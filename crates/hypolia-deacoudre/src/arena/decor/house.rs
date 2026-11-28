use rspigot_plugin::BlockType;

use super::{Canvas, Frame, Local};

pub const WIDTH: i32 = 7;
pub const DEPTH: i32 = 7;
const WALL_HEIGHT: i32 = 4;

#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub planks: BlockType,
    pub log: BlockType,
    pub roof: BlockType,
    pub ridge: BlockType,
    pub chimney: bool,
}

pub const STYLES: [Style; 3] = [
    Style {
        planks: BlockType::OakPlanks,
        log: BlockType::SpruceLog,
        roof: BlockType::DarkOakStairs,
        ridge: BlockType::DarkOakSlab,
        chimney: true,
    },
    Style {
        planks: BlockType::SprucePlanks,
        log: BlockType::DarkOakLog,
        roof: BlockType::SpruceStairs,
        ridge: BlockType::SpruceSlab,
        chimney: false,
    },
    Style {
        planks: BlockType::BirchPlanks,
        log: BlockType::OakLog,
        roof: BlockType::BirchStairs,
        ridge: BlockType::BirchSlab,
        chimney: true,
    },
];

pub fn house(canvas: &mut Canvas, frame: Frame, ground: i32, style: Style) {
    foundation(canvas, frame, ground);
    walls(canvas, frame, ground, style);
    door(canvas, frame, ground);
    roof(canvas, frame, ground, style);
    furniture(canvas, frame, ground);
    if style.chimney {
        for y in ground + 3..=ground + WALL_HEIGHT + 6 {
            frame.put(canvas, 5, y, 5, BlockType::Cobblestone);
        }
    }
}

fn foundation(canvas: &mut Canvas, frame: Frame, ground: i32) {
    for u in 0..WIDTH {
        for v in 0..DEPTH {
            let edge = u == 0 || v == 0 || u == WIDTH - 1 || v == DEPTH - 1;
            let kind = if edge {
                BlockType::Cobblestone
            } else {
                BlockType::SprucePlanks
            };
            frame.put(canvas, u, ground, v, kind);
        }
    }
    for v in [-1, -2] {
        frame.put(canvas, 3, ground, v, BlockType::DirtPath);
    }
}

fn is_window(u: i32, v: i32, y_offset: i32) -> bool {
    if !(2..=3).contains(&y_offset) {
        return false;
    }
    let front_or_back = v == 0 || v == DEPTH - 1;
    let side = u == 0 || u == WIDTH - 1;
    (front_or_back && (u == 1 || u == 5) && v == 0)
        || (front_or_back && v == DEPTH - 1 && (u == 2 || u == 4))
        || (side && (v == 2 || v == 4))
}

fn walls(canvas: &mut Canvas, frame: Frame, ground: i32, style: Style) {
    for y_offset in 1..=WALL_HEIGHT {
        let y = ground + y_offset;
        for u in 0..WIDTH {
            for v in 0..DEPTH {
                let edge = u == 0 || v == 0 || u == WIDTH - 1 || v == DEPTH - 1;
                if !edge {
                    continue;
                }
                let corner = (u == 0 || u == WIDTH - 1) && (v == 0 || v == DEPTH - 1);
                let kind = if corner {
                    style.log
                } else if is_window(u, v, y_offset) {
                    BlockType::GlassPane
                } else if y_offset == 1 {
                    BlockType::Cobblestone
                } else {
                    style.planks
                };
                frame.put(canvas, u, y, v, kind);
            }
        }
    }
}

fn door(canvas: &mut Canvas, frame: Frame, ground: i32) {
    let facing = frame.dir(Local::PlusV).name();
    for (y, half) in [(ground + 1, "lower"), (ground + 2, "upper")] {
        frame.put_with(
            canvas,
            3,
            y,
            0,
            BlockType::OakDoor,
            &[
                ("facing", facing),
                ("half", half),
                ("hinge", "left"),
                ("open", "false"),
            ],
        );
    }
}

fn roof(canvas: &mut Canvas, frame: Frame, ground: i32, style: Style) {
    let base = ground + WALL_HEIGHT + 1;
    for level in 0..=3 {
        let y = base + level;
        for v in -1..=DEPTH {
            frame.stairs(canvas, level - 1, y, v, style.roof, Local::PlusU);
            frame.stairs(canvas, WIDTH - level, y, v, style.roof, Local::MinusU);
        }
        for u in level..WIDTH - level {
            for v in [0, DEPTH - 1] {
                frame.put(canvas, u, y, v, style.planks);
            }
        }
    }
    for v in -1..=DEPTH {
        frame.put_with(canvas, 3, base + 4, v, style.ridge, &[("type", "bottom")]);
    }
}

fn furniture(canvas: &mut Canvas, frame: Frame, ground: i32) {
    let y = ground + 1;
    frame.put(canvas, 1, y, 1, BlockType::CraftingTable);
    frame.put(canvas, 5, y, 1, BlockType::Barrel);
    frame.put(canvas, 1, y, 5, BlockType::Bookshelf);
    frame.put(canvas, 1, y + 1, 5, BlockType::Bookshelf);
    frame.put_with(canvas, 3, y, 5, BlockType::Lantern, &[("hanging", "false")]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::decor::Facing;

    #[test]
    fn a_house_has_a_two_block_door_on_its_front() {
        let mut canvas = Canvas::default();
        let frame = Frame::centered((0, 0), Facing::South, WIDTH, DEPTH);
        house(&mut canvas, frame, 65, STYLES[0]);
        let (x, z) = frame.at(3, 0);
        assert_eq!(canvas.kind_at(x, 66, z), Some(BlockType::OakDoor));
        assert_eq!(canvas.kind_at(x, 67, z), Some(BlockType::OakDoor));
        assert_eq!(z, 3);
    }

    #[test]
    fn the_roof_ridge_closes_the_top() {
        let mut canvas = Canvas::default();
        let frame = Frame::centered((0, 0), Facing::East, WIDTH, DEPTH);
        house(&mut canvas, frame, 65, STYLES[1]);
        let (x, z) = frame.at(3, 3);
        assert_eq!(canvas.kind_at(x, 74, z), Some(BlockType::SpruceSlab));
        assert!(canvas.is_free(x, 66, z));
    }
}
