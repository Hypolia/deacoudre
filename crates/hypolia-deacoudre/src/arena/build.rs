use rspigot_plugin::{
    ActionError, ActionErrorKind, BlockType, Dimension, Error, GameRule, GameRuleSetting,
    Generator, Server, Weather, World, WorldOptions,
};

use super::layout::Layout;
use super::settings::{ArenaError, ArenaSettings};

const WORLD_SEED: i64 = 0;
const WORLD_NAMESPACE: &str = "rspigot";
const ALREADY_EXISTS: &str = "already exists";
const NOON: i64 = 6000;
const DEFAULT_WORLD_NAMES: [&str; 3] = ["world", "overworld", "minecraft:overworld"];

fn is_default_world(name: &str) -> bool {
    DEFAULT_WORLD_NAMES.contains(&name)
}

fn prebuilt_world_id(name: &str) -> String {
    if name.contains(':') {
        name.to_owned()
    } else {
        created_world_id(name)
    }
}

fn created_world_id(name: &str) -> String {
    format!("{WORLD_NAMESPACE}:{name}")
}

fn is_already_created(error: &ActionError) -> bool {
    error.kind == ActionErrorKind::InvalidArgument && error.reason.contains(ALREADY_EXISTS)
}

#[derive(Debug, Clone)]
pub struct Arena {
    pub world: World,
    pub layout: Layout,
    pub reused: bool,
}

impl Arena {
    pub async fn create(server: &Server, settings: ArenaSettings) -> Result<Self, ArenaError> {
        let (world, reused) = if is_default_world(&settings.world_name) {
            (server.world.clone(), true)
        } else if settings.prebuilt {
            (
                server.world.by_id(prebuilt_world_id(&settings.world_name)),
                true,
            )
        } else {
            Self::generated_world(server, &settings).await?
        };
        world.time.set(NOON);
        world.weather.set(Weather::Clear);
        world
            .game_rule
            .set(GameRuleSetting::new(GameRule::DaylightCycle, false));
        world
            .game_rule
            .set(GameRuleSetting::new(GameRule::MobGriefing, false));
        Ok(Self {
            world,
            layout: Layout::new(settings),
            reused,
        })
    }

    async fn generated_world(
        server: &Server,
        settings: &ArenaSettings,
    ) -> Result<(World, bool), ArenaError> {
        let options = WorldOptions {
            name: settings.world_name.clone(),
            dimension: Dimension::Overworld,
            seed: WORLD_SEED,
            generator: Generator::Void,
            structures: false,
        };
        match server.world.create(options).await {
            Ok(world) => Ok((world, false)),
            Err(Error::Action(error)) if is_already_created(&error) => Ok((
                server.world.by_id(created_world_id(&settings.world_name)),
                true,
            )),
            Err(error) => Err(error.into()),
        }
    }

    pub fn place_chunk(&self, chunk_x: i32, chunk_z: i32, water: bool) -> usize {
        let blocks: Vec<_> = self
            .layout
            .blocks_in_chunk(chunk_x, chunk_z)
            .into_iter()
            .filter(|block| (block.kind == BlockType::Water) == water)
            .collect();
        for block in &blocks {
            let target = self.world.block(block.pos);
            if block.properties.is_empty() {
                target.set(block.kind);
            } else {
                target.set_with(block.kind, &block.properties);
            }
        }
        blocks.len()
    }
}

pub async fn place_all(arena: &Arena) -> usize {
    let mut placed = 0;
    let chunks = arena.layout.chunks();
    for (chunk_x, chunk_z) in &chunks {
        let chunk = arena.world.chunks.at(*chunk_x, *chunk_z);
        chunk.set_force_loaded(true);
        if let Err(error) = chunk.get_state(true).await {
            tracing::warn!("chunk ({chunk_x}, {chunk_z}) non chargé : {error}");
        }
        placed += arena.place_chunk(*chunk_x, *chunk_z, false);
    }
    for (chunk_x, chunk_z) in &chunks {
        placed += arena.place_chunk(*chunk_x, *chunk_z, true);
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(kind: ActionErrorKind, reason: &str) -> ActionError {
        ActionError {
            kind,
            reason: reason.to_owned(),
        }
    }

    #[test]
    fn a_prebuilt_world_name_without_namespace_gets_the_server_one() {
        assert_eq!(prebuilt_world_id("dac"), "rspigot:dac");
        assert_eq!(prebuilt_world_id("minecraft:the_end"), "minecraft:the_end");
        assert!(is_default_world("minecraft:overworld"));
        assert!(!is_default_world("deacoudre"));
    }

    #[test]
    fn a_created_world_id_carries_the_server_namespace() {
        assert_eq!(created_world_id("deacoudre"), "rspigot:deacoudre");
    }

    #[test]
    fn only_an_already_exists_refusal_reuses_the_world() {
        assert!(is_already_created(&refusal(
            ActionErrorKind::InvalidArgument,
            "the world rspigot:deacoudre already exists"
        )));
        assert!(!is_already_created(&refusal(
            ActionErrorKind::InvalidArgument,
            "`Bad Name` is not a world name"
        )));
        assert!(!is_already_created(&refusal(
            ActionErrorKind::LimitReached,
            "the world already exists"
        )));
    }
}
