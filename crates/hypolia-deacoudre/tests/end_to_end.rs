use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use crossbeam_channel::{Receiver, RecvTimeoutError};
use hypolia_deacoudre::{DeaCoudreConfig, DeaCoudrePlugin};
use hypolia_protocol::{
    GameKind, HeartbeatRequest, LevelProgress, MatchOutcome, MatchReport, MatchReportAck,
    PhaseUpdateRequest, PlayerReward, SendToLobbyRequest, ServerKind, ServerPhase,
};
use rspigot_core::config::{GameConfig, LevelData};
use rspigot_core::events::{ClientEvent, DigAction, Direction, Hand, Inbound, PlayerInput};
use rspigot_core::ports::{ChunkGenerator, ChunkStore, ClientLink, EntityStore, StoreError};
use rspigot_core::server::Server;
use rspigot_core::status::StatusBoard;
use rspigot_core::worlds::WorldSpec;
use rspigot_domain::chunk::ChunkColumn;
use rspigot_domain::player::{ClientSettings, GameProfile, PlayerId};
use rspigot_domain::text::Component;
use rspigot_domain::world::Dimension;
use rspigot_domain::{BiomeId, BlockPos, BlockStateId, ChunkPos, Identifier, Vec3};
use rspigot_nbt::Compound;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::watch;
use uuid::Uuid;

const TICK: Duration = Duration::from_millis(50);
const PATIENCE: Duration = Duration::from_secs(60);
const DEFAULT_SPAWN: Vec3 = Vec3::new(0.5, 65.0, 0.5);
const EXPECTED_TOKEN: &str = "e2e-orch-secret";

#[derive(Clone, Default)]
struct Link {
    events: Arc<Mutex<Vec<ClientEvent>>>,
    closed: Arc<AtomicBool>,
}

impl Link {
    fn take(&self) -> Vec<ClientEvent> {
        self.events
            .lock()
            .map(|mut e| std::mem::take(&mut *e))
            .unwrap_or_default()
    }
}

impl ClientLink for Link {
    fn send(&self, event: ClientEvent) {
        if let Ok(mut events) = self.events.lock() {
            events.push(event);
        }
    }

    fn disconnect(&self, _: Component) {
        self.closed.store(true, Ordering::Release);
    }

    fn is_connected(&self) -> bool {
        !self.closed.load(Ordering::Acquire)
    }
}

struct NoStore;

impl ChunkStore for NoStore {
    fn load(&self, _: &Identifier, _: ChunkPos) -> Result<Option<ChunkColumn>, StoreError> {
        Ok(None)
    }
    fn save(&self, _: &Identifier, _: &ChunkColumn) -> Result<(), StoreError> {
        Ok(())
    }
    fn flush(&self) -> Result<(), StoreError> {
        Ok(())
    }
}

impl EntityStore for NoStore {
    fn load_entities(
        &self,
        _: &Identifier,
        _: ChunkPos,
    ) -> Result<Option<Vec<Compound>>, StoreError> {
        Ok(None)
    }
    fn save_entities(&self, _: &Identifier, _: ChunkPos, _: &[Compound]) -> Result<(), StoreError> {
        Ok(())
    }
}

struct VoidPlatform;

impl ChunkGenerator for VoidPlatform {
    fn generate(&self, dimension: &Dimension, pos: ChunkPos) -> ChunkColumn {
        let mut chunk = ChunkColumn::empty(pos, dimension.height, BiomeId(0));
        if pos == ChunkPos::new(0, 0) {
            for x in 0..4 {
                for z in 0..4 {
                    chunk.set_block(BlockPos::new(x, 64, z), BlockStateId(1));
                }
            }
        }
        chunk
    }

    fn spawn_point(&self, _: &Dimension) -> Vec3 {
        DEFAULT_SPAWN
    }
}

struct TestPlayer {
    id: PlayerId,
    link: Link,
    log: Vec<ClientEvent>,
    confirmed_cursor: usize,
    pos: Vec3,
}

impl TestPlayer {
    fn drain_into_log(&mut self) -> &[ClientEvent] {
        self.log.extend(self.link.take());
        &self.log
    }

    fn received_chunk(&mut self, pos: ChunkPos) -> bool {
        self.drain_into_log()
            .iter()
            .any(|event| matches!(event, ClientEvent::Chunk { chunk, .. } if chunk.pos() == pos))
    }

    fn said(&mut self, text: &str) -> bool {
        self.drain_into_log().iter().any(|event| {
            matches!(event, ClientEvent::SystemChat { message, .. } if message.plain_text().contains(text))
        })
    }

    fn last_teleport_y(&mut self) -> Option<f64> {
        self.drain_into_log()
            .iter()
            .rev()
            .find_map(|event| match event {
                ClientEvent::Teleport { position, .. } => Some(position.y),
                _ => None,
            })
    }
}

fn world_factory(server: &mut Server<Link>, spec: &WorldSpec) -> Result<(), String> {
    server.load_world(spec, Arc::new(VoidPlatform), Arc::new(NoStore));
    Ok(())
}

fn build_server() -> Server<Link> {
    let config = GameConfig {
        view_distance: 4,
        spawn_chunk_radius: 2,
        chunk_workers: 2,
        spawn_protection: 0,
        ..GameConfig::default()
    };
    let mut server = Server::new(
        config,
        LevelData::default(),
        Arc::new(NoStore),
        Arc::new(VoidPlatform),
        StatusBoard::new(20),
    )
    .with_world_factory(world_factory);
    server.wait_for_spawn(Duration::from_secs(10));
    server
}

fn confirm_teleports(server: &mut Server<Link>, player: &mut TestPlayer) {
    player.drain_into_log();
    let mut updates = Vec::new();
    for event in &player.log[player.confirmed_cursor..] {
        if let ClientEvent::Teleport { id, position, .. } = event {
            updates.push((*id, *position));
        }
    }
    player.confirmed_cursor = player.log.len();
    for (id, pos) in updates {
        player.pos = pos;
        server.handle(Inbound::Input {
            player: player.id,
            input: PlayerInput::TeleportConfirm(id),
        });
    }
    server.deliver();
}

fn join(server: &mut Server<Link>, name: &str) -> TestPlayer {
    let link = Link::default();
    let id = PlayerId::offline(name);
    server.handle(Inbound::Join {
        profile: GameProfile {
            id,
            name: name.to_owned(),
            properties: Vec::new(),
        },
        settings: ClientSettings::default(),
        link: link.clone(),
        address: std::net::Ipv4Addr::LOCALHOST.into(),
        session: 0,
    });
    server.deliver();
    server.tick();
    let mut player = TestPlayer {
        id,
        link,
        log: Vec::new(),
        confirmed_cursor: 0,
        pos: DEFAULT_SPAWN,
    };
    assert!(player.received_chunk(DEFAULT_SPAWN.chunk()));
    confirm_teleports(server, &mut player);
    server.handle(Inbound::Input {
        player: id,
        input: PlayerInput::Loaded,
    });
    player
}

struct Core {
    server: Server<Link>,
    inbox: Receiver<Inbound<Link>>,
    plugin: Option<u64>,
    next_tick: Instant,
}

impl Core {
    fn new(inbox: Receiver<Inbound<Link>>) -> Self {
        Self {
            server: build_server(),
            inbox,
            plugin: None,
            next_tick: Instant::now(),
        }
    }

    fn run_until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !done(self) {
            let now = Instant::now();
            assert!(now < deadline, "timed out waiting for: {what}");
            if now >= self.next_tick {
                let waiting = self.inbox.len();
                let inbox = self.inbox.clone();
                for msg in inbox.try_iter().take(waiting) {
                    self.handle(msg);
                }
                self.server.tick();
                self.next_tick += TICK;
                continue;
            }
            match self.inbox.recv_timeout(self.next_tick - now) {
                Ok(msg) => self.handle(msg),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => panic!("plugin host stopped"),
            }
        }
    }

    fn handle(&mut self, msg: Inbound<Link>) {
        match &msg {
            Inbound::PluginConnected { connection, .. } => self.plugin = Some(*connection),
            Inbound::PluginDisconnected { connection } if self.plugin == Some(*connection) => {
                self.plugin = None;
            }
            _ => {}
        }
        self.server.handle(msg);
        self.server.deliver();
    }
}

#[derive(Default)]
struct MockOrchestrator {
    heartbeats: Vec<HeartbeatRequest>,
    phase_updates: Vec<(String, ServerPhase)>,
    send_lobby_calls: Vec<(Uuid, Option<String>)>,
    unauthorized_requests: usize,
    report_attempts: Vec<MatchReport>,
    order: Vec<&'static str>,
}

type SharedOrchestrator = Arc<Mutex<MockOrchestrator>>;

fn authorized(headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        == Some(EXPECTED_TOKEN)
}

fn progress(level: u32) -> LevelProgress {
    LevelProgress {
        level,
        xp_into_level: 10,
        xp_for_next: 100,
        total_xp: 10,
    }
}

fn ack_for(report: &MatchReport) -> MatchReportAck {
    MatchReportAck {
        match_id: report.match_id,
        counted: true,
        duplicate: false,
        rewards: report
            .participants
            .iter()
            .map(|participant| PlayerReward {
                uuid: participant.uuid,
                xp: if participant.outcome == MatchOutcome::Win {
                    150
                } else {
                    50
                },
                coins: 30,
                game: progress(12),
                game_level_up: participant.outcome == MatchOutcome::Win,
                network: progress(3),
                network_level_up: false,
            })
            .collect(),
    }
}

fn mock_orchestrator_router(state: SharedOrchestrator) -> Router {
    Router::new()
        .route(
            "/api/v1/servers/heartbeat",
            post(
                |State(orch): State<SharedOrchestrator>,
                 headers: HeaderMap,
                 Json(body): Json<HeartbeatRequest>| async move {
                    let mut guard = orch.lock().unwrap();
                    if !authorized(&headers) {
                        guard.unauthorized_requests += 1;
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    guard.heartbeats.push(body);
                    Json(json!({ "ok": true })).into_response()
                },
            ),
        )
        .route(
            "/api/v1/servers/{server_id}/phase",
            post(
                |State(orch): State<SharedOrchestrator>,
                 AxumPath(server_id): AxumPath<String>,
                 headers: HeaderMap,
                 Json(body): Json<PhaseUpdateRequest>| async move {
                    let mut guard = orch.lock().unwrap();
                    if !authorized(&headers) {
                        guard.unauthorized_requests += 1;
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    if body.phase == ServerPhase::Ending {
                        guard.order.push("phase_ending");
                    }
                    guard.phase_updates.push((server_id, body.phase));
                    Json(json!({ "ok": true })).into_response()
                },
            ),
        )
        .route(
            "/api/v1/players/{uuid}/send-lobby",
            post(
                |State(orch): State<SharedOrchestrator>,
                 AxumPath(uuid): AxumPath<Uuid>,
                 headers: HeaderMap,
                 Json(body): Json<SendToLobbyRequest>| async move {
                    let mut guard = orch.lock().unwrap();
                    if !authorized(&headers) {
                        guard.unauthorized_requests += 1;
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    guard.order.push("send_lobby");
                    guard.send_lobby_calls.push((uuid, body.reason));
                    Json(json!({ "ok": true })).into_response()
                },
            ),
        )
        .route(
            "/api/v1/matches",
            post(
                |State(orch): State<SharedOrchestrator>,
                 headers: HeaderMap,
                 Json(body): Json<MatchReport>| async move {
                    let mut guard = orch.lock().unwrap();
                    if !authorized(&headers) {
                        guard.unauthorized_requests += 1;
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    guard.order.push("report");
                    guard.report_attempts.push(body.clone());
                    Json(ack_for(&body)).into_response()
                },
            ),
        )
        .with_state(state)
}
#[derive(Default)]
struct Seen {
    entries: Mutex<Vec<(&'static str, bool)>>,
}

impl Seen {
    fn push(&self, kind: &'static str, cancelled: bool) {
        self.entries.lock().unwrap().push((kind, cancelled));
    }

    fn entries(&self) -> Vec<(&'static str, bool)> {
        self.entries.lock().unwrap().clone()
    }

    fn summary(&self) -> String {
        let mut counts: std::collections::BTreeMap<(&str, bool), usize> = Default::default();
        for entry in self.entries() {
            *counts.entry(entry).or_default() += 1;
        }
        format!("{counts:?}")
    }
}

#[derive(rspigot_plugin::Plugin)]
#[plugin(name = "e2e-spy")]
struct Spy {
    seen: Arc<Seen>,
}

#[rspigot_plugin::listeners]
impl Spy {
    async fn on_block_place(&self, event: &rspigot_plugin::BlockPlace) {
        self.seen.push("place", event.is_cancelled());
    }

    async fn on_block_break(&self, event: &rspigot_plugin::BlockBreak) {
        self.seen.push("break", event.is_cancelled());
    }

    async fn on_player_drop_item(&self, event: &rspigot_plugin::PlayerDropItem) {
        self.seen.push("drop", event.is_cancelled());
    }

    async fn on_block_from_to(&self, event: &rspigot_plugin::BlockFromTo) {
        self.seen.push("flow", event.is_cancelled());
    }

    async fn on_entity_damage(&self, event: &rspigot_plugin::EntityDamage) {
        if event.entity_type() == rspigot_plugin::EntityType::Player
            && event.cause() == rspigot_plugin::EntityDamageCause::Fall
        {
            self.seen.push("fall_damage", event.is_cancelled());
        }
    }
}

struct Rig {
    runtime: tokio::runtime::Runtime,
    core: Core,
    orchestrator: SharedOrchestrator,
    plugin: tokio::task::JoinHandle<Result<(), rspigot_plugin::Error>>,
    _stop: watch::Sender<bool>,
    seen: Arc<Seen>,
    spy: tokio::task::JoinHandle<Result<(), rspigot_plugin::Error>>,
}

fn plain_arena() -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("deacoudre-e2e-arena-{}.json", std::process::id()));
    if !path.exists() {
        std::fs::write(&path, r#"{"decor": "none", "tiers": [{"height": 15, "multiplier": 100}, {"height": 25, "multiplier": 150}, {"height": 35, "multiplier": 200}]}"#).expect("write the e2e arena");
    }
    path
}

fn test_config(orchestrator: Option<std::net::SocketAddr>) -> DeaCoudreConfig {
    DeaCoudreConfig {
        server_id: "deacoudre-e2e".to_owned(),
        orchestrator_url: orchestrator.map(|addr| format!("http://{addr}")),
        orchestrator_token: orchestrator.map(|_| EXPECTED_TOKEN.to_owned()),
        heartbeat_interval: Duration::from_millis(500),
        ephemeral_pod: orchestrator.is_some(),
        arena_path: plain_arena(),
        min_players: 2,
        max_players: 4,
        rounds: 1,
        countdown_secs: 1,
        announce_secs: 1,
        prepare_secs: 1,
        fall_max_secs: 1,
        end_delay_secs: 1,
        version: None,
    }
}

fn boot(with_orchestrator: bool, tune: impl FnOnce(&mut DeaCoudreConfig)) -> Rig {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("info")
        .with_test_writer()
        .try_init();
    let runtime = tokio::runtime::Runtime::new().unwrap();

    let host_listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
    let host_addr = host_listener.local_addr().unwrap();
    let (inbound_tx, inbox_rx) = crossbeam_channel::unbounded::<Inbound<Link>>();
    let (stop_tx, stop_rx) = watch::channel(false);
    runtime.spawn(rspigot_plugins::serve(
        host_listener,
        None,
        inbound_tx,
        stop_rx,
    ));

    let orchestrator: SharedOrchestrator = Arc::new(Mutex::new(MockOrchestrator::default()));
    let orch_addr = if with_orchestrator {
        let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let addr = listener.local_addr().unwrap();
        let router = mock_orchestrator_router(Arc::clone(&orchestrator));
        runtime.spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Some(addr)
    } else {
        None
    };

    let mut config = test_config(orch_addr);
    tune(&mut config);
    let plugin = runtime.spawn(rspigot_plugin::run_with(
        DeaCoudrePlugin::new(config),
        format!("http://{host_addr}"),
        None,
    ));
    let seen = Arc::new(Seen::default());
    let spy = runtime.spawn(rspigot_plugin::run_with(
        Spy {
            seen: Arc::clone(&seen),
        },
        format!("http://{host_addr}"),
        None,
    ));
    Rig {
        runtime,
        core: Core::new(inbox_rx),
        orchestrator,
        plugin,
        _stop: stop_tx,
        seen,
        spy,
    }
}

impl Rig {
    fn finish(self) {
        self.plugin.abort();
        self.spy.abort();
        drop(self.runtime);
    }
}

#[test]
fn spec_dac_19_end_of_game_sends_the_report_returns_everyone_and_ends_the_pod() {
    let mut rig = boot(true, |_| {});
    let orchestrator = Arc::clone(&rig.orchestrator);
    rig.core
        .run_until("the plugin connects and the server is waiting", |c| {
            c.plugin.is_some()
                && orchestrator
                    .lock()
                    .unwrap()
                    .heartbeats
                    .iter()
                    .any(|hb| hb.phase == ServerPhase::Waiting && hb.kind == ServerKind::DeACoudre)
        });

    let mut alice = join(&mut rig.core.server, "Alice");
    let mut bob = join(&mut rig.core.server, "Bob");

    rig.core
        .run_until("the game is played and the pod is ending", |c| {
            confirm_teleports(&mut c.server, &mut alice);
            confirm_teleports(&mut c.server, &mut bob);
            let guard = orchestrator.lock().unwrap();
            !guard.report_attempts.is_empty()
                && guard.send_lobby_calls.len() >= 2
                && guard
                    .phase_updates
                    .iter()
                    .any(|(_, phase)| *phase == ServerPhase::Ending)
                && guard
                    .heartbeats
                    .iter()
                    .any(|hb| hb.phase == ServerPhase::Ending)
        });

    let guard = orchestrator.lock().unwrap();
    assert_eq!(guard.report_attempts.len(), 1);
    let report = &guard.report_attempts[0];
    assert_eq!(report.game, GameKind::DeACoudre);
    assert_eq!(report.server_id, "deacoudre-e2e");
    assert!(!report.forced_start);
    assert_eq!(report.participants.len(), 2);
    let names: Vec<&str> = report
        .participants
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert!(names.contains(&"Alice") && names.contains(&"Bob"));
    assert!(report.participants.iter().all(|p| p.completed));
    assert!(
        report
            .participants
            .iter()
            .all(|p| p.outcome == MatchOutcome::Draw)
    );

    let returned: Vec<Uuid> = guard
        .send_lobby_calls
        .iter()
        .map(|(uuid, _)| *uuid)
        .collect();
    assert!(returned.contains(&alice.id.0) && returned.contains(&bob.id.0));
    assert!(
        guard
            .send_lobby_calls
            .iter()
            .all(|(_, reason)| reason.as_deref() == Some("fin de partie"))
    );
    assert_eq!(
        guard.phase_updates,
        vec![("deacoudre-e2e".to_owned(), ServerPhase::Ending)]
    );

    let report_at = guard
        .order
        .iter()
        .position(|step| *step == "report")
        .unwrap();
    let ending_at = guard
        .order
        .iter()
        .position(|step| *step == "phase_ending")
        .unwrap();
    let last_lobby = guard
        .order
        .iter()
        .rposition(|step| *step == "send_lobby")
        .unwrap();
    assert!(report_at < last_lobby && last_lobby < ending_at);
    assert_eq!(guard.unauthorized_requests, 0);
    drop(guard);
    for player in [&mut alice, &mut bob] {
        assert!(player.said("RÉCAP DE PARTIE • Dé à coudre"));
        assert!(player.said("+50 XP • +30 coins"));
        assert!(player.said("Niveau Dé à coudre 12"));
        assert!(player.said("Niveau réseau 3"));
        assert!(player.said("[Rejouer]"));
    }
    rig.finish();
}

impl Core {
    fn pump(&mut self, duration: Duration) {
        let until = Instant::now() + duration;
        self.run_until("a short pause", |_| Instant::now() >= until);
    }
}

impl TestPlayer {
    fn health_readings(&mut self) -> Vec<f32> {
        self.drain_into_log()
            .iter()
            .filter_map(|event| match event {
                ClientEvent::Health { health, .. } => Some(*health),
                _ => None,
            })
            .collect()
    }
}

fn step_to(core: &mut Core, player: &mut TestPlayer, position: Vec3, on_ground: bool) {
    core.server.handle(Inbound::Input {
        player: player.id,
        input: PlayerInput::Move {
            position: Some(position),
            rotation: None,
            on_ground,
        },
    });
    core.server.deliver();
    core.pump(TICK);
    confirm_teleports(&mut core.server, player);
}

#[test]
fn spec_dac_17_fall_damage_placing_breaking_dropping_and_flowing_are_cancelled() {
    let mut rig = boot(false, |config| {
        config.prepare_secs = 60;
        config.fall_max_secs = 30;
    });
    rig.core
        .run_until("the plugin connects", |c| c.plugin.is_some());
    rig.core.pump(Duration::from_secs(2));

    let mut alice = join(&mut rig.core.server, "Alice");
    let mut bob = join(&mut rig.core.server, "Bob");

    rig.core
        .run_until("both players stand on the waiting deck", |c| {
            confirm_teleports(&mut c.server, &mut alice);
            confirm_teleports(&mut c.server, &mut bob);
            alice
                .last_teleport_y()
                .is_some_and(|y| (y - 66.0).abs() < 0.5)
                && bob
                    .last_teleport_y()
                    .is_some_and(|y| (y - 66.0).abs() < 0.5)
        });

    rig.core
        .run_until("a jumper is placed on the first platform", |c| {
            confirm_teleports(&mut c.server, &mut alice);
            confirm_teleports(&mut c.server, &mut bob);
            alice
                .last_teleport_y()
                .is_some_and(|y| (y - 80.0).abs() < 0.5)
                || bob
                    .last_teleport_y()
                    .is_some_and(|y| (y - 80.0).abs() < 0.5)
        });
    let (mut jumper, mut other) = if alice
        .last_teleport_y()
        .is_some_and(|y| (y - 80.0).abs() < 0.5)
    {
        (alice, bob)
    } else {
        (bob, alice)
    };
    let other_name = if other.id == PlayerId::offline("Bob") {
        "Bob"
    } else {
        "Alice"
    };

    let started = Instant::now();
    let mut y = jumper.pos.y;
    while y > 68.5 {
        y -= 0.8;
        let at = Vec3::new(0.5, y.max(68.0), -4.5);
        step_to(&mut rig.core, &mut jumper, at, false);
    }
    step_to(&mut rig.core, &mut jumper, Vec3::new(0.5, 68.0, -4.5), true);

    rig.core
        .run_until("the fall of the jumper reaches the game as a miss", |c| {
            confirm_teleports(&mut c.server, &mut jumper);
            confirm_teleports(&mut c.server, &mut other);
            jumper.said("a raté son saut")
        });
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "the miss came from the fall delay, not from the fall damage"
    );
    let readings = jumper.health_readings();
    assert!(
        readings.iter().all(|health| *health >= 20.0),
        "the jumper was hurt: {readings:?}"
    );

    rig.core
        .run_until("the next jumper is placed on the first platform", |c| {
            confirm_teleports(&mut c.server, &mut other);
            confirm_teleports(&mut c.server, &mut jumper);
            other
                .last_teleport_y()
                .is_some_and(|y| (y - 80.0).abs() < 0.5)
        });
    let ground = BlockPos::new(1, 79, -4);
    rig.core.pump(Duration::from_millis(800));
    rig.core
        .server
        .handle(Inbound::Console(format!("gamemode creative {other_name}")));
    rig.core.server.handle(Inbound::Console(format!(
        "give {other_name} minecraft:stone 8"
    )));
    rig.core.server.handle(Inbound::Console(format!(
        "give {other_name} minecraft:water_bucket 1"
    )));
    rig.core.server.handle(Inbound::Console(
        "setblock 0 66 8 minecraft:water".to_owned(),
    ));
    rig.core.pump(Duration::from_millis(400));
    confirm_teleports(&mut rig.core.server, &mut other);

    let mut sequence = 1;
    for _attempt in 0..5 {
        let seen = rig.seen.entries();
        if ["place", "break"]
            .iter()
            .all(|kind| seen.iter().any(|(seen_kind, _)| seen_kind == kind))
        {
            break;
        }
        confirm_teleports(&mut rig.core.server, &mut other);
        rig.core.server.handle(Inbound::Input {
            player: other.id,
            input: PlayerInput::Dig {
                action: DigAction::Start,
                pos: ground,
                face: Direction::Up,
                sequence,
            },
        });
        rig.core.server.deliver();
        rig.core.pump(Duration::from_millis(400));

        rig.core.server.handle(Inbound::Input {
            player: other.id,
            input: PlayerInput::Move {
                position: None,
                rotation: Some(rspigot_domain::Rotation {
                    yaw: 0.0,
                    pitch: 90.0,
                }),
                on_ground: true,
            },
        });
        rig.core.server.deliver();
        rig.core.pump(Duration::from_millis(100));
        for slot in 0..9u8 {
            let act = |rig: &mut Rig, input: PlayerInput| {
                rig.core.server.handle(Inbound::Input {
                    player: other.id,
                    input,
                });
                rig.core.server.deliver();
                rig.core.pump(Duration::from_millis(60));
            };
            act(&mut rig, PlayerInput::HeldSlot(slot));
            sequence += 1;
            act(
                &mut rig,
                PlayerInput::UseItemOn {
                    hand: Hand::Main,
                    pos: ground,
                    face: Direction::Up,
                    cursor: Vec3::new(0.5, 1.0, 0.5),
                    inside_block: false,
                    sequence,
                },
            );
            sequence += 1;
            act(
                &mut rig,
                PlayerInput::UseItem {
                    hand: Hand::Main,
                    sequence,
                    rotation: rspigot_domain::Rotation {
                        yaw: 0.0,
                        pitch: 90.0,
                    },
                },
            );
            sequence += 1;
            act(
                &mut rig,
                PlayerInput::Dig {
                    action: DigAction::DropItem,
                    pos: BlockPos::new(0, 0, 0),
                    face: Direction::Down,
                    sequence,
                },
            );
        }
    }
    let seen = rig.seen.entries();
    for kind in ["fall_damage", "place", "break", "drop", "flow"] {
        let outcomes: Vec<bool> = seen
            .iter()
            .filter(|(seen_kind, _)| *seen_kind == kind)
            .map(|(_, cancelled)| *cancelled)
            .collect();
        assert!(
            !outcomes.is_empty(),
            "no {kind} event reached the plugin: {}",
            rig.seen.summary()
        );
        assert!(
            outcomes.iter().all(|cancelled| *cancelled),
            "a {kind} event was allowed: {}",
            rig.seen.summary()
        );
    }

    assert_eq!(rig.core.server.player_health(jumper.id), Some(20.0));
    assert_eq!(rig.core.server.player_health(other.id), Some(20.0));
    rig.finish();
}

impl TestPlayer {
    fn teleport_ys_since(&mut self, from: usize) -> Vec<f64> {
        self.drain_into_log()[from..]
            .iter()
            .filter_map(|event| match event {
                ClientEvent::Teleport { position, .. } => Some(position.y),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn choosing_a_higher_level_lifts_the_platform_block_by_block() {
    let mut rig = boot(false, |config| config.prepare_secs = 60);
    let mut alice = join(&mut rig.core.server, "Alice");
    let mut bob = join(&mut rig.core.server, "Bob");
    rig.core
        .run_until("a jumper stands on the first level", |c| {
            confirm_teleports(&mut c.server, &mut alice);
            confirm_teleports(&mut c.server, &mut bob);
            [alice.last_teleport_y(), bob.last_teleport_y()]
                .iter()
                .any(|y| y.is_some_and(|y| (y - 80.0).abs() < 0.5))
        });
    let jumper = if alice
        .last_teleport_y()
        .is_some_and(|y| (y - 80.0).abs() < 0.5)
    {
        &mut alice
    } else {
        &mut bob
    };
    let mark = jumper.drain_into_log().len();
    rig.core.server.handle(Inbound::Input {
        player: jumper.id,
        input: PlayerInput::Command("dac up".to_owned()),
    });
    rig.core.server.deliver();
    rig.core
        .run_until("the jumper reaches the second level", |c| {
            confirm_teleports(&mut c.server, jumper);
            jumper
                .last_teleport_y()
                .is_some_and(|y| (y - 90.0).abs() < 0.5)
        });
    let path = jumper.teleport_ys_since(mark);
    let mut steps: Vec<i64> = path.iter().map(|y| y.round() as i64).collect();
    steps.dedup();
    assert_eq!(steps, (81..=90).collect::<Vec<i64>>(), "{path:?}");
    rig.finish();
}
