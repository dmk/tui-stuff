//! Guidance observes accepted actions. It never changes combat or blocks legal play.
use crate::command::GameAction;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Intro {
    pub active: bool,
    pub welcome: bool,
    pub selected: bool,
    pub moved: bool,
    pub attacked: bool,
    pub ended: bool,
}
impl Default for Intro {
    fn default() -> Self {
        Self {
            active: true,
            welcome: true,
            selected: false,
            moved: false,
            attacked: false,
            ended: false,
        }
    }
}
impl Intro {
    pub fn skip(&mut self) {
        self.active = false;
        self.welcome = false;
    }
    pub fn observe(&mut self, action: &GameAction) {
        if !self.active || self.welcome {
            return;
        }
        match action {
            GameAction::Move { .. } => self.moved = true,
            GameAction::Attack { .. } => self.attacked = true,
            GameAction::EndTurn => self.ended = true,
            _ => {}
        }
    }
    pub fn complete(&self) -> bool {
        self.selected && self.moved && self.attacked && self.ended
    }
    pub fn lesson(&self) -> (&'static str, &'static str) {
        if self.welcome {
            ("ONE BATTLE", "Defeat the enemy. Keep one formation alive.")
        } else if !self.selected {
            ("SELECT", "Choose a blue formation and press Enter.")
        } else if !self.moved {
            ("MOVE", "Green tiles show your reach. Move beside an enemy.")
        } else if !self.attacked {
            ("ATTACK", "Point at an enemy to preview an attack.")
        } else if !self.ended {
            (
                "END TURN",
                "Command your archer, or press Space to end the turn.",
            )
        } else {
            ("READY", "You're ready. Press Enter to dismiss the guide.")
        }
    }
}
