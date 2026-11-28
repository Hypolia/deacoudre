use rspigot_plugin::BlockType;

use super::{Canvas, Facing};

#[derive(Debug, Clone, Copy)]
pub struct Footprint {
    pub center_x: i32,
    pub front: i32,
    pub back: i32,
    pub ground: i32,
    pub top: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub body: BlockType,
    pub corner: BlockType,
    pub band: BlockType,
    pub roof: BlockType,
}

pub const WOODEN: Style = Style {
    body: BlockType::StoneBricks,
    corner: BlockType::SpruceLog,
    band: BlockType::SprucePlanks,
    roof: BlockType::SpruceStairs,
};

pub const ROMAN: Style = Style {
    body: BlockType::StoneBricks,
    corner: BlockType::PolishedAndesite,
    band: BlockType::ChiseledStoneBricks,
    roof: BlockType::StoneBrickStairs,
};

pub fn tower(canvas: &mut Canvas, at: Footprint, style: Style) {
    let cx = at.center_x;
    let g = at.ground;
    for x in cx - 2..=cx + 2 {
        for z in at.back..=at.front {
            for y in g..=at.top {
                let corner = (x == cx - 2 || x == cx + 2) && (z == at.back || z == at.front);
                let window = (y - g) % 6 == 3
                    && ((x == cx && z == at.back)
                        || (z == at.back + 1 && (x == cx - 2 || x == cx + 2)));
                let kind = if corner {
                    style.corner
                } else if window {
                    BlockType::GlassPane
                } else if (y - g) % 10 == 0 {
                    style.band
                } else {
                    style.body
                };
                canvas.put(x, y, z, kind);
            }
        }
    }
    for layer in 0..=2 {
        let y = at.top + 1 + layer;
        let (x0, x1) = (cx - 3 + layer, cx + 3 - layer);
        let (z0, z1) = (at.back - 1 + layer, at.front + 1 - layer);
        for x in x0..=x1 {
            for z in z0..=z1 {
                let facing = if z == z0 {
                    Facing::South
                } else if z == z1 {
                    Facing::North
                } else if x == x0 {
                    Facing::East
                } else if x == x1 {
                    Facing::West
                } else {
                    continue;
                };
                canvas.put_with(
                    x,
                    y,
                    z,
                    style.roof,
                    &[("facing", facing.name()), ("half", "bottom")],
                );
            }
        }
    }
    canvas.put_with(
        cx,
        at.top + 4,
        at.back + 1,
        BlockType::Lantern,
        &[("hanging", "false")],
    );
}
