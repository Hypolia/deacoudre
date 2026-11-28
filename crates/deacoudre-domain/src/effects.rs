use crate::{Column, Multiplier, PhaseKind, PlayerColor, PlayerId, TierIndex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    PhaseChanged(PhaseKind),
    SendToWaitingArea(PlayerId),
    PlaceOnTier {
        player: PlayerId,
        tier: TierIndex,
    },
    GiveJumpItems(PlayerId),
    ClearItems(PlayerId),
    PlugCell {
        column: Column,
        owner: PlayerId,
        color: PlayerColor,
    },
    ResetPool,
    Announce(Announcement),
    Scoreboard(ScoreboardView),
    MatchFinished(MatchResult),
    ReturnAllToLobby,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Announcement {
    CountdownStarted {
        seconds: u32,
    },
    CountdownTick {
        seconds: u32,
    },
    CountdownCancelled,
    GameStarted {
        order: Vec<PlayerId>,
    },
    RoundStarted {
        round: u32,
        of: u32,
    },
    YourTurn {
        player: PlayerId,
    },
    PrepareTick {
        player: PlayerId,
        seconds: u32,
        tier: TierIndex,
        multiplier: Multiplier,
    },
    Success {
        player: PlayerId,
        points: i32,
        neighbours: u8,
        thimble: bool,
        tier: TierIndex,
        column: Column,
        color: PlayerColor,
    },
    Miss {
        player: PlayerId,
        points: i32,
        tier: TierIndex,
    },
    Refusal {
        player: PlayerId,
        points: i32,
    },
    Podium(Vec<Standing>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub player: PlayerId,
    pub name: String,
    pub score: i32,
    pub thimbles: u32,
    pub successes: u32,
    pub misses: u32,
    pub refusals: u32,
    pub abandoned: bool,
    pub best_jump: i32,
    /// Somme des numéros de palier (1-based) de chaque saut, pour le palier moyen.
    pub tier_sum: u32,
    pub jumps: u32,
    pub color: PlayerColor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhaseView {
    Waiting { players: usize, min: usize },
    Countdown { remaining: u32, total: u32 },
    Playing { elapsed: u32 },
    Ended { winners: Vec<PlayerId> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreboardView {
    pub phase: PhaseView,
    pub round: u32,
    pub of: u32,
    pub jumper: Option<PlayerId>,
    pub water_left: usize,
    /// Déjà triés par `rank`.
    pub standings: Vec<Standing>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchOutcome {
    Win,
    Loss,
    Draw,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchResult {
    /// Déjà triés par `rank`.
    pub standings: Vec<Standing>,
    pub outcomes: Vec<(PlayerId, MatchOutcome)>,
    pub duration_ticks: u32,
    pub forced_start: bool,
}
