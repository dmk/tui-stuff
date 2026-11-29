use iron_provinces::{combat, command::GameAction, rules, state::*};
#[test]
fn movement_and_attacks_are_previewable_without_spending_rng() {
    let game = GameState::new(123);
    let mut next = rules::evaluate(
        &game,
        Faction::Player,
        &GameAction::Move {
            unit: 0,
            to: Pos::new(5, 3),
        },
    )
    .unwrap();
    assert_eq!(next.rng_state, game.rng_state);
    assert!(combat::damage_range(&next.battle, 0, 2).is_some());
    let before = next.clone();
    assert!(rules::evaluate(
        &next,
        Faction::Player,
        &GameAction::Move {
            unit: 0,
            to: Pos::new(4, 3)
        }
    )
    .is_err());
    assert_eq!(next, before);
    next = rules::evaluate(
        &next,
        Faction::Player,
        &GameAction::Attack { unit: 0, target: 2 },
    )
    .unwrap();
    assert!((7..=9).contains(&next.battle.units[2].regiment.strength));
    assert!(next.battle.units[0].done);
    assert!(rules::evaluate(
        &next,
        Faction::Player,
        &GameAction::Attack { unit: 0, target: 2 }
    )
    .is_err());
}
#[test]
fn ranged_units_cannot_fire_adjacent_and_terrain_and_occupancy_matter() {
    let mut game = GameState::new(1);
    game.battle.units[1].pos = Pos::new(5, 3);
    assert!(combat::damage_range(&game.battle, 1, 2).is_none());
    assert!(combat::move_unit(&mut game.battle, 0, Pos::new(5, 3)).is_err());
    game.battle.units[1].pos = Pos::new(4, 3);
    let range = combat::damage_range(&game.battle, 1, 2).unwrap();
    assert_eq!(range, (4, 6));
    game.battle.terrain[Pos::new(6, 3).index()] = Terrain::Forest;
    assert_eq!(combat::damage_range(&game.battle, 1, 2), Some((3, 5)));
}
#[test]
fn wrong_side_and_finished_battles_reject_commands() {
    let game = GameState::new(1);
    assert!(rules::evaluate(
        &game,
        Faction::Rival,
        &GameAction::Move {
            unit: 2,
            to: Pos::new(5, 3)
        }
    )
    .is_err());
    let mut game = game;
    game.scene = Scene::Defeat;
    assert!(rules::evaluate(&game, Faction::Player, &GameAction::EndTurn).is_err());
}
