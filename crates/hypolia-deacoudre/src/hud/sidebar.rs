use deacoudre_domain::ScoreboardView;
use rspigot_plugin::{Criteria, DisplaySlot, Objective, Scoreboard};

use crate::color::chat_code;

pub const SIDEBAR_TITLE: &str = "§b§lDé à coudre";
const OBJECTIVE_NAME: &str = "deacoudre";
const MAX_RANKED: usize = 8;

pub fn sidebar_lines(view: &ScoreboardView) -> Vec<String> {
    let jumper = view
        .jumper
        .and_then(|id| view.standings.iter().find(|s| s.player == id))
        .map_or_else(
            || "§8—".to_owned(),
            |s| format!("{}{}", chat_code(s.color), s.name),
        );
    let mut lines = vec![
        format!("§7Tour §f{}§7/§f{}", view.round, view.of),
        format!("§7Sauteur §f: {jumper}"),
        format!("§7Cases d'eau §f: §b{}", view.water_left),
        "§1".to_owned(),
    ];
    for (index, standing) in view.standings.iter().take(MAX_RANKED).enumerate() {
        lines.push(format!(
            "§e{}. {}{} §f{}",
            index + 1,
            chat_code(standing.color),
            standing.name,
            standing.score
        ));
    }
    lines
}

#[derive(Debug)]
pub struct Sidebar {
    scoreboard: Scoreboard,
    objective: Objective,
    shown: Vec<String>,
}

impl Sidebar {
    pub fn new(scoreboard: Scoreboard) -> Self {
        let objective =
            scoreboard.register_objective(OBJECTIVE_NAME, &Criteria::dummy(), SIDEBAR_TITLE);
        scoreboard.set_display_slot(DisplaySlot::Sidebar, Some(&objective));
        Self {
            scoreboard,
            objective,
            shown: Vec::new(),
        }
    }

    pub fn render(&mut self, view: &ScoreboardView) {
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
    }
}

#[cfg(test)]
mod tests {
    use deacoudre_domain::{PlayerColor, PlayerId, Standing};
    use uuid::Uuid;

    use super::*;

    fn standing(n: u128, name: &str, score: i32) -> Standing {
        Standing {
            player: PlayerId(Uuid::from_u128(n)),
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

    fn view(jumper: Option<u128>) -> ScoreboardView {
        ScoreboardView {
            round: 2,
            of: 4,
            jumper: jumper.map(|n| PlayerId(Uuid::from_u128(n))),
            water_left: 57,
            standings: vec![standing(1, "Alex", 63), standing(2, "Bob", 12)],
        }
    }

    #[test]
    fn the_sidebar_shows_round_jumper_water_and_ranking() {
        let lines = sidebar_lines(&view(Some(2)));
        assert_eq!(lines[0], "§7Tour §f2§7/§f4");
        assert!(lines[1].contains("Bob"));
        assert!(lines[2].contains("57"));
        assert_eq!(lines[4], "§e1. §aAlex §f63");
        assert_eq!(lines[5], "§e2. §aBob §f12");
    }

    #[test]
    fn without_a_jumper_a_dash_is_shown() {
        assert!(sidebar_lines(&view(None))[1].contains('—'));
    }

    #[test]
    fn every_line_is_unique() {
        let lines = sidebar_lines(&view(Some(1)));
        let mut sorted = lines.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), lines.len());
    }

    #[test]
    fn only_the_first_eight_are_ranked() {
        let mut big = view(None);
        big.standings = (1..=12)
            .map(|n| standing(n, &format!("P{n}"), 10))
            .collect();
        assert_eq!(sidebar_lines(&big).len(), 4 + 8);
    }
}
