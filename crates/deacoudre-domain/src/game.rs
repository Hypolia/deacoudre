use std::collections::BTreeMap;

use crate::rng::Rng;
use crate::scoring::orthogonal_solid;
use crate::{
    Announcement, Cell, Column, Effect, MatchOutcome, MatchResult, Multiplier, PhaseView,
    PlayerColor, PlayerId, Pool, ScoreboardView, Scoring, Standing, TierIndex, Tiers, miss_points,
    neighbours, rank, success_points,
};

const TICKS_PER_SECOND: u32 = 20;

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
    ChooseTier {
        player: PlayerId,
        tier: TierIndex,
    },
    LeftPlatform(PlayerId),
    /// Pieds passés sous `y_water + 1`. `None` = hors du bassin.
    Impact {
        player: PlayerId,
        column: Option<Column>,
    },
    FallDamage(PlayerId),
}

#[derive(Debug, Clone, Copy)]
enum Stage {
    Announce(u32),
    Prepare(u32),
    Falling(u32),
}

#[derive(Debug, Clone, Copy)]
struct Jump {
    player: PlayerId,
    tier: TierIndex,
    stage: Stage,
}

#[derive(Debug, Clone)]
struct Play {
    order: Vec<PlayerId>,
    pos: usize,
    jump: Jump,
}

#[derive(Debug, Clone)]
struct Ended {
    remaining: u32,
    returned: bool,
}

#[derive(Debug, Clone)]
enum Phase {
    Waiting,
    Countdown(u32),
    Playing(Play),
    Ended(Ended),
}

#[derive(Debug, Clone, Copy)]
enum Resolution {
    Success(Column),
    Miss,
    Refusal,
}

#[derive(Debug, Clone)]
pub struct Game {
    rules: Rules,
    pool: Pool,
    rng: Rng,
    phase: Phase,
    players: Vec<Standing>,
    plugged: BTreeMap<Column, PlayerId>,
    round: u32,
    elapsed: u32,
    started_with: usize,
    forced_start: bool,
}

fn seconds(ticks: u32) -> u32 {
    ticks.div_ceil(TICKS_PER_SECOND)
}

impl Game {
    pub fn new(rules: Rules, pool: Pool, seed: u64) -> Self {
        Self {
            rules,
            pool,
            rng: Rng::new(seed),
            phase: Phase::Waiting,
            players: Vec::new(),
            plugged: BTreeMap::new(),
            round: 0,
            elapsed: 0,
            started_with: 0,
            forced_start: false,
        }
    }

    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        let mut out = Vec::new();
        match event {
            Event::Join { player, name } => self.join(&mut out, player, name),
            Event::Leave(player) => self.leave(&mut out, player),
            Event::Tick => self.tick(&mut out),
            Event::ForceStart => {
                let open = matches!(self.phase, Phase::Waiting | Phase::Countdown(_));
                if open && !self.players.is_empty() {
                    self.start(&mut out, true);
                }
            }
            Event::Stop => match self.phase {
                Phase::Countdown(_) => self.cancel_countdown(&mut out),
                Phase::Playing(_) => self.end_game(&mut out),
                Phase::Waiting | Phase::Ended(_) => {}
            },
            Event::TierUp(player) => {
                if let Some(next) = self
                    .jump_of(player)
                    .and_then(|jump| jump.tier.next(&self.rules.tiers))
                {
                    self.choose_tier(&mut out, player, next);
                }
            }
            Event::ChooseTier { player, tier } => self.choose_tier(&mut out, player, tier),
            Event::LeftPlatform(player) => {
                if let Some(jump) = self.jump_of(player)
                    && matches!(jump.stage, Stage::Prepare(_))
                {
                    self.set_stage(Stage::Falling(self.rules.timings.fall_max));
                }
            }
            Event::Impact { player, column } => {
                if self.falling(player) {
                    let landed = column.filter(|c| matches!(self.cell(*c), Some(Cell::Water)));
                    let kind = landed.map_or(Resolution::Miss, Resolution::Success);
                    self.resolve(&mut out, kind, false);
                    self.proceed(&mut out, true);
                }
            }
            Event::FallDamage(player) => {
                if self.falling(player) {
                    self.resolve(&mut out, Resolution::Miss, false);
                    self.proceed(&mut out, true);
                }
            }
        }
        out
    }

    pub fn phase(&self) -> PhaseKind {
        match self.phase {
            Phase::Waiting => PhaseKind::Waiting,
            Phase::Countdown(_) => PhaseKind::Countdown,
            Phase::Playing(_) => PhaseKind::Playing,
            Phase::Ended(_) => PhaseKind::Ended,
        }
    }

    pub fn jumper(&self) -> Option<(PlayerId, TierIndex)> {
        match &self.phase {
            Phase::Playing(play) => Some((play.jump.player, play.jump.tier)),
            _ => None,
        }
    }

    pub fn cell(&self, column: Column) -> Option<Cell> {
        if !self.pool.contains(column) {
            return None;
        }
        Some(
            self.plugged
                .get(&column)
                .map_or(Cell::Water, |owner| Cell::Plugged(*owner)),
        )
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn pool(&self) -> &Pool {
        &self.pool
    }

    fn min_players(&self) -> usize {
        self.rules.min_players.max(1)
    }

    fn water_left(&self) -> usize {
        self.pool.len() - self.plugged.len()
    }

    fn phase_view(&self) -> PhaseView {
        match &self.phase {
            Phase::Waiting => PhaseView::Waiting {
                players: self.players.len(),
                min: self.min_players(),
            },
            Phase::Countdown(remaining) => PhaseView::Countdown {
                remaining: *remaining,
                total: self.rules.timings.countdown,
            },
            Phase::Playing(_) => PhaseView::Playing {
                elapsed: self.elapsed,
            },
            Phase::Ended(_) => PhaseView::Ended {
                winners: rank(&self.players)
                    .into_iter()
                    .filter(|(place, _)| *place == 1)
                    .map(|(_, standing)| standing.player)
                    .collect(),
            },
        }
    }

    fn scoreboard(&self, jumper: Option<PlayerId>) -> Effect {
        Effect::Scoreboard(ScoreboardView {
            phase: self.phase_view(),
            round: self.round,
            of: self.rules.rounds,
            jumper,
            water_left: self.water_left(),
            standings: rank(&self.players).into_iter().map(|(_, s)| s).collect(),
        })
    }

    fn jump_of(&self, player: PlayerId) -> Option<Jump> {
        match &self.phase {
            Phase::Playing(play) if play.jump.player == player => Some(play.jump),
            _ => None,
        }
    }

    fn falling(&self, player: PlayerId) -> bool {
        self.jump_of(player)
            .is_some_and(|jump| matches!(jump.stage, Stage::Falling(_)))
    }

    fn set_stage(&mut self, stage: Stage) {
        if let Phase::Playing(play) = &mut self.phase {
            play.jump.stage = stage;
        }
    }

    fn join(&mut self, out: &mut Vec<Effect>, player: PlayerId, name: String) {
        let open = matches!(self.phase, Phase::Waiting | Phase::Countdown(_));
        let known = self.players.iter().any(|s| s.player == player);
        if !open || known || self.players.len() >= self.rules.max_players {
            return;
        }
        self.players.push(Standing {
            player,
            name,
            score: 0,
            thimbles: 0,
            successes: 0,
            misses: 0,
            refusals: 0,
            abandoned: false,
            best_jump: 0,
            tier_sum: 0,
            jumps: 0,
            color: PlayerColor::White,
        });
        out.push(Effect::SendToWaitingArea(player));
        out.push(self.scoreboard(None));
        if matches!(self.phase, Phase::Waiting) && self.players.len() >= self.min_players() {
            self.phase = Phase::Countdown(self.rules.timings.countdown);
            out.push(Effect::PhaseChanged(PhaseKind::Countdown));
            out.push(Effect::Announce(Announcement::CountdownStarted {
                seconds: seconds(self.rules.timings.countdown),
            }));
            out.push(self.scoreboard(None));
        }
    }

    fn cancel_countdown(&mut self, out: &mut Vec<Effect>) {
        self.phase = Phase::Waiting;
        out.push(Effect::Announce(Announcement::CountdownCancelled));
        out.push(Effect::PhaseChanged(PhaseKind::Waiting));
    }

    fn leave(&mut self, out: &mut Vec<Effect>, player: PlayerId) {
        match self.phase {
            Phase::Waiting | Phase::Countdown(_) => {
                let Some(index) = self.players.iter().position(|s| s.player == player) else {
                    return;
                };
                self.players.remove(index);
                if matches!(self.phase, Phase::Countdown(_))
                    && self.players.len() < self.min_players()
                {
                    self.cancel_countdown(out);
                }
                out.push(self.scoreboard(None));
            }
            Phase::Playing(_) => self.leave_playing(out, player),
            Phase::Ended(_) => {}
        }
    }

    fn leave_playing(&mut self, out: &mut Vec<Effect>, player: PlayerId) {
        let Phase::Playing(play) = &self.phase else {
            return;
        };
        let Some(index) = play.order.iter().position(|p| *p == player) else {
            return;
        };
        let is_jumper = play.jump.player == player;
        if is_jumper {
            self.resolve(out, Resolution::Miss, true);
        }
        if let Some(standing) = self.players.iter_mut().find(|s| s.player == player) {
            standing.abandoned = true;
        }
        let active = match &mut self.phase {
            Phase::Playing(play) => {
                play.order.remove(index);
                if index < play.pos {
                    play.pos -= 1;
                }
                play.order.len()
            }
            _ => return,
        };
        if !is_jumper {
            out.push(self.scoreboard(None));
        }
        if active == 0 || (active == 1 && self.started_with >= 2) {
            self.end_game(out);
        } else if is_jumper {
            self.proceed(out, false);
        }
    }

    fn tick(&mut self, out: &mut Vec<Effect>) {
        match &mut self.phase {
            Phase::Waiting => {}
            Phase::Countdown(remaining) => {
                *remaining = remaining.saturating_sub(1);
                let left = *remaining;
                if left == 0 {
                    self.start(out, false);
                } else if left % TICKS_PER_SECOND == 0 {
                    out.push(Effect::Announce(Announcement::CountdownTick {
                        seconds: left / TICKS_PER_SECOND,
                    }));
                    out.push(self.scoreboard(None));
                }
            }
            Phase::Playing(play) => {
                let jumper = play.jump.player;
                self.elapsed = self.elapsed.saturating_add(1);
                if self.elapsed.is_multiple_of(TICKS_PER_SECOND) {
                    out.push(self.scoreboard(Some(jumper)));
                }
                self.tick_jump(out);
            }
            Phase::Ended(ended) => {
                if !ended.returned {
                    ended.remaining = ended.remaining.saturating_sub(1);
                    if ended.remaining == 0 {
                        ended.returned = true;
                        out.push(Effect::ReturnAllToLobby);
                    }
                }
            }
        }
    }

    fn tick_jump(&mut self, out: &mut Vec<Effect>) {
        let Phase::Playing(play) = &self.phase else {
            return;
        };
        let jump = play.jump;
        match jump.stage {
            Stage::Announce(remaining) => {
                let left = remaining.saturating_sub(1);
                if left == 0 {
                    self.enter_prepare(out);
                } else {
                    self.set_stage(Stage::Announce(left));
                }
            }
            Stage::Prepare(remaining) => {
                let left = remaining.saturating_sub(1);
                if left == 0 {
                    self.resolve(out, Resolution::Refusal, false);
                    self.proceed(out, true);
                } else {
                    self.set_stage(Stage::Prepare(left));
                    if left % TICKS_PER_SECOND == 0 {
                        out.push(self.prepare_tick(jump, left));
                    }
                }
            }
            Stage::Falling(remaining) => {
                let left = remaining.saturating_sub(1);
                if left == 0 {
                    self.resolve(out, Resolution::Miss, false);
                    self.proceed(out, true);
                } else {
                    self.set_stage(Stage::Falling(left));
                }
            }
        }
    }

    fn prepare_tick(&self, jump: Jump, remaining: u32) -> Effect {
        Effect::Announce(Announcement::PrepareTick {
            player: jump.player,
            seconds: seconds(remaining),
            tier: jump.tier,
            multiplier: self.rules.tiers.get(jump.tier).multiplier,
        })
    }

    fn enter_prepare(&mut self, out: &mut Vec<Effect>) {
        let prepare = self.rules.timings.prepare;
        let Phase::Playing(play) = &mut self.phase else {
            return;
        };
        play.jump.stage = Stage::Prepare(prepare);
        let jump = play.jump;
        out.push(Effect::PlaceOnTier {
            player: jump.player,
            tier: TierIndex::FIRST,
        });
        out.push(Effect::GiveJumpItems(jump.player));
        out.push(self.prepare_tick(jump, prepare));
    }

    fn choose_tier(&mut self, out: &mut Vec<Effect>, player: PlayerId, tier: TierIndex) {
        let Some(jump) = self.jump_of(player) else {
            return;
        };
        let Stage::Prepare(remaining) = jump.stage else {
            return;
        };
        if jump.tier == tier || usize::from(tier.number()) > self.rules.tiers.len() {
            return;
        }
        let Phase::Playing(play) = &mut self.phase else {
            return;
        };
        play.jump.tier = tier;
        let jump = play.jump;
        out.push(Effect::PlaceOnTier { player, tier });
        out.push(self.prepare_tick(jump, remaining));
    }

    fn begin_jump(&mut self, out: &mut Vec<Effect>, player: PlayerId) {
        let announce = self.rules.timings.announce;
        if let Phase::Playing(play) = &mut self.phase {
            play.jump = Jump {
                player,
                tier: TierIndex::FIRST,
                stage: Stage::Announce(announce),
            };
        }
        out.push(Effect::Announce(Announcement::YourTurn { player }));
        if announce == 0 {
            self.enter_prepare(out);
        }
    }

    fn start(&mut self, out: &mut Vec<Effect>, forced: bool) {
        self.forced_start = forced;
        self.elapsed = 0;
        self.round = 1;
        self.plugged.clear();
        self.started_with = self.players.len();
        out.push(Effect::ResetPool);

        let mut order: Vec<PlayerId> = self.players.iter().map(|s| s.player).collect();
        self.rng.shuffle(&mut order);
        let mut colors = PlayerColor::ALL;
        self.rng.shuffle(&mut colors);
        for (player, color) in order.iter().zip(colors.iter().cycle()) {
            if let Some(standing) = self.players.iter_mut().find(|s| s.player == *player) {
                standing.color = *color;
            }
        }

        let first = order[0];
        self.phase = Phase::Playing(Play {
            order: order.clone(),
            pos: 0,
            jump: Jump {
                player: first,
                tier: TierIndex::FIRST,
                stage: Stage::Announce(0),
            },
        });
        out.push(Effect::PhaseChanged(PhaseKind::Playing));
        out.push(Effect::Announce(Announcement::GameStarted { order }));
        out.push(Effect::Announce(Announcement::RoundStarted {
            round: 1,
            of: self.rules.rounds,
        }));
        out.push(self.scoreboard(None));
        if self.rules.rounds == 0 {
            self.end_game(out);
        } else {
            self.begin_jump(out, first);
        }
    }

    fn resolve(&mut self, out: &mut Vec<Effect>, kind: Resolution, left: bool) {
        let Phase::Playing(play) = &self.phase else {
            return;
        };
        let Jump { player, tier, .. } = play.jump;
        let scoring = self.rules.scoring;
        let multiplier = self.rules.tiers.get(tier).multiplier;
        let color = self
            .players
            .iter()
            .find(|s| s.player == player)
            .map_or(PlayerColor::White, |s| s.color);

        let (points, thimble) = match kind {
            Resolution::Success(column) => {
                let cells = |c| self.cell(c);
                let count = neighbours(&self.pool, cells, column, scoring.count_diagonals);
                let thimble = orthogonal_solid(&self.pool, &cells, column) == 4;
                let points = success_points(&scoring, count, thimble, multiplier);
                self.plugged.insert(column, player);
                out.push(Effect::PlugCell {
                    column,
                    owner: player,
                    color,
                });
                out.push(Effect::Announce(Announcement::Success {
                    player,
                    points,
                    neighbours: count,
                    thimble,
                    tier,
                    column,
                    color,
                }));
                (points, thimble)
            }
            Resolution::Miss => {
                let points = miss_points(&scoring, multiplier);
                out.push(Effect::Announce(Announcement::Miss {
                    player,
                    points,
                    tier,
                }));
                (points, false)
            }
            Resolution::Refusal => {
                let points = miss_points(&scoring, Multiplier::ONE);
                out.push(Effect::Announce(Announcement::Refusal { player, points }));
                (points, false)
            }
        };

        if let Some(standing) = self.players.iter_mut().find(|s| s.player == player) {
            standing.score = standing.score.saturating_add(points);
            if let Some(floor) = scoring.score_floor {
                standing.score = standing.score.max(floor);
            }
            match kind {
                Resolution::Success(_) => {
                    standing.successes += 1;
                    if thimble {
                        standing.thimbles += 1;
                    }
                }
                Resolution::Miss => standing.misses += 1,
                Resolution::Refusal => standing.refusals += 1,
            }
            standing.best_jump = standing.best_jump.max(points);
            standing.tier_sum += u32::from(tier.number());
            standing.jumps += 1;
        }

        out.push(Effect::ClearItems(player));
        if !left {
            out.push(Effect::SendToWaitingArea(player));
        }
        out.push(self.scoreboard(None));
    }

    fn proceed(&mut self, out: &mut Vec<Effect>, step: bool) {
        if self.water_left() == 0 {
            self.end_game(out);
            return;
        }
        let rounds = self.rules.rounds;
        let round = self.round;
        let Phase::Playing(play) = &mut self.phase else {
            return;
        };
        if step {
            play.pos += 1;
        }
        let mut new_round = None;
        if play.pos >= play.order.len() {
            if round >= rounds || play.order.is_empty() {
                self.end_game(out);
                return;
            }
            play.order.rotate_left(1);
            play.pos = 0;
            new_round = Some(round + 1);
        }
        let next = play.order[play.pos];
        if let Some(round) = new_round {
            self.round = round;
            out.push(Effect::Announce(Announcement::RoundStarted {
                round,
                of: rounds,
            }));
        }
        self.begin_jump(out, next);
    }

    fn end_game(&mut self, out: &mut Vec<Effect>) {
        let ranked = rank(&self.players);
        let winners = ranked.iter().filter(|(place, _)| *place == 1).count();
        let outcomes = ranked
            .iter()
            .map(|(place, s)| {
                let outcome = match (*place, winners) {
                    (1, 1) => MatchOutcome::Win,
                    (1, _) => MatchOutcome::Draw,
                    _ => MatchOutcome::Loss,
                };
                (s.player, outcome)
            })
            .collect();
        let standings: Vec<Standing> = ranked.into_iter().map(|(_, s)| s).collect();
        self.phase = Phase::Ended(Ended {
            remaining: self.rules.timings.results,
            returned: false,
        });
        out.push(Effect::PhaseChanged(PhaseKind::Ended));
        out.push(Effect::Announce(Announcement::Podium(standings.clone())));
        out.push(Effect::MatchFinished(MatchResult {
            standings,
            outcomes,
            duration_ticks: self.elapsed,
            forced_start: self.forced_start,
        }));
        out.push(self.scoreboard(None));
    }
}

#[cfg(test)]
mod tests;
