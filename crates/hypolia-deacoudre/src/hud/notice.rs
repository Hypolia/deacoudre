use deacoudre_domain::{Announcement, Column, Multiplier, PlayerColor, PlayerId, Standing};

use crate::color::chat_code;

const MEDALS: [&str; 3] = ["§6§l1.", "§7§l2.", "§c§l3."];
const TICK_FROM_SECONDS: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    Everyone,
    Player(PlayerId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Success,
    Thimble,
    Miss,
    Refusal,
    Tick,
    Start,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Chat {
        to: Audience,
        text: String,
    },
    ActionBar {
        to: Audience,
        text: String,
    },
    Title {
        to: Audience,
        title: String,
        subtitle: String,
    },
    Sound {
        to: Audience,
        cue: Cue,
    },
    Burst {
        column: Column,
        color: PlayerColor,
        thimble: bool,
    },
}

pub fn format_multiplier(multiplier: Multiplier) -> String {
    let hundredths = multiplier.hundredths();
    let whole = hundredths / 100;
    match hundredths % 100 {
        0 => whole.to_string(),
        frac if frac % 10 == 0 => format!("{whole},{}", frac / 10),
        frac => format!("{whole},{frac:02}"),
    }
}

fn signed(points: i32) -> String {
    if points < 0 {
        format!("−{}", points.unsigned_abs())
    } else {
        format!("+{points}")
    }
}

fn plural(count: u8, word: &str) -> String {
    if count > 1 {
        format!("{count} {word}s")
    } else {
        format!("{count} {word}")
    }
}

fn chat(to: Audience, text: impl Into<String>) -> Notice {
    Notice::Chat {
        to,
        text: text.into(),
    }
}

pub fn podium_lines(standings: &[Standing]) -> Vec<String> {
    let mut lines = vec!["§6§l━━━ Podium ━━━".to_owned()];
    let mut place = 0;
    let mut previous: Option<&Standing> = None;
    for (index, standing) in standings.iter().enumerate() {
        let tied = previous.is_some_and(|prev| {
            (prev.score, prev.thimbles, prev.successes, prev.misses)
                == (
                    standing.score,
                    standing.thimbles,
                    standing.successes,
                    standing.misses,
                )
        });
        if !tied {
            place = index;
        }
        previous = Some(standing);
        let medal = MEDALS
            .get(place)
            .map_or_else(|| format!("§7{}.", place + 1), |medal| (*medal).to_owned());
        let thimbles = if standing.thimbles > 0 {
            format!(" §8• §b{} dé(s) à coudre", standing.thimbles)
        } else {
            String::new()
        };
        lines.push(format!(
            "{medal} {}{} §7— §f{} pts{thimbles}",
            chat_code(standing.color),
            standing.name,
            standing.score
        ));
    }
    lines
}

pub fn notices(announcement: &Announcement, name_of: impl Fn(PlayerId) -> String) -> Vec<Notice> {
    let everyone = Audience::Everyone;
    match announcement {
        Announcement::CountdownTick { seconds } => {
            let mut out = vec![Notice::ActionBar {
                to: everyone,
                text: format!("§eDébut de la partie dans §f{seconds} s"),
            }];
            if *seconds <= TICK_FROM_SECONDS {
                out.push(Notice::Sound {
                    to: everyone,
                    cue: Cue::Tick,
                });
            }
            if matches!(seconds, 30 | 15 | 10 | 5 | 4 | 3 | 2 | 1) {
                out.push(chat(
                    everyone,
                    format!("§7La partie commence dans §e{seconds} §7seconde(s)."),
                ));
            }
            out
        }
        Announcement::CountdownCancelled => vec![chat(
            everyone,
            "§cCompte à rebours annulé : il manque des joueurs.",
        )],
        Announcement::GameStarted { order } => {
            let names: Vec<String> = order.iter().map(|id| name_of(*id)).collect();
            vec![
                chat(everyone, "§6§l━━━ Dé à coudre ━━━"),
                chat(
                    everyone,
                    format!("§7Ordre de passage : §f{}", names.join("§7, §f")),
                ),
                Notice::Sound {
                    to: everyone,
                    cue: Cue::Start,
                },
            ]
        }
        Announcement::RoundStarted { round, of } => {
            vec![chat(everyone, format!("§6§l— Tour {round}/{of} —"))]
        }
        Announcement::YourTurn { player } => vec![
            Notice::Title {
                to: Audience::Player(*player),
                title: "§aÀ toi de sauter !".to_owned(),
                subtitle: "§7Quitte la plateforme pour plonger".to_owned(),
            },
            chat(
                everyone,
                format!("§7C'est au tour de §f{}§7.", name_of(*player)),
            ),
        ],
        Announcement::PrepareTick {
            player,
            seconds,
            tier,
            multiplier,
        } => {
            let to = Audience::Player(*player);
            let mut out = vec![Notice::ActionBar {
                to,
                text: format!(
                    "§bPalier {} §8— §e×{} §8• §7saute dans §f{seconds} s",
                    tier.number(),
                    format_multiplier(*multiplier)
                ),
            }];
            if *seconds <= TICK_FROM_SECONDS {
                out.push(Notice::Sound { to, cue: Cue::Tick });
            }
            out
        }
        Announcement::Success {
            player,
            points,
            neighbours,
            thimble,
            tier,
            column,
            color,
        } => {
            let name = name_of(*player);
            let mut out = Vec::new();
            if *thimble {
                out.push(Notice::Title {
                    to: everyone,
                    title: "§b§lDÉ À COUDRE !".to_owned(),
                    subtitle: format!("§a{} §7: §e{}", name, signed(*points)),
                });
                out.push(Notice::Sound {
                    to: everyone,
                    cue: Cue::Thimble,
                });
                out.push(chat(
                    everyone,
                    format!(
                        "§b§lDÉ À COUDRE ! {}{name} §7réussit un dé à coudre : §a{} §8(palier {})",
                        chat_code(*color),
                        signed(*points),
                        tier.number()
                    ),
                ));
            } else {
                out.push(Notice::Title {
                    to: Audience::Player(*player),
                    title: format!("§a{}", signed(*points)),
                    subtitle: format!("§7{}", plural(*neighbours, "voisin")),
                });
                out.push(Notice::Sound {
                    to: Audience::Player(*player),
                    cue: Cue::Success,
                });
                out.push(chat(
                    everyone,
                    format!(
                        "{}{name} §7a réussi son saut : §a{} §8({}, palier {})",
                        chat_code(*color),
                        signed(*points),
                        plural(*neighbours, "voisin"),
                        tier.number()
                    ),
                ));
            }
            out.push(Notice::Burst {
                column: *column,
                color: *color,
                thimble: *thimble,
            });
            out
        }
        Announcement::Miss {
            player,
            points,
            tier,
        } => vec![
            Notice::Title {
                to: Audience::Player(*player),
                title: format!("§cRaté… {}", signed(*points)),
                subtitle: String::new(),
            },
            Notice::Sound {
                to: Audience::Player(*player),
                cue: Cue::Miss,
            },
            chat(
                everyone,
                format!(
                    "§f{} §7a raté son saut : §c{} §8(palier {})",
                    name_of(*player),
                    signed(*points),
                    tier.number()
                ),
            ),
        ],
        Announcement::Refusal { player, points } => vec![
            Notice::Title {
                to: Audience::Player(*player),
                title: "§cSaut refusé".to_owned(),
                subtitle: format!("§7{}", signed(*points)),
            },
            Notice::Sound {
                to: Audience::Player(*player),
                cue: Cue::Refusal,
            },
            chat(
                everyone,
                format!(
                    "§f{} §7a refusé de sauter : §c{}",
                    name_of(*player),
                    signed(*points)
                ),
            ),
        ],
        Announcement::Podium(standings) => podium_lines(standings)
            .into_iter()
            .map(|line| chat(everyone, line))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use deacoudre_domain::TierIndex;
    use uuid::Uuid;

    use super::*;

    fn id(n: u128) -> PlayerId {
        PlayerId(Uuid::from_u128(n))
    }

    fn name(player: PlayerId) -> String {
        format!("P{}", player.0.as_u128())
    }

    fn standing(n: u128, score: i32, thimbles: u32) -> Standing {
        Standing {
            player: id(n),
            name: format!("P{n}"),
            score,
            thimbles,
            successes: 0,
            misses: 0,
            refusals: 0,
            abandoned: false,
            best_jump: 0,
            tier_sum: 0,
            jumps: 0,
            color: PlayerColor::Red,
        }
    }

    fn success(points: i32, neighbours: u8, thimble: bool) -> Announcement {
        Announcement::Success {
            player: id(1),
            points,
            neighbours,
            thimble,
            tier: TierIndex::FIRST,
            column: Column { x: 2, z: 3 },
            color: PlayerColor::Lime,
        }
    }

    fn titles(notices: &[Notice]) -> Vec<(Audience, String, String)> {
        notices
            .iter()
            .filter_map(|notice| match notice {
                Notice::Title {
                    to,
                    title,
                    subtitle,
                } => Some((*to, title.clone(), subtitle.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn multipliers_are_written_with_a_decimal_comma() {
        let format = |h| format_multiplier(Multiplier::from_hundredths(h).unwrap());
        assert_eq!(format(100), "1");
        assert_eq!(format(150), "1,5");
        assert_eq!(format(200), "2");
        assert_eq!(format(125), "1,25");
        assert_eq!(format(105), "1,05");
    }

    #[test]
    fn a_success_shows_points_and_neighbours_to_the_jumper() {
        let out = notices(&success(23, 1, false), name);
        assert_eq!(
            titles(&out),
            vec![(
                Audience::Player(id(1)),
                "§a+23".to_owned(),
                "§71 voisin".to_owned()
            )]
        );
        assert!(out.contains(&Notice::Sound {
            to: Audience::Player(id(1)),
            cue: Cue::Success
        }));
    }

    #[test]
    fn neighbours_are_pluralised() {
        let out = notices(&success(35, 3, false), name);
        assert_eq!(titles(&out)[0].2, "§73 voisins");
    }

    #[test]
    fn a_thimble_is_announced_to_everyone() {
        let out = notices(&success(100, 4, true), name);
        let titles = titles(&out);
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].0, Audience::Everyone);
        assert!(titles[0].1.contains("DÉ À COUDRE !"));
        assert!(titles[0].2.contains("+100"));
        assert!(out.contains(&Notice::Sound {
            to: Audience::Everyone,
            cue: Cue::Thimble
        }));
    }

    #[test]
    fn a_thimble_bursts_bigger_than_a_plain_success() {
        let plain = notices(&success(23, 1, false), name);
        let thimble = notices(&success(100, 4, true), name);
        assert!(plain.contains(&Notice::Burst {
            column: Column { x: 2, z: 3 },
            color: PlayerColor::Lime,
            thimble: false
        }));
        assert!(thimble.contains(&Notice::Burst {
            column: Column { x: 2, z: 3 },
            color: PlayerColor::Lime,
            thimble: true
        }));
    }

    #[test]
    fn a_miss_shows_the_loss_with_a_true_minus() {
        let out = notices(
            &Announcement::Miss {
                player: id(1),
                points: -15,
                tier: TierIndex::FIRST,
            },
            name,
        );
        assert_eq!(titles(&out)[0].1, "§cRaté… −15");
        assert!(out.contains(&Notice::Sound {
            to: Audience::Player(id(1)),
            cue: Cue::Miss
        }));
    }

    #[test]
    fn each_jump_writes_one_chat_line() {
        let chats = |a: &Announcement| {
            notices(a, name)
                .iter()
                .filter(|n| matches!(n, Notice::Chat { .. }))
                .count()
        };
        assert_eq!(chats(&success(23, 1, false)), 1);
        assert_eq!(chats(&success(100, 4, true)), 1);
        assert_eq!(
            chats(&Announcement::Miss {
                player: id(1),
                points: -15,
                tier: TierIndex::FIRST
            }),
            1
        );
        assert_eq!(
            chats(&Announcement::Refusal {
                player: id(1),
                points: -15
            }),
            1
        );
    }

    #[test]
    fn the_prepare_tick_shows_the_tier_and_multiplier_in_the_action_bar() {
        let out = notices(
            &Announcement::PrepareTick {
                player: id(1),
                seconds: 7,
                tier: TierIndex::FIRST,
                multiplier: Multiplier::from_hundredths(150).unwrap(),
            },
            name,
        );
        let Notice::ActionBar { to, text } = &out[0] else {
            panic!("expected an action bar");
        };
        assert_eq!(*to, Audience::Player(id(1)));
        assert!(text.contains("Palier 1") && text.contains("×1,5") && text.contains("7 s"));
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn the_prepare_tick_sounds_during_the_last_five_seconds_only() {
        let tick = |seconds| {
            notices(
                &Announcement::PrepareTick {
                    player: id(1),
                    seconds,
                    tier: TierIndex::FIRST,
                    multiplier: Multiplier::ONE,
                },
                name,
            )
            .iter()
            .any(|n| matches!(n, Notice::Sound { cue: Cue::Tick, .. }))
        };
        assert!(tick(5));
        assert!(tick(1));
        assert!(!tick(6));
        assert!(!tick(10));
    }

    #[test]
    fn the_game_start_lists_the_order_of_play() {
        let out = notices(
            &Announcement::GameStarted {
                order: vec![id(2), id(1)],
            },
            name,
        );
        let joined = format!("{out:?}");
        assert!(joined.find("P2").unwrap() < joined.find("P1").unwrap());
    }

    #[test]
    fn the_podium_ranks_with_medals_and_shares_places_on_ties() {
        let lines = podium_lines(&[standing(1, 80, 1), standing(2, 80, 1), standing(3, 40, 0)]);
        assert_eq!(lines.len(), 4);
        assert!(
            lines[1].starts_with("§6§l1.")
                && lines[1].contains("P1")
                && lines[1].contains("80 pts")
        );
        assert!(lines[2].starts_with("§6§l1.") && lines[2].contains("P2"));
        assert!(lines[3].starts_with("§c§l3.") && lines[3].contains("P3"));
    }

    #[test]
    fn the_podium_beyond_the_third_place_uses_plain_numbers() {
        let standings: Vec<Standing> = (1..=5)
            .map(|n| standing(n, 100 - n as i32 * 10, 0))
            .collect();
        let lines = podium_lines(&standings);
        assert!(lines[5].starts_with("§75."));
    }

    #[test]
    fn the_countdown_ticks_the_last_five_seconds() {
        let out = notices(&Announcement::CountdownTick { seconds: 3 }, name);
        assert!(
            out.iter()
                .any(|n| matches!(n, Notice::Sound { cue: Cue::Tick, .. }))
        );
        let quiet = notices(&Announcement::CountdownTick { seconds: 14 }, name);
        assert!(!quiet.iter().any(|n| matches!(n, Notice::Sound { .. })));
        assert!(!quiet.iter().any(|n| matches!(n, Notice::Chat { .. })));
    }

    #[test]
    fn a_cancelled_countdown_is_told_in_chat() {
        let out = notices(&Announcement::CountdownCancelled, name);
        assert!(matches!(&out[0], Notice::Chat { text, .. } if text.contains("annulé")));
    }

    #[test]
    fn your_turn_titles_the_jumper_and_tells_the_others() {
        let out = notices(&Announcement::YourTurn { player: id(1) }, name);
        assert_eq!(titles(&out)[0].0, Audience::Player(id(1)));
        assert!(
            out.iter()
                .any(|n| matches!(n, Notice::Chat { text, .. } if text.contains("P1")))
        );
    }
}
