use crate::{action::Action, state::*};

pub fn reducer(s: &mut AppState, action: Action) -> tui_dispatch::ReducerResult {
    match action {
        Action::Resize(width, height) => {
            if width < 48 || height < 18 {
                return tui_dispatch::ReducerResult::unchanged();
            }
            let columns = (width as f32 / CELL_ZOOM).ceil() as usize;
            let rows = (height as f32 * 2. / CELL_ZOOM).ceil() as usize;
            if !s.resize_fluid(columns, rows) {
                return tui_dispatch::ReducerResult::unchanged();
            }
            s.cursor.0 = s.cursor.0.min(s.fluid.width as f32);
            s.cursor.1 = s.cursor.1.min(s.fluid.height as f32);
            s.stroke = None;
        }
        Action::Step if s.settings.is_none() && !s.help => {
            s.paused = true;
            s.advance(1. / 30.);
        }
        Action::Pause => s.paused = !s.paused,
        Action::Clear => {
            s.clear_fluid();
            s.emitters = false;
            s.time = 0.;
            s.steps = 0;
            s.stroke = None;
        }
        Action::Reset => {
            let preset = s.preset;
            reducer(s, Action::Preset(preset));
        }
        Action::Preset(preset) => {
            s.preset = preset;
            s.parameters = preset.parameters();
            s.clear_fluid();
            s.emitters = true;
            s.time = 0.;
            s.steps = 0;
            s.stroke = None;
        }
        Action::Emitters => s.emitters = !s.emitters,
        Action::Color(index) => s.color = index % COLORS.len(),
        Action::Radius(delta) => {
            s.parameters.radius = (s.parameters.radius + delta as f32).clamp(1., 12.)
        }
        Action::Cursor(dx, dy) => {
            s.cursor = (
                (s.cursor.0 + dx as f32).clamp(1., s.fluid.width as f32),
                (s.cursor.1 + dy as f32).clamp(1., s.fluid.height as f32),
            );
            s.cursor_visible = true;
        }
        Action::Inject => s.splat(
            s.cursor,
            (0., -s.parameters.force),
            COLORS[s.color],
            s.parameters.dye,
            s.parameters.radius,
        ),
        Action::Stroke { x, y, dye } => {
            let target = (
                x.clamp(1., s.fluid.width as f32),
                y.clamp(1., s.fluid.height as f32),
            );
            let last = s.stroke.unwrap_or(target);
            let dx = target.0 - last.0;
            let dy = target.1 - last.1;
            let count = ((dx * dx + dy * dy).sqrt() / (s.parameters.radius * 0.5))
                .ceil()
                .max(1.) as usize;
            let length = (dx * dx + dy * dy).sqrt().max(1.);
            let velocity = if s.stroke.is_none() {
                (0., -s.parameters.force * 0.3)
            } else {
                (
                    dx / length * s.parameters.force,
                    dy / length * s.parameters.force,
                )
            };
            for n in 1..=count {
                let t = n as f32 / count as f32;
                s.splat(
                    (last.0 + dx * t, last.1 + dy * t),
                    velocity,
                    COLORS[s.color],
                    if dye {
                        s.parameters.dye / count as f32
                    } else {
                        0.
                    },
                    s.parameters.radius,
                );
            }
            s.stroke = Some(target);
            s.cursor = target;
            s.cursor_visible = false;
        }
        Action::StrokeEnd => s.stroke = None,
        Action::SettingsOpen => {
            s.settings = Some(SettingsForm::new(&s.parameters));
            s.help = false;
            s.stroke = None;
        }
        Action::SettingsField(delta) => {
            if let Some(f) = &mut s.settings {
                f.field = (f.field as i8 + delta).rem_euclid(9) as usize;
                f.replace = true;
            }
        }
        Action::SettingsSelect(index) => {
            if let Some(f) = &mut s.settings {
                f.field = index.min(8);
                f.replace = true;
            }
        }
        Action::SettingsValue(value) => {
            if let Some(f) = &mut s.settings {
                f.values[f.field] = value;
                f.replace = false;
                f.error = None;
            }
        }
        Action::SettingsCursor => {
            if let Some(f) = &mut s.settings {
                f.replace = false;
            }
        }
        Action::SettingsDefaults => s.settings = Some(SettingsForm::new(&Parameters::default())),
        Action::SettingsApply => {
            if let Some(f) = &mut s.settings {
                let mut values = [0.; 9];
                for (i, field) in FIELDS.iter().enumerate() {
                    match f.values[i].parse::<f32>() {
                        Ok(v) if v.is_finite() && (field.min..=field.max).contains(&v) => {
                            values[i] = v
                        }
                        _ => {
                            f.field = i;
                            f.replace = true;
                            f.error =
                                Some(format!("{}: {} to {}", field.label, field.min, field.max));
                            return tui_dispatch::ReducerResult::changed();
                        }
                    }
                }
                s.parameters = Parameters::from_values(values);
                s.settings = None;
            }
        }
        Action::Cancel => {
            s.settings = None;
            s.help = false;
            s.stroke = None;
        }
        Action::Help => {
            s.help = !s.help;
            s.settings = None;
            s.stroke = None;
        }
        _ => return tui_dispatch::ReducerResult::unchanged(),
    }
    tui_dispatch::ReducerResult::changed()
}
