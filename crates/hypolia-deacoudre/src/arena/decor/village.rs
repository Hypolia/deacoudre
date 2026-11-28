use rspigot_plugin::{BlockType, Position, Rotation};

use super::house::{self, STYLES};
use super::nature::{self, Tree, ground_is_open};
use super::{Canvas, Facing, Frame, Local, noise};

pub const RADIUS: i32 = 34;
const PLAZA_MARGIN: i32 = 6;
const STANDS_GAP: i32 = 7;
const STANDS_HALF: i32 = 6;
const SEAT_ROWS: i32 = 4;
const HALL_WIDTH: i32 = 13;
const HALL_DEPTH: i32 = 9;
const HALL_WALL: i32 = 6;

const HOUSES: [((i32, i32), Facing); 8] = [
    ((-20, -14), Facing::South),
    ((20, -14), Facing::South),
    ((-20, 14), Facing::North),
    ((20, 14), Facing::North),
    ((-14, -24), Facing::East),
    ((14, -24), Facing::West),
    ((-14, 24), Facing::East),
    ((14, 24), Facing::West),
];

const TREES: [((i32, i32), Tree); 22] = [
    ((-28, -28), Tree::Oak),
    ((28, -28), Tree::Birch),
    ((-28, 28), Tree::Birch),
    ((28, 28), Tree::Oak),
    ((-27, -6), Tree::Oak),
    ((27, -6), Tree::Birch),
    ((-27, 6), Tree::Birch),
    ((27, 6), Tree::Oak),
    ((-27, -19), Tree::Oak),
    ((27, -19), Tree::Oak),
    ((-27, 19), Tree::Birch),
    ((27, 19), Tree::Birch),
    ((-22, -29), Tree::Birch),
    ((22, -29), Tree::Oak),
    ((-22, 29), Tree::Oak),
    ((22, 29), Tree::Birch),
    ((-6, -16), Tree::Oak),
    ((6, -16), Tree::Birch),
    ((-7, -28), Tree::Oak),
    ((7, -28), Tree::Birch),
    ((-8, 28), Tree::Birch),
    ((8, 28), Tree::Oak),
];

const CANOPIES: [BlockType; 4] = [
    BlockType::RedWool,
    BlockType::BlueWool,
    BlockType::YellowWool,
    BlockType::LimeWool,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Village {
    pub min_x: i32,
    pub max_x: i32,
    pub min_z: i32,
    pub max_z: i32,
    pub ground: i32,
    pub tower_top: i32,
}

impl Village {
    const fn center(&self) -> (i32, i32) {
        (
            self.min_x + (self.max_x - self.min_x) / 2,
            self.min_z + (self.max_z - self.min_z) / 2,
        )
    }

    const fn in_ring_box(&self, x: i32, z: i32) -> bool {
        x >= self.min_x - 1 && x <= self.max_x + 1 && z >= self.min_z - 1 && z <= self.max_z + 1
    }

    const fn in_plaza(&self, x: i32, z: i32) -> bool {
        x >= self.min_x - PLAZA_MARGIN
            && x <= self.max_x + PLAZA_MARGIN
            && z >= self.min_z - PLAZA_MARGIN
            && z <= self.max_z + PLAZA_MARGIN
    }

    fn hall(&self) -> Frame {
        let (cx, _) = self.center();
        Frame::centered(
            (cx, self.max_z + 10 + HALL_DEPTH / 2),
            Facing::North,
            HALL_WIDTH,
            HALL_DEPTH,
        )
    }

    pub fn waiting_room(&self) -> (Position, Rotation) {
        let (x, z) = self.hall().at(HALL_WIDTH / 2, 2);
        (
            Position {
                x: f64::from(x) + 0.5,
                y: f64::from(self.ground + 1),
                z: f64::from(z) + 0.5,
            },
            Rotation {
                yaw: 180.0,
                pitch: 0.0,
            },
        )
    }

    pub fn stands(&self) -> (Position, Rotation) {
        let (_, cz) = self.center();
        let walkway = self.max_x + STANDS_GAP + SEAT_ROWS;
        (
            Position {
                x: f64::from(walkway) + 0.5,
                y: f64::from(self.ground + SEAT_ROWS + 1),
                z: f64::from(cz) + 0.5,
            },
            Rotation {
                yaw: 90.0,
                pitch: 20.0,
            },
        )
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        self.ground_layer(canvas);
        self.plaza(canvas);
        self.paths(canvas);
        self.houses(canvas);
        self.town_hall(canvas);
        self.stand(canvas, 1);
        self.stand(canvas, -1);
        self.stalls(canvas);
        self.tower(canvas);
        self.lamps(canvas);
        self.trees(canvas);
        nature::hedge(canvas, self.center(), RADIUS, self.ground);
        nature::meadow(canvas, self.center(), RADIUS, self.ground);
    }

    fn ground_layer(&self, canvas: &mut Canvas) {
        let (cx, cz) = self.center();
        for x in cx - RADIUS..=cx + RADIUS {
            for z in cz - RADIUS..=cz + RADIUS {
                if self.in_ring_box(x, z) {
                    continue;
                }
                canvas.put(x, self.ground, z, BlockType::GrassBlock);
                canvas.put(x, self.ground - 1, z, BlockType::Dirt);
                canvas.put(x, self.ground - 2, z, BlockType::Dirt);
            }
        }
    }

    fn plaza(&self, canvas: &mut Canvas) {
        for x in self.min_x - PLAZA_MARGIN..=self.max_x + PLAZA_MARGIN {
            for z in self.min_z - PLAZA_MARGIN..=self.max_z + PLAZA_MARGIN {
                if self.in_ring_box(x, z) {
                    continue;
                }
                let kind = match noise(x, z, 11) % 10 {
                    0 | 1 => BlockType::MossyStoneBricks,
                    2 => BlockType::CrackedStoneBricks,
                    3 => BlockType::PolishedAndesite,
                    _ => BlockType::StoneBricks,
                };
                canvas.put(x, self.ground, z, kind);
            }
        }
    }

    fn paths(&self, canvas: &mut Canvas) {
        let (cx, cz) = self.center();
        for distance in 1..RADIUS - 1 {
            for side in -1..=1 {
                for (x, z) in [
                    (cx + side, cz - distance),
                    (cx + side, cz + distance),
                    (cx - distance, cz + side),
                    (cx + distance, cz + side),
                ] {
                    if !self.in_plaza(x, z) {
                        canvas.put(x, self.ground, z, BlockType::DirtPath);
                    }
                }
            }
        }
    }

    fn houses(&self, canvas: &mut Canvas) {
        let (cx, cz) = self.center();
        for (index, ((dx, dz), front)) in HOUSES.into_iter().enumerate() {
            let frame = Frame::centered((cx + dx, cz + dz), front, house::WIDTH, house::DEPTH);
            house::house(canvas, frame, self.ground, STYLES[index % STYLES.len()]);
        }
    }

    fn town_hall(&self, canvas: &mut Canvas) {
        let frame = self.hall();
        let g = self.ground;
        let last_u = HALL_WIDTH - 1;
        let last_v = HALL_DEPTH - 1;
        for u in 0..HALL_WIDTH {
            for v in 0..HALL_DEPTH {
                let edge = u == 0 || v == 0 || u == last_u || v == last_v;
                let floor = if edge {
                    BlockType::StoneBricks
                } else {
                    BlockType::PolishedAndesite
                };
                frame.put(canvas, u, g, v, floor);
                if !edge {
                    continue;
                }
                let pillar = ((v == 0 || v == last_v) && u % 4 == 0)
                    || ((u == 0 || u == last_u) && v % 4 == 0);
                for dy in 1..=HALL_WALL {
                    let window = match (u, v) {
                        (_, 0) => (2..=4).contains(&dy),
                        (_, v) if v == last_v => u % 4 == 2 && (3..=4).contains(&dy),
                        _ => (v == 2 || v == 6) && (3..=4).contains(&dy),
                    };
                    let kind = if pillar {
                        BlockType::SpruceLog
                    } else if dy == 1 {
                        BlockType::StoneBricks
                    } else if window {
                        BlockType::GlassPane
                    } else {
                        BlockType::SprucePlanks
                    };
                    frame.put(canvas, u, g + dy, v, kind);
                }
            }
        }
        self.hall_roof(canvas, frame);
        self.hall_furniture(canvas, frame);
    }

    fn hall_roof(&self, canvas: &mut Canvas, frame: Frame) {
        let base = self.ground + HALL_WALL + 1;
        for level in 0..=4 {
            let y = base + level;
            for u in -1..=HALL_WIDTH {
                frame.stairs(
                    canvas,
                    u,
                    y,
                    level - 1,
                    BlockType::DarkOakStairs,
                    Local::PlusV,
                );
                frame.stairs(
                    canvas,
                    u,
                    y,
                    HALL_DEPTH - level,
                    BlockType::DarkOakStairs,
                    Local::MinusV,
                );
            }
            for v in level..HALL_DEPTH - level {
                for u in [0, HALL_WIDTH - 1] {
                    frame.put(canvas, u, y, v, BlockType::SprucePlanks);
                }
            }
        }
        for u in -1..=HALL_WIDTH {
            frame.put_with(
                canvas,
                u,
                base + 5,
                HALL_DEPTH / 2,
                BlockType::DarkOakSlab,
                &[("type", "bottom")],
            );
        }
    }

    fn hall_furniture(&self, canvas: &mut Canvas, frame: Frame) {
        let y = self.ground + 1;
        let aisle = HALL_WIDTH / 2;
        for v in [4, 6] {
            for u in 2..HALL_WIDTH - 2 {
                if u != aisle {
                    frame.stairs(canvas, u, y, v, BlockType::OakStairs, Local::PlusV);
                }
            }
        }
        for v in 3..HALL_DEPTH - 1 {
            frame.put(canvas, aisle, y, v, BlockType::RedCarpet);
        }
        for u in [1, 2, 3, HALL_WIDTH - 4, HALL_WIDTH - 3, HALL_WIDTH - 2] {
            frame.put(canvas, u, y, HALL_DEPTH - 2, BlockType::Bookshelf);
            frame.put(canvas, u, y + 1, HALL_DEPTH - 2, BlockType::Bookshelf);
        }
        for (u, v) in [
            (1, 1),
            (HALL_WIDTH - 2, 1),
            (1, HALL_DEPTH - 3),
            (HALL_WIDTH - 2, HALL_DEPTH - 3),
        ] {
            frame.put_with(canvas, u, y, v, BlockType::Lantern, &[("hanging", "false")]);
        }
    }

    fn stand(&self, canvas: &mut Canvas, side: i32) {
        let (_, cz) = self.center();
        let g = self.ground;
        let start = if side > 0 {
            self.max_x + STANDS_GAP
        } else {
            self.min_x - STANDS_GAP
        };
        let back = if side > 0 { Facing::East } else { Facing::West };
        let seat = [("facing", back.name()), ("half", "bottom")];
        for row in 0..=SEAT_ROWS + 1 {
            let x = start + side * row;
            let top = g + row.min(SEAT_ROWS);
            for z in cz - STANDS_HALF - 1..=cz + STANDS_HALF + 1 {
                canvas.fill((x, g, z), (x, top, z), BlockType::SprucePlanks);
                let rail = z == cz - STANDS_HALF - 1 || z == cz + STANDS_HALF + 1;
                if rail || row > SEAT_ROWS {
                    canvas.put(x, top + 1, z, BlockType::SpruceFence);
                } else if row < SEAT_ROWS {
                    canvas.put_with(x, top + 1, z, BlockType::SpruceStairs, &seat);
                }
            }
        }
        let corner = start + side * (SEAT_ROWS + 1);
        for z in [cz - STANDS_HALF - 1, cz + STANDS_HALF + 1] {
            canvas.put_with(
                corner,
                g + SEAT_ROWS + 2,
                z,
                BlockType::Lantern,
                &[("hanging", "false")],
            );
        }
    }

    fn stalls(&self, canvas: &mut Canvas) {
        let (cx, cz) = self.center();
        let reach = (self.max_x - cx) + PLAZA_MARGIN - 2;
        let g = self.ground;
        for (index, (sx, sz)) in [(-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().enumerate() {
            let (x0, z0) = (cx + sx * reach, cz + sz * reach);
            let canopy = CANOPIES[index];
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let (x, z) = (x0 + dx, z0 + dz);
                    if dx != 0 && dz != 0 {
                        canvas.fill((x, g + 1, z), (x, g + 3, z), BlockType::OakFence);
                    }
                    let kind = if (dx + dz) % 2 == 0 {
                        canopy
                    } else {
                        BlockType::WhiteWool
                    };
                    canvas.put(x, g + 4, z, kind);
                }
            }
            canvas.put(x0, g + 1, z0, BlockType::Barrel);
            canvas.put(x0, g + 2, z0, BlockType::HayBlock);
        }
    }

    fn tower(&self, canvas: &mut Canvas) {
        let (cx, _) = self.center();
        let front = self.min_z - 3;
        let back = self.min_z - 5;
        let g = self.ground;
        for x in cx - 2..=cx + 2 {
            for z in back..=front {
                for y in g..=self.tower_top {
                    let corner = (x == cx - 2 || x == cx + 2) && (z == back || z == front);
                    let window = (y - g) % 6 == 3
                        && ((x == cx && z == back)
                            || (z == back + 1 && (x == cx - 2 || x == cx + 2)));
                    let kind = if corner {
                        BlockType::SpruceLog
                    } else if window {
                        BlockType::GlassPane
                    } else if (y - g) % 10 == 0 {
                        BlockType::SprucePlanks
                    } else {
                        BlockType::StoneBricks
                    };
                    canvas.put(x, y, z, kind);
                }
            }
        }
        for layer in 0..=2 {
            let y = self.tower_top + 1 + layer;
            let (x0, x1) = (cx - 3 + layer, cx + 3 - layer);
            let (z0, z1) = (back - 1 + layer, front + 1 - layer);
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
                        BlockType::SpruceStairs,
                        &[("facing", facing.name()), ("half", "bottom")],
                    );
                }
            }
        }
    }

    fn lamps(&self, canvas: &mut Canvas) {
        let (cx, cz) = self.center();
        let g = self.ground;
        for (index, distance) in (12..RADIUS - 1).step_by(6).enumerate() {
            let side = if index % 2 == 0 { 3 } else { -3 };
            for (x, z) in [
                (cx + side, cz - distance),
                (cx - side, cz + distance),
                (cx - distance, cz - side),
                (cx + distance, cz + side),
            ] {
                if ground_is_open(canvas, x, z, g, 4) {
                    canvas.fill((x, g + 1, z), (x, g + 3, z), BlockType::OakFence);
                    canvas.put_with(x, g + 4, z, BlockType::Lantern, &[("hanging", "false")]);
                }
            }
        }
    }

    fn trees(&self, canvas: &mut Canvas) {
        let (cx, cz) = self.center();
        for ((dx, dz), kind) in TREES {
            nature::tree(canvas, cx + dx, cz + dz, self.ground, kind);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> Village {
        Village {
            min_x: -4,
            max_x: 4,
            min_z: -4,
            max_z: 4,
            ground: 65,
            tower_top: 101,
        }
    }

    fn drawn() -> Canvas {
        let mut canvas = Canvas::default();
        village().draw(&mut canvas);
        canvas
    }

    #[test]
    fn the_village_leaves_the_pool_and_its_ring_to_the_arena() {
        let canvas = drawn();
        for x in -5..=5 {
            for z in -5..=5 {
                for y in 60..=70 {
                    assert!(canvas.is_free(x, y, z), "({x},{y},{z})");
                }
            }
        }
    }

    #[test]
    fn the_waiting_room_is_inside_the_closed_town_hall() {
        let canvas = drawn();
        let (spot, rotation) = village().waiting_room();
        let (x, z) = (spot.x.floor() as i32, spot.z.floor() as i32);
        assert_eq!(canvas.kind_at(x, 65, z), Some(BlockType::PolishedAndesite));
        assert!(canvas.is_free(x, 66, z) && canvas.is_free(x, 67, z));
        assert_eq!(rotation.yaw, 180.0);
        let frame = village().hall();
        for u in 0..HALL_WIDTH {
            for v in [0, HALL_DEPTH - 1] {
                let (wx, wz) = frame.at(u, v);
                assert!(!canvas.is_free(wx, 66, wz), "hole at ({wx},{wz})");
                assert!(!canvas.is_free(wx, 67, wz), "hole at ({wx},{wz})");
            }
        }
    }

    #[test]
    fn the_stands_spot_is_on_the_top_walkway_facing_the_pool() {
        let canvas = drawn();
        let (spot, rotation) = village().stands();
        assert_eq!((spot.x, spot.y, spot.z), (15.5, 70.0, 0.5));
        assert_eq!(canvas.kind_at(15, 69, 0), Some(BlockType::SprucePlanks));
        assert!(canvas.is_free(15, 70, 0) && canvas.is_free(15, 71, 0));
        assert_eq!(rotation.yaw, 90.0);
    }

    #[test]
    fn the_tower_stands_behind_the_diving_platforms() {
        let canvas = drawn();
        assert_eq!(canvas.kind_at(0, 80, -7), Some(BlockType::StoneBricks));
        assert!(canvas.is_free(0, 80, -6));
        assert!(!canvas.is_free(0, 104, -8));
        assert!(!canvas.is_free(-3, 102, -8));
    }

    #[test]
    fn a_hedge_closes_the_village() {
        let canvas = drawn();
        for offset in -RADIUS..=RADIUS {
            assert_eq!(
                canvas.kind_at(offset, 66, -RADIUS),
                Some(BlockType::OakLeaves)
            );
            assert_eq!(
                canvas.kind_at(RADIUS, 68, offset),
                Some(BlockType::OakLeaves)
            );
        }
    }

    #[test]
    fn every_house_keeps_its_door() {
        let canvas = drawn();
        let doors = (-RADIUS..=RADIUS)
            .flat_map(|x| (-RADIUS..=RADIUS).map(move |z| (x, z)))
            .filter(|(x, z)| canvas.kind_at(*x, 66, *z) == Some(BlockType::OakDoor))
            .count();
        assert_eq!(doors, HOUSES.len());
    }
}
