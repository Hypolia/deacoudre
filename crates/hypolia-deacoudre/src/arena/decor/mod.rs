mod amphitheatre;
mod house;
mod nature;
mod tower;
mod village;

use std::collections::BTreeMap;

use rspigot_plugin::{BlockPos, BlockType};

pub use amphitheatre::Amphitheatre;
pub use village::Village;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub pos: BlockPos,
    pub kind: BlockType,
    pub properties: Vec<(&'static str, &'static str)>,
}

type Properties = Vec<(&'static str, &'static str)>;

#[derive(Debug, Default)]
pub struct Canvas {
    blocks: BTreeMap<(i32, i32, i32), (BlockType, Properties)>,
}

impl Canvas {
    pub fn put(&mut self, x: i32, y: i32, z: i32, kind: BlockType) {
        self.blocks.insert((x, y, z), (kind, Vec::new()));
    }

    pub fn put_with(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        kind: BlockType,
        properties: &[(&'static str, &'static str)],
    ) {
        self.blocks.insert((x, y, z), (kind, properties.to_vec()));
    }

    pub fn fill(&mut self, from: (i32, i32, i32), to: (i32, i32, i32), kind: BlockType) {
        for x in from.0.min(to.0)..=from.0.max(to.0) {
            for y in from.1.min(to.1)..=from.1.max(to.1) {
                for z in from.2.min(to.2)..=from.2.max(to.2) {
                    self.put(x, y, z, kind);
                }
            }
        }
    }

    pub fn clear(&mut self, x: i32, y: i32, z: i32) {
        self.blocks.remove(&(x, y, z));
    }

    pub fn kind_at(&self, x: i32, y: i32, z: i32) -> Option<BlockType> {
        self.blocks.get(&(x, y, z)).map(|(kind, _)| *kind)
    }

    pub fn is_free(&self, x: i32, y: i32, z: i32) -> bool {
        !self.blocks.contains_key(&(x, y, z))
    }

    pub fn connect(&mut self) {
        let joinable: Vec<(i32, i32, i32)> = self
            .blocks
            .iter()
            .filter(|(_, (kind, _))| connects(*kind))
            .map(|(pos, _)| *pos)
            .collect();
        for (x, y, z) in joinable {
            let side = |dx: i32, dz: i32| {
                let solid = self
                    .kind_at(x + dx, y, z + dz)
                    .is_some_and(|kind| connects(kind) || is_full(kind));
                if solid { "true" } else { "false" }
            };
            let properties = vec![
                ("north", side(0, -1)),
                ("south", side(0, 1)),
                ("east", side(1, 0)),
                ("west", side(-1, 0)),
            ];
            if let Some(entry) = self.blocks.get_mut(&(x, y, z)) {
                entry.1 = properties;
            }
        }
    }

    pub fn into_placed(self) -> Vec<Placed> {
        self.blocks
            .into_iter()
            .map(|((x, y, z), (kind, properties))| Placed {
                pos: BlockPos { x, y, z },
                kind,
                properties,
            })
            .collect()
    }
}

const fn connects(kind: BlockType) -> bool {
    matches!(
        kind,
        BlockType::OakFence | BlockType::SpruceFence | BlockType::GlassPane | BlockType::IronBars
    )
}

const fn is_full(kind: BlockType) -> bool {
    !matches!(
        kind,
        BlockType::Air
            | BlockType::Water
            | BlockType::ShortGrass
            | BlockType::Poppy
            | BlockType::Dandelion
            | BlockType::Cornflower
            | BlockType::OxeyeDaisy
            | BlockType::AzureBluet
            | BlockType::Allium
            | BlockType::Lantern
            | BlockType::RedCarpet
            | BlockType::OakDoor
            | BlockType::OakStairs
            | BlockType::SpruceStairs
            | BlockType::DarkOakStairs
            | BlockType::BirchStairs
            | BlockType::SpruceSlab
            | BlockType::DarkOakSlab
            | BlockType::BirchSlab
            | BlockType::StoneBrickStairs
            | BlockType::SmoothStoneSlab
            | BlockType::Barrier
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    North,
    South,
    East,
    West,
}

impl Facing {
    pub const fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
        }
    }

    pub const fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::East => Self::West,
            Self::West => Self::East,
        }
    }

    pub const fn delta(self) -> (i32, i32) {
        match self {
            Self::North => (0, -1),
            Self::South => (0, 1),
            Self::East => (1, 0),
            Self::West => (-1, 0),
        }
    }

    const fn along_front(self) -> Self {
        match self {
            Self::South => Self::East,
            Self::North => Self::West,
            Self::East => Self::North,
            Self::West => Self::South,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Local {
    PlusU,
    MinusU,
    PlusV,
    MinusV,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub x: i32,
    pub z: i32,
    pub front: Facing,
}

impl Frame {
    pub fn centered(center: (i32, i32), front: Facing, width: i32, depth: i32) -> Self {
        let (ux, uz) = front.along_front().delta();
        let (vx, vz) = front.opposite().delta();
        Self {
            x: center.0 - ux * (width / 2) - vx * (depth / 2),
            z: center.1 - uz * (width / 2) - vz * (depth / 2),
            front,
        }
    }

    pub const fn at(self, u: i32, v: i32) -> (i32, i32) {
        let (ux, uz) = self.front.along_front().delta();
        let (vx, vz) = self.front.opposite().delta();
        (self.x + u * ux + v * vx, self.z + u * uz + v * vz)
    }

    pub const fn dir(self, local: Local) -> Facing {
        match local {
            Local::PlusU => self.front.along_front(),
            Local::MinusU => self.front.along_front().opposite(),
            Local::PlusV => self.front.opposite(),
            Local::MinusV => self.front,
        }
    }

    pub fn put(self, canvas: &mut Canvas, u: i32, y: i32, v: i32, kind: BlockType) {
        let (x, z) = self.at(u, v);
        canvas.put(x, y, z, kind);
    }

    pub fn put_with(
        self,
        canvas: &mut Canvas,
        u: i32,
        y: i32,
        v: i32,
        kind: BlockType,
        properties: &[(&'static str, &'static str)],
    ) {
        let (x, z) = self.at(u, v);
        canvas.put_with(x, y, z, kind, properties);
    }

    pub fn stairs(self, canvas: &mut Canvas, u: i32, y: i32, v: i32, kind: BlockType, up: Local) {
        self.put_with(
            canvas,
            u,
            y,
            v,
            kind,
            &[("facing", self.dir(up).name()), ("half", "bottom")],
        );
    }
}

pub const fn noise(x: i32, z: i32, salt: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA77) ^ salt;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_keeps_its_footprint_centered_whatever_the_facing() {
        for front in [Facing::North, Facing::South, Facing::East, Facing::West] {
            let frame = Frame::centered((10, 20), front, 7, 7);
            assert_eq!(frame.at(3, 3), (10, 20), "{front:?}");
        }
    }

    #[test]
    fn the_front_row_is_on_the_facing_side() {
        let frame = Frame::centered((0, 0), Facing::North, 7, 7);
        let (_, front_z) = frame.at(3, 0);
        let (_, back_z) = frame.at(3, 6);
        assert!(front_z < back_z);
        assert_eq!(frame.dir(Local::MinusV), Facing::North);
    }

    #[test]
    fn a_later_block_replaces_an_earlier_one() {
        let mut canvas = Canvas::default();
        canvas.put(0, 0, 0, BlockType::Dirt);
        canvas.put(0, 0, 0, BlockType::Stone);
        assert_eq!(canvas.kind_at(0, 0, 0), Some(BlockType::Stone));
        assert_eq!(canvas.into_placed().len(), 1);
    }

    #[test]
    fn a_fence_joins_its_neighbours_and_not_the_void() {
        let mut canvas = Canvas::default();
        canvas.put(0, 0, 0, BlockType::OakFence);
        canvas.put(1, 0, 0, BlockType::OakFence);
        canvas.put(0, 0, -1, BlockType::Stone);
        canvas.connect();
        let placed = canvas.into_placed();
        let first = placed
            .iter()
            .find(|block| block.pos == BlockPos { x: 0, y: 0, z: 0 })
            .expect("fence");
        assert_eq!(
            first.properties,
            vec![
                ("north", "true"),
                ("south", "false"),
                ("east", "true"),
                ("west", "false")
            ]
        );
    }

    #[test]
    fn noise_is_stable() {
        assert_eq!(noise(3, -7, 1), noise(3, -7, 1));
        assert_ne!(noise(3, -7, 1), noise(3, -7, 2));
    }
}
