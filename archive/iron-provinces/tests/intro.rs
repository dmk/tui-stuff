mod common;
use common::reducer;
use iron_provinces::{action::Action, command::GameAction, state::*};
#[test]
fn intro_teaches_real_actions_and_finishes_without_changing_rules() {
    let mut s = AppState::new(123);
    let before = s.game.clone();
    reducer(&mut s, Action::Confirm);
    assert!(!s.intro.welcome);
    assert_eq!(s.game, before);
    reducer(&mut s, Action::Confirm);
    assert_eq!(s.selected, Some(0));
    assert!(s.intro.selected);
    assert_eq!(s.game, before);
    for _ in 0..3 {
        reducer(&mut s, Action::CursorMove { dx: 1, dy: 0 });
    }
    reducer(&mut s, Action::Confirm);
    assert!(s.intro.moved);
    assert_eq!(s.game.battle.units[0].pos, Pos::new(5, 3));
    reducer(&mut s, Action::CursorMove { dx: 1, dy: 0 });
    reducer(&mut s, Action::Confirm);
    assert!(s.intro.attacked);
    reducer(&mut s, Action::EndTurnRequested);
    assert_eq!(s.prompt, Prompt::EndTurn);
    reducer(&mut s, Action::Confirm);
    assert!(s.intro.complete());
    assert_eq!(s.game.battle.side, Faction::Player);
    assert_eq!(s.game.battle.round, 2);
    let before = s.game.clone();
    reducer(&mut s, Action::Confirm);
    assert!(!s.intro.active);
    assert_eq!(s.game, before);
}
#[test]
fn skip_is_available_at_every_lesson_and_never_changes_the_battle() {
    for step in 0..5 {
        let mut s = AppState::new(123);
        s.intro.welcome = step == 0;
        s.intro.selected = step > 1;
        s.intro.moved = step > 2;
        s.intro.attacked = step > 3;
        let before = s.game.clone();
        reducer(&mut s, Action::SkipIntro);
        assert!(!s.intro.active);
        assert_eq!(s.game, before);
    }
}
#[test]
fn rejected_actions_and_key_presses_do_not_complete_lessons() {
    let mut s = AppState::new(1);
    reducer(&mut s, Action::Confirm);
    let before = s.game.clone();
    reducer(
        &mut s,
        Action::Game(GameAction::Move {
            unit: 0,
            to: Pos::new(11, 7),
        }),
    );
    assert!(!s.intro.moved);
    assert!(!s.status.is_empty());
    assert_eq!(s.game, before);
    reducer(&mut s, Action::CursorMove { dx: 1, dy: 0 });
    assert!(!s.intro.selected);
}
#[test]
fn ending_a_turn_early_does_not_softlock_the_intro() {
    let mut s = AppState::new(123);
    s.intro.welcome = false;
    reducer(&mut s, Action::Game(GameAction::EndTurn));
    assert!(s.intro.ended);
    assert!(!s.intro.complete());
    assert!(s.intro.lesson().0.contains("SELECT"));
    reducer(&mut s, Action::SkipIntro);
    assert!(!s.intro.active);
}

#[test]
fn tab_skips_guidance_even_during_a_confirmation() {
    use crossterm::event::{KeyCode, KeyEvent};
    use tui_dispatch::EventKind;
    let mut s = AppState::new(123);
    s.prompt = Prompt::EndTurn;
    let before = s.game.clone();
    let outcome = iron_provinces::ui::map_event(&EventKind::Key(KeyEvent::from(KeyCode::Tab)), &s);
    assert_eq!(outcome.actions, vec![Action::SkipIntro]);
    reducer(&mut s, Action::SkipIntro);
    assert!(!s.intro.active);
    assert_eq!(s.game, before);
}
