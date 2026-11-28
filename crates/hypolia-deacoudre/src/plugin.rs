use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use deacoudre_domain::{Event, Game, PhaseKind, PlayerId, TierIndex};
use hypolia_protocol::{GameKind, JoinQueueRequest, QueueJoinStatus};
use rspigot_plugin::prelude::*;
use tokio::task::JoinHandle;

use crate::arena::{Arena, ArenaSettings, Layout, place_all};
use crate::config::{DeaCoudreConfig, load_settings};
use crate::game_task::{GameHandle, GameTask};
use crate::heartbeat::{Beat, starting_request};
use crate::hud::{GAME_NAME, Sidebar};
use crate::listeners::{fall_damage_event, move_events};
use crate::orchestrator::OrchestratorClient;
use crate::report::ReportTracker;
use crate::roster::Roster;
use crate::rspigot_executor::{RspigotExecutor, tier_of_item};

const ADMIN_PERMISSION: &str = "deacoudre.admin";
const ACTIONS: [&str; 6] = ["leave", "hub", "up", "version", "forcestart", "stop"];
pub const SHUTDOWN_REPORT_GRACE: Duration = Duration::from_secs(5);

struct Runtime {
    handle: GameHandle,
    lifting: Arc<AtomicBool>,
    layout: Layout,
    arena: Arena,
    roster: Arc<Roster>,
}

fn short_ref(raw: Option<&str>) -> String {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_else(|| "?".to_owned(), |value| value.chars().take(7).collect())
}

fn seed_from(counter: &AtomicU64) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64);
    nanos ^ counter.fetch_add(1, Ordering::Relaxed).rotate_left(32)
}

fn replay_reply(status: QueueJoinStatus, position: usize, target: Option<&str>) -> String {
    match status {
        QueueJoinStatus::Transferring => "§aPartie trouvée, transfert en cours…".to_owned(),
        QueueJoinStatus::NotPartyLeader => format!(
            "§cSeul §f{} §cpeut relancer une partie pour le groupe.",
            target.unwrap_or("le chef")
        ),
        QueueJoinStatus::AlreadyQueued => {
            format!("§eTu es déjà en file pour Dé à coudre (position {position}).")
        }
        QueueJoinStatus::Queued => {
            format!(
                "§aTu es en file pour une nouvelle partie de Dé à coudre (position {position})."
            )
        }
    }
}

#[derive(Clone)]
pub struct ShutdownHandle {
    beat: Arc<OnceLock<Arc<Beat>>>,
    reports: Arc<ReportTracker>,
}

impl ShutdownHandle {
    pub async fn drain(&self) {
        if let Some(beat) = self.beat.get() {
            beat.shutdown().await;
        }
        if !self.reports.wait_idle(SHUTDOWN_REPORT_GRACE).await {
            tracing::warn!("rapport de partie encore en cours à l'arrêt, abandon");
        }
    }
}

#[derive(Plugin)]
pub struct DeaCoudrePlugin {
    config: DeaCoudreConfig,
    orchestrator: Option<Arc<OrchestratorClient>>,
    runtime: OnceLock<Runtime>,
    beat: Arc<OnceLock<Arc<Beat>>>,
    reports: Arc<ReportTracker>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
}

impl Default for DeaCoudrePlugin {
    fn default() -> Self {
        Self::new(DeaCoudreConfig::default())
    }
}

impl DeaCoudrePlugin {
    pub fn new(config: DeaCoudreConfig) -> Self {
        let orchestrator = config.orchestrator_url.as_deref().map(|url| {
            Arc::new(OrchestratorClient::new(
                url,
                config.orchestrator_token.clone(),
            ))
        });
        Self {
            config,
            orchestrator,
            runtime: OnceLock::new(),
            beat: Arc::new(OnceLock::new()),
            reports: Arc::new(ReportTracker::default()),
            tasks: Mutex::new(Vec::new()),
        }
    }

    pub fn shutdown_handle(&self) -> ShutdownHandle {
        ShutdownHandle {
            beat: Arc::clone(&self.beat),
            reports: Arc::clone(&self.reports),
        }
    }

    fn handle(&self) -> Option<&GameHandle> {
        self.runtime.get().map(|runtime| &runtime.handle)
    }

    fn keep(&self, task: JoinHandle<()>) {
        self.tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(task);
    }

    async fn actions(&self, _player: &Player, typed: &str) -> Vec<String> {
        ACTIONS
            .iter()
            .filter(|action| action.starts_with(typed))
            .map(|action| (*action).to_owned())
            .collect()
    }

    async fn admit(&self, player: Player) {
        let Some(runtime) = self.runtime.get() else {
            return;
        };
        player.game_mode.set(GameMode::Adventure);
        player.inventory.clear();
        runtime.roster.insert(player.clone());
        let (position, rotation) = match runtime.handle.snapshot().phase {
            PhaseKind::Playing | PhaseKind::Ended => runtime.layout.stands(),
            PhaseKind::Waiting | PhaseKind::Countdown => runtime.layout.waiting_room(),
        };
        let location = Location {
            world: runtime.arena.world.id().to_owned(),
            position,
            rotation,
        };
        if let Err(error) = player.location.teleport_to(&location).await {
            tracing::warn!(player = %player.name, "téléportation à l'arrivée impossible : {error}");
        }
        runtime.handle.send(Event::Join {
            player: PlayerId(player.uuid),
            name: player.name,
        });
    }

    async fn send_hub(&self, player: &Player) {
        match &self.orchestrator {
            Some(orchestrator) => {
                player.message.send("§eRetour au Hub Hypolia...");
                if let Err(error) = orchestrator
                    .send_player_to_lobby(player.uuid, Some("retour demandé".to_owned()))
                    .await
                {
                    tracing::warn!(player = %player.name, "send-lobby échoué : {error}");
                    player
                        .message
                        .send("§cOrchestrateur indisponible, utilisez §d/hub§c.");
                }
            }
            None => player
                .message
                .send("§eUtilisez §d/hub §epour retourner au Hub Hypolia."),
        }
    }

    async fn replay(&self, player: &Player) {
        if self
            .handle()
            .is_some_and(|handle| handle.snapshot().phase == PhaseKind::Playing)
        {
            player
                .message
                .send("§cLa partie est en cours : attends la fin pour rejouer.");
            return;
        }
        let Some(orchestrator) = &self.orchestrator else {
            player
                .message
                .send("§cRejouer n'est pas disponible sur ce serveur.");
            return;
        };
        let request = JoinQueueRequest {
            player_uuid: player.uuid,
            player_name: player.name.clone(),
            game: GameKind::DeACoudre,
            match_size: 0,
        };
        match orchestrator.join_queue(&request).await {
            Ok(response) => player.message.send(replay_reply(
                response.status,
                response.position,
                response.target_server.as_deref(),
            )),
            Err(error) => {
                tracing::warn!(player = %player.name, "rejouer : file indisponible : {error}");
                player
                    .message
                    .send("§cFile d'attente indisponible, réessaie depuis le Hub.");
            }
        }
    }

    fn settings(&self) -> ArenaSettings {
        let settings = load_settings(&self.config.arena_path);
        match settings.tiers().and_then(|_| settings.pool()) {
            Ok(_) => settings,
            Err(error) => {
                tracing::error!("arène invalide, arène par défaut : {error}");
                ArenaSettings::default()
            }
        }
    }
}

#[listeners]
impl DeaCoudrePlugin {
    async fn on_enable(&self, server: &Server) {
        if let Some(orchestrator) = &self.orchestrator
            && let Err(error) = orchestrator
                .send_heartbeat(&starting_request(&self.config))
                .await
        {
            tracing::warn!("heartbeat de démarrage refusé : {error}");
        }

        let settings = self.settings();
        let (Ok(tiers), Ok(pool)) = (settings.tiers(), settings.pool()) else {
            tracing::error!("impossible de construire les règles de l'arène");
            return;
        };
        let arena = match Arena::create(server, settings).await {
            Ok(arena) => arena,
            Err(error) => {
                tracing::error!("impossible de créer l'arène Dé à coudre : {error}");
                return;
            }
        };
        let placed = place_all(&arena).await;
        tracing::info!(
            placed,
            reused = arena.reused,
            "arène Dé à coudre construite"
        );

        let roster = Arc::new(Roster::default());
        let bar = match server
            .boss_bars
            .create(GAME_NAME, BarColor::Purple, BarStyle::Solid, &[])
            .await
        {
            Ok(bar) => Some(bar),
            Err(error) => {
                tracing::warn!("boss bar indisponible : {error}");
                None
            }
        };
        let sidebar = Sidebar::new(server.scoreboard_manager.main_scoreboard(), bar);
        let executor = RspigotExecutor::new(
            arena.clone(),
            Arc::clone(&roster),
            sidebar,
            self.orchestrator.clone(),
            self.config.server_id.clone(),
            Arc::clone(&self.reports),
            self.config.ephemeral_pod,
        );
        let lifting = executor.lifting();
        let rules = self.config.rules(tiers);
        let counter = AtomicU64::new(0);
        let make_game = move || Game::new(rules.clone(), pool.clone(), seed_from(&counter));
        let (task, handle) =
            GameTask::new(make_game(), make_game, executor, self.config.ephemeral_pod);
        let runtime = Runtime {
            handle: handle.clone(),
            lifting,
            layout: arena.layout.clone(),
            arena,
            roster: Arc::clone(&roster),
        };
        if self.runtime.set(runtime).is_err() {
            return;
        }
        self.keep(tokio::spawn(task.run()));

        match server.get_players().await {
            Ok(players) => {
                for player in players {
                    self.admit(player).await;
                }
            }
            Err(error) => tracing::warn!("impossible de lister les joueurs : {error}"),
        }

        if let Some(orchestrator) = &self.orchestrator {
            let beat = Arc::new(Beat::new(
                Arc::clone(orchestrator),
                &self.config,
                roster,
                handle.subscribe(),
            ));
            if self.beat.set(Arc::clone(&beat)).is_ok() {
                self.keep(beat.spawn(self.config.heartbeat_interval));
            }
        }

        tracing::info!(
            server_id = %self.config.server_id,
            orchestrator = ?self.config.orchestrator_url,
            ephemeral = self.config.ephemeral_pod,
            min_players = self.config.min_players,
            max_players = self.config.max_players,
            rounds = self.config.rounds,
            "hypolia-deacoudre initialisé"
        );
    }

    async fn on_disable(&self) {
        for task in self
            .tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain(..)
        {
            task.abort();
        }
    }

    #[command("rejouer")]
    async fn rejouer(&self, ctx: Context) {
        self.replay(&ctx.sender).await;
    }

    #[command("dac")]
    async fn dac(&self, ctx: Context, #[suggest(Self::actions)] action: String) {
        let Some(handle) = self.handle() else {
            ctx.reply("§cLe jeu n'est pas prêt.");
            return;
        };
        let player = &ctx.sender;
        let id = PlayerId(player.uuid);
        let admin = player.permissions.has(ADMIN_PERMISSION);
        match action.as_str() {
            "leave" => {
                handle.send(Event::Leave(id));
                self.send_hub(player).await;
            }
            "hub" => self.send_hub(player).await,
            "up" => handle.send(Event::TierUp(id)),
            "version" => ctx.reply(format!(
                "§bDé à coudre §8» §7serveur §f{} §8• §7plugin §f{} §8• §7rspigot §f{}",
                self.config.server_id,
                self.config.version.as_deref().unwrap_or("dev"),
                short_ref(std::env::var("RSPIGOT_REF").ok().as_deref())
            )),
            "forcestart" | "stop" if !admin => ctx.reply("§cVous ne pouvez pas faire ça."),
            "forcestart" => handle.send(Event::ForceStart),
            "stop" => handle.send(Event::Stop),
            other => ctx.reply(format!("§cAction inconnue : {other}")),
        }
    }

    async fn announce_join(&self, event: &mut PlayerJoin) {
        let message = hypolia_protocol::chat::join_message(&event.player().name);
        event.set_join_message(Some(message));
    }

    async fn announce_quit(&self, event: &mut PlayerLeave) {
        let message = hypolia_protocol::chat::quit_message(&event.player().name);
        event.set_quit_message(Some(message));
    }

    async fn on_player_join(&self, event: &PlayerJoin) {
        self.admit(event.player().clone()).await;
    }

    async fn on_player_leave(&self, event: &PlayerLeave) {
        let Some(runtime) = self.runtime.get() else {
            return;
        };
        let uuid = event.player().uuid;
        runtime.handle.send(Event::Leave(PlayerId(uuid)));
        runtime.roster.remove(uuid);
    }

    async fn on_player_move(&self, event: &PlayerMove) {
        let Some(runtime) = self.runtime.get() else {
            return;
        };
        let Some(to) = event.to() else { return };
        if runtime.lifting.load(Ordering::Relaxed) {
            return;
        }
        let snapshot = runtime.handle.snapshot();
        let from = event.from().position;
        let uuid = event.player().uuid;
        for game_event in move_events(&runtime.layout, &snapshot, uuid, from, to.position) {
            runtime.handle.send(game_event);
        }
    }

    async fn on_entity_damage(&self, event: &mut EntityDamage) {
        if event.entity_type() != EntityType::Player {
            return;
        }
        if let Some(handle) = self.handle()
            && let Some(game_event) =
                fall_damage_event(&handle.snapshot(), event.entity().uuid, event.cause())
        {
            handle.send(game_event);
        }
        event.cancel();
    }

    async fn on_player_interact(&self, event: &mut PlayerInteract) {
        let right_click = matches!(
            event.action(),
            Action::RightClickAir | Action::RightClickBlock
        );
        let Some(number) = tier_of_item(event.material()) else {
            return;
        };
        if !right_click || event.hand() != Some(EquipmentSlot::Hand) {
            return;
        }
        event.cancel();
        let Some(runtime) = self.runtime.get() else {
            return;
        };
        let Some(tier) = runtime
            .layout
            .settings()
            .tiers()
            .ok()
            .and_then(|tiers| TierIndex::from_number(number, &tiers))
        else {
            return;
        };
        runtime.handle.send(Event::ChooseTier {
            player: PlayerId(event.player().uuid),
            tier,
        });
    }

    async fn on_block_place(&self, event: &mut BlockPlace) {
        event.cancel();
    }

    async fn on_block_break(&self, event: &mut BlockBreak) {
        event.cancel();
    }

    async fn on_player_bucket_empty(&self, event: &mut PlayerBucketEmpty) {
        event.cancel();
    }

    async fn on_player_bucket_fill(&self, event: &mut PlayerBucketFill) {
        event.cancel();
    }

    async fn on_block_from_to(&self, event: &mut BlockFromTo) {
        event.cancel();
    }

    async fn on_player_drop_item(&self, event: &mut PlayerDropItem) {
        event.cancel();
    }

    async fn on_food_level_change(&self, event: &mut FoodLevelChange) {
        event.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rspigot_ref_is_cut_to_seven_characters() {
        assert_eq!(short_ref(Some("0123456789abcdef")), "0123456");
        assert_eq!(short_ref(Some("abc")), "abc");
        assert_eq!(short_ref(Some("  ")), "?");
        assert_eq!(short_ref(None), "?");
    }

    #[test]
    fn the_replay_reply_names_the_party_leader_for_a_member() {
        assert!(replay_reply(QueueJoinStatus::NotPartyLeader, 0, Some("Steve")).contains("Steve"));
    }

    #[test]
    fn the_replay_reply_tells_the_queue_position() {
        assert!(replay_reply(QueueJoinStatus::Queued, 3, None).contains("position 3"));
        assert!(replay_reply(QueueJoinStatus::AlreadyQueued, 2, None).contains("position 2"));
        assert!(replay_reply(QueueJoinStatus::Transferring, 0, None).contains("transfert"));
    }

    #[test]
    fn two_seeds_drawn_in_a_row_differ() {
        let counter = AtomicU64::new(0);
        assert_ne!(seed_from(&counter), seed_from(&counter));
    }
}
