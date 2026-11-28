use proptest::prelude::*;
use uuid::Uuid;

use super::*;
use crate::{Tier, Tiers};

fn pid(n: u128) -> PlayerId {
    PlayerId(Uuid::from_u128(n))
}

fn col(x: i32, z: i32) -> Column {
    Column { x, z }
}

fn tier(height: u32, hundredths: u16) -> Tier {
    Tier {
        height,
        multiplier: Multiplier::from_hundredths(hundredths).unwrap(),
    }
}

fn rules() -> Rules {
    Rules {
        min_players: 2,
        max_players: 8,
        rounds: 2,
        scoring: Scoring::default(),
        timings: Timings {
            countdown: 40,
            announce: 2,
            prepare: 40,
            fall_max: 3,
            results: 2,
        },
        tiers: Tiers::new(vec![tier(5, 100), tier(10, 200), tier(15, 300)]).unwrap(),
    }
}

fn big_pool() -> Pool {
    Pool::rectangle(col(0, 0), col(9, 9), 60).unwrap()
}

fn join(game: &mut Game, n: u128) -> Vec<Effect> {
    game.handle(Event::Join {
        player: pid(n),
        name: format!("p{n}"),
    })
}

fn tick(game: &mut Game, times: u32) -> Vec<Effect> {
    (0..times).flat_map(|_| game.handle(Event::Tick)).collect()
}

fn started_with(rules: Rules, pool: Pool, players: u128, seed: u64) -> (Game, Vec<Effect>) {
    let countdown = rules.timings.countdown;
    let mut game = Game::new(rules, pool, seed);
    for n in 1..=players {
        join(&mut game, n);
    }
    let effects = tick(&mut game, countdown);
    (game, effects)
}

fn started(players: u128) -> (Game, Vec<Effect>) {
    started_with(rules(), big_pool(), players, 42)
}

fn order_of(effects: &[Effect]) -> Vec<PlayerId> {
    effects
        .iter()
        .find_map(|e| match e {
            Effect::Announce(Announcement::GameStarted { order }) => Some(order.clone()),
            _ => None,
        })
        .unwrap()
}

fn to_prepare(game: &mut Game) -> Vec<Effect> {
    tick(game, game.rules().timings.announce)
}

fn jumper(game: &Game) -> PlayerId {
    game.jumper().unwrap().0
}

fn jump_to(game: &mut Game, column: Option<Column>) -> Vec<Effect> {
    let mut out = to_prepare(game);
    let player = jumper(game);
    out.extend(game.handle(Event::LeftPlatform(player)));
    out.extend(game.handle(Event::Impact { player, column }));
    out
}

fn announces(effects: &[Effect]) -> Vec<&Announcement> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Announce(a) => Some(a),
            _ => None,
        })
        .collect()
}

fn finished(effects: &[Effect]) -> Option<&MatchResult> {
    effects.iter().find_map(|e| match e {
        Effect::MatchFinished(r) => Some(r),
        _ => None,
    })
}

fn scoreboard_of(game: &Game, player: PlayerId) -> Standing {
    game.players
        .iter()
        .find(|s| s.player == player)
        .unwrap()
        .clone()
}

#[test]
fn waiting_join_rules() {
    let mut game = Game::new(rules(), big_pool(), 1);
    let effects = join(&mut game, 1);
    assert!(matches!(effects[0], Effect::SendToWaitingArea(p) if p == pid(1)));
    assert!(matches!(effects[1], Effect::Scoreboard(_)));
    assert_eq!(game.phase(), PhaseKind::Waiting);
    assert!(join(&mut game, 1).is_empty());
    let effects = join(&mut game, 2);
    assert!(effects.contains(&Effect::PhaseChanged(PhaseKind::Countdown)));
    assert!(
        effects.contains(&Effect::Announce(Announcement::CountdownStarted {
            seconds: 2
        }))
    );
    assert_eq!(game.player_count(), 2);
    assert!(game.handle(Event::Leave(pid(99))).is_empty());
}

#[test]
fn join_ignored_when_full_or_playing() {
    let mut small = rules();
    small.max_players = 2;
    let mut game = Game::new(small, big_pool(), 1);
    join(&mut game, 1);
    join(&mut game, 2);
    assert!(join(&mut game, 3).is_empty());
    tick(&mut game, 40);
    assert_eq!(game.phase(), PhaseKind::Playing);
    assert!(join(&mut game, 4).is_empty());
}

#[test]
fn countdown_ticks_each_full_second() {
    let mut game = Game::new(rules(), big_pool(), 1);
    join(&mut game, 1);
    join(&mut game, 2);
    let effects = tick(&mut game, 20);
    assert_eq!(
        announces(&effects),
        vec![&Announcement::CountdownTick { seconds: 1 }]
    );
}

#[test]
fn spec_dac_4_three_players_two_rounds() {
    let (mut game, start) = started(3);
    let order = order_of(&start);
    assert_eq!(order.len(), 3);
    assert!(start.contains(&Effect::ResetPool));
    assert!(
        start.contains(&Effect::Announce(Announcement::RoundStarted {
            round: 1,
            of: 2
        }))
    );
    let mut seen = Vec::new();
    let mut all = Vec::new();
    for _ in 0..6 {
        assert_eq!(game.phase(), PhaseKind::Playing);
        seen.push(jumper(&game));
        all.extend(jump_to(&mut game, None));
    }
    assert_eq!(
        seen,
        vec![order[0], order[1], order[2], order[1], order[2], order[0]]
    );
    assert_eq!(game.phase(), PhaseKind::Ended);
    assert!(finished(&all).is_some());
    assert!(all.contains(&Effect::Announce(Announcement::RoundStarted {
        round: 2,
        of: 2
    })));
}

#[test]
fn jump_announce_prepare_and_ticks() {
    let (mut game, start) = started(2);
    assert!(
        start
            .iter()
            .any(|e| matches!(e, Effect::Announce(Announcement::YourTurn { .. })))
    );
    let player = jumper(&game);
    let effects = to_prepare(&mut game);
    assert_eq!(
        effects,
        vec![
            Effect::PlaceOnTier {
                player,
                tier: TierIndex::FIRST
            },
            Effect::GiveJumpItems(player),
            Effect::Announce(Announcement::PrepareTick {
                player,
                seconds: 2,
                tier: TierIndex::FIRST,
                multiplier: Multiplier::ONE,
            }),
        ]
    );
    let effects = tick(&mut game, 20);
    assert_eq!(
        announces(&effects),
        vec![&Announcement::PrepareTick {
            player,
            seconds: 1,
            tier: TierIndex::FIRST,
            multiplier: Multiplier::ONE,
        }]
    );
}

#[test]
fn success_plugs_cell_and_scores() {
    let (mut game, _) = started(2);
    let player = jumper(&game);
    let effects = jump_to(&mut game, Some(col(4, 4)));
    assert_eq!(game.cell(col(4, 4)), Some(Cell::Plugged(player)));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::PlugCell { column, owner, .. } if *column == col(4, 4) && *owner == player))
    );
    assert!(announces(&effects).iter().any(|a| matches!(
        a,
        Announcement::Success {
            points: 10,
            neighbours: 0,
            thimble: false,
            ..
        }
    )));
    assert!(effects.contains(&Effect::ClearItems(player)));
    assert!(effects.contains(&Effect::SendToWaitingArea(player)));
    let s = scoreboard_of(&game, player);
    assert_eq!(
        (s.score, s.successes, s.jumps, s.best_jump, s.tier_sum),
        (10, 1, 1, 10, 1)
    );
}

#[test]
fn thimble_is_detected_and_scored() {
    let pool = Pool::new([col(0, 0)], 60).unwrap();
    let (mut game, _) = started_with(rules(), pool, 2, 5);
    let player = jumper(&game);
    let effects = jump_to(&mut game, Some(col(0, 0)));
    assert!(announces(&effects).iter().any(|a| matches!(
        a,
        Announcement::Success {
            points: 50,
            neighbours: 4,
            thimble: true,
            ..
        }
    )));
    assert_eq!(scoreboard_of(&game, player).thimbles, 1);
}

#[test]
fn impact_on_plugged_cell_is_a_miss() {
    let (mut game, _) = started(3);
    jump_to(&mut game, Some(col(4, 4)));
    let effects = jump_to(&mut game, Some(col(4, 4)));
    assert!(
        announces(&effects)
            .iter()
            .any(|a| matches!(a, Announcement::Miss { points: -15, .. }))
    );
}

#[test]
fn spec_dac_5_refusal() {
    let mut r = rules();
    r.scoring.score_floor = None;
    let (mut game, _) = started_with(r, big_pool(), 3, 1);
    let first = jumper(&game);
    to_prepare(&mut game);
    let effects = tick(&mut game, 40);
    assert!(announces(&effects).contains(&&Announcement::Refusal {
        player: first,
        points: -15
    }));
    assert_ne!(jumper(&game), first);
    let s = scoreboard_of(&game, first);
    assert_eq!((s.score, s.refusals, s.misses, s.jumps), (-15, 1, 0, 1));
}

#[test]
fn spec_dac_6_fall_timeout_is_miss_at_chosen_tier() {
    let (mut game, _) = started(3);
    let first = jumper(&game);
    to_prepare(&mut game);
    game.handle(Event::TierUp(first));
    game.handle(Event::LeftPlatform(first));
    let effects = tick(&mut game, 3);
    let next = TierIndex::FIRST.next(&game.rules().tiers).unwrap();
    assert!(announces(&effects).contains(&&Announcement::Miss {
        player: first,
        points: -30,
        tier: next
    }));
    assert_ne!(jumper(&game), first);
}

#[test]
fn fall_damage_and_outside_impact_are_misses() {
    let (mut game, _) = started(3);
    let first = jumper(&game);
    to_prepare(&mut game);
    game.handle(Event::LeftPlatform(first));
    let effects = game.handle(Event::FallDamage(first));
    assert!(
        announces(&effects)
            .iter()
            .any(|a| matches!(a, Announcement::Miss { points: -15, .. }))
    );
    let effects = jump_to(&mut game, None);
    assert!(
        announces(&effects)
            .iter()
            .any(|a| matches!(a, Announcement::Miss { .. }))
    );
}

#[test]
fn events_after_resolution_are_ignored() {
    let (mut game, _) = started(3);
    let first = jumper(&game);
    jump_to(&mut game, None);
    assert!(game.handle(Event::FallDamage(first)).is_empty());
    assert!(
        game.handle(Event::Impact {
            player: first,
            column: Some(col(1, 1))
        })
        .is_empty()
    );
    assert_eq!(game.cell(col(1, 1)), Some(Cell::Water));
}

#[test]
fn spec_dac_7_jumper_disconnect_is_miss_then_removed() {
    let (mut game, start) = started(3);
    let order = order_of(&start);
    to_prepare(&mut game);
    let effects = game.handle(Event::Leave(order[0]));
    assert!(announces(&effects).iter().any(
        |a| matches!(a, Announcement::Miss { player, points: -15, .. } if *player == order[0])
    ));
    assert!(!effects.contains(&Effect::SendToWaitingArea(order[0])));
    assert!(effects.contains(&Effect::ClearItems(order[0])));
    assert!(scoreboard_of(&game, order[0]).abandoned);
    assert_eq!(jumper(&game), order[1]);
    let mut seen = vec![order[1]];
    jump_to(&mut game, None);
    seen.push(jumper(&game));
    jump_to(&mut game, None);
    seen.push(jumper(&game));
    assert!(!seen.contains(&order[0]));
}

#[test]
fn spec_dac_8_waiting_player_leaves() {
    let (mut game, start) = started(3);
    let order = order_of(&start);
    jump_to(&mut game, Some(col(4, 4)));
    let earned = scoreboard_of(&game, order[0]).score;
    assert!(earned > 0);
    let effects = game.handle(Event::Leave(order[0]));
    assert!(effects.iter().any(|e| matches!(e, Effect::Scoreboard(_))));
    let s = scoreboard_of(&game, order[0]);
    assert!(s.abandoned);
    assert_eq!(s.score, earned);
    assert_eq!(jumper(&game), order[1]);
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(jumper(&game));
        jump_to(&mut game, None);
    }
    assert!(!seen.contains(&order[0]));
    assert_eq!(game.phase(), PhaseKind::Ended);
}

#[test]
fn waiting_player_before_jumper_in_order_keeps_position() {
    let (mut game, start) = started(4);
    let order = order_of(&start);
    jump_to(&mut game, None);
    jump_to(&mut game, None);
    assert_eq!(jumper(&game), order[2]);
    game.handle(Event::Leave(order[0]));
    assert_eq!(jumper(&game), order[2]);
    jump_to(&mut game, None);
    assert_eq!(jumper(&game), order[3]);
}

#[test]
fn spec_dac_9_last_cell_ends_game() {
    let pool = Pool::rectangle(col(0, 0), col(1, 0), 60).unwrap();
    let (mut game, _) = started_with(rules(), pool, 2, 3);
    jump_to(&mut game, Some(col(0, 0)));
    assert_eq!(game.phase(), PhaseKind::Playing);
    let effects = jump_to(&mut game, Some(col(1, 0)));
    assert_eq!(game.phase(), PhaseKind::Ended);
    assert!(finished(&effects).is_some());
}

#[test]
fn spec_dac_10_single_remaining_player_ends_game() {
    let (mut game, start) = started(2);
    let order = order_of(&start);
    let effects = game.handle(Event::Leave(order[1]));
    assert_eq!(game.phase(), PhaseKind::Ended);
    let result = finished(&effects).unwrap();
    assert_eq!(result.standings.len(), 2);
    assert!(!result.forced_start);
}

#[test]
fn spec_dac_10_jumper_leaving_ends_game_after_resolution() {
    let (mut game, start) = started(2);
    let order = order_of(&start);
    let effects = game.handle(Event::Leave(order[0]));
    assert_eq!(game.phase(), PhaseKind::Ended);
    assert!(
        announces(&effects)
            .iter()
            .any(|a| matches!(a, Announcement::Miss { .. }))
    );
    assert!(finished(&effects).is_some());
}

#[test]
fn force_start_alone_continues() {
    let mut game = Game::new(rules(), big_pool(), 9);
    join(&mut game, 1);
    let effects = game.handle(Event::ForceStart);
    assert_eq!(game.phase(), PhaseKind::Playing);
    assert!(effects.contains(&Effect::PhaseChanged(PhaseKind::Playing)));
    jump_to(&mut game, None);
    assert_eq!(game.phase(), PhaseKind::Playing);
    let effects = jump_to(&mut game, None);
    assert_eq!(game.phase(), PhaseKind::Ended);
    assert!(finished(&effects).is_some());
}

#[test]
fn force_start_flag_is_reported() {
    let mut game = Game::new(rules(), big_pool(), 9);
    assert!(game.handle(Event::ForceStart).is_empty());
    join(&mut game, 1);
    join(&mut game, 2);
    game.handle(Event::ForceStart);
    let effects = game.handle(Event::Stop);
    assert!(finished(&effects).unwrap().forced_start);
}

#[test]
fn spec_dac_11_leaving_countdown_returns_to_waiting() {
    let mut game = Game::new(rules(), big_pool(), 1);
    join(&mut game, 1);
    join(&mut game, 2);
    assert_eq!(game.phase(), PhaseKind::Countdown);
    let effects = game.handle(Event::Leave(pid(2)));
    assert_eq!(game.phase(), PhaseKind::Waiting);
    assert!(effects.contains(&Effect::Announce(Announcement::CountdownCancelled)));
    assert!(effects.contains(&Effect::PhaseChanged(PhaseKind::Waiting)));
    assert!(tick(&mut game, 100).is_empty());
}

#[test]
fn stop_in_countdown_returns_to_waiting() {
    let mut game = Game::new(rules(), big_pool(), 1);
    join(&mut game, 1);
    join(&mut game, 2);
    game.handle(Event::Stop);
    assert_eq!(game.phase(), PhaseKind::Waiting);
    assert!(game.handle(Event::Stop).is_empty());
}

#[test]
fn stop_in_playing_ends_with_results() {
    let (mut game, _) = started(3);
    let effects = game.handle(Event::Stop);
    assert_eq!(game.phase(), PhaseKind::Ended);
    assert!(finished(&effects).is_some());
    assert!(game.handle(Event::Stop).is_empty());
}

#[test]
fn spec_dac_12_tier_up() {
    let (mut game, _) = started(3);
    let first = jumper(&game);
    let other = pid(if first == pid(1) { 2 } else { 1 });
    assert!(game.handle(Event::TierUp(first)).is_empty());
    to_prepare(&mut game);
    assert!(game.handle(Event::TierUp(other)).is_empty());
    let effects = game.handle(Event::TierUp(first));
    let second = TierIndex::FIRST.next(&game.rules().tiers).unwrap();
    assert_eq!(game.jumper(), Some((first, second)));
    assert_eq!(effects.len(), 2);
    assert_eq!(
        effects[0],
        Effect::PlaceOnTier {
            player: first,
            tier: second
        }
    );
    assert!(matches!(
        effects[1],
        Effect::Announce(Announcement::PrepareTick { tier, .. }) if tier == second
    ));
    game.handle(Event::TierUp(first));
    let last = game.jumper().unwrap().1;
    assert_eq!(last.number(), 3);
    assert!(game.handle(Event::TierUp(first)).is_empty());
    assert_eq!(game.jumper().unwrap().1, last);
    game.handle(Event::LeftPlatform(first));
    assert!(game.handle(Event::TierUp(first)).is_empty());
}

#[test]
fn left_platform_requires_prepare_and_jumper() {
    let (mut game, _) = started(3);
    let first = jumper(&game);
    game.handle(Event::LeftPlatform(first));
    assert!(game.handle(Event::FallDamage(first)).is_empty());
    to_prepare(&mut game);
    game.handle(Event::LeftPlatform(pid(77)));
    assert!(game.handle(Event::FallDamage(first)).is_empty());
}

fn outcome_of(result: &MatchResult, player: PlayerId) -> MatchOutcome {
    result
        .outcomes
        .iter()
        .find(|(p, _)| *p == player)
        .unwrap()
        .1
}

#[test]
fn spec_dac_14_single_winner() {
    let mut r = rules();
    r.rounds = 1;
    let (mut game, start) = started_with(r, big_pool(), 2, 8);
    let order = order_of(&start);
    jump_to(&mut game, Some(col(4, 4)));
    let effects = jump_to(&mut game, None);
    let result = finished(&effects).unwrap();
    assert_eq!(outcome_of(result, order[0]), MatchOutcome::Win);
    assert_eq!(outcome_of(result, order[1]), MatchOutcome::Loss);
    assert_eq!(result.standings[0].player, order[0]);
}

#[test]
fn spec_dac_14_two_way_draw_and_a_loss() {
    let mut r = rules();
    r.rounds = 1;
    let (mut game, start) = started_with(r, big_pool(), 3, 8);
    let order = order_of(&start);
    jump_to(&mut game, Some(col(1, 1)));
    jump_to(&mut game, Some(col(6, 6)));
    let effects = jump_to(&mut game, None);
    let result = finished(&effects).unwrap();
    assert_eq!(outcome_of(result, order[0]), MatchOutcome::Draw);
    assert_eq!(outcome_of(result, order[1]), MatchOutcome::Draw);
    assert_eq!(outcome_of(result, order[2]), MatchOutcome::Loss);
}

#[test]
fn spec_dac_14_everyone_tied_is_a_draw() {
    let mut r = rules();
    r.rounds = 1;
    let (mut game, _) = started_with(r, big_pool(), 2, 8);
    jump_to(&mut game, None);
    let effects = jump_to(&mut game, None);
    let result = finished(&effects).unwrap();
    assert!(
        result
            .outcomes
            .iter()
            .all(|(_, o)| *o == MatchOutcome::Draw)
    );
}

#[test]
fn spec_dac_2_floor_in_game() {
    let play = |floor: Option<i32>| {
        let mut r = rules();
        r.scoring.score_floor = floor;
        let (mut game, _) = started_with(r, big_pool(), 2, 8);
        let player = jumper(&game);
        jump_to(&mut game, Some(col(4, 4)));
        jump_to(&mut game, None);
        jump_to(&mut game, None);
        assert_eq!(jumper(&game), player);
        to_prepare(&mut game);
        game.handle(Event::TierUp(player));
        game.handle(Event::TierUp(player));
        game.handle(Event::LeftPlatform(player));
        game.handle(Event::Impact {
            player,
            column: None,
        });
        scoreboard_of(&game, player).score
    };
    assert_eq!(play(Some(0)), 0);
    assert_eq!(play(None), -35);
}

#[test]
fn ended_returns_to_lobby_exactly_once_and_duration_is_counted() {
    let mut r = rules();
    r.rounds = 1;
    let (mut game, _) = started_with(r, big_pool(), 2, 8);
    let mut effects = jump_to(&mut game, None);
    effects.extend(jump_to(&mut game, None));
    let result = finished(&effects).unwrap();
    assert_eq!(result.duration_ticks, 2 + 2);
    let after = tick(&mut game, 10);
    assert_eq!(
        after
            .iter()
            .filter(|e| **e == Effect::ReturnAllToLobby)
            .count(),
        1
    );
    assert!(join(&mut game, 9).is_empty());
    assert!(game.handle(Event::Leave(pid(1))).is_empty());
}

fn colors_of(effects: &[Effect]) -> Vec<(PlayerId, PlayerColor)> {
    let order = order_of(effects);
    let board = effects
        .iter()
        .find_map(|e| match e {
            Effect::Scoreboard(view) if view.round == 1 => Some(view.clone()),
            _ => None,
        })
        .unwrap();
    order
        .iter()
        .map(|p| {
            (
                *p,
                board
                    .standings
                    .iter()
                    .find(|s| s.player == *p)
                    .unwrap()
                    .color,
            )
        })
        .collect()
}

#[test]
fn spec_dac_16_same_seed_same_draw() {
    let mut r = rules();
    r.max_players = 12;
    let (_, a) = started_with(r.clone(), big_pool(), 12, 1234);
    let (_, b) = started_with(r.clone(), big_pool(), 12, 1234);
    let (_, c) = started_with(r.clone(), big_pool(), 12, 99);
    assert_eq!(order_of(&a), order_of(&b));
    assert_eq!(colors_of(&a), colors_of(&b));
    assert_ne!((order_of(&a), colors_of(&a)), (order_of(&c), colors_of(&c)));
    let mut colors: Vec<PlayerColor> = colors_of(&a).into_iter().map(|(_, c)| c).collect();
    assert_eq!(colors.len(), 12);
    colors.sort();
    colors.dedup();
    assert_eq!(colors.len(), 12);
}

#[test]
fn spec_dac_16_zero_seed_is_valid() {
    let (_, a) = started_with(rules(), big_pool(), 4, 0);
    let (_, b) = started_with(rules(), big_pool(), 4, 0);
    assert_eq!(order_of(&a), order_of(&b));
}

fn arb_event() -> impl Strategy<Value = Event> {
    let player = 1u128..=4;
    let column = prop::option::of((-1i32..4, -1i32..4).prop_map(|(x, z)| col(x, z)));
    prop_oneof![
        8 => Just(Event::Tick),
        2 => (player.clone()).prop_map(|n| Event::Join { player: pid(n), name: format!("p{n}") }),
        1 => player.clone().prop_map(|n| Event::Leave(pid(n))),
        1 => Just(Event::ForceStart),
        1 => player.clone().prop_map(|n| Event::TierUp(pid(n))),
        3 => player.clone().prop_map(|n| Event::LeftPlatform(pid(n))),
        3 => (player.clone(), column).prop_map(|(n, column)| Event::Impact { player: pid(n), column }),
        1 => player.prop_map(|n| Event::FallDamage(pid(n))),
    ]
}

proptest! {
    #[test]
    fn spec_dac_15_plugged_matches_successes_and_water_never_rises(
        events in prop::collection::vec(arb_event(), 0..600),
        seed in any::<u64>(),
    ) {
        let pool = Pool::rectangle(col(0, 0), col(2, 2), 60).unwrap();
        let mut r = rules();
        r.max_players = 4;
        r.rounds = 3;
        let mut game = Game::new(r, pool.clone(), seed);
        let mut successes = 0usize;
        let mut water = pool.len();
        let mut returns = 0usize;
        for event in events {
            let effects = game.handle(event);
            for effect in &effects {
                match effect {
                    Effect::ResetPool => {
                        successes = 0;
                        water = pool.len();
                    }
                    Effect::Announce(Announcement::Success { .. }) => successes += 1,
                    Effect::ReturnAllToLobby => returns += 1,
                    _ => {}
                }
            }
            let plugged = pool
                .columns()
                .filter(|c| matches!(game.cell(*c), Some(Cell::Plugged(_))))
                .count();
            let now = pool.len() - plugged;
            prop_assert_eq!(plugged, successes);
            prop_assert!(now <= water);
            water = now;
            prop_assert!(returns <= 1);
        }
    }
}

#[test]
fn a_jumper_picks_any_tier_while_preparing() {
    let (mut game, _) = started(3);
    let first = jumper(&game);
    to_prepare(&mut game);
    let tiers = game.rules().tiers.clone();
    let third = TierIndex::from_number(3, &tiers).unwrap();
    let effects = game.handle(Event::ChooseTier {
        player: first,
        tier: third,
    });
    assert!(effects.contains(&Effect::PlaceOnTier {
        player: first,
        tier: third
    }));
    assert_eq!(game.jumper(), Some((first, third)));
    let effects = game.handle(Event::ChooseTier {
        player: first,
        tier: TierIndex::FIRST,
    });
    assert!(effects.contains(&Effect::PlaceOnTier {
        player: first,
        tier: TierIndex::FIRST
    }));
    assert!(
        game.handle(Event::ChooseTier {
            player: first,
            tier: TierIndex::FIRST
        })
        .is_empty()
    );
}

#[test]
fn only_the_preparing_jumper_picks_a_tier() {
    let (mut game, _) = started(3);
    let first = jumper(&game);
    let tiers = game.rules().tiers.clone();
    let second = TierIndex::from_number(2, &tiers).unwrap();
    assert!(
        game.handle(Event::ChooseTier {
            player: first,
            tier: second
        })
        .is_empty()
    );
    to_prepare(&mut game);
    let other = (1..=3).map(pid).find(|p| *p != first).unwrap();
    assert!(
        game.handle(Event::ChooseTier {
            player: other,
            tier: second
        })
        .is_empty()
    );
    game.handle(Event::LeftPlatform(first));
    assert!(
        game.handle(Event::ChooseTier {
            player: first,
            tier: second
        })
        .is_empty()
    );
}

#[test]
fn tier_numbers_outside_the_rules_do_not_exist() {
    let tiers = rules().tiers;
    assert_eq!(TierIndex::from_number(0, &tiers), None);
    assert_eq!(TierIndex::from_number(4, &tiers), None);
    assert_eq!(TierIndex::from_number(1, &tiers), Some(TierIndex::FIRST));
}

fn phases(effects: &[Effect]) -> Vec<PhaseView> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Scoreboard(view) => Some(view.phase.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_sidebar_clock_refreshes_every_second_while_playing() {
    let (mut game, _) = started(3);
    let effects = tick(&mut game, 20);
    assert!(phases(&effects).contains(&PhaseView::Playing { elapsed: 20 }));
    let effects = tick(&mut game, 19);
    assert!(phases(&effects).is_empty());
}

#[test]
fn the_countdown_view_counts_down_from_the_total() {
    let mut game = Game::new(rules(), big_pool(), 1);
    join(&mut game, 1);
    let effects = join(&mut game, 2);
    assert!(phases(&effects).contains(&PhaseView::Waiting { players: 2, min: 2 }));
    let effects = tick(&mut game, 20);
    assert!(phases(&effects).contains(&PhaseView::Countdown {
        remaining: 20,
        total: 40
    }));
}

#[test]
fn the_ended_view_names_the_winner() {
    let (mut game, _) = started(2);
    let first = jumper(&game);
    to_prepare(&mut game);
    game.handle(Event::LeftPlatform(first));
    jump_to(&mut game, Some(col(0, 0)));
    let effects = game.handle(Event::Stop);
    assert!(phases(&effects).contains(&PhaseView::Ended {
        winners: vec![first]
    }));
}
