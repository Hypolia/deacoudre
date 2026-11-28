use std::collections::BTreeSet;
use std::sync::Arc;

use deacoudre_domain::TierIndex;
use rspigot_plugin::{BlockPos, BlockType, Position, Rotation};

use super::decor::{Amphitheatre, Canvas, Placed, Village};
use super::settings::{ArenaSettings, Decor, SpotSetting};

const CHUNK_SIZE: i32 = 16;
const PLATFORM_HALF: i32 = 1;
const WALL_HEIGHT: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenery {
    Village(Village),
    Amphitheatre(Amphitheatre),
}

impl Scenery {
    fn draw(self, canvas: &mut Canvas) {
        match self {
            Self::Village(village) => village.draw(canvas),
            Self::Amphitheatre(theatre) => theatre.draw(canvas),
        }
    }

    fn waiting_room(self) -> (Position, Rotation) {
        match self {
            Self::Village(village) => village.waiting_room(),
            Self::Amphitheatre(theatre) => theatre.waiting_room(),
        }
    }

    fn stands(self) -> (Position, Rotation) {
        match self {
            Self::Village(village) => village.stands(),
            Self::Amphitheatre(theatre) => theatre.stands(),
        }
    }

    const fn rail(self) -> BlockType {
        match self {
            Self::Village(_) => BlockType::OakFence,
            Self::Amphitheatre(_) => BlockType::IronBars,
        }
    }

    const fn platform(self) -> BlockType {
        match self {
            Self::Village(_) => BlockType::SprucePlanks,
            Self::Amphitheatre(_) => BlockType::PolishedAndesite,
        }
    }

    const fn platform_rail(self) -> BlockType {
        match self {
            Self::Village(_) => BlockType::SpruceFence,
            Self::Amphitheatre(_) => BlockType::IronBars,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Layout {
    settings: ArenaSettings,
    blocks: Arc<Vec<Placed>>,
}

impl Layout {
    pub fn new(mut settings: ArenaSettings) -> Self {
        settings.deck_width = settings.deck_width.max(1);
        settings.water_depth = settings.water_depth.max(1);
        let mut layout = Self {
            settings,
            blocks: Arc::new(Vec::new()),
        };
        layout.blocks = Arc::new(layout.draw());
        layout
    }

    pub const fn settings(&self) -> &ArenaSettings {
        &self.settings
    }

    pub const fn y_water(&self) -> i32 {
        self.settings.y_water
    }

    pub const fn min_x(&self) -> i32 {
        self.settings.pool.min.x
    }

    pub const fn max_x(&self) -> i32 {
        self.settings.pool.max.x
    }

    pub const fn min_z(&self) -> i32 {
        self.settings.pool.min.z
    }

    pub const fn max_z(&self) -> i32 {
        self.settings.pool.max.z
    }

    pub const fn in_pool(&self, x: i32, z: i32) -> bool {
        x >= self.min_x() && x <= self.max_x() && z >= self.min_z() && z <= self.max_z()
    }

    pub fn pool_columns(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        (self.min_x()..=self.max_x())
            .flat_map(move |x| (self.min_z()..=self.max_z()).map(move |z| (x, z)))
    }

    pub const fn center_x(&self) -> i32 {
        self.min_x() + (self.max_x() - self.min_x()) / 2
    }

    pub fn tier_height(&self, tier: TierIndex) -> i32 {
        let index = usize::from(tier.number().saturating_sub(1));
        self.settings
            .tiers
            .get(index)
            .or_else(|| self.settings.tiers.last())
            .map_or(0, |tier| i32::try_from(tier.height).unwrap_or(i32::MAX))
    }

    pub fn tier_stand_y(&self, tier: TierIndex) -> f64 {
        f64::from(self.y_water() + self.tier_height(tier) + 1)
    }

    pub fn tier_spot(&self, tier: TierIndex) -> (Position, Rotation) {
        let (x, z) = self.platform_center();
        let yaw = self.settings.diving_board.map_or(0.0, |board| board.yaw);
        (
            Position {
                x,
                y: self.tier_stand_y(tier),
                z,
            },
            Rotation { yaw, pitch: 0.0 },
        )
    }

    pub fn platform_center(&self) -> (f64, f64) {
        self.settings.diving_board.map_or_else(
            || {
                (
                    f64::from(self.center_x()) + 0.5,
                    f64::from(self.min_z() - 1) + 0.5,
                )
            },
            |board| (board.x, board.z),
        )
    }

    pub const fn platform_radius(&self) -> f64 {
        self.settings.platform_radius
    }

    pub fn waiting_room(&self) -> (Position, Rotation) {
        self.settings.waiting_room.map_or_else(
            || {
                self.scenery().map_or_else(
                    || (self.deck_spawn(), Rotation::default()),
                    Scenery::waiting_room,
                )
            },
            spot,
        )
    }

    pub fn stands(&self) -> (Position, Rotation) {
        self.settings.stands.map_or_else(
            || {
                self.scenery()
                    .map_or_else(|| self.waiting_room(), Scenery::stands)
            },
            spot,
        )
    }

    fn deck_spawn(&self) -> Position {
        Position {
            x: f64::from(self.center_x()) + 0.5,
            y: f64::from(self.y_water() + 2),
            z: f64::from(self.max_z() + 2 + self.settings.deck_width / 2) + 0.5,
        }
    }

    pub fn surface_block(&self, x: i32, z: i32) -> BlockPos {
        BlockPos {
            x,
            y: self.y_water(),
            z,
        }
    }

    fn floor_y(&self) -> i32 {
        self.y_water() - i32::try_from(self.settings.water_depth).unwrap_or(i32::MAX)
    }

    fn in_ring(&self, x: i32, z: i32) -> bool {
        x >= self.min_x() - 1
            && x <= self.max_x() + 1
            && z >= self.min_z() - 1
            && z <= self.max_z() + 1
    }

    pub fn scenery(&self) -> Option<Scenery> {
        if self.settings.prebuilt {
            return None;
        }
        self.style()
    }

    fn style(&self) -> Option<Scenery> {
        let top = self
            .settings
            .tiers
            .iter()
            .map(|tier| i32::try_from(tier.height).unwrap_or(i32::MAX))
            .max()
            .unwrap_or(0);
        let (min_x, max_x, min_z, max_z) = (self.min_x(), self.max_x(), self.min_z(), self.max_z());
        let ground = self.y_water() + 1;
        let tower_top = self.y_water() + top + 2;
        match self.settings.decor {
            Decor::None => None,
            Decor::Village => Some(Scenery::Village(Village {
                min_x,
                max_x,
                min_z,
                max_z,
                ground,
                tower_top,
            })),
            Decor::Amphitheatre => Some(Scenery::Amphitheatre(Amphitheatre {
                min_x,
                max_x,
                min_z,
                max_z,
                ground,
                tower_top,
            })),
        }
    }

    pub fn blocks(&self) -> &[Placed] {
        &self.blocks
    }

    fn draw(&self) -> Vec<Placed> {
        if self.settings.prebuilt {
            return Vec::new();
        }
        let mut canvas = Canvas::default();
        let scenery = self.scenery();
        match scenery {
            Some(scenery) => scenery.draw(&mut canvas),
            None => self.push_deck(&mut canvas),
        }
        self.push_pool(&mut canvas);
        self.push_ring(&mut canvas, scenery);
        canvas.connect();
        canvas.into_placed()
    }

    fn push_pool(&self, canvas: &mut Canvas) {
        let floor = self.floor_y();
        for (x, z) in self.pool_columns() {
            canvas.put(x, floor, z, BlockType::StoneBricks);
            for y in floor + 1..=self.y_water() {
                canvas.put(x, y, z, BlockType::Water);
            }
        }
    }

    fn push_ring(&self, canvas: &mut Canvas, scenery: Option<Scenery>) {
        let floor = self.floor_y();
        let deck = self.y_water() + 1;
        for x in self.min_x() - 1..=self.max_x() + 1 {
            for z in self.min_z() - 1..=self.max_z() + 1 {
                if self.in_pool(x, z) {
                    continue;
                }
                for y in floor..=deck {
                    canvas.put(x, y, z, BlockType::StoneBricks);
                }
                if let Some(scenery) = scenery {
                    canvas.put(x, deck + 1, z, scenery.rail());
                } else {
                    for y in deck + 1..=deck + WALL_HEIGHT {
                        canvas.put(x, y, z, BlockType::Glass);
                    }
                }
            }
        }
    }

    fn push_deck(&self, canvas: &mut Canvas) {
        let reach = 1 + self.settings.deck_width;
        let y = self.y_water() + 1;
        for x in self.min_x() - reach..=self.max_x() + reach {
            for z in self.min_z() - reach..=self.max_z() + reach {
                if !self.in_ring(x, z) {
                    canvas.put(x, y, z, BlockType::SmoothStone);
                }
            }
        }
    }

    pub fn platform_y(&self, tier: TierIndex) -> i32 {
        self.y_water() + self.tier_height(tier)
    }

    pub fn platform_blocks(&self, y: i32) -> Vec<Placed> {
        let scenery = self.style();
        let z0 = self.min_z() - 1;
        let cx = self.center_x();
        let floor = scenery.map_or(BlockType::QuartzBlock, Scenery::platform);
        let rail = scenery.map_or(BlockType::IronBars, Scenery::platform_rail);
        let mut canvas = Canvas::default();
        for x in cx - PLATFORM_HALF..=cx + PLATFORM_HALF {
            for z in z0 - PLATFORM_HALF..=z0 + PLATFORM_HALF {
                canvas.put(x, y, z, floor);
            }
        }
        for x in [cx - PLATFORM_HALF - 1, cx + PLATFORM_HALF + 1] {
            for z in z0 - PLATFORM_HALF..=z0 + PLATFORM_HALF {
                canvas.put(x, y + 1, z, rail);
            }
        }
        canvas.connect();
        canvas.into_placed()
    }

    pub fn blocks_in_chunk(&self, chunk_x: i32, chunk_z: i32) -> Vec<Placed> {
        self.blocks
            .iter()
            .filter(|block| {
                block.pos.x.div_euclid(CHUNK_SIZE) == chunk_x
                    && block.pos.z.div_euclid(CHUNK_SIZE) == chunk_z
            })
            .cloned()
            .collect()
    }

    pub fn chunks(&self) -> BTreeSet<(i32, i32)> {
        self.blocks
            .iter()
            .map(|block| (block.pos.x, block.pos.z))
            .chain(self.pool_columns())
            .map(|(x, z)| (x.div_euclid(CHUNK_SIZE), z.div_euclid(CHUNK_SIZE)))
            .collect()
    }
}

fn spot(setting: SpotSetting) -> (Position, Rotation) {
    (
        Position {
            x: setting.x,
            y: setting.y,
            z: setting.z,
        },
        Rotation {
            yaw: setting.yaw,
            pitch: setting.pitch,
        },
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn plain() -> ArenaSettings {
        ArenaSettings {
            decor: Decor::None,
            ..ArenaSettings::default()
        }
    }

    fn layout() -> Layout {
        Layout::new(plain())
    }

    fn map(layout: &Layout) -> HashMap<(i32, i32, i32), BlockType> {
        layout
            .blocks()
            .iter()
            .map(|block| ((block.pos.x, block.pos.y, block.pos.z), block.kind))
            .collect()
    }

    fn village() -> Layout {
        Layout::new(ArenaSettings {
            decor: Decor::Village,
            ..ArenaSettings::default()
        })
    }

    #[test]
    fn a_prebuilt_amphitheatre_keeps_its_platform_style() {
        let layout = Layout::new(ArenaSettings {
            prebuilt: true,
            ..ArenaSettings::default()
        });
        assert!(layout.blocks().is_empty());
        let kinds: Vec<BlockType> = layout
            .platform_blocks(89)
            .into_iter()
            .map(|block| block.kind)
            .collect();
        assert!(kinds.contains(&BlockType::PolishedAndesite));
    }

    #[test]
    fn the_amphitheatre_is_the_default_scenery() {
        let layout = Layout::new(ArenaSettings::default());
        assert!(matches!(layout.scenery(), Some(Scenery::Amphitheatre(_))));
        let blocks = map(&layout);
        assert_eq!(blocks[&(0, 66, -5)], BlockType::IronBars);
        assert!(!blocks.contains_key(&(0, 89, -5)));
        assert_eq!(layout.stands().0.y, 76.0);
        assert_eq!(layout.waiting_room().0.z, 16.5);
    }

    #[test]
    fn the_village_closes_the_pool_with_a_fence() {
        let blocks = map(&village());
        assert_eq!(blocks[&(-5, 66, 0)], BlockType::OakFence);
        assert_eq!(blocks[&(0, 64, 0)], BlockType::Water);
        assert!(!blocks.contains_key(&(0, 65, 0)));
        assert!(!blocks.contains_key(&(0, 66, 0)));
    }

    #[test]
    fn the_village_platform_is_wooden_with_fences() {
        let layout = village();
        let kinds: Vec<BlockType> = layout
            .platform_blocks(89)
            .into_iter()
            .map(|block| block.kind)
            .collect();
        assert!(kinds.contains(&BlockType::SprucePlanks));
        assert!(kinds.contains(&BlockType::SpruceFence));
    }

    #[test]
    fn the_village_moves_waiting_and_watching_into_its_buildings() {
        let layout = village();
        assert_eq!(layout.waiting_room().0.z, 16.5);
        assert_eq!(layout.stands().0.x, 15.5);
    }

    #[test]
    fn every_pool_column_holds_water_down_to_a_brick_floor() {
        let layout = layout();
        let blocks = map(&layout);
        for (x, z) in layout.pool_columns() {
            assert_eq!(blocks[&(x, 64, z)], BlockType::Water);
            assert_eq!(blocks[&(x, 63, z)], BlockType::Water);
            assert_eq!(blocks[&(x, 62, z)], BlockType::StoneBricks);
        }
        assert_eq!(layout.pool_columns().count(), 81);
    }

    #[test]
    fn the_border_ring_is_solid_and_watertight() {
        let layout = layout();
        let blocks = map(&layout);
        for x in -5..=5 {
            for z in -5..=5 {
                if layout.in_pool(x, z) {
                    continue;
                }
                for y in 62..=65 {
                    assert_eq!(blocks[&(x, y, z)], BlockType::StoneBricks, "({x},{y},{z})");
                }
            }
        }
    }

    #[test]
    fn a_two_block_wall_stands_on_the_ring() {
        let blocks = map(&layout());
        for y in [66, 67] {
            assert_eq!(blocks[&(-5, y, 0)], BlockType::Glass);
            assert_eq!(blocks[&(5, y, 5)], BlockType::Glass);
        }
        assert!(!blocks.contains_key(&(-5, 68, 0)));
        assert!(!blocks.contains_key(&(0, 66, 0)));
    }

    #[test]
    fn the_deck_surrounds_the_ring_at_water_level_plus_one() {
        let blocks = map(&layout());
        assert_eq!(blocks[&(-6, 65, 0)], BlockType::SmoothStone);
        assert_eq!(blocks[&(9, 65, 9)], BlockType::SmoothStone);
        assert!(!blocks.contains_key(&(10, 65, 0)));
        assert_eq!(blocks[&(-5, 65, 0)], BlockType::StoneBricks);
    }

    #[test]
    fn no_platform_is_built_in_advance() {
        let blocks = map(&layout());
        for height in [15, 25, 35] {
            assert!(!blocks.contains_key(&(0, 64 + height, -5)));
        }
    }

    #[test]
    fn the_platform_is_three_by_three_above_the_north_border_with_rails() {
        let layout = layout();
        let y = layout.platform_y(TierIndex::FIRST);
        assert_eq!(y, 89);
        let blocks: HashMap<(i32, i32, i32), BlockType> = layout
            .platform_blocks(y)
            .into_iter()
            .map(|block| ((block.pos.x, block.pos.y, block.pos.z), block.kind))
            .collect();
        for x in -1..=1 {
            for z in -6..=-4 {
                assert_eq!(blocks[&(x, 89, z)], BlockType::QuartzBlock, "({x},{z})");
            }
        }
        assert_eq!(blocks[&(-2, 90, -5)], BlockType::IronBars);
        assert_eq!(blocks[&(2, 90, -4)], BlockType::IronBars);
        assert!(!blocks.contains_key(&(0, 90, -3)));
        assert_eq!(blocks.len(), 15);
    }

    #[test]
    fn the_first_tier_spot_stands_on_its_platform() {
        let layout = layout();
        let (spot, _) = layout.tier_spot(TierIndex::FIRST);
        assert_eq!((spot.x, spot.y, spot.z), (0.5, 90.0, -4.5));
        assert_eq!(layout.tier_stand_y(TierIndex::FIRST), 90.0);
    }

    #[test]
    fn the_waiting_spawn_is_on_the_south_deck() {
        let (spawn, _) = layout().waiting_room();
        assert_eq!((spawn.x, spawn.y, spawn.z), (0.5, 66.0, 8.5));
        let blocks = map(&layout());
        assert_eq!(blocks[&(0, 65, 8)], BlockType::SmoothStone);
    }

    #[test]
    fn the_pool_bounds_decide_membership() {
        let layout = layout();
        assert!(layout.in_pool(-4, 4));
        assert!(!layout.in_pool(5, 0));
        assert!(!layout.in_pool(0, -5));
    }

    #[test]
    fn a_custom_pool_moves_the_platforms_with_it() {
        let mut settings = plain();
        settings.pool.min.x = 10;
        settings.pool.max.x = 14;
        settings.pool.min.z = 20;
        settings.pool.max.z = 24;
        let layout = Layout::new(settings);
        let (spot, _) = layout.tier_spot(TierIndex::FIRST);
        assert_eq!((spot.x, spot.z), (12.5, 19.5));
    }

    fn prebuilt() -> Layout {
        let mut settings = plain();
        settings.prebuilt = true;
        settings.waiting_room = Some(SpotSetting {
            x: 0.5,
            y: 120.0,
            z: 0.5,
            yaw: 180.0,
            pitch: 0.0,
        });
        settings.stands = Some(SpotSetting {
            x: 12.5,
            y: 68.0,
            z: 0.5,
            yaw: 90.0,
            pitch: 15.0,
        });
        settings.diving_board = Some(super::super::settings::DivingBoardSetting {
            x: 0.5,
            z: -8.5,
            yaw: 0.0,
        });
        Layout::new(settings)
    }

    #[test]
    fn a_prebuilt_arena_places_no_block() {
        assert!(prebuilt().blocks().is_empty());
    }

    #[test]
    fn a_prebuilt_arena_still_loads_the_pool_chunks() {
        let chunks = prebuilt().chunks();
        assert!(chunks.contains(&(-1, -1)));
        assert!(chunks.contains(&(0, 0)));
    }

    #[test]
    fn a_prebuilt_arena_uses_its_own_spots() {
        let layout = prebuilt();
        let (room, _) = layout.waiting_room();
        let (stands, rotation) = layout.stands();
        assert_eq!(room.y, 120.0);
        assert_eq!((stands.x, rotation.yaw, rotation.pitch), (12.5, 90.0, 15.0));
        let (jump, _) = layout.tier_spot(TierIndex::FIRST);
        assert_eq!((jump.x, jump.y, jump.z), (0.5, 90.0, -8.5));
        assert_eq!(layout.platform_center(), (0.5, -8.5));
    }

    #[test]
    fn without_stands_the_waiting_room_is_used() {
        let layout = layout();
        assert_eq!(layout.stands().0, layout.waiting_room().0);
    }

    #[test]
    fn chunks_partition_the_blocks() {
        let layout = layout();
        let total: usize = layout
            .chunks()
            .iter()
            .map(|(cx, cz)| layout.blocks_in_chunk(*cx, *cz).len())
            .sum();
        assert_eq!(total, layout.blocks().len());
        assert!(layout.chunks().contains(&(-1, -1)));
        assert!(layout.chunks().contains(&(0, 0)));
    }

    #[test]
    fn negative_coordinates_land_in_the_right_chunk() {
        let layout = layout();
        let chunk = layout.blocks_in_chunk(-1, -1);
        assert!(chunk.iter().all(|block| block.pos.x < 0 && block.pos.z < 0));
        assert!(!chunk.is_empty());
    }
}
