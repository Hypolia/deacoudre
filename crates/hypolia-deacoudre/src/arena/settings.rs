use deacoudre_domain::{Column, DomainError, Multiplier, Pool, Tier, Tiers};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DEFAULT_WORLD_NAME: &str = "minecraft:overworld";
pub const DEFAULT_Y_WATER: i32 = 64;
pub const DEFAULT_WATER_DEPTH: u32 = 2;
pub const DEFAULT_PLATFORM_RADIUS: f64 = 3.0;
pub const DEFAULT_DECK_WIDTH: i32 = 4;

#[derive(Debug, Error)]
pub enum ArenaError {
    #[error("configuration d'arène illisible : {0}")]
    Json(#[from] serde_json::Error),
    #[error("arène invalide : {0}")]
    Domain(#[from] DomainError),
    #[error("le bassin est vide : min doit être inférieur ou égal à max")]
    EmptyPool,
    #[error("bloc inconnu : {0}")]
    UnknownBlock(String),
    #[error("arène prébâtie : `{0}` manque dans arena.json")]
    MissingSpot(&'static str),
    #[error("{0}")]
    World(#[from] rspigot_plugin::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decor {
    None,
    Village,
    #[default]
    Amphitheatre,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpotSetting {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DivingBoardSetting {
    pub x: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnSetting {
    pub x: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PoolSettings {
    pub min: ColumnSetting,
    pub max: ColumnSetting,
}

impl Default for PoolSettings {
    fn default() -> Self {
        Self {
            min: ColumnSetting { x: -4, z: -4 },
            max: ColumnSetting { x: 4, z: 4 },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierSetting {
    pub height: u32,
    pub multiplier: u16,
}

fn default_tiers() -> Vec<TierSetting> {
    vec![
        TierSetting {
            height: 25,
            multiplier: 100,
        },
        TierSetting {
            height: 50,
            multiplier: 150,
        },
        TierSetting {
            height: 75,
            multiplier: 200,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArenaSettings {
    pub prebuilt: bool,
    pub decor: Decor,
    pub world_name: String,
    pub pool: PoolSettings,
    pub y_water: i32,
    pub water_depth: u32,
    pub tiers: Vec<TierSetting>,
    pub platform_radius: f64,
    pub deck_width: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_room: Option<SpotSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stands: Option<SpotSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diving_board: Option<DivingBoardSetting>,
}

impl Default for ArenaSettings {
    fn default() -> Self {
        Self {
            prebuilt: false,
            decor: Decor::default(),
            world_name: DEFAULT_WORLD_NAME.to_owned(),
            pool: PoolSettings::default(),
            y_water: DEFAULT_Y_WATER,
            water_depth: DEFAULT_WATER_DEPTH,
            tiers: default_tiers(),
            platform_radius: DEFAULT_PLATFORM_RADIUS,
            deck_width: DEFAULT_DECK_WIDTH,
            waiting_room: None,
            stands: None,
            diving_board: None,
        }
    }
}

impl ArenaSettings {
    pub fn from_json(json: &str) -> Result<Self, ArenaError> {
        let settings: Self = serde_json::from_str(json)?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn validate(&self) -> Result<(), ArenaError> {
        if self.pool.min.x > self.pool.max.x || self.pool.min.z > self.pool.max.z {
            return Err(ArenaError::EmptyPool);
        }
        if self.prebuilt {
            if self.waiting_room.is_none() {
                return Err(ArenaError::MissingSpot("waiting_room"));
            }
            if self.stands.is_none() {
                return Err(ArenaError::MissingSpot("stands"));
            }
            if self.diving_board.is_none() {
                return Err(ArenaError::MissingSpot("diving_board"));
            }
        }
        Ok(())
    }

    pub fn tiers(&self) -> Result<Tiers, ArenaError> {
        let tiers = self
            .tiers
            .iter()
            .map(|tier| {
                Ok(Tier {
                    height: tier.height,
                    multiplier: Multiplier::from_hundredths(tier.multiplier)?,
                })
            })
            .collect::<Result<Vec<_>, DomainError>>()?;
        Ok(Tiers::new(tiers)?)
    }

    pub fn pool(&self) -> Result<Pool, ArenaError> {
        Ok(Pool::rectangle(
            Column {
                x: self.pool.min.x,
                z: self.pool.min.z,
            },
            Column {
                x: self.pool.max.x,
                z: self.pool.max.z,
            },
            self.y_water,
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_object_gives_the_defaults() {
        let settings = ArenaSettings::from_json("{}").expect("valid");
        assert_eq!(settings, ArenaSettings::default());
    }

    #[test]
    fn a_partial_object_keeps_the_other_defaults() {
        let settings = ArenaSettings::from_json(r#"{"y_water": 70}"#).expect("valid");
        assert_eq!(settings.y_water, 70);
        assert_eq!(settings.tiers, default_tiers());
        assert_eq!(settings.pool, PoolSettings::default());
    }

    #[test]
    fn the_default_pool_is_nine_by_nine_around_the_origin() {
        let pool = PoolSettings::default();
        assert_eq!(
            (pool.min.x, pool.min.z, pool.max.x, pool.max.z),
            (-4, -4, 4, 4)
        );
    }

    #[test]
    fn an_inverted_pool_is_refused() {
        let json = r#"{"pool": {"min": {"x": 3, "z": 0}, "max": {"x": 1, "z": 0}}}"#;
        assert!(matches!(
            ArenaSettings::from_json(json),
            Err(ArenaError::EmptyPool)
        ));
    }

    #[test]
    fn broken_json_is_an_error() {
        assert!(matches!(
            ArenaSettings::from_json("{ nope"),
            Err(ArenaError::Json(_))
        ));
    }

    #[test]
    fn multipliers_are_hundredths_in_json() {
        let json =
            r#"{"tiers": [{"height": 10, "multiplier": 100}, {"height": 20, "multiplier": 250}]}"#;
        let settings = ArenaSettings::from_json(json).expect("valid");
        assert_eq!(settings.tiers[1].multiplier, 250);
    }

    const PREBUILT: &str = r#"{
        "prebuilt": true,
        "world_name": "minecraft:overworld",
        "waiting_room": {"x": 0.5, "y": 120.0, "z": 0.5, "yaw": 180.0},
        "stands": {"x": 10.5, "y": 70.0, "z": 0.5, "yaw": 90.0, "pitch": 10.0},
        "diving_board": {"x": 0.5, "z": -6.5, "yaw": 0.0}
    }"#;

    #[test]
    fn a_prebuilt_arena_reads_its_spots() {
        let settings = ArenaSettings::from_json(PREBUILT).expect("valid");
        assert!(settings.prebuilt);
        let stands = settings.stands.expect("stands");
        assert_eq!((stands.x, stands.yaw, stands.pitch), (10.5, 90.0, 10.0));
        assert_eq!(settings.waiting_room.expect("room").pitch, 0.0);
    }

    #[test]
    fn a_prebuilt_arena_without_stands_is_refused() {
        let json = PREBUILT.replace(r#""stands""#, r#""ignored""#);
        assert!(matches!(
            ArenaSettings::from_json(&json),
            Err(ArenaError::MissingSpot("stands"))
        ));
    }

    #[test]
    fn the_decor_is_named_in_json() {
        let settings = ArenaSettings::from_json(r#"{"decor": "village"}"#).expect("valid");
        assert_eq!(settings.decor, Decor::Village);
        assert_eq!(ArenaSettings::default().decor, Decor::Amphitheatre);
    }

    #[test]
    fn a_generated_arena_needs_no_spot() {
        assert!(ArenaSettings::from_json(r#"{"prebuilt": false}"#).is_ok());
    }

    #[test]
    fn the_s3_amphitheatre_matches_the_generated_one() {
        use crate::arena::Layout;
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../maps/amphitheatre/arena.json");
        let raw = std::fs::read_to_string(path).expect("read maps/amphitheatre/arena.json");
        let prebuilt = Layout::new(ArenaSettings::from_json(&raw).expect("valid"));
        let generated = Layout::new(ArenaSettings {
            prebuilt: false,
            waiting_room: None,
            stands: None,
            diving_board: None,
            ..prebuilt.settings().clone()
        });
        assert_eq!(prebuilt.waiting_room(), generated.waiting_room());
        assert_eq!(prebuilt.stands(), generated.stands());
        assert_eq!(prebuilt.platform_center(), generated.platform_center());
        let tier = deacoudre_domain::TierIndex::FIRST;
        assert_eq!(prebuilt.tier_spot(tier), generated.tier_spot(tier));
        assert_eq!(prebuilt.platform_blocks(89), generated.platform_blocks(89));
        assert_eq!(generated.settings(), &ArenaSettings::default());
    }

    #[test]
    fn the_prebuilt_server_arena_json_parses() {
        let path =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../server/arena.json");
        let raw = std::fs::read_to_string(path).expect("read server/arena.json");
        let parsed = ArenaSettings::from_json(&raw).expect("valid");
        assert_eq!(parsed, ArenaSettings::default());
    }
}
