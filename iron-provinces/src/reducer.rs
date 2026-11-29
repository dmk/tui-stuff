use crate::{
    action::Action,
    combat,
    command::{Command, GameAction},
    effect::Effect,
    rules,
    state::*,
};
use tui_dispatch::ReducerResult;

fn dispatch(action: Action) -> ReducerResult<Effect> {
    ReducerResult::effect(Effect::Dispatch(action))
}
fn pause(s: &mut AppState) {
    s.generation = s.generation.wrapping_add(1);
    s.progress_paused = true;
}
fn schedule(s: &AppState) -> ReducerResult<Effect> {
    let mut result = ReducerResult::changed();
    if !s.progress_paused && s.ready() && !s.save_busy {
        if let Some(command) = s.game.pending.front() {
            result.effects.push(Effect::Dispatch(Action::Advance {
                generation: s.generation,
                revision: s.game.revision,
                command: command.clone(),
            }));
        }
    }
    result
}
fn save(s: &mut AppState) -> ReducerResult<Effect> {
    if s.save_enabled {
        s.save_busy = true;
        ReducerResult::changed().with(Effect::Save(Box::new(s.game.clone())))
    } else {
        schedule(s)
    }
}
fn open(s: &mut AppState, prompt: Prompt) -> ReducerResult<Effect> {
    pause(s);
    s.prompt = prompt;
    ReducerResult::changed()
}

pub fn reducer(s: &mut AppState, action: Action) -> ReducerResult<Effect> {
    match action {
        Action::Advance {
            generation,
            revision,
            command,
        } => {
            if generation != s.generation
                || revision != s.game.revision
                || s.progress_paused
                || s.save_busy
                || !s.ready()
                || s.game.pending.front() != Some(&command)
            {
                return ReducerResult::unchanged();
            }
            return apply(s, command);
        }
        Action::PauseProgress => {
            pause(s);
            return ReducerResult::changed();
        }
        Action::ResumeProgress => {
            s.progress_paused = false;
            return schedule(s);
        }
        Action::ViewportResize { width, height } => {
            s.width = width;
            s.height = height;
            return schedule(s);
        }
        Action::Tick => {
            s.tick = s.tick.wrapping_add(1);
            return ReducerResult::changed();
        }
        Action::Saved => {
            s.save_busy = false;
            s.status = "Battle saved.".into();
            return if s.quit_after_save {
                ReducerResult::changed().with(Effect::Exit)
            } else {
                schedule(s)
            };
        }
        Action::SaveFailed(error) | Action::LoadFailed(error) => {
            s.save_busy = false;
            s.quit_after_save = false;
            s.status = error;
            return ReducerResult::changed();
        }
        Action::Loaded(game) => {
            if let Err(error) = crate::persist::validate(&game) {
                s.status = error;
                return ReducerResult::changed();
            }
            pause(s);
            s.game = *game;
            s.selected = None;
            s.intro.skip();
            s.prompt = Prompt::None;
            s.save_busy = false;
            s.progress_paused = false;
            s.cursor = s
                .game
                .battle
                .units
                .iter()
                .find(|u| u.faction == Faction::Player && u.regiment.strength > 0)
                .map_or(Pos::new(2, 3), |u| u.pos);
            return schedule(s);
        }
        Action::Quit => return ReducerResult::unchanged(),
        Action::SkipIntro => {
            s.intro.skip();
            return ReducerResult::changed();
        }
        Action::Save => return save(s),
        Action::Continue => return ReducerResult::effect(Effect::Load),
        _ => {}
    }
    if s.save_busy {
        return ReducerResult::unchanged();
    }
    if matches!(action, Action::OpenQuit) && s.prompt == Prompt::Quit {
        return ReducerResult::changed().with(Effect::Exit);
    }
    if matches!(action, Action::OpenQuit) {
        return open(s, Prompt::Quit);
    }
    if !s.ready() && s.prompt != Prompt::Quit {
        return ReducerResult::unchanged();
    }
    if s.prompt != Prompt::None {
        match action {
            Action::Cancel => {
                s.prompt = Prompt::None;
                s.progress_paused = false;
                return schedule(s);
            }
            Action::Confirm => {
                let prompt = s.prompt;
                s.prompt = Prompt::None;
                s.progress_paused = false;
                return match prompt {
                    Prompt::EndTurn => dispatch(Action::Game(GameAction::EndTurn)),
                    Prompt::Restart => {
                        let mut fresh = AppState::new(s.game.seed);
                        fresh.width = s.width;
                        fresh.height = s.height;
                        fresh.save_enabled = s.save_enabled;
                        fresh.generation = s.generation.wrapping_add(1);
                        *s = fresh;
                        save(s)
                    }
                    Prompt::Quit => {
                        s.quit_after_save = true;
                        if s.save_enabled {
                            save(s)
                        } else {
                            ReducerResult::changed().with(Effect::Exit)
                        }
                    }
                    _ => schedule(s),
                };
            }
            _ => return ReducerResult::unchanged(),
        }
    }
    match action {
        Action::CursorMove { dx, dy } => {
            s.cursor.x = (s.cursor.x as i16 + dx).clamp(0, 11) as u16;
            s.cursor.y = (s.cursor.y as i16 + dy).clamp(0, 7) as u16;
            s.status.clear();
        }
        Action::Confirm => {
            if s.game.scene != Scene::Battle {
                return open(s, Prompt::Restart);
            }
            if s.intro.active && s.intro.welcome {
                s.intro.welcome = false;
                return ReducerResult::changed();
            }
            if s.intro.active && s.intro.complete() {
                s.intro.skip();
                return ReducerResult::changed();
            }
            if let Some(u) = s.game.battle.units.iter().find(|u| {
                u.pos == s.cursor
                    && u.faction == Faction::Player
                    && u.regiment.strength > 0
                    && !u.done
            }) {
                if s.selected != Some(u.regiment.id) {
                    s.selected = Some(u.regiment.id);
                    s.intro.selected = true;
                    s.status.clear();
                    return ReducerResult::changed();
                }
            }
            if let Some(action) = pointed_action(s) {
                return dispatch(Action::Game(action));
            }
            s.status = if s.selected.is_none() {
                "Select a blue unit with Enter."
            } else {
                "Choose a green destination or an enemy within attack range."
            }
            .into();
        }
        Action::Cancel => {
            if s.selected.take().is_none() {
                return open(s, Prompt::Help);
            }
        }
        Action::Help => return open(s, Prompt::Help),
        Action::CycleUnit => {
            if s.intro.active {
                s.intro.skip();
            } else {
                let ready: Vec<_> = s
                    .game
                    .battle
                    .units
                    .iter()
                    .filter(|u| u.faction == Faction::Player && !u.done && u.regiment.strength > 0)
                    .collect();
                let index = ready
                    .iter()
                    .position(|u| Some(u.regiment.id) == s.selected)
                    .map_or(0, |i| (i + 1) % ready.len().max(1));
                if let Some(u) = ready.get(index) {
                    s.selected = Some(u.regiment.id);
                    s.cursor = u.pos;
                }
            }
        }
        Action::EndTurnRequested => {
            if s.game.scene == Scene::Battle
                && s.game.battle.side == Faction::Player
                && s.game.pending.is_empty()
            {
                return open(s, Prompt::EndTurn);
            }
        }
        Action::Restart => return open(s, Prompt::Restart),
        Action::Game(action) => return apply(s, Command::new(Faction::Player, action)),
        _ => return ReducerResult::unchanged(),
    }
    ReducerResult::changed()
}

pub fn pointed_action(s: &AppState) -> Option<GameAction> {
    if s.game.scene != Scene::Battle
        || s.game.battle.side != Faction::Player
        || !s.game.pending.is_empty()
    {
        return None;
    }
    let id = s.selected?;
    let unit = combat::unit(&s.game.battle, id)?;
    if unit.done || unit.faction != Faction::Player {
        return None;
    }
    if let Some(target) = s
        .game
        .battle
        .units
        .iter()
        .find(|u| u.pos == s.cursor && u.faction != Faction::Player && u.regiment.strength > 0)
    {
        return combat::damage_range(&s.game.battle, id, target.regiment.id).map(|_| {
            GameAction::Attack {
                unit: id,
                target: target.regiment.id,
            }
        });
    }
    (unit.pos != s.cursor && combat::destinations(&s.game.battle, id).contains(&s.cursor))
        .then_some(GameAction::Move {
            unit: id,
            to: s.cursor,
        })
}

fn apply(s: &mut AppState, command: Command) -> ReducerResult<Effect> {
    match rules::evaluate(&s.game, command.actor, &command.action) {
        Err(error) => {
            s.status = error;
            ReducerResult::changed()
        }
        Ok(next) => {
            s.game = next;
            s.status.clear();
            if command.actor == Faction::Player {
                s.intro.observe(&command.action);
            }
            if s.selected
                .is_some_and(|id| combat::unit(&s.game.battle, id).is_none_or(|u| u.done))
            {
                s.selected = None;
            }
            if s.game.pending.is_empty() {
                save(s)
            } else {
                schedule(s)
            }
        }
    }
}
