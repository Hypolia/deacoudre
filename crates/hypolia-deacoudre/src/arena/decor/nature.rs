use rspigot_plugin::BlockType;

use super::{Canvas, noise};

const PERSISTENT: &[(&str, &str)] = &[("persistent", "true")];
const FLOWERS: [BlockType; 6] = [
    BlockType::Poppy,
    BlockType::Dandelion,
    BlockType::Cornflower,
    BlockType::OxeyeDaisy,
    BlockType::AzureBluet,
    BlockType::Allium,
];

#[derive(Debug, Clone, Copy)]
pub enum Tree {
    Oak,
    Birch,
}

impl Tree {
    const fn log(self) -> BlockType {
        match self {
            Self::Oak => BlockType::OakLog,
            Self::Birch => BlockType::BirchLog,
        }
    }

    const fn leaves(self) -> BlockType {
        match self {
            Self::Oak => BlockType::OakLeaves,
            Self::Birch => BlockType::BirchLeaves,
        }
    }

    const fn trunk(self) -> i32 {
        match self {
            Self::Oak => 5,
            Self::Birch => 6,
        }
    }
}

pub fn ground_is_open(canvas: &Canvas, x: i32, z: i32, ground: i32, height: i32) -> bool {
    matches!(
        canvas.kind_at(x, ground, z),
        Some(BlockType::GrassBlock | BlockType::DirtPath)
    ) && (1..=height).all(|dy| canvas.is_free(x, ground + dy, z))
}

pub fn tree(canvas: &mut Canvas, x: i32, z: i32, ground: i32, kind: Tree) {
    if !ground_is_open(canvas, x, z, ground, kind.trunk() + 2) {
        return;
    }
    let top = ground + kind.trunk();
    for dy in -2..=1 {
        let y = top + dy;
        let radius: i32 = if dy < 0 { 2 } else { 1 };
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let corner = dx.abs() == radius && dz.abs() == radius;
                if corner
                    && (dy == 1 || noise(x + dx, z + dz, (7 + dy).unsigned_abs()).is_multiple_of(2))
                {
                    continue;
                }
                if canvas.is_free(x + dx, y, z + dz) {
                    canvas.put_with(x + dx, y, z + dz, kind.leaves(), PERSISTENT);
                }
            }
        }
    }
    for y in ground + 1..=top {
        canvas.put(x, y, z, kind.log());
    }
}

pub fn hedge(canvas: &mut Canvas, center: (i32, i32), radius: i32, ground: i32) {
    for offset in -radius..=radius {
        for (x, z) in [
            (center.0 + offset, center.1 - radius),
            (center.0 + offset, center.1 + radius),
            (center.0 - radius, center.1 + offset),
            (center.0 + radius, center.1 + offset),
        ] {
            for y in ground + 1..=ground + 3 {
                canvas.put_with(x, y, z, BlockType::OakLeaves, PERSISTENT);
            }
        }
    }
}

pub fn meadow(canvas: &mut Canvas, center: (i32, i32), radius: i32, ground: i32) {
    for x in center.0 - radius + 1..center.0 + radius {
        for z in center.1 - radius + 1..center.1 + radius {
            if canvas.kind_at(x, ground, z) != Some(BlockType::GrassBlock)
                || !canvas.is_free(x, ground + 1, z)
            {
                continue;
            }
            let roll = noise(x, z, 31) % 100;
            if roll < 14 {
                canvas.put(x, ground + 1, z, BlockType::ShortGrass);
            } else if roll < 18 {
                let flower = FLOWERS[(noise(x, z, 37) as usize) % FLOWERS.len()];
                canvas.put(x, ground + 1, z, flower);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lawn() -> Canvas {
        let mut canvas = Canvas::default();
        canvas.fill((-5, 65, -5), (5, 65, 5), BlockType::GrassBlock);
        canvas
    }

    #[test]
    fn a_tree_stands_on_grass_with_persistent_leaves() {
        let mut canvas = lawn();
        tree(&mut canvas, 0, 0, 65, Tree::Oak);
        assert_eq!(canvas.kind_at(0, 70, 0), Some(BlockType::OakLog));
        assert_eq!(canvas.kind_at(0, 71, 0), Some(BlockType::OakLeaves));
        let placed = canvas.into_placed();
        assert!(
            placed
                .iter()
                .filter(|block| block.kind == BlockType::OakLeaves)
                .all(|block| block.properties == PERSISTENT)
        );
    }

    #[test]
    fn a_tree_is_not_planted_on_stone() {
        let mut canvas = Canvas::default();
        canvas.put(0, 65, 0, BlockType::StoneBricks);
        tree(&mut canvas, 0, 0, 65, Tree::Birch);
        assert!(canvas.is_free(0, 66, 0));
    }

    #[test]
    fn the_meadow_only_grows_on_free_grass() {
        let mut canvas = lawn();
        canvas.put(0, 66, 0, BlockType::Stone);
        meadow(&mut canvas, (0, 0), 6, 65);
        assert_eq!(canvas.kind_at(0, 66, 0), Some(BlockType::Stone));
        let grown = (-5..=5)
            .flat_map(|x| (-5..=5).map(move |z| (x, z)))
            .filter(|(x, z)| !canvas.is_free(*x, 66, *z))
            .count();
        assert!(grown > 1);
    }
}
