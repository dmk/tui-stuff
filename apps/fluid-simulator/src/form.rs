use crate::{
    action::Action,
    state::{SettingsForm, FIELDS},
    ui::{MINT, MUTED, SURFACE, TEXT},
};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    layout::{Margin, Rect},
    style::{Color, Style},
    widgets::{Block, Clear, Paragraph},
    Frame,
};
use std::rc::Rc;
use tui_dispatch::{process_raw_event, Component, RawEvent};
use tui_dispatch_components::{BaseStyle, Padding, TextInput, TextInputProps, TextInputStyle};

#[derive(Default)]
pub struct Ui {
    inputs: [TextInput; 9],
}

/// The same unbordered, canvas-anchored surface as Pixel Painter's layers.
pub fn panel(area: Rect) -> Rect {
    let width = area.width.saturating_sub(2).min(44);
    let height = area.height.saturating_sub(2).min(28);
    Rect::new(
        area.right().saturating_sub(width + 1),
        area.y + 1,
        width,
        height,
    )
}
fn visible(panel: Rect, form: &SettingsForm) -> (usize, usize) {
    let count = (panel.height.saturating_sub(9) / 2).clamp(1, 9) as usize;
    (form.field.saturating_sub(count - 1), count)
}
fn input_area(panel: Rect, row: usize) -> Rect {
    let inner = panel.inner(Margin::new(2, 1));
    Rect::new(
        inner.x + 16,
        inner.y + 2 + row as u16 * 2,
        inner.width.saturating_sub(16),
        1,
    )
}
fn props(form: &SettingsForm, index: usize, replace: bool) -> TextInputProps<'_, Action> {
    TextInputProps {
        value: if replace { "" } else { &form.values[index] },
        placeholder: "",
        is_focused: index == form.field,
        style: TextInputStyle {
            base: BaseStyle {
                border: None,
                padding: Padding {
                    left: 1,
                    right: 1,
                    ..Default::default()
                },
                bg: Some(Color::Rgb(50, 50, 60)),
                fg: Some(TEXT),
            },
            placeholder_style: None,
            cursor_style: Some(Style::default().fg(SURFACE).bg(MINT)),
        },
        on_change: Rc::new(Action::SettingsValue),
        on_submit: Rc::new(|_| Action::SettingsApply),
        on_cursor_move: Some(Rc::new(|_| Action::SettingsCursor)),
        on_cancel: Some(Rc::new(|_| Action::Cancel)),
    }
}
impl Ui {
    pub fn key(&mut self, event: &Event, form: &SettingsForm) -> Vec<Action> {
        let Event::Key(key) = event else {
            return vec![];
        };
        if key.kind == KeyEventKind::Release {
            return vec![];
        }
        match key.code {
            KeyCode::Esc => return vec![Action::Cancel],
            KeyCode::Tab | KeyCode::Down => return vec![Action::SettingsField(1)],
            KeyCode::BackTab | KeyCode::Up => return vec![Action::SettingsField(-1)],
            KeyCode::Enter => return vec![Action::SettingsApply],
            KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                return vec![Action::SettingsDefaults]
            }
            KeyCode::Backspace | KeyCode::Delete if form.replace => {
                return vec![Action::SettingsValue(String::new())]
            }
            KeyCode::Char(c) if !c.is_ascii_digit() && c != '.' && c != '-' => return vec![],
            KeyCode::Char(_) if !form.replace && form.values[form.field].len() >= 12 => {
                return vec![]
            }
            _ => {}
        }
        let replace = form.replace && matches!(key.code, KeyCode::Char(_));
        self.inputs[form.field]
            .handle_event(
                &process_raw_event(RawEvent::Key(*key)),
                props(form, form.field, replace),
            )
            .into_iter()
            .collect()
    }
    pub fn click(&self, area: Rect, form: &SettingsForm, x: u16, y: u16) -> Option<Action> {
        let p = panel(area);
        if !p.contains((x, y).into()) {
            return Some(Action::Cancel);
        }
        if y == p.y + 1 && x >= p.right().saturating_sub(4) {
            return Some(Action::Cancel);
        }
        let (first, count) = visible(p, form);
        for row in 0..count {
            let input = input_area(p, row);
            if y == input.y {
                return Some(Action::SettingsSelect(first + row));
            }
        }
        if y == p.bottom().saturating_sub(2) {
            return Some(if x < p.x + p.width / 2 {
                Action::SettingsApply
            } else {
                Action::Cancel
            });
        }
        None
    }
    pub fn render(&mut self, frame: &mut Frame, area: Rect, form: &SettingsForm) {
        let p = panel(area);
        frame.render_widget(Clear, p);
        frame.render_widget(Block::default().style(Style::default().bg(SURFACE)), p);
        let inner = p.inner(Margin::new(2, 1));
        let row = |y| Rect::new(inner.x, y, inner.width, 1);
        frame.render_widget(
            Paragraph::new("variables").style(Style::default().fg(MINT)),
            row(inner.y),
        );
        frame.render_widget(
            Paragraph::new("×").style(Style::default().fg(MINT)),
            Rect::new(p.right() - 3, inner.y, 1, 1),
        );
        let (first, count) = visible(p, form);
        for r in 0..count {
            let i = first + r;
            let input = input_area(p, r);
            frame.render_widget(
                Paragraph::new(format!(
                    "{} {}",
                    if i == form.field { "›" } else { " " },
                    FIELDS[i].label
                ))
                .style(Style::default().fg(if i == form.field {
                    MINT
                } else {
                    TEXT
                })),
                Rect::new(inner.x, input.y, 16, 1),
            );
            self.inputs[i].render(frame, input, props(form, i, false));
        }
        let foot = p.bottom() - 6;
        frame.render_widget(
            Paragraph::new(FIELDS[form.field].hint).style(Style::default().fg(MUTED)),
            row(foot),
        );
        frame.render_widget(
            Paragraph::new(
                form.error
                    .as_deref()
                    .unwrap_or("Changes apply together · clock paused"),
            )
            .style(Style::default().fg(if form.error.is_some() {
                Color::LightRed
            } else {
                MUTED
            })),
            row(foot + 1),
        );
        frame.render_widget(
            Paragraph::new("tab select · ctrl-r defaults").style(Style::default().fg(MUTED)),
            row(foot + 2),
        );
        frame.render_widget(
            Paragraph::new("enter apply       esc cancel").style(Style::default().fg(TEXT)),
            row(foot + 4),
        );
    }
}
