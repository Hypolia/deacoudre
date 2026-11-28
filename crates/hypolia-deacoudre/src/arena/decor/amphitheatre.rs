use std::f64::consts::{FRAC_PI_4, TAU};

use rspigot_plugin::{BlockType, Position, Rotation};

use super::nature::{self, Tree};
use super::{Canvas, Facing, noise, tower};

const STRETCH: f64 = 1.15;
const ARENA: f64 = 13.0;
const PODIUM_HEIGHT: i32 = 3;
const LOWER_ROWS: i32 = 6;
const WALKWAY_ROWS: i32 = 2;
const UPPER_ROWS: i32 = 8;
const ROWS: i32 = LOWER_ROWS + WALKWAY_ROWS + UPPER_ROWS;
const CORRIDOR: f64 = 2.0;
const FACADE: f64 = 1.4;
const STOREY: i32 = 6;
const STOREYS: i32 = 3;
const ATTIC: i32 = 5;
const BAY: f64 = 4.0;
const PILLAR: f64 = 1.2;
const AISLES: f64 = 16.0;
const APRON: f64 = 6.0;
const LAWN: f64 = 4.0;
const BOX_HALF: i32 = 4;
const BOX_DEPTH: i32 = 7;
const BOX_HEIGHT: i32 = 6;
const RUIN_FROM: f64 = -2.9;
const RUIN_TO: f64 = -2.1;
const BRAZIER_EVERY: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Zone {
    Arena,
    Podium,
    Seat(i32),
    Corridor,
    Facade,
    Apron,
    Lawn,
    Edge,
    Outside,
}

const fn cavea_out() -> f64 {
    ARENA + 1.0 + ROWS as f64
}

const fn facade_in() -> f64 {
    cavea_out() + CORRIDOR
}

const fn outer() -> f64 {
    facade_in() + FACADE
}

fn zone(radius: f64) -> Zone {
    if radius < ARENA {
        Zone::Arena
    } else if radius < ARENA + 1.0 {
        Zone::Podium
    } else if radius < cavea_out() {
        Zone::Seat((radius - ARENA - 1.0).floor() as i32)
    } else if radius < facade_in() {
        Zone::Corridor
    } else if radius < outer() {
        Zone::Facade
    } else if radius < outer() + APRON {
        Zone::Apron
    } else if radius < outer() + APRON + LAWN {
        Zone::Lawn
    } else if radius < outer() + APRON + LAWN + 1.0 {
        Zone::Edge
    } else {
        Zone::Outside
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amphitheatre {
    pub min_x: i32,
    pub max_x: i32,
    pub min_z: i32,
    pub max_z: i32,
    pub ground: i32,
    pub tower_top: i32,
}

impl Amphitheatre {
    const fn center(&self) -> (i32, i32) {
        (
            self.min_x + (self.max_x - self.min_x) / 2,
            self.min_z + (self.max_z - self.min_z) / 2,
        )
    }

    const fn in_ring_box(&self, x: i32, z: i32) -> bool {
        x >= self.min_x - 1 && x <= self.max_x + 1 && z >= self.min_z - 1 && z <= self.max_z + 1
    }

    fn scaled(&self, x: i32, z: i32) -> (f64, f64) {
        let (cx, cz) = self.center();
        (f64::from(x - cx) / STRETCH, f64::from(z - cz))
    }

    fn radius(&self, x: i32, z: i32) -> f64 {
        let (dx, dz) = self.scaled(x, z);
        dx.hypot(dz)
    }

    fn angle(&self, x: i32, z: i32) -> f64 {
        let (dx, dz) = self.scaled(x, z);
        dz.atan2(dx)
    }

    fn outward(&self, x: i32, z: i32) -> Facing {
        let (dx, dz) = self.scaled(x, z);
        if dx.abs() > dz.abs() {
            if dx > 0.0 { Facing::East } else { Facing::West }
        } else if dz > 0.0 {
            Facing::South
        } else {
            Facing::North
        }
    }

    const fn seat_height(&self, row: i32) -> i32 {
        let base = self.ground + PODIUM_HEIGHT + 1;
        if row < LOWER_ROWS {
            base + row
        } else if row < LOWER_ROWS + WALKWAY_ROWS {
            base + LOWER_ROWS
        } else {
            base + LOWER_ROWS + row - LOWER_ROWS - WALKWAY_ROWS + 1
        }
    }

    const fn is_walkway(row: i32) -> bool {
        row >= LOWER_ROWS && row < LOWER_ROWS + WALKWAY_ROWS
    }

    const fn box_front(&self) -> i32 {
        self.center().1 + ARENA as i32 + 1
    }

    fn extent(&self) -> i32 {
        ((outer() + APRON + LAWN + 2.0) * STRETCH).ceil() as i32
    }

    fn columns(&self) -> impl Iterator<Item = (i32, i32)> {
        let (cx, cz) = self.center();
        let reach = self.extent();
        (cx - reach..=cx + reach).flat_map(move |x| (cz - reach..=cz + reach).map(move |z| (x, z)))
    }

    pub fn waiting_room(&self) -> (Position, Rotation) {
        let (cx, _) = self.center();
        (
            Position {
                x: f64::from(cx) + 0.5,
                y: f64::from(self.ground + PODIUM_HEIGHT + 2),
                z: f64::from(self.box_front() + 2) + 0.5,
            },
            Rotation {
                yaw: 180.0,
                pitch: 0.0,
            },
        )
    }

    pub fn stands(&self) -> (Position, Rotation) {
        let (cx, cz) = self.center();
        let walkway = LOWER_ROWS + WALKWAY_ROWS - 1;
        let x = (cx..cx + self.extent())
            .find(|x| zone(self.radius(*x, cz)) == Zone::Seat(walkway))
            .unwrap_or(cx);
        (
            Position {
                x: f64::from(x) + 0.5,
                y: f64::from(self.seat_height(walkway) + 1),
                z: f64::from(cz) + 0.5,
            },
            Rotation {
                yaw: 90.0,
                pitch: 25.0,
            },
        )
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        for (x, z) in self.columns() {
            if self.in_ring_box(x, z) {
                continue;
            }
            match zone(self.radius(x, z)) {
                Zone::Arena => self.arena_floor(canvas, x, z),
                Zone::Podium => self.podium(canvas, x, z),
                Zone::Seat(row) => self.seat(canvas, x, z, row),
                Zone::Corridor => self.corridor(canvas, x, z),
                Zone::Facade => self.facade(canvas, x, z),
                Zone::Apron => {
                    self.apron(canvas, x, z);
                    self.hanging(canvas, x, z);
                }
                Zone::Lawn => Self::lawn(canvas, x, z, self.ground),
                Zone::Edge => {
                    Self::lawn(canvas, x, z, self.ground);
                    canvas.fill(
                        (x, self.ground + 1, z),
                        (x, self.ground + 4, z),
                        BlockType::Barrier,
                    );
                }
                Zone::Outside => {}
            }
        }
        self.imperial_box(canvas);
        self.tower(canvas);
        self.trees(canvas);
    }

    fn weathered(x: i32, y: i32, z: i32) -> BlockType {
        match noise(x + y * 7, z - y * 3, 41) % 20 {
            0 | 1 => BlockType::MossyStoneBricks,
            2 | 3 => BlockType::CrackedStoneBricks,
            _ => BlockType::StoneBricks,
        }
    }

    fn arena_floor(&self, canvas: &mut Canvas, x: i32, z: i32) {
        let radius = self.radius(x, z);
        let sector = (self.angle(x, z) / TAU * AISLES).floor() as i32;
        let kind = if (7.2..8.0).contains(&radius) || (11.2..12.0).contains(&radius) {
            BlockType::RedTerracotta
        } else if (8.0..11.2).contains(&radius) {
            if sector.rem_euclid(2) == 0 {
                BlockType::SmoothSandstone
            } else {
                BlockType::CutSandstone
            }
        } else if radius >= 12.0 {
            BlockType::ChiseledSandstone
        } else {
            match noise(x, z, 43) % 6 {
                0 => BlockType::Sandstone,
                _ => BlockType::SmoothSandstone,
            }
        };
        canvas.put(x, self.ground, z, kind);
        canvas.put(x, self.ground - 1, z, BlockType::Sandstone);
    }

    fn podium(&self, canvas: &mut Canvas, x: i32, z: i32) {
        let g = self.ground;
        for y in g..g + PODIUM_HEIGHT {
            canvas.put(x, y, z, BlockType::PolishedAndesite);
        }
        let along = (self.angle(x, z) * ARENA).rem_euclid(BRAZIER_EVERY);
        if along < 1.0 {
            canvas.put(x, g + PODIUM_HEIGHT, z, BlockType::ChiseledStoneBricks);
            canvas.put(x, g + PODIUM_HEIGHT + 1, z, BlockType::PolishedAndesite);
            canvas.put_with(
                x,
                g + PODIUM_HEIGHT + 2,
                z,
                BlockType::Campfire,
                &[("lit", "true"), ("signal_fire", "false")],
            );
        } else {
            canvas.put(x, g + PODIUM_HEIGHT, z, BlockType::SmoothStone);
            canvas.put(x, g + PODIUM_HEIGHT + 1, z, BlockType::IronBars);
        }
    }

    fn in_aisle(&self, x: i32, z: i32) -> bool {
        let radius = self.radius(x, z);
        let turn = self.angle(x, z) / TAU * AISLES;
        (turn - turn.round()).abs() * TAU * radius / AISLES < 0.8
    }

    fn seat(&self, canvas: &mut Canvas, x: i32, z: i32, row: i32) {
        let height = self.seat_height(row);
        let last = row == ROWS - 1;
        let bottom = if last {
            self.ground
        } else {
            self.ground + PODIUM_HEIGHT
        };
        for y in bottom..height {
            canvas.put(x, y, z, Self::weathered(x, y, z));
        }
        if Self::is_walkway(row) {
            canvas.put(x, height, z, BlockType::PolishedAndesite);
            let odd_aisle = (self.angle(x, z) / TAU * AISLES).round() as i32 % 2 != 0;
            if row == LOWER_ROWS + WALKWAY_ROWS - 1 && self.in_aisle(x, z) && odd_aisle {
                canvas.put_with(
                    x,
                    height + 1,
                    z,
                    BlockType::Lantern,
                    &[("hanging", "false")],
                );
            }
        } else if self.in_aisle(x, z) {
            canvas.put(x, height, z, BlockType::SmoothStone);
        } else {
            canvas.put_with(
                x,
                height,
                z,
                BlockType::StoneBrickStairs,
                &[("facing", self.outward(x, z).name()), ("half", "bottom")],
            );
        }
    }

    fn facade_top(&self, x: i32, z: i32) -> i32 {
        let full = self.ground + STOREYS * STOREY + ATTIC;
        let angle = self.angle(x, z);
        if (RUIN_FROM..=RUIN_TO).contains(&angle) {
            let depth = ((angle - RUIN_FROM).min(RUIN_TO - angle) * 20.0) as i32;
            full - depth.clamp(2, 12) - (noise(x, z, 47) % 3) as i32
        } else {
            full
        }
    }

    fn corridor(&self, canvas: &mut Canvas, x: i32, z: i32) {
        let top = self.facade_top(x, z);
        for storey in 0..=STOREYS {
            let y = self.ground + storey * STOREY;
            if y <= top {
                canvas.put(x, y, z, BlockType::PolishedAndesite);
            }
        }
    }

    fn facade(&self, canvas: &mut Canvas, x: i32, z: i32) {
        let g = self.ground;
        let top = self.facade_top(x, z);
        let along = self.angle(x, z) * outer();
        let bay = along.div_euclid(BAY) as i32;
        let local = along.rem_euclid(BAY);
        let pillar = local < PILLAR;
        let centre = (2.0..3.0).contains(&local);
        let arcades = g + STOREYS * STOREY;
        for y in g..=top {
            let offset = (y - g) % STOREY;
            let kind = if y >= arcades {
                let window = y - arcades == 2 && centre && bay % 2 == 0;
                if window {
                    continue;
                }
                Self::weathered(x, y, z)
            } else if offset == 0 {
                BlockType::PolishedAndesite
            } else if pillar {
                if offset == 4 {
                    BlockType::ChiseledStoneBricks
                } else {
                    BlockType::Andesite
                }
            } else if offset <= 3 || (offset == 4 && centre) {
                continue;
            } else {
                Self::weathered(x, y, z)
            };
            canvas.put(x, y, z, kind);
        }
        if top == g + STOREYS * STOREY + ATTIC {
            canvas.put_with(
                x,
                top + 1,
                z,
                BlockType::SmoothStoneSlab,
                &[("type", "bottom")],
            );
            self.flag(canvas, x, z, top);
        }
    }

    fn bay_of(&self, x: i32, z: i32) -> (i32, bool) {
        let along = self.angle(x, z) * outer();
        (along.div_euclid(BAY) as i32, along.rem_euclid(BAY) < PILLAR)
    }

    fn hanging(&self, canvas: &mut Canvas, x: i32, z: i32) {
        if self.radius(x, z) >= outer() + 1.0 {
            return;
        }
        let (bay, pillar) = self.bay_of(x, z);
        if !pillar
            || bay.rem_euclid(3) != 0
            || self.facade_top(x, z) < self.ground + STOREYS * STOREY
        {
            return;
        }
        let top = self.ground + STOREYS * STOREY + 1;
        for y in top - 7..=top {
            let kind = if y == top - 7 {
                BlockType::YellowWool
            } else {
                BlockType::RedWool
            };
            canvas.put(x, y, z, kind);
        }
    }

    fn flag(&self, canvas: &mut Canvas, x: i32, z: i32, top: i32) {
        let (bay, pillar) = self.bay_of(x, z);
        if !pillar || bay.rem_euclid(3) != 1 {
            return;
        }
        canvas.fill((x, top + 2, z), (x, top + 4, z), BlockType::OakFence);
        let rotation = match self.outward(x, z) {
            Facing::South => "0",
            Facing::West => "4",
            Facing::North => "8",
            Facing::East => "12",
        };
        canvas.put_with(
            x,
            top + 5,
            z,
            BlockType::RedBanner,
            &[("rotation", rotation)],
        );
    }

    fn apron(&self, canvas: &mut Canvas, x: i32, z: i32) {
        let kind = match noise(x, z, 53) % 5 {
            0 => BlockType::Andesite,
            1 => BlockType::PolishedAndesite,
            _ => BlockType::StoneBricks,
        };
        canvas.put(x, self.ground, z, kind);
        canvas.put(x, self.ground - 1, z, BlockType::Dirt);
    }

    fn lawn(canvas: &mut Canvas, x: i32, z: i32, ground: i32) {
        canvas.put(x, ground, z, BlockType::GrassBlock);
        canvas.put(x, ground - 1, z, BlockType::Dirt);
    }

    fn imperial_box(&self, canvas: &mut Canvas) {
        let (cx, _) = self.center();
        let floor = self.ground + PODIUM_HEIGHT + 1;
        let roof = floor + BOX_HEIGHT;
        let front = self.box_front();
        let back = front + BOX_DEPTH - 1;
        for x in cx - BOX_HALF..=cx + BOX_HALF {
            for z in front..=back {
                for y in floor..=roof {
                    canvas.clear(x, y, z);
                }
                canvas.put(x, floor, z, BlockType::PolishedAndesite);
                let side = x == cx - BOX_HALF || x == cx + BOX_HALF;
                let edge = side || z == front || z == back;
                let trim = if edge && (x + z) % 2 == 0 {
                    BlockType::YellowWool
                } else {
                    BlockType::RedWool
                };
                canvas.put(x, roof, z, trim);
                let column = side && (z == front || z == back);
                if column {
                    for y in floor + 1..roof {
                        let kind = if y == roof - 1 {
                            BlockType::ChiseledStoneBricks
                        } else {
                            BlockType::PolishedAndesite
                        };
                        canvas.put(x, y, z, kind);
                    }
                } else if z == front {
                    canvas.put(x, floor + 1, z, BlockType::IronBars);
                }
            }
        }
        let y = floor + 1;
        for z in [front + 3, front + 5] {
            for x in cx - BOX_HALF + 1..cx + BOX_HALF {
                if x != cx {
                    canvas.put_with(
                        x,
                        y,
                        z,
                        BlockType::StoneBrickStairs,
                        &[("facing", "south"), ("half", "bottom")],
                    );
                }
            }
        }
        for z in front + 3..back {
            canvas.put(cx, y, z, BlockType::RedCarpet);
        }
        for (x, z) in [
            (cx - BOX_HALF + 1, front + 1),
            (cx + BOX_HALF - 1, front + 1),
            (cx - BOX_HALF + 1, back - 1),
            (cx + BOX_HALF - 1, back - 1),
        ] {
            canvas.put_with(x, y, z, BlockType::Lantern, &[("hanging", "false")]);
        }
    }

    fn tower(&self, canvas: &mut Canvas) {
        let (cx, _) = self.center();
        tower::tower(
            canvas,
            tower::Footprint {
                center_x: cx,
                front: self.min_z - 3,
                back: self.min_z - 5,
                ground: self.ground,
                top: self.tower_top,
            },
            tower::ROMAN,
        );
    }

    fn trees(&self, canvas: &mut Canvas) {
        let (cx, cz) = self.center();
        let radius = outer() + APRON + LAWN / 2.0;
        for index in 0..8 {
            let angle = FRAC_PI_4 * (f64::from(index) + 0.5);
            let x = cx + (radius * STRETCH * angle.cos()).round() as i32;
            let z = cz + (radius * angle.sin()).round() as i32;
            let kind = if index % 2 == 0 {
                Tree::Oak
            } else {
                Tree::Birch
            };
            nature::tree(canvas, x, z, self.ground, kind);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amphitheatre() -> Amphitheatre {
        Amphitheatre {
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
        amphitheatre().draw(&mut canvas);
        canvas
    }

    #[test]
    fn the_pool_and_its_ring_are_left_to_the_arena() {
        let canvas = drawn();
        for x in -5..=5 {
            for z in -5..=5 {
                for y in 60..=75 {
                    assert!(canvas.is_free(x, y, z), "({x},{y},{z})");
                }
            }
        }
    }

    #[test]
    fn seats_climb_from_the_podium_to_the_attic() {
        let theatre = amphitheatre();
        assert_eq!(theatre.seat_height(0), 69);
        assert_eq!(theatre.seat_height(LOWER_ROWS), 75);
        assert_eq!(theatre.seat_height(LOWER_ROWS + 1), 75);
        assert_eq!(theatre.seat_height(ROWS - 1), 83);
        let canvas = drawn();
        assert_eq!(
            canvas.kind_at(3, 69, -14),
            Some(BlockType::StoneBrickStairs)
        );
        assert_eq!(canvas.kind_at(0, 69, -14), Some(BlockType::SmoothStone));
    }

    #[test]
    fn a_rail_keeps_spectators_out_of_the_arena() {
        let canvas = drawn();
        assert_eq!(canvas.kind_at(0, 69, -13), Some(BlockType::IronBars));
        assert_eq!(canvas.kind_at(0, 68, -13), Some(BlockType::SmoothStone));
    }

    #[test]
    fn the_stands_spot_is_on_the_east_walkway() {
        let canvas = drawn();
        let (spot, rotation) = amphitheatre().stands();
        let (x, y, z) = (spot.x.floor() as i32, spot.y as i32, spot.z.floor() as i32);
        assert_eq!(
            canvas.kind_at(x, y - 1, z),
            Some(BlockType::PolishedAndesite)
        );
        assert!(canvas.is_free(x, y, z) && canvas.is_free(x, y + 1, z));
        assert_eq!(y, 76);
        assert_eq!(rotation.yaw, 90.0);
    }

    #[test]
    fn the_waiting_room_is_an_open_tribune_under_a_canopy() {
        let canvas = drawn();
        let (spot, rotation) = amphitheatre().waiting_room();
        let (x, y, z) = (spot.x.floor() as i32, spot.y as i32, spot.z.floor() as i32);
        assert_eq!(
            canvas.kind_at(x, y - 1, z),
            Some(BlockType::PolishedAndesite)
        );
        assert!(canvas.is_free(x, y, z) && canvas.is_free(x, y + 1, z));
        assert_eq!(canvas.kind_at(x, y + 5, z), Some(BlockType::RedWool));
        assert_eq!(rotation.yaw, 180.0);
        let front = amphitheatre().box_front();
        assert_eq!(canvas.kind_at(0, y, front), Some(BlockType::IronBars));
        assert!(canvas.is_free(BOX_HALF, y, front + 3));
        assert!(canvas.is_free(-BOX_HALF, y + 1, front + 3));
    }

    #[test]
    fn braziers_burn_along_the_podium() {
        let canvas = drawn();
        let fires = (-20..=20)
            .flat_map(|x| (-20..=20).map(move |z| (x, z)))
            .filter(|(x, z)| canvas.kind_at(*x, 70, *z) == Some(BlockType::Campfire))
            .count();
        assert!(fires >= 8, "{fires} braziers");
    }

    #[test]
    fn the_cavea_has_no_hollow_under_its_seats() {
        let canvas = drawn();
        for y in 68..75 {
            assert!(!canvas.is_free(-5, y, 14 + (y - 68)), "hole at y {y}");
        }
    }

    #[test]
    fn the_facade_opens_arcades_between_pillars() {
        let canvas = drawn();
        let (open, closed) = (0..360)
            .map(|degree| f64::from(degree).to_radians())
            .map(|angle| {
                let radius = facade_in() + 0.5;
                let x = (radius * STRETCH * angle.cos()).round() as i32;
                let z = (radius * angle.sin()).round() as i32;
                canvas.is_free(x, 67, z)
            })
            .fold((0, 0), |(open, closed), free| {
                if free {
                    (open + 1, closed)
                } else {
                    (open, closed + 1)
                }
            });
        assert!(open > 100 && closed > 50, "open {open}, closed {closed}");
    }

    #[test]
    fn one_side_of_the_facade_has_fallen() {
        let theatre = amphitheatre();
        let full = 65 + STOREYS * STOREY + ATTIC;
        let east = theatre.facade_top(38, 0);
        assert_eq!(east, full);
        let angle: f64 = -2.5;
        let radius = facade_in() + 0.5;
        let x = (radius * STRETCH * angle.cos()).round() as i32;
        let z = (radius * angle.sin()).round() as i32;
        assert!(theatre.facade_top(x, z) < full);
    }

    #[test]
    fn an_invisible_wall_keeps_players_on_the_ground() {
        let canvas = drawn();
        let edge = outer() + APRON + LAWN + 0.5;
        let z = edge.round() as i32;
        assert_eq!(canvas.kind_at(0, 66, z), Some(BlockType::Barrier));
    }
}
