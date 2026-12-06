use iron_provinces::{
    action::Action, command::GameAction, effect::Effect, persist, reducer::reducer, state::*,
};
use std::{collections::VecDeque, fs};
fn actions(effects: Vec<Effect>) -> Vec<Action> {
    effects
        .into_iter()
        .filter_map(|e| match e {
            Effect::Dispatch(a) => Some(a),
            _ => None,
        })
        .collect()
}
#[test]
fn full_battle_is_cancellable_and_resumable_at_every_action() {
    let directory = std::env::temp_dir().join(format!("iron-battle-flow-{}", std::process::id()));
    let path = directory.join("battle.json");
    let inputs: Vec<Action> =
        serde_json::from_str(include_str!("../scenarios/victory.json")).unwrap();
    let mut s = AppState::new(123);
    let mut inspected = 0;
    for input in inputs {
        let mut queue = VecDeque::from([input]);
        while let Some(action) = queue.pop_front() {
            let before = s.clone();
            let effects = reducer(&mut s, action.clone()).effects;
            assert!(s.status.is_empty(), "{}", s.status);
            if matches!(action, Action::Advance { .. }) {
                inspected += 1;
                let mut paused = before.clone();
                reducer(&mut paused, Action::PauseProgress);
                let game = paused.game.clone();
                reducer(&mut paused, action.clone());
                assert_eq!(paused.game, game);
                let resume =
                    actions(reducer(&mut paused, Action::ResumeProgress).effects).remove(0);
                reducer(&mut paused, resume);
                assert_eq!(paused.game, s.game);
                persist::save(&path, &before.game).unwrap();
                let restored = persist::load(&path).unwrap();
                let mut loaded = before.clone();
                let resume =
                    actions(reducer(&mut loaded, Action::Loaded(Box::new(restored))).effects)
                        .remove(0);
                let game = loaded.game.clone();
                reducer(&mut loaded, action.clone());
                assert_eq!(loaded.game, game);
                reducer(&mut loaded, resume);
                assert_eq!(loaded.game, s.game);
                let once = s.game.clone();
                reducer(&mut s, action);
                assert_eq!(s.game, once);
            }
            queue.extend(actions(effects));
            assert!(inspected < 500);
        }
    }
    assert_eq!(s.game.scene, Scene::Victory);
    assert!(inspected > 10);
    let _ = fs::remove_dir_all(directory);
}
#[test]
fn finishing_a_battle_remains_an_explicit_traced_action() {
    let mut s = AppState::new(1);
    let result = reducer(&mut s, Action::Game(GameAction::Surrender));
    assert_eq!(s.game.scene, Scene::Battle);
    assert_eq!(
        s.game.pending.front().unwrap().action,
        GameAction::FinishBattle
    );
    let next = actions(result.effects).remove(0);
    reducer(&mut s, next);
    assert_eq!(s.game.scene, Scene::Defeat);
    assert_eq!(s.game.last_command.unwrap().caused_by, Some(1));
}
