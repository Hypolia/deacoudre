use std::collections::HashSet;

use deacoudre_domain::{PhaseView, PlayerId, ScoreboardView, Standing};
use rspigot_plugin::{BossBar, Criteria, DisplaySlot, Objective, Player, Scoreboard};
use uuid::Uuid;

use crate::color::chat_code;

pub const SIDEBAR_TITLE: &str = "§d§lHypolia §8• §e§lDé à coudre";
pub const GAME_NAME: &str = "Dé à coudre";
pub const MAX_NAME_CHARS: usize = 12;
const OBJECTIVE_NAME: &str = "deacoudre";
const MAX_RANKED: usize = 8;
const TICKS_PER_SECOND: u32 = 20;
const SECONDS_PER_MINUTE: u32 = 60;

pub fn clock(ticks: u32) -> String {
    let seconds = ticks / TICKS_PER_SECOND;
    format!(
        "{:02}:{:02}",
        seconds / SECONDS_PER_MINUTE,
        seconds % SECONDS_PER_MINUTE
    )
}

fn short(name: &str) -> String {
    name.chars().take(MAX_NAME_CHARS).collect()
}

fn standing_of(view: &ScoreboardView, player: PlayerId) -> Option<&Standing> {
    view.standings.iter().find(|s| s.player == player)
}

fn colored_name(standing: &Standing) -> String {
    format!("{}{}", chat_code(standing.color), short(&standing.name))
}

fn sole_winner(view: &ScoreboardView, winners: &[PlayerId]) -> Option<String> {
    match winners {
        [winner] => standing_of(view, *winner).map(colored_name),
        _ => None,
    }
}

fn phase_line(view: &ScoreboardView) -> String {
    match &view.phase {
        PhaseView::Waiting { players, min } => format!("§7En attente §f{players}§7/§f{min}"),
        PhaseView::Countdown { remaining, .. } => {
            format!("§eDébut dans §f{}s", remaining.div_ceil(TICKS_PER_SECOND))
        }
        PhaseView::Playing { elapsed } => format!("§aTemps §f{}", clock(*elapsed)),
        PhaseView::Ended { winners } => sole_winner(view, winners).map_or_else(
            || "§6Égalité".to_owned(),
            |name| format!("§6Victoire {name}"),
        ),
    }
}

pub fn sidebar_lines(view: &ScoreboardView) -> Vec<String> {
    let mut lines = vec!["§r".to_owned(), phase_line(view), "§r§r".to_owned()];
    if matches!(
        view.phase,
        PhaseView::Waiting { .. } | PhaseView::Countdown { .. }
    ) {
        lines.push(format!("§7Joueurs §f{}", view.standings.len()));
        return lines;
    }
    lines.push(format!("§7Tour §f{}§7/§f{}", view.round, view.of));
    if matches!(view.phase, PhaseView::Playing { .. }) {
        let jumper = view
            .jumper
            .and_then(|id| standing_of(view, id))
            .map_or_else(|| "§8—".to_owned(), colored_name);
        lines.push(format!("§7Sauteur §f: {jumper}"));
    }
    lines.push(format!("§7Cases d'eau §f: §b{}", view.water_left));
    lines.push("§r§r§r".to_owned());
    for (index, standing) in view.standings.iter().take(MAX_RANKED).enumerate() {
        lines.push(format!(
            "§e{}. {} §f{}",
            index + 1,
            colored_name(standing),
            standing.score
        ));
    }
    lines
}

pub fn bossbar_title(view: &ScoreboardView) -> String {
    match &view.phase {
        PhaseView::Waiting { players, min } => {
            format!("§d{GAME_NAME} §7- en attente §f{players}§7/§f{min}")
        }
        PhaseView::Countdown { remaining, .. } => format!(
            "§d{GAME_NAME} §7- début dans §f{}s",
            remaining.div_ceil(TICKS_PER_SECOND)
        ),
        PhaseView::Playing { elapsed } => format!(
            "§d{GAME_NAME} §7- tour §f{}§7/§f{} §8• §f{}",
            view.round,
            view.of,
            clock(*elapsed)
        ),
        PhaseView::Ended { winners } => sole_winner(view, winners).map_or_else(
            || "§6Égalité".to_owned(),
            |name| format!("§6Victoire de {name}"),
        ),
    }
}

pub fn bossbar_progress(view: &ScoreboardView) -> f64 {
    let ratio = match &view.phase {
        PhaseView::Waiting { .. } => 0.0,
        PhaseView::Countdown { remaining, total } => {
            if *total == 0 {
                0.0
            } else {
                1.0 - f64::from(*remaining) / f64::from(*total)
            }
        }
        PhaseView::Playing { .. } => {
            if view.of == 0 {
                0.0
            } else {
                f64::from(view.round.saturating_sub(1)) / f64::from(view.of)
            }
        }
        PhaseView::Ended { .. } => 1.0,
    };
    ratio.clamp(0.0, 1.0)
}

#[derive(Debug)]
pub struct Sidebar {
    scoreboard: Scoreboard,
    objective: Objective,
    shown: Vec<String>,
    bar: Option<BossBar>,
    watching: HashSet<Uuid>,
}

impl Sidebar {
    pub fn new(scoreboard: Scoreboard, bar: Option<BossBar>) -> Self {
        let objective =
            scoreboard.register_objective(OBJECTIVE_NAME, &Criteria::dummy(), SIDEBAR_TITLE);
        scoreboard.set_display_slot(DisplaySlot::Sidebar, Some(&objective));
        Self {
            scoreboard,
            objective,
            shown: Vec::new(),
            bar,
            watching: HashSet::new(),
        }
    }

    pub fn render(&mut self, view: &ScoreboardView, players: &[Player]) {
        let lines = sidebar_lines(view);
        for stale in self.shown.iter().filter(|line| !lines.contains(line)) {
            self.scoreboard.reset_scores(stale.as_str());
        }
        let top = i32::try_from(lines.len()).unwrap_or(i32::MAX);
        for (index, line) in lines.iter().enumerate() {
            let offset = i32::try_from(index).unwrap_or(i32::MAX);
            self.objective
                .score(line.as_str())
                .set(top.saturating_sub(offset));
        }
        self.shown = lines;
        if let Some(bar) = &self.bar {
            self.watching
                .retain(|watcher| players.iter().any(|player| player.uuid == *watcher));
            for player in players {
                if self.watching.insert(player.uuid) {
                    bar.add_player(player);
                }
            }
            bar.set_title(bossbar_title(view));
            bar.set_progress(bossbar_progress(view));
        }
    }
}

#[cfg(test)]
mod tests {
    use deacoudre_domain::{PlayerColor, PlayerId, Standing};
    use uuid::Uuid;

    use super::*;

    const MAX_LINE_CHARS: usize = 40;

    fn id(n: u128) -> PlayerId {
        PlayerId(Uuid::from_u128(n))
    }

    fn standing(n: u128, name: &str, score: i32) -> Standing {
        Standing {
            player: id(n),
            name: name.to_owned(),
            score,
            thimbles: 0,
            successes: 0,
            misses: 0,
            refusals: 0,
            abandoned: false,
            best_jump: 0,
            tier_sum: 0,
            jumps: 0,
            color: PlayerColor::Lime,
        }
    }

    fn view(phase: PhaseView, jumper: Option<u128>) -> ScoreboardView {
        ScoreboardView {
            phase,
            round: 2,
            of: 4,
            jumper: jumper.map(id),
            water_left: 57,
            standings: vec![standing(1, "Alex", 63), standing(2, "Bob", 12)],
        }
    }

    fn playing(jumper: Option<u128>) -> ScoreboardView {
        view(PhaseView::Playing { elapsed: 65 * 20 }, jumper)
    }

    #[test]
    fn the_title_follows_the_network_brand() {
        assert_eq!(SIDEBAR_TITLE, "§d§lHypolia §8• §e§lDé à coudre");
    }

    #[test]
    fn the_clock_formats_minutes_and_seconds() {
        assert_eq!(clock(0), "00:00");
        assert_eq!(clock(65 * 20), "01:05");
    }

    #[test]
    fn the_lobby_shows_the_wait_then_the_countdown() {
        let waiting = sidebar_lines(&view(PhaseView::Waiting { players: 1, min: 2 }, None));
        assert_eq!(
            waiting,
            vec!["§r", "§7En attente §f1§7/§f2", "§r§r", "§7Joueurs §f2"]
        );
        let countdown = view(
            PhaseView::Countdown {
                remaining: 81,
                total: 300,
            },
            None,
        );
        assert_eq!(sidebar_lines(&countdown)[1], "§eDébut dans §f5s");
        assert_eq!(
            bossbar_title(&countdown),
            "§dDé à coudre §7- début dans §f5s"
        );
        assert!((bossbar_progress(&countdown) - 0.73).abs() < 1e-9);
    }

    #[test]
    fn the_game_shows_time_round_jumper_water_and_ranking() {
        let lines = sidebar_lines(&playing(Some(2)));
        assert_eq!(lines[1], "§aTemps §f01:05");
        assert_eq!(lines[3], "§7Tour §f2§7/§f4");
        assert_eq!(lines[4], "§7Sauteur §f: §aBob");
        assert_eq!(lines[5], "§7Cases d'eau §f: §b57");
        assert_eq!(lines[7], "§e1. §aAlex §f63");
        assert_eq!(lines[8], "§e2. §aBob §f12");
        assert_eq!(
            bossbar_title(&playing(None)),
            "§dDé à coudre §7- tour §f2§7/§f4 §8• §f01:05"
        );
        assert!((bossbar_progress(&playing(None)) - 0.25).abs() < 1e-9);
    }

    #[test]
    fn without_a_jumper_a_dash_is_shown() {
        assert!(sidebar_lines(&playing(None))[4].contains('—'));
    }

    #[test]
    fn the_end_names_the_winner_or_a_draw() {
        let won = view(
            PhaseView::Ended {
                winners: vec![id(1)],
            },
            None,
        );
        assert_eq!(sidebar_lines(&won)[1], "§6Victoire §aAlex");
        assert_eq!(bossbar_title(&won), "§6Victoire de §aAlex");
        assert_eq!(bossbar_progress(&won), 1.0);
        let tie = view(
            PhaseView::Ended {
                winners: vec![id(1), id(2)],
            },
            None,
        );
        assert_eq!(sidebar_lines(&tie)[1], "§6Égalité");
    }

    #[test]
    fn lines_are_unique_and_short_in_every_phase() {
        let mut big = playing(Some(1));
        big.standings = (1..=12)
            .map(|n| standing(n, &format!("Joueur_tres_long_{n}"), -150))
            .collect();
        for phase in [
            PhaseView::Waiting { players: 1, min: 2 },
            PhaseView::Countdown {
                remaining: 20,
                total: 300,
            },
            PhaseView::Playing { elapsed: 0 },
            PhaseView::Ended { winners: vec![] },
        ] {
            let lines = sidebar_lines(&ScoreboardView {
                phase,
                ..big.clone()
            });
            for line in &lines {
                assert!(line.chars().count() <= MAX_LINE_CHARS, "{line}");
            }
            let mut sorted = lines.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted.len(), lines.len());
        }
    }

    #[test]
    fn only_the_first_eight_are_ranked() {
        let mut big = playing(None);
        big.standings = (1..=12)
            .map(|n| standing(n, &format!("P{n}"), 10))
            .collect();
        assert_eq!(sidebar_lines(&big).len(), 7 + 8);
    }
}
