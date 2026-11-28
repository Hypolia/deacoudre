use std::path::PathBuf;
use std::time::Duration;

use deacoudre_domain::{Rules, Scoring, Tiers, Timings};

use crate::arena::{ArenaError, ArenaSettings};

pub const DEFAULT_SETTINGS_FILE: &str = "arena.json";
pub const DEFAULT_SERVER_ID: &str = "deacoudre-1";
pub const TICKS_PER_SECOND: u32 = 20;
const MIN_HEARTBEAT_MS: u64 = 500;
const DEFAULT_HEARTBEAT_MS: u64 = 2000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeaCoudreConfig {
    pub server_id: String,
    pub orchestrator_url: Option<String>,
    pub orchestrator_token: Option<String>,
    pub heartbeat_interval: Duration,
    pub ephemeral_pod: bool,
    pub arena_path: PathBuf,
    pub min_players: usize,
    pub max_players: usize,
    pub rounds: u32,
    pub countdown_secs: u32,
    pub announce_secs: u32,
    pub prepare_secs: u32,
    pub fall_max_secs: u32,
    pub end_delay_secs: u32,
    pub version: Option<String>,
}

impl Default for DeaCoudreConfig {
    fn default() -> Self {
        Self {
            server_id: DEFAULT_SERVER_ID.to_owned(),
            orchestrator_url: None,
            orchestrator_token: None,
            heartbeat_interval: Duration::from_millis(DEFAULT_HEARTBEAT_MS),
            ephemeral_pod: false,
            arena_path: PathBuf::from(DEFAULT_SETTINGS_FILE),
            min_players: 2,
            max_players: 8,
            rounds: 4,
            countdown_secs: 15,
            announce_secs: 3,
            prepare_secs: 10,
            fall_max_secs: 10,
            end_delay_secs: 10,
            version: None,
        }
    }
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

impl DeaCoudreConfig {
    pub fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let get = |name: &str| {
            lookup(name)
                .map(|raw| raw.trim().to_owned())
                .filter(|raw| !raw.is_empty())
        };
        let number = |name: &str| get(name).and_then(|raw| raw.parse::<u32>().ok());
        let defaults = Self::default();

        let orchestrator_url =
            get("ORCHESTRATOR_URL").map(|url| url.trim_end_matches('/').to_owned());
        let heartbeat_ms = get("DEACOUDRE_HEARTBEAT_INTERVAL_MS")
            .and_then(|raw| raw.parse::<u64>().ok())
            .unwrap_or(DEFAULT_HEARTBEAT_MS)
            .max(MIN_HEARTBEAT_MS);
        let min_players = number("DEACOUDRE_MIN_PLAYERS")
            .map_or(defaults.min_players, |value| value as usize)
            .max(1);
        let max_players = number("DEACOUDRE_MAX_PLAYERS")
            .map_or(defaults.max_players, |value| value as usize)
            .max(min_players);
        Self {
            server_id: get("SERVER_ID").unwrap_or(defaults.server_id),
            ephemeral_pod: get("DEACOUDRE_EPHEMERAL")
                .and_then(|raw| parse_bool(&raw))
                .unwrap_or(orchestrator_url.is_some()),
            orchestrator_url,
            orchestrator_token: get("ORCHESTRATOR_TOKEN"),
            heartbeat_interval: Duration::from_millis(heartbeat_ms),
            arena_path: get("DEACOUDRE_ARENA_PATH").map_or(defaults.arena_path, PathBuf::from),
            min_players,
            max_players,
            rounds: number("DEACOUDRE_ROUNDS").unwrap_or(defaults.rounds).max(1),
            countdown_secs: number("DEACOUDRE_COUNTDOWN_SECS").unwrap_or(defaults.countdown_secs),
            announce_secs: number("DEACOUDRE_ANNOUNCE_SECS").unwrap_or(defaults.announce_secs),
            prepare_secs: number("DEACOUDRE_PREPARE_SECS")
                .unwrap_or(defaults.prepare_secs)
                .max(1),
            fall_max_secs: number("DEACOUDRE_FALL_MAX_SECS")
                .unwrap_or(defaults.fall_max_secs)
                .max(1),
            end_delay_secs: number("DEACOUDRE_END_DELAY_SECS").unwrap_or(defaults.end_delay_secs),
            version: get("HYPOLIA_VERSION"),
        }
    }

    pub fn timings(&self) -> Timings {
        let ticks = |secs: u32| secs.saturating_mul(TICKS_PER_SECOND);
        Timings {
            countdown: ticks(self.countdown_secs),
            announce: ticks(self.announce_secs),
            prepare: ticks(self.prepare_secs),
            fall_max: ticks(self.fall_max_secs),
            results: ticks(self.end_delay_secs),
        }
    }

    pub fn rules(&self, tiers: Tiers) -> Rules {
        Rules {
            min_players: self.min_players,
            max_players: self.max_players,
            rounds: self.rounds,
            scoring: Scoring::default(),
            timings: self.timings(),
            tiers,
        }
    }
}

pub fn settings_from(source: std::io::Result<String>, path: &std::path::Path) -> ArenaSettings {
    match source {
        Ok(json) => ArenaSettings::from_json(&json).unwrap_or_else(|error: ArenaError| {
            tracing::error!(
                path = %path.display(),
                "Configuration d'arène invalide, arène par défaut : {error}"
            );
            ArenaSettings::default()
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => ArenaSettings::default(),
        Err(error) => {
            tracing::error!(
                path = %path.display(),
                "Configuration d'arène illisible, arène par défaut : {error}"
            );
            ArenaSettings::default()
        }
    }
}

pub fn load_settings(path: &std::path::Path) -> ArenaSettings {
    settings_from(std::fs::read_to_string(path), path)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io;
    use std::path::Path;

    use super::*;

    fn env(pairs: &[(&str, &str)]) -> DeaCoudreConfig {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        DeaCoudreConfig::from_lookup(|name| map.get(name).cloned())
    }

    #[test]
    fn an_empty_environment_gives_the_documented_defaults() {
        let config = env(&[]);
        assert_eq!(config, DeaCoudreConfig::default());
        assert_eq!(config.min_players, 2);
        assert_eq!(config.max_players, 8);
        assert_eq!(config.rounds, 4);
        assert_eq!(config.countdown_secs, 15);
        assert_eq!(config.announce_secs, 3);
        assert_eq!(config.prepare_secs, 10);
        assert_eq!(config.fall_max_secs, 10);
        assert_eq!(config.end_delay_secs, 10);
        assert_eq!(config.heartbeat_interval, Duration::from_millis(2000));
        assert!(!config.ephemeral_pod);
        assert_eq!(config.arena_path, PathBuf::from("arena.json"));
    }

    #[test]
    fn the_orchestrator_url_makes_the_pod_ephemeral() {
        let config = env(&[("ORCHESTRATOR_URL", "http://orch:8080/")]);
        assert_eq!(config.orchestrator_url.as_deref(), Some("http://orch:8080"));
        assert!(config.ephemeral_pod);
    }

    #[test]
    fn the_ephemeral_flag_overrides_the_default() {
        let config = env(&[
            ("ORCHESTRATOR_URL", "http://orch:8080"),
            ("DEACOUDRE_EPHEMERAL", "false"),
        ]);
        assert!(!config.ephemeral_pod);
        assert!(env(&[("DEACOUDRE_EPHEMERAL", "yes")]).ephemeral_pod);
    }

    #[test]
    fn the_heartbeat_interval_has_a_floor() {
        assert_eq!(
            env(&[("DEACOUDRE_HEARTBEAT_INTERVAL_MS", "10")]).heartbeat_interval,
            Duration::from_millis(500)
        );
        assert_eq!(
            env(&[("DEACOUDRE_HEARTBEAT_INTERVAL_MS", "3000")]).heartbeat_interval,
            Duration::from_millis(3000)
        );
    }

    #[test]
    fn garbage_values_fall_back_to_the_defaults() {
        let config = env(&[("DEACOUDRE_ROUNDS", "many"), ("DEACOUDRE_MAX_PLAYERS", "")]);
        assert_eq!(config.rounds, 4);
        assert_eq!(config.max_players, 8);
    }

    #[test]
    fn the_capacity_never_drops_below_the_minimum() {
        let config = env(&[
            ("DEACOUDRE_MIN_PLAYERS", "5"),
            ("DEACOUDRE_MAX_PLAYERS", "3"),
        ]);
        assert_eq!((config.min_players, config.max_players), (5, 5));
    }

    #[test]
    fn durations_are_converted_to_ticks() {
        let timings = env(&[
            ("DEACOUDRE_PREPARE_SECS", "7"),
            ("DEACOUDRE_END_DELAY_SECS", "2"),
        ])
        .timings();
        assert_eq!(timings.prepare, 140);
        assert_eq!(timings.results, 40);
        assert_eq!(timings.countdown, 300);
        assert_eq!(timings.announce, 60);
        assert_eq!(timings.fall_max, 200);
    }

    #[test]
    fn server_identity_and_token_are_read() {
        let config = env(&[("SERVER_ID", "dac-a1b2"), ("ORCHESTRATOR_TOKEN", "s3cret")]);
        assert_eq!(config.server_id, "dac-a1b2");
        assert_eq!(config.orchestrator_token.as_deref(), Some("s3cret"));
    }

    #[test]
    fn a_missing_arena_file_gives_the_default() {
        let settings = settings_from(Err(io::ErrorKind::NotFound.into()), Path::new("arena.json"));
        assert_eq!(settings, ArenaSettings::default());
    }

    #[test]
    fn an_unreadable_arena_file_gives_the_default() {
        let settings = settings_from(
            Err(io::ErrorKind::PermissionDenied.into()),
            Path::new("arena.json"),
        );
        assert_eq!(settings, ArenaSettings::default());
    }

    #[test]
    fn invalid_arena_json_gives_the_default() {
        let settings = settings_from(Ok("{ nope".to_owned()), Path::new("arena.json"));
        assert_eq!(settings, ArenaSettings::default());
    }

    #[test]
    fn valid_arena_json_is_used() {
        let settings = settings_from(Ok(r#"{"y_water": 80}"#.to_owned()), Path::new("arena.json"));
        assert_eq!(settings.y_water, 80);
    }
}
