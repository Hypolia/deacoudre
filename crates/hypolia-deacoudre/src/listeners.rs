use deacoudre_domain::{Column, Event, PlayerId};
use rspigot_plugin::{EntityDamageCause, Position};
use uuid::Uuid;

use crate::arena::Layout;
use crate::snapshot::GameSnapshot;

pub fn move_events(
    layout: &Layout,
    snapshot: &GameSnapshot,
    mover: Uuid,
    from: Position,
    to: Position,
) -> Vec<Event> {
    let Some((jumper, tier)) = snapshot.jumper else {
        return Vec::new();
    };
    if jumper != PlayerId(mover) {
        return Vec::new();
    }
    let mut events = Vec::new();
    let tier_y = layout.tier_stand_y(tier);
    if left_platform(layout, tier_y, to) && !left_platform(layout, tier_y, from) {
        events.push(Event::LeftPlatform(jumper));
    }
    if let Some(column) = impact(layout, to) {
        events.push(Event::Impact {
            player: jumper,
            column,
        });
    }
    events
}

pub fn left_platform(layout: &Layout, tier_y: f64, to: Position) -> bool {
    let (center_x, center_z) = layout.platform_center();
    let distance = (to.x - center_x).hypot(to.z - center_z);
    to.y < tier_y - 1.5 || distance > layout.platform_radius()
}

pub fn impact(layout: &Layout, feet: Position) -> Option<Option<Column>> {
    if feet.y >= f64::from(layout.y_water() + 1) {
        return None;
    }
    let x = feet.x.floor() as i32;
    let z = feet.z.floor() as i32;
    Some(layout.in_pool(x, z).then_some(Column { x, z }))
}

pub fn fall_damage_event(
    snapshot: &GameSnapshot,
    victim: Uuid,
    cause: EntityDamageCause,
) -> Option<Event> {
    let (jumper, _) = snapshot.jumper?;
    (cause == EntityDamageCause::Fall && jumper == PlayerId(victim))
        .then_some(Event::FallDamage(jumper))
}

#[cfg(test)]
mod tests {
    use deacoudre_domain::{PhaseKind, TierIndex};

    use super::*;
    use crate::arena::ArenaSettings;

    fn layout() -> Layout {
        Layout::new(ArenaSettings::default())
    }

    fn pos(x: f64, y: f64, z: f64) -> Position {
        Position { x, y, z }
    }

    fn on_platform() -> Position {
        pos(0.5, 90.0, -4.5)
    }

    fn jumping(id: Uuid) -> GameSnapshot {
        GameSnapshot {
            phase: PhaseKind::Playing,
            jumper: Some((PlayerId(id), TierIndex::FIRST)),
            ending: false,
        }
    }

    #[test]
    fn spec_dac_18_feet_below_the_surface_in_a_water_column_is_a_successful_impact() {
        let id = Uuid::from_u128(1);
        let events = move_events(
            &layout(),
            &jumping(id),
            id,
            on_platform(),
            pos(1.5, 64.5, -2.2),
        );
        assert_eq!(
            events.last(),
            Some(&Event::Impact {
                player: PlayerId(id),
                column: Some(Column { x: 1, z: -3 }),
            })
        );
    }

    #[test]
    fn spec_dac_18_feet_below_the_surface_on_the_border_is_a_miss() {
        let id = Uuid::from_u128(1);
        let events = move_events(
            &layout(),
            &jumping(id),
            id,
            on_platform(),
            pos(5.5, 64.5, 0.5),
        );
        assert_eq!(
            events.last(),
            Some(&Event::Impact {
                player: PlayerId(id),
                column: None,
            })
        );
    }

    #[test]
    fn spec_dac_18_negative_coordinates_floor_towards_the_pool() {
        let id = Uuid::from_u128(1);
        let events = move_events(
            &layout(),
            &jumping(id),
            id,
            on_platform(),
            pos(-0.2, 64.9, -0.2),
        );
        assert_eq!(
            events.last(),
            Some(&Event::Impact {
                player: PlayerId(id),
                column: Some(Column { x: -1, z: -1 }),
            })
        );
    }

    #[test]
    fn spec_dac_18_the_surface_itself_is_not_an_impact_yet() {
        assert_eq!(impact(&layout(), pos(0.5, 65.0, 0.5)), None);
        assert_eq!(impact(&layout(), pos(0.5, 65.5, 0.5)), None);
        assert!(impact(&layout(), pos(0.5, 64.99, 0.5)).is_some());
    }

    #[test]
    fn spec_dac_18_the_pool_edges_are_inside() {
        let layout = layout();
        assert_eq!(
            impact(&layout, pos(-3.5, 60.0, 4.5)),
            Some(Some(Column { x: -4, z: 4 }))
        );
        assert_eq!(impact(&layout, pos(5.0, 60.0, 0.5)), Some(None));
        assert_eq!(impact(&layout, pos(0.5, 60.0, -4.9)), Some(None));
    }

    #[test]
    fn only_the_jumper_produces_events() {
        let jumper = Uuid::from_u128(1);
        let other = Uuid::from_u128(2);
        assert!(
            move_events(
                &layout(),
                &jumping(jumper),
                other,
                on_platform(),
                pos(0.0, 10.0, 0.0)
            )
            .is_empty()
        );
        assert!(
            move_events(
                &layout(),
                &GameSnapshot::default(),
                jumper,
                on_platform(),
                pos(0.0, 10.0, 0.0)
            )
            .is_empty()
        );
    }

    #[test]
    fn staying_on_the_platform_produces_nothing() {
        let id = Uuid::from_u128(1);
        let events = move_events(
            &layout(),
            &jumping(id),
            id,
            on_platform(),
            pos(0.5, 90.0, -4.5),
        );
        assert!(events.is_empty());
    }

    #[test]
    fn dropping_more_than_one_and_a_half_blocks_leaves_the_platform() {
        let layout = layout();
        assert!(!left_platform(&layout, 80.0, pos(0.5, 78.6, -4.5)));
        assert!(left_platform(&layout, 80.0, pos(0.5, 78.4, -4.5)));
    }

    #[test]
    fn walking_beyond_the_platform_radius_leaves_the_platform() {
        let layout = layout();
        assert!(!left_platform(&layout, 80.0, pos(3.4, 80.0, -4.5)));
        assert!(left_platform(&layout, 80.0, pos(3.6, 80.0, -4.5)));
        assert!(left_platform(&layout, 80.0, pos(0.5, 80.0, -1.4)));
    }

    #[test]
    fn moving_on_the_deck_while_waiting_for_the_turn_is_not_leaving_a_platform() {
        let id = Uuid::from_u128(1);
        let deck = pos(0.5, 66.0, 8.5);
        let events = move_events(&layout(), &jumping(id), id, deck, pos(1.5, 66.0, 8.5));
        assert!(events.is_empty());
    }

    #[test]
    fn a_player_already_off_the_platform_does_not_repeat_left_platform() {
        let id = Uuid::from_u128(1);
        let events = move_events(
            &layout(),
            &jumping(id),
            id,
            pos(0.5, 72.0, -3.5),
            pos(0.5, 70.0, -3.5),
        );
        assert!(events.is_empty());
    }

    #[test]
    fn leaving_the_platform_sends_left_platform() {
        let id = Uuid::from_u128(1);
        let events = move_events(
            &layout(),
            &jumping(id),
            id,
            on_platform(),
            pos(0.5, 70.0, -3.5),
        );
        assert_eq!(events, vec![Event::LeftPlatform(PlayerId(id))]);
    }

    #[test]
    fn a_fall_hurting_the_jumper_is_reported() {
        let id = Uuid::from_u128(1);
        assert_eq!(
            fall_damage_event(&jumping(id), id, EntityDamageCause::Fall),
            Some(Event::FallDamage(PlayerId(id)))
        );
    }

    #[test]
    fn other_damage_and_other_victims_are_not_reported() {
        let id = Uuid::from_u128(1);
        let other = Uuid::from_u128(2);
        assert_eq!(
            fall_damage_event(&jumping(id), other, EntityDamageCause::Fall),
            None
        );
        assert_eq!(
            fall_damage_event(&jumping(id), id, EntityDamageCause::Fire),
            None
        );
        assert_eq!(
            fall_damage_event(&GameSnapshot::default(), id, EntityDamageCause::Fall),
            None
        );
    }
}
