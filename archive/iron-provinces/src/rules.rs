//! Pure, ordered rules. No terminal state, filesystem access, clocks or tasks.
//!
//! Validate against the input first, then fold one owned working copy through
//! the rules. Rejection drops that copy, including any RNG draws. The caller
//! commits only a successful result and runs effects through tui-dispatch.
use crate::{
    combat,
    command::{Command, GameAction},
    progression,
    state::*,
};

pub type RuleResult<T = ()> = Result<T, String>;

pub trait Rule {
    fn check(&self, _state: &GameState, _command: &Command) -> RuleResult {
        Ok(())
    }
    fn apply(&self, state: GameState, _command: &Command) -> RuleResult<GameState> {
        Ok(state)
    }
    fn follow_ups(&self, _state: &GameState, _command: &Command) -> Vec<Command> {
        Vec::new()
    }
}

/// A custom rule can veto an action before any rule changes state. Application
/// failures also roll back the whole action; the input is never mutated.
pub fn evaluate_with(
    state: &GameState,
    command: &Command,
    rules: &[&dyn Rule],
) -> RuleResult<GameState> {
    if state
        .pending
        .front()
        .is_some_and(|pending| pending != command)
    {
        return Err("A follow-up command is pending.".into());
    }
    for rule in rules {
        rule.check(state, command)?;
    }
    let mut working = state.clone();
    working.pending.pop_front();
    let mut next = rules
        .iter()
        .try_fold(working, |state, rule| rule.apply(state, command))?;
    next.revision = next
        .revision
        .checked_add(1)
        .ok_or("Command revision overflow.")?;
    next.last_command = Some(command.clone());
    // Effects are collected only after every transformation succeeds. Existing
    // siblings stay ahead of newly emitted children: deterministic FIFO order.
    let children: Vec<_> = rules
        .iter()
        .flat_map(|rule| rule.follow_ups(&next, command))
        .map(|mut child| {
            child.caused_by = Some(next.revision);
            child
        })
        .collect();
    next.pending.extend(children);
    Ok(next)
}

pub fn evaluate(state: &GameState, actor: Faction, action: &GameAction) -> RuleResult<GameState> {
    if state.pending.is_empty() && matches!(action, GameAction::FinishBattle) {
        return Err("Battle completion requires a pending action.".into());
    }
    let command = state
        .pending
        .front()
        .filter(|c| c.actor == actor && &c.action == action)
        .cloned()
        .unwrap_or_else(|| Command::new(actor, action.clone()));
    evaluate_with(state, &command, &RULES)
}

pub struct Phase;
pub struct Movement;
pub struct Attack;
pub struct Wait;
pub struct TurnEnd;
pub struct Surrender;
pub struct Completion;
pub struct FollowUps;
pub const RULES: [&dyn Rule; 8] = [
    &Phase,
    &Movement,
    &Attack,
    &Wait,
    &TurnEnd,
    &Surrender,
    &Completion,
    &FollowUps,
];

impl Rule for Phase {
    fn check(&self, state: &GameState, command: &Command) -> RuleResult {
        if state.scene != Scene::Battle {
            return Err("This battle is over. Press Enter to play again.".into());
        }
        if state.battle.side != command.actor && !matches!(command.action, GameAction::Surrender) {
            return Err("Wait for your turn.".into());
        }
        Ok(())
    }
}
impl Rule for Movement {
    fn apply(&self, mut state: GameState, command: &Command) -> RuleResult<GameState> {
        if let GameAction::Move { unit, to } = command.action {
            combat::move_unit(&mut state.battle, unit, to)?;
        }
        Ok(state)
    }
}
impl Rule for Attack {
    fn apply(&self, mut state: GameState, command: &Command) -> RuleResult<GameState> {
        if let GameAction::Attack { unit, target } = command.action {
            combat::attack(&mut state, unit, target)?;
        }
        Ok(state)
    }
}
impl Rule for Wait {
    fn apply(&self, mut state: GameState, command: &Command) -> RuleResult<GameState> {
        if let GameAction::Wait(unit) = command.action {
            combat::wait(&mut state.battle, unit)?;
        }
        Ok(state)
    }
}
impl Rule for TurnEnd {
    fn apply(&self, mut state: GameState, command: &Command) -> RuleResult<GameState> {
        if matches!(command.action, GameAction::EndTurn) {
            combat::next_side(&mut state.battle);
        }
        Ok(state)
    }
}
impl Rule for Surrender {
    fn apply(&self, mut state: GameState, command: &Command) -> RuleResult<GameState> {
        if matches!(command.action, GameAction::Surrender) {
            for u in &mut state.battle.units {
                if u.faction == command.actor {
                    u.regiment.strength = 0;
                }
            }
        }
        Ok(state)
    }
}
impl Rule for Completion {
    fn apply(&self, mut state: GameState, command: &Command) -> RuleResult<GameState> {
        if matches!(command.action, GameAction::FinishBattle) {
            let winner = combat::winner(&state.battle).ok_or("The battle is not over.")?;
            state.scene = if winner == Faction::Player {
                Scene::Victory
            } else {
                Scene::Defeat
            };
            state.note(if winner == Faction::Player {
                "Victory. The enemy force has been defeated."
            } else {
                "Defeat. Your force has been lost."
            });
        }
        Ok(state)
    }
}
impl Rule for FollowUps {
    fn follow_ups(&self, state: &GameState, _command: &Command) -> Vec<Command> {
        progression::after(state)
    }
}
