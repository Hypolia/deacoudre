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

/// Voisines solides de `column` : case bouchée ou bord (hors du bassin).
/// N, S, E, O ; plus les diagonales si `count_diagonals`.
pub fn neighbours(
    pool: &Pool,
    cell_of: impl Fn(Column) -> Option<Cell>,
    column: Column,
    count_diagonals: bool,
) -> u8 {
    todo!()
}

/// Points d'une réussite. Dé à coudre quand les 4 voisines orthogonales sont solides.
pub fn success_points(
    scoring: &Scoring,
    neighbours: u8,
    thimble: bool,
    multiplier: Multiplier,
) -> i32 {
    todo!()
}

/// Points d'un raté ou d'un refus (négatifs).
pub fn miss_points(scoring: &Scoring, multiplier: Multiplier) -> i32 {
    todo!()
}

/// Trie par score, dés à coudre, réussites, moins de ratés.
/// Renvoie les classements dans l'ordre avec leur place (1 = premier, ex æquo partagent la place).
pub fn rank(standings: &[Standing]) -> Vec<(u32, Standing)> {
    todo!()
}
