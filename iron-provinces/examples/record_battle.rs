use iron_provinces::{
    action::Action, ai, command::GameAction, effect::Effect, reducer::reducer, state::*,
};
fn main() {
    let seed = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(123);
    let mut state = AppState::new(seed);
    let mut inputs = vec![Action::SkipIntro];
    reducer(&mut state, Action::SkipIntro);
    for _ in 0..200 {
        if state.game.scene != Scene::Battle {
            break;
        }
        let b = &state.game.battle;
        let id = b
            .units
            .iter()
            .filter(|u| u.faction == Faction::Player && !u.done && u.regiment.strength > 0)
            .map(|u| u.regiment.id)
            .min()
            .unwrap();
        let action = Action::Game(if std::env::args().nth(2).as_deref() == Some("defeat") {
            GameAction::Surrender
        } else {
            ai::order(&state.game, id).unwrap()
        });
        inputs.push(action.clone());
        let mut queue = std::collections::VecDeque::from([action]);
        while let Some(action) = queue.pop_front() {
            for effect in reducer(&mut state, action).effects {
                if let Effect::Dispatch(next) = effect {
                    queue.push_back(next);
                }
            }
        }
    }
    eprintln!(
        "{:?}, turn {}, {} player actions",
        state.game.scene,
        state.game.battle.round,
        inputs.len()
    );
    println!("{}", serde_json::to_string_pretty(&inputs).unwrap());
}
