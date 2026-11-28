use crate::{Cell, Column, Effect, PlayerId, Pool, Scoring, TierIndex, Tiers};

/// Durées en ticks (20 par seconde).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timings {
    pub countdown: u32,
    pub announce: u32,
    pub prepare: u32,
    pub fall_max: u32,
    pub results: u32,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            countdown: 15 * 20,
            announce: 3 * 20,
            prepare: 10 * 20,
            fall_max: 10 * 20,
            results: 10 * 20,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub min_players: usize,
    pub max_players: usize,
    pub rounds: u32,
    pub scoring: Scoring,
    pub timings: Timings,
    pub tiers: Tiers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhaseKind {
    Waiting,
    Countdown,
    Playing,
    Ended,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Join {
        player: PlayerId,
        name: String,
    },
    Leave(PlayerId),
    Tick,
    ForceStart,
    Stop,
    TierUp(PlayerId),
    LeftPlatform(PlayerId),
    /// Pieds passés sous `y_water + 1`. `None` = hors du bassin.
    Impact {
        player: PlayerId,
        column: Option<Column>,
    },
    FallDamage(PlayerId),
}

#[derive(Debug, Clone)]
pub struct Game {
    rules: Rules,
    pool: Pool,
}

impl Game {
    pub fn new(rules: Rules, pool: Pool, seed: u64) -> Self {
        todo!()
    }

    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        todo!()
    }

    pub fn phase(&self) -> PhaseKind {
        todo!()
    }

    pub fn jumper(&self) -> Option<(PlayerId, TierIndex)> {
        todo!()
    }

    pub fn cell(&self, column: Column) -> Option<Cell> {
        todo!()
    }

    pub fn player_count(&self) -> usize {
        todo!()
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn pool(&self) -> &Pool {
        &self.pool
    }
}
