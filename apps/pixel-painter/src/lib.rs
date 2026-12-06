//! Pixel Painter: a terminal sprite editor driven by tui-dispatch actions.
pub mod action;
pub mod export;
pub mod reducer;
pub mod size_form;
pub mod state;
pub mod ui;

#[cfg(test)]
mod tests;
