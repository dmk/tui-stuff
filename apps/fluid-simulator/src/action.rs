use crate::state::Preset;

#[derive(tui_dispatch::Action, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Action {
    Resize(u16, u16),
    Pause,
    Step,
    Clear,
    Reset,
    Preset(Preset),
    Emitters,
    Color(usize),
    Radius(i8),
    Cursor(i8, i8),
    Inject,
    Stroke { x: f32, y: f32, dye: bool },
    StrokeEnd,
    SettingsOpen,
    SettingsField(i8),
    SettingsSelect(usize),
    SettingsValue(String),
    SettingsCursor,
    SettingsApply,
    SettingsDefaults,
    Cancel,
    Help,
    Quit,
}
