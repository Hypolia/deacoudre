use std::cmp::Reverse;

use crate::{Cell, Column, Multiplier, Pool, Standing};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scoring {
    pub base: u32,
    pub per_neighbour: u32,
    pub thimble_bonus: u32,
    pub miss_base: u32,
    pub count_diagonals: bool,
    pub score_floor: Option<i32>,
}

impl Default for Scoring {
    fn default() -> Self {
        Self {
            base: 10,
            per_neighbour: 5,
            thimble_bonus: 20,
            miss_base: 15,
            count_diagonals: false,
            score_floor: Some(0),
        }
    }
}

const ORTHOGONAL: [(i32, i32); 4] = [(0, -1), (0, 1), (1, 0), (-1, 0)];
const DIAGONAL: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

fn count_solid(
    pool: &Pool,
    cell_of: &impl Fn(Column) -> Option<Cell>,
    column: Column,
    offsets: &[(i32, i32)],
) -> u8 {
    let solid = offsets
        .iter()
        .filter(|(dx, dz)| {
            let neighbour = Column {
                x: column.x.saturating_add(*dx),
                z: column.z.saturating_add(*dz),
            };
            !pool.contains(neighbour) || matches!(cell_of(neighbour), Some(Cell::Plugged(_)))
        })
        .count();
    u8::try_from(solid).unwrap_or(u8::MAX)
}

pub(crate) fn orthogonal_solid(
    pool: &Pool,
    cell_of: &impl Fn(Column) -> Option<Cell>,
    column: Column,
) -> u8 {
    count_solid(pool, cell_of, column, &ORTHOGONAL)
}

/// Voisines solides de `column` : case bouchée ou bord (hors du bassin).
/// N, S, E, O ; plus les diagonales si `count_diagonals`.
pub fn neighbours(
    pool: &Pool,
    cell_of: impl Fn(Column) -> Option<Cell>,
    column: Column,
    count_diagonals: bool,
) -> u8 {
    let orthogonal = orthogonal_solid(pool, &cell_of, column);
    if count_diagonals {
        orthogonal + count_solid(pool, &cell_of, column, &DIAGONAL)
    } else {
        orthogonal
    }
}

fn scaled(raw: u32, multiplier: Multiplier) -> i32 {
    let value = (u64::from(raw) * u64::from(multiplier.hundredths()) + 50) / 100;
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Points d'une réussite. Dé à coudre quand les 4 voisines orthogonales sont solides.
pub fn success_points(
    scoring: &Scoring,
    neighbours: u8,
    thimble: bool,
    multiplier: Multiplier,
) -> i32 {
    let bonus = if thimble { scoring.thimble_bonus } else { 0 };
    let raw = scoring
        .base
        .saturating_add(scoring.per_neighbour.saturating_mul(u32::from(neighbours)))
        .saturating_add(bonus);
    scaled(raw, multiplier)
}

/// Points d'un raté ou d'un refus (négatifs).
pub fn miss_points(scoring: &Scoring, multiplier: Multiplier) -> i32 {
    -scaled(scoring.miss_base, multiplier)
}

/// Trie par score, dés à coudre, réussites, moins de ratés.
/// Renvoie les classements dans l'ordre avec leur place (1 = premier, ex æquo partagent la place).
pub fn rank(standings: &[Standing]) -> Vec<(u32, Standing)> {
    let key = |s: &Standing| {
        (
            Reverse(s.score),
            Reverse(s.thimbles),
            Reverse(s.successes),
            s.misses,
        )
    };
    let mut sorted: Vec<&Standing> = standings.iter().collect();
    sorted.sort_by_key(|s| key(s));
    let mut ranked: Vec<(u32, Standing)> = Vec::with_capacity(sorted.len());
    for (index, standing) in sorted.iter().enumerate() {
        let place = match index.checked_sub(1).map(|prev| sorted[prev]) {
            Some(previous) if key(previous) == key(standing) => ranked[index - 1].0,
            _ => u32::try_from(index + 1).unwrap_or(u32::MAX),
        };
        ranked.push((place, (*standing).clone()));
    }
    ranked
}

#[cfg(test)]
mod tests;
