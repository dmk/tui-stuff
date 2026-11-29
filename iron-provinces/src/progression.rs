//! Choose actions without executing them. Rules may emit additional branches.
use crate::{
    ai, combat,
    command::{Command, GameAction},
    state::*,
};
pub fn after(state: &GameState) -> Vec<Command> {
    if state.scene != Scene::Battle {
        return vec![];
    }
    let battle = &state.battle;
    let action = if combat::winner(battle).is_some() {
        Some(GameAction::FinishBattle)
    } else if combat::side_finished(battle) {
        Some(GameAction::EndTurn)
    } else if battle.side == Faction::Rival {
        battle
            .units
            .iter()
            .filter(|u| u.faction == battle.side && !u.done && u.regiment.strength > 0)
            .map(|u| u.regiment.id)
            .min()
            .and_then(|id| ai::order(state, id))
    } else {
        None
    };
    action
        .into_iter()
        .map(|action| Command::new(battle.side, action))
        .collect()
}
