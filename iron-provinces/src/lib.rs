pub mod action;
pub mod ai;
pub mod combat;
pub mod command;
pub mod effect;
pub mod intro;
pub mod persist;
pub mod progression;
pub mod reducer;
pub mod rules;
pub mod setup;
pub mod sprites;
pub mod state;
pub mod ui;

pub const DEFAULT_SEED: u64 = 0x1A0F_CE55;
pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 34;
pub const TICK_MS: u64 = 100;
