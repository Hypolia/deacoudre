use deacoudre_domain::{Column, DomainError, Multiplier, Pool, Tier, Tiers};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DEFAULT_WORLD_NAME: &str = "deacoudre";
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
    #[error("{0}")]
    World(#[from] rspigot_plugin::Error),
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
            height: 15,
            multiplier: 100,
        },
        TierSetting {
            height: 25,
            multiplier: 150,
        },
        TierSetting {
            height: 35,
            multiplier: 200,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArenaSettings {
    pub world_name: String,
    pub pool: PoolSettings,
    pub y_water: i32,
    pub water_depth: u32,
    pub tiers: Vec<TierSetting>,
    pub platform_radius: f64,
    pub deck_width: i32,
}

impl Default for ArenaSettings {
    fn default() -> Self {
        Self {
            world_name: DEFAULT_WORLD_NAME.to_owned(),
            pool: PoolSettings::default(),
            y_water: DEFAULT_Y_WATER,
            water_depth: DEFAULT_WATER_DEPTH,
            tiers: default_tiers(),
            platform_radius: DEFAULT_PLATFORM_RADIUS,
            deck_width: DEFAULT_DECK_WIDTH,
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

    #[test]
    fn the_prebuilt_server_arena_json_parses() {
        let path =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../server/arena.json");
        let raw = std::fs::read_to_string(path).expect("read server/arena.json");
        let parsed = ArenaSettings::from_json(&raw).expect("valid");
        assert_eq!(parsed, ArenaSettings::default());
    }
}
