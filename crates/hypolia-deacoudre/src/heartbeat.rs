use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use deacoudre_domain::PhaseKind;
use hypolia_protocol::{HeartbeatRequest, ServerKind, ServerPhase};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::config::DeaCoudreConfig;
use crate::orchestrator::OrchestratorClient;
use crate::roster::Roster;
use crate::snapshot::GameSnapshot;

const FAILURE_LOG_EVERY: Duration = Duration::from_secs(30);

pub const fn server_phase(snapshot: &GameSnapshot, shutting_down: bool) -> ServerPhase {
    if shutting_down || snapshot.ending {
        return ServerPhase::Ending;
    }
    match snapshot.phase {
        PhaseKind::Waiting => ServerPhase::Waiting,
        PhaseKind::Countdown => ServerPhase::Countdown,
        PhaseKind::Playing | PhaseKind::Ended => ServerPhase::InGame,
    }
}

pub fn starting_request(config: &DeaCoudreConfig) -> HeartbeatRequest {
    HeartbeatRequest {
        server_id: config.server_id.clone(),
        address: None,
        kind: ServerKind::DeACoudre,
        phase: ServerPhase::Starting,
        player_count: 0,
        max_players: u32::try_from(config.max_players).unwrap_or(u32::MAX),
        player_uuids: Vec::new(),
        version: config.version.clone(),
    }
}

pub struct Beat {
    client: Arc<OrchestratorClient>,
    server_id: String,
    max_players: u32,
    version: Option<String>,
    roster: Arc<Roster>,
    snapshot: watch::Receiver<GameSnapshot>,
    shutting_down: AtomicBool,
}

impl Beat {
    pub fn new(
        client: Arc<OrchestratorClient>,
        config: &DeaCoudreConfig,
        roster: Arc<Roster>,
        snapshot: watch::Receiver<GameSnapshot>,
    ) -> Self {
        Self {
            client,
            server_id: config.server_id.clone(),
            max_players: u32::try_from(config.max_players).unwrap_or(u32::MAX),
            version: config.version.clone(),
            roster,
            snapshot,
            shutting_down: AtomicBool::new(false),
        }
    }

    pub fn payload(&self) -> HeartbeatRequest {
        let uuids = self.roster.uuids();
        let snapshot = *self.snapshot.borrow();
        HeartbeatRequest {
            server_id: self.server_id.clone(),
            address: None,
            kind: ServerKind::DeACoudre,
            phase: server_phase(&snapshot, self.shutting_down.load(Ordering::Acquire)),
            player_count: u32::try_from(uuids.len()).unwrap_or(u32::MAX),
            max_players: self.max_players,
            player_uuids: uuids,
            version: self.version.clone(),
        }
    }

    pub async fn shutdown(&self) {
        self.shutting_down.store(true, Ordering::Release);
        if let Err(error) = self.client.send_heartbeat(&self.payload()).await {
            tracing::warn!("dernier heartbeat non envoyé : {error}");
        }
    }

    pub fn spawn(self: &Arc<Self>, interval: Duration) -> JoinHandle<()> {
        let beat = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
            let mut changes = beat.snapshot.clone();
            let mut last_failure: Option<Instant> = None;
            loop {
                let payload = beat.payload();
                match beat.client.send_heartbeat(&payload).await {
                    Ok(()) => {
                        if last_failure.take().is_some() {
                            tracing::info!(server_id = %payload.server_id, "heartbeat rétabli");
                        }
                    }
                    Err(error) => {
                        let now = Instant::now();
                        if last_failure.is_none_or(|at| now.duration_since(at) >= FAILURE_LOG_EVERY)
                        {
                            last_failure = Some(now);
                            tracing::warn!(
                                server_id = %payload.server_id,
                                phase = ?payload.phase,
                                players = payload.player_count,
                                "échec d'envoi du heartbeat : {error}"
                            );
                        }
                    }
                }
                tokio::select! {
                    _ = ticker.tick() => {}
                    _ = changes.changed() => {}
                    () = beat.roster.changed() => {}
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(phase: PhaseKind, ending: bool) -> GameSnapshot {
        GameSnapshot {
            phase,
            jumper: None,
            ending,
        }
    }

    #[test]
    fn the_starting_heartbeat_announces_an_empty_deacoudre_server() {
        let config = DeaCoudreConfig {
            server_id: "dac-1".to_owned(),
            max_players: 6,
            ..DeaCoudreConfig::default()
        };
        let request = starting_request(&config);
        assert_eq!(request.kind, ServerKind::DeACoudre);
        assert_eq!(request.phase, ServerPhase::Starting);
        assert_eq!((request.player_count, request.max_players), (0, 6));
        assert!(request.player_uuids.is_empty());
    }

    #[test]
    fn phases_map_onto_the_orchestrator_lifecycle() {
        assert_eq!(
            server_phase(&snapshot(PhaseKind::Waiting, false), false),
            ServerPhase::Waiting
        );
        assert_eq!(
            server_phase(&snapshot(PhaseKind::Countdown, false), false),
            ServerPhase::Countdown
        );
        assert_eq!(
            server_phase(&snapshot(PhaseKind::Playing, false), false),
            ServerPhase::InGame
        );
        assert_eq!(
            server_phase(&snapshot(PhaseKind::Ended, false), false),
            ServerPhase::InGame
        );
    }

    #[test]
    fn once_everyone_is_sent_back_the_server_is_ending() {
        assert_eq!(
            server_phase(&snapshot(PhaseKind::Ended, true), false),
            ServerPhase::Ending
        );
    }

    #[test]
    fn a_shutdown_is_ending_whatever_the_game_says() {
        assert_eq!(
            server_phase(&snapshot(PhaseKind::Playing, false), true),
            ServerPhase::Ending
        );
        assert_eq!(
            server_phase(&snapshot(PhaseKind::Waiting, false), true),
            ServerPhase::Ending
        );
    }
}
