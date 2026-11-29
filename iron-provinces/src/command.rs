//! Commands understood by the game. Terminal input and file operations live elsewhere.
use crate::state::{Faction, Pos};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum GameAction {
    Move { unit: u32, to: Pos },
    Attack { unit: u32, target: u32 },
    Wait(u32),
    EndTurn,
    Surrender,
    FinishBattle,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Command {
    pub actor: Faction,
    pub action: GameAction,
    pub caused_by: Option<u64>,
}

impl Command {
    pub fn new(actor: Faction, action: GameAction) -> Self {
        Self {
            actor,
            action,
            caused_by: None,
        }
    }
}
