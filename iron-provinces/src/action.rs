use crate::{
    command::{Command, GameAction},
    state::*,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[derive(tui_dispatch::Action, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[action(infer_categories)]
pub enum Action {
    CursorMove {
        dx: i16,
        dy: i16,
    },
    Confirm,
    Cancel,
    CycleUnit,
    SkipIntro,
    Help,
    EndTurnRequested,
    Restart,
    OpenQuit,
    Game(GameAction),
    Advance {
        generation: u64,
        revision: u64,
        command: Command,
    },
    PauseProgress,
    ResumeProgress,
    Save,
    Saved,
    SaveFailed(String),
    Continue,
    Loaded(Box<GameState>),
    LoadFailed(String),
    ViewportResize {
        width: u16,
        height: u16,
    },
    Tick,
    Quit,
}
