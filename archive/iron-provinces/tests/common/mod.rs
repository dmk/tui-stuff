use iron_provinces::{action::Action, effect::Effect, state::AppState};
use std::collections::VecDeque;
use tui_dispatch::ReducerResult;
pub fn reducer(state: &mut AppState, action: Action) -> ReducerResult<Effect> {
    let mut result = ReducerResult::unchanged();
    let mut queue = VecDeque::from([action]);
    let mut count = 0;
    while let Some(action) = queue.pop_front() {
        count += 1;
        assert!(count < 1000, "follow-up chain did not finish");
        let step = iron_provinces::reducer::reducer(state, action);
        result.changed |= step.changed;
        for effect in step.effects {
            match effect {
                Effect::Dispatch(next) => queue.push_back(next),
                other => result.effects.push(other),
            }
        }
    }
    result
}
