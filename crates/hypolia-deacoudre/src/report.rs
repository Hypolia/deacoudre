use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use deacoudre_domain::{MatchOutcome as DomainOutcome, MatchResult};
use hypolia_protocol::{GameKind, MatchOutcome, MatchParticipant, MatchReport, PlayerReward};
use uuid::Uuid;

use crate::config::TICKS_PER_SECOND;
use crate::orchestrator::OrchestratorClientError;

pub const RETRY_FIRST_DELAY: Duration = Duration::from_secs(1);
pub const RETRY_MAX_DELAY: Duration = Duration::from_secs(10);
pub const RETRY_BUDGET: Duration = Duration::from_secs(120);
pub const GAME_LABEL: &str = "Dé à coudre";

pub const fn network_outcome(outcome: DomainOutcome) -> MatchOutcome {
    match outcome {
        DomainOutcome::Win => MatchOutcome::Win,
        DomainOutcome::Loss => MatchOutcome::Loss,
        DomainOutcome::Draw => MatchOutcome::Draw,
    }
}

pub fn build_report(match_id: Uuid, result: &MatchResult, server_id: &str) -> MatchReport {
    MatchReport {
        match_id,
        game: GameKind::DeACoudre,
        server_id: server_id.to_owned(),
        forced_start: result.forced_start,
        duration_secs: result.duration_ticks / TICKS_PER_SECOND,
        participants: result
            .outcomes
            .iter()
            .map(|(player, outcome)| {
                let standing = result
                    .standings
                    .iter()
                    .find(|standing| standing.player == *player);
                MatchParticipant {
                    uuid: player.0,
                    name: standing.map_or_else(|| player.0.to_string(), |s| s.name.clone()),
                    outcome: network_outcome(*outcome),
                    completed: standing.is_none_or(|s| !s.abandoned),
                }
            })
            .collect(),
    }
}

pub fn retry_schedule() -> Vec<Duration> {
    let mut delays = Vec::new();
    let mut total = Duration::ZERO;
    let mut next = RETRY_FIRST_DELAY;
    while total + next <= RETRY_BUDGET {
        delays.push(next);
        total += next;
        next = (next * 2).min(RETRY_MAX_DELAY);
    }
    delays
}

pub const fn is_retryable(error: &OrchestratorClientError) -> bool {
    match error {
        OrchestratorClientError::Transport(_) => true,
        OrchestratorClientError::HttpStatus(status) => *status >= 500,
    }
}

#[derive(Debug)]
pub enum DeliveryError {
    Rejected(OrchestratorClientError),
    Exhausted(OrchestratorClientError),
}

pub async fn deliver<T, F, Fut>(schedule: &[Duration], mut attempt: F) -> Result<T, DeliveryError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, OrchestratorClientError>>,
{
    let mut delays = schedule.iter();
    loop {
        match attempt().await {
            Ok(value) => return Ok(value),
            Err(error) if !is_retryable(&error) => return Err(DeliveryError::Rejected(error)),
            Err(error) => match delays.next() {
                Some(delay) => {
                    tracing::debug!("rapport de partie refusé temporairement : {error}");
                    tokio::time::sleep(*delay).await;
                }
                None => return Err(DeliveryError::Exhausted(error)),
            },
        }
    }
}

#[derive(Debug, Default)]
pub struct ReportTracker {
    in_flight: AtomicUsize,
}

impl ReportTracker {
    pub fn started(&self) {
        self.in_flight.fetch_add(1, Ordering::AcqRel);
    }

    pub fn settled(&self) {
        self.in_flight.fetch_sub(1, Ordering::AcqRel);
    }

    pub fn pending(&self) -> usize {
        self.in_flight.load(Ordering::Acquire)
    }

    pub async fn wait_idle(&self, grace: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + grace;
        while self.pending() > 0 {
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardDisplay {
    pub lines: Vec<String>,
    pub title: Option<String>,
}

pub fn reward_display(reward: &PlayerReward) -> RewardDisplay {
    RewardDisplay {
        lines: hypolia_protocol::chat::reward_recap(GAME_LABEL, reward),
        title: reward
            .game_level_up
            .then(|| format!("§dNiveau {} {GAME_LABEL} !", reward.game.level)),
    }
}

pub fn not_counted_notice() -> String {
    "§eCette partie n'est pas comptée (démarrage forcé, trop peu de joueurs ou partie trop courte) : aucune récompense.".to_owned()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use deacoudre_domain::{PlayerColor, PlayerId, Standing};
    use hypolia_protocol::LevelProgress;

    use super::*;

    fn standing(id: u128, name: &str, abandoned: bool) -> Standing {
        Standing {
            player: PlayerId(Uuid::from_u128(id)),
            name: name.to_owned(),
            score: 0,
            thimbles: 0,
            successes: 0,
            misses: 0,
            refusals: 0,
            abandoned,
            best_jump: 0,
            tier_sum: 0,
            jumps: 0,
            color: PlayerColor::Red,
        }
    }

    fn result() -> MatchResult {
        MatchResult {
            standings: vec![
                standing(1, "Alex", false),
                standing(2, "Bob", true),
                standing(3, "Chloe", false),
            ],
            outcomes: vec![
                (PlayerId(Uuid::from_u128(1)), DomainOutcome::Draw),
                (PlayerId(Uuid::from_u128(2)), DomainOutcome::Loss),
                (PlayerId(Uuid::from_u128(3)), DomainOutcome::Draw),
            ],
            duration_ticks: 20 * 61 + 7,
            forced_start: true,
        }
    }

    #[test]
    fn domain_outcomes_map_one_to_one() {
        assert_eq!(network_outcome(DomainOutcome::Win), MatchOutcome::Win);
        assert_eq!(network_outcome(DomainOutcome::Loss), MatchOutcome::Loss);
        assert_eq!(network_outcome(DomainOutcome::Draw), MatchOutcome::Draw);
    }

    #[test]
    fn the_report_is_a_deacoudre_report_with_the_match_facts() {
        let id = Uuid::from_u128(99);
        let report = build_report(id, &result(), "dac-1");
        assert_eq!(report.game, GameKind::DeACoudre);
        assert_eq!(report.match_id, id);
        assert_eq!(report.server_id, "dac-1");
        assert!(report.forced_start);
        assert_eq!(report.duration_secs, 61);
        assert_eq!(report.participants.len(), 3);
    }

    #[test]
    fn participants_carry_name_outcome_and_completion() {
        let report = build_report(Uuid::nil(), &result(), "dac-1");
        let bob = &report.participants[1];
        assert_eq!(bob.uuid, Uuid::from_u128(2));
        assert_eq!(bob.name, "Bob");
        assert_eq!(bob.outcome, MatchOutcome::Loss);
        assert!(!bob.completed);
        let alex = &report.participants[0];
        assert_eq!(alex.outcome, MatchOutcome::Draw);
        assert!(alex.completed);
    }

    #[test]
    fn a_player_missing_from_the_standings_is_named_by_uuid() {
        let mut result = result();
        result.standings.clear();
        let report = build_report(Uuid::nil(), &result, "dac-1");
        assert_eq!(report.participants[0].name, Uuid::from_u128(1).to_string());
        assert!(report.participants[0].completed);
    }

    #[test]
    fn the_retry_schedule_backs_off_from_one_to_ten_seconds_within_two_minutes() {
        let schedule = retry_schedule();
        let secs: Vec<u64> = schedule.iter().map(Duration::as_secs).collect();
        assert_eq!(&secs[..6], &[1, 2, 4, 8, 10, 10]);
        let total: Duration = schedule.iter().sum();
        assert!(total <= RETRY_BUDGET);
        assert!(total + RETRY_MAX_DELAY > RETRY_BUDGET);
    }

    #[test]
    fn server_errors_are_retried_and_client_errors_are_final() {
        assert!(is_retryable(&OrchestratorClientError::HttpStatus(500)));
        assert!(is_retryable(&OrchestratorClientError::HttpStatus(503)));
        assert!(!is_retryable(&OrchestratorClientError::HttpStatus(422)));
        assert!(!is_retryable(&OrchestratorClientError::HttpStatus(401)));
    }

    #[tokio::test]
    async fn delivery_retries_then_succeeds() {
        let calls = AtomicUsize::new(0);
        let schedule = [Duration::from_millis(1); 5];
        let result = deliver(&schedule, || async {
            if calls.fetch_add(1, Ordering::SeqCst) < 2 {
                Err(OrchestratorClientError::HttpStatus(503))
            } else {
                Ok(7)
            }
        })
        .await;
        assert_eq!(result.ok(), Some(7));
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn delivery_stops_on_a_client_error() {
        let calls = AtomicUsize::new(0);
        let schedule = [Duration::from_millis(1); 5];
        let result: Result<(), _> = deliver(&schedule, || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(OrchestratorClientError::HttpStatus(422))
        })
        .await;
        assert!(matches!(result, Err(DeliveryError::Rejected(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn delivery_gives_up_when_the_budget_is_spent() {
        let calls = AtomicUsize::new(0);
        let schedule = [Duration::from_millis(1); 3];
        let result: Result<(), _> = deliver(&schedule, || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(OrchestratorClientError::HttpStatus(500))
        })
        .await;
        assert!(matches!(result, Err(DeliveryError::Exhausted(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn the_tracker_is_idle_once_every_report_settled() {
        let tracker = ReportTracker::default();
        assert!(tracker.wait_idle(Duration::from_millis(10)).await);
        tracker.started();
        assert!(!tracker.wait_idle(Duration::from_millis(60)).await);
        tracker.settled();
        assert!(tracker.wait_idle(Duration::from_millis(10)).await);
    }

    #[test]
    fn a_game_level_up_adds_a_title() {
        let progress = LevelProgress {
            level: 12,
            xp_into_level: 0,
            xp_for_next: 100,
            total_xp: 0,
        };
        let reward = PlayerReward {
            uuid: Uuid::nil(),
            xp: 150,
            coins: 30,
            game: progress.clone(),
            game_level_up: true,
            network: progress,
            network_level_up: false,
        };
        let display = reward_display(&reward);
        assert_eq!(display.title.as_deref(), Some("§dNiveau 12 Dé à coudre !"));
        assert!(
            display
                .lines
                .contains(&"§a+150 XP §8• §6+30 coins".to_owned())
        );
    }

    #[test]
    fn the_not_counted_notice_is_in_french() {
        assert!(not_counted_notice().contains("pas comptée"));
    }
}
