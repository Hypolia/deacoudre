use std::collections::BTreeMap;

use uuid::Uuid;

use super::*;
use crate::{Column, PlayerColor, PlayerId};

fn mult(hundredths: u16) -> Multiplier {
    Multiplier::from_hundredths(hundredths).unwrap()
}

fn col(x: i32, z: i32) -> Column {
    Column { x, z }
}

fn pid(n: u128) -> PlayerId {
    PlayerId(Uuid::from_u128(n))
}

#[test]
fn spec_dac_1_scoring_table() {
    let s = Scoring::default();
    assert_eq!(success_points(&s, 0, false, mult(100)), 10);
    assert_eq!(success_points(&s, 1, false, mult(150)), 23);
    assert_eq!(success_points(&s, 2, false, mult(200)), 40);
    assert_eq!(success_points(&s, 3, false, mult(100)), 25);
    assert_eq!(success_points(&s, 4, true, mult(200)), 100);
    assert_eq!(miss_points(&s, mult(100)), -15);
    assert_eq!(miss_points(&s, mult(200)), -30);
    assert_eq!(miss_points(&s, Multiplier::ONE), -15);
}

#[test]
fn spec_dac_1_rounding_is_half_up_on_absolute_value() {
    let s = Scoring::default();
    assert_eq!(miss_points(&s, mult(150)), -23);
    assert_eq!(success_points(&s, 1, false, mult(150)), 23);
}

#[test]
fn spec_dac_2_floor_is_applied_in_scoring_inputs() {
    let s = Scoring::default();
    let miss = miss_points(&s, mult(200));
    assert_eq!(10 + miss, -20);
    assert_eq!(s.score_floor.map(|f| (10 + miss).max(f)), Some(0));
}

fn pool_cells(pool: &Pool, plugged: &[Column]) -> impl Fn(Column) -> Option<Cell> + use<> {
    let map: BTreeMap<Column, Cell> = pool
        .columns()
        .map(|c| {
            let cell = if plugged.contains(&c) {
                Cell::Plugged(pid(1))
            } else {
                Cell::Water
            };
            (c, cell)
        })
        .collect();
    move |c| map.get(&c).copied()
}

#[test]
fn spec_dac_3_neighbours() {
    let pool = Pool::rectangle(col(0, 0), col(4, 4), 60).unwrap();
    let none = pool_cells(&pool, &[]);
    assert_eq!(neighbours(&pool, &none, col(2, 2), false), 0);
    assert_eq!(neighbours(&pool, &none, col(0, 2), false), 1);
    assert_eq!(neighbours(&pool, &none, col(0, 0), false), 2);

    let around = [col(1, 2), col(3, 2), col(2, 1), col(2, 3)];
    let surrounded = pool_cells(&pool, &around);
    assert_eq!(neighbours(&pool, &surrounded, col(2, 2), false), 4);

    let mixed = pool_cells(&pool, &[col(1, 0)]);
    assert_eq!(neighbours(&pool, &mixed, col(0, 0), false), 3);
    assert_eq!(neighbours(&pool, &mixed, col(2, 0), false), 2);

    let diagonal = pool_cells(&pool, &[col(1, 1), col(3, 3)]);
    assert_eq!(neighbours(&pool, &diagonal, col(2, 2), false), 0);
    assert_eq!(neighbours(&pool, &diagonal, col(2, 2), true), 2);
    assert_eq!(neighbours(&pool, &none, col(0, 0), true), 5);
}

#[test]
fn spec_dac_3_l_shaped_pool() {
    let columns = [col(0, 0), col(1, 0), col(0, 1)];
    let pool = Pool::new(columns, 60).unwrap();
    let cells = pool_cells(&pool, &[]);
    assert_eq!(neighbours(&pool, &cells, col(0, 0), false), 2);
    assert_eq!(neighbours(&pool, &cells, col(1, 0), false), 3);
    assert_eq!(neighbours(&pool, &cells, col(0, 1), false), 3);
    assert_eq!(neighbours(&pool, &cells, col(0, 0), true), 6);
}

fn standing(n: u128, score: i32, thimbles: u32, successes: u32, misses: u32) -> Standing {
    Standing {
        player: pid(n),
        name: format!("p{n}"),
        score,
        thimbles,
        successes,
        misses,
        refusals: 0,
        abandoned: false,
        best_jump: 0,
        tier_sum: 0,
        jumps: 0,
        color: PlayerColor::White,
    }
}

fn places(standings: &[Standing]) -> Vec<(u128, u32)> {
    rank(standings)
        .iter()
        .map(|(place, s)| (s.player.0.as_u128(), *place))
        .collect()
}

#[test]
fn spec_dac_13_each_criterion_alone() {
    assert_eq!(
        places(&[standing(1, 10, 0, 0, 0), standing(2, 20, 0, 0, 0)]),
        vec![(2, 1), (1, 2)]
    );
    assert_eq!(
        places(&[standing(1, 10, 0, 5, 5), standing(2, 10, 1, 0, 9)]),
        vec![(2, 1), (1, 2)]
    );
    assert_eq!(
        places(&[standing(1, 10, 1, 1, 0), standing(2, 10, 1, 2, 9)]),
        vec![(2, 1), (1, 2)]
    );
    assert_eq!(
        places(&[standing(1, 10, 1, 2, 3), standing(2, 10, 1, 2, 1)]),
        vec![(2, 1), (1, 2)]
    );
}

#[test]
fn spec_dac_13_full_tie_keeps_input_order_and_skips_places() {
    let ranked = places(&[
        standing(1, 5, 0, 0, 0),
        standing(2, 9, 0, 0, 0),
        standing(3, 9, 0, 0, 0),
    ]);
    assert_eq!(ranked, vec![(2, 1), (3, 1), (1, 3)]);
}
