use crate::{combat, setup, state::*};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const SAVE_VERSION: u32 = 4;
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SaveGame {
    pub version: u32,
    pub game: GameState,
}
pub fn default_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("iron-provinces/battle.json")
}
pub fn validate(game: &GameState) -> Result<(), String> {
    setup::validate(&game.battle)?;
    if game.log.len() > 80
        || game
            .pending
            .iter()
            .any(|c| c.caused_by.is_none_or(|id| id > game.revision))
        || game
            .last_command
            .as_ref()
            .is_some_and(|c| c.caused_by.is_some_and(|id| id >= game.revision))
    {
        return Err("Invalid action history.".into());
    }
    let winner = combat::winner(&game.battle);
    match game.scene {
        Scene::Victory if winner != Some(Faction::Player) => {
            return Err("Invalid victory state.".into())
        }
        Scene::Defeat if winner != Some(Faction::Rival) => {
            return Err("Invalid defeat state.".into())
        }
        Scene::Battle
            if winner.is_some()
                && !game.pending.front().is_some_and(|c| {
                    matches!(c.action, crate::command::GameAction::FinishBattle)
                }) =>
        {
            return Err("Missing battle completion action.".into())
        }
        _ => {}
    }
    if let Some(command) = game.pending.front() {
        crate::rules::evaluate(game, command.actor, &command.action)?;
    }
    Ok(())
}
pub fn load(path: &Path) -> Result<GameState, String> {
    let data = fs::read(path).map_err(|e| format!("Cannot read battle: {e}"))?;
    let json: serde_json::Value =
        serde_json::from_slice(&data).map_err(|e| format!("Invalid save JSON: {e}"))?;
    if json.get("version").and_then(serde_json::Value::as_u64) != Some(SAVE_VERSION.into()) {
        return Err("Unsupported save version. Start a new battle.".into());
    }
    let save: SaveGame = serde_json::from_value(json).map_err(|e| e.to_string())?;
    validate(&save.game)?;
    Ok(save.game)
}
pub fn save(path: &Path, game: &GameState) -> Result<(), String> {
    validate(game)?;
    let data = serde_json::to_vec_pretty(&SaveGame {
        version: SAVE_VERSION,
        game: game.clone(),
    })
    .map_err(|e| e.to_string())?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let temporary = parent.join(format!(
        ".iron-battle-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|e| e.to_string())?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(&data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result.map_err(|e| format!("Cannot save battle: {e}"))
}
