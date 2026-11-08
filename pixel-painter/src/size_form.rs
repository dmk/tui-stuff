use super::{action::Action, state::NewCanvasForm};
use crossterm::event::{Event, KeyCode, KeyEventKind};
use ratatui::{
    layout::{Margin, Rect},
    style::{Color, Modifier, Style},
    widgets::Paragraph,
    Frame,
};
use tui_dispatch::{process_raw_event, Component, RawEvent};
use tui_dispatch_components::{BaseStyle, Padding, TextInput, TextInputProps, TextInputStyle};

#[derive(Default)]
pub struct Ui {
    inputs: [TextInput; 2],
}

pub fn panel(area: Rect) -> Rect {
    let width = area.width.saturating_sub(2).min(48);
    let height = area.height.saturating_sub(2).min(17);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}
fn field_area(panel: Rect, index: usize) -> Rect {
    let inner = panel.inner(Margin::new(2, 1));
    Rect::new(
        inner.x + 10,
        inner.y + 2 + index as u16 * 4,
        inner.width.saturating_sub(10),
        3,
    )
}
fn props(form: &NewCanvasForm, index: usize, replace: bool) -> TextInputProps<'_, Action> {
    TextInputProps {
        value: if replace { "" } else { &form.values[index] },
        placeholder: "1–128",
        is_focused: form.field == index,
        style: TextInputStyle {
            base: BaseStyle {
                border: None,
                padding: Padding::all(1),
                bg: Some(Color::Rgb(50, 50, 60)),
                fg: Some(Color::Rgb(230, 230, 238)),
            },
            placeholder_style: Some(Style::default().fg(Color::Rgb(183, 185, 198))),
            cursor_style: Some(
                Style::default()
                    .fg(Color::Rgb(24, 28, 44))
                    .bg(Color::Rgb(230, 230, 238)),
            ),
        },
        on_change: std::rc::Rc::new(Action::SizeValue),
        on_submit: std::rc::Rc::new(|_| Action::Confirm),
        on_cursor_move: Some(std::rc::Rc::new(|_| Action::SizeCursorMove)),
        on_cancel: None,
    }
}
impl Ui {
    pub fn key(&mut self, event: &Event, form: &NewCanvasForm) -> Vec<Action> {
        let Event::Key(key) = event else {
            return vec![];
        };
        if key.kind == KeyEventKind::Release {
            return vec![];
        }
        match key.code {
            KeyCode::Esc => return vec![Action::Cancel],
            KeyCode::Tab | KeyCode::Down => return vec![Action::SizeField(1)],
            KeyCode::BackTab | KeyCode::Up => return vec![Action::SizeField(-1)],
            KeyCode::Enter => return vec![Action::Confirm],
            KeyCode::Backspace | KeyCode::Delete if form.replace => {
                return vec![Action::SizeValue(String::new())]
            }
            KeyCode::Char(c) if !c.is_ascii_digit() => return vec![],
            KeyCode::Char(_) if !form.replace && form.values[form.field].len() >= 3 => {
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
    pub fn render(&mut self, frame: &mut Frame, panel: Rect, form: &NewCanvasForm) {
        let inner = panel.inner(Margin::new(2, 1));
        let line = |y| Rect::new(inner.x, inner.y + y, inner.width, 1);
        frame.render_widget(
            Paragraph::new("New image").style(
                Style::default()
                    .fg(Color::Rgb(230, 230, 238))
                    .add_modifier(Modifier::BOLD),
            ),
            line(0),
        );
        for (index, label) in ["Width", "Height"].into_iter().enumerate() {
            frame.render_widget(
                Paragraph::new(label).style(Style::default().fg(Color::Rgb(183, 185, 198))),
                Rect::new(inner.x, inner.y + 3 + index as u16 * 4, 9, 1),
            );
            self.inputs[index].render(frame, field_area(panel, index), props(form, index, false));
        }
        frame.render_widget(
            Paragraph::new(form.error.unwrap_or("Pixels · 1–128 per side")).style(
                Style::default().fg(if form.error.is_some() {
                    Color::LightRed
                } else {
                    Color::Rgb(183, 185, 198)
                }),
            ),
            line(10),
        );
        frame.render_widget(
            Paragraph::new("enter create · esc cancel")
                .style(Style::default().fg(Color::Rgb(230, 230, 238))),
            line(12),
        );
    }
}
pub fn click(area: Rect, x: u16, y: u16) -> Option<Action> {
    let panel = panel(area);
    for index in 0..2 {
        if field_area(panel, index).contains((x, y).into()) {
            return Some(Action::SizeSelect(index));
        }
    }
    let inner = panel.inner(Margin::new(2, 1));
    if y == inner.y + 12 {
        return Some(if x < inner.x + 12 {
            Action::Confirm
        } else {
            Action::Cancel
        });
    }
    None
}
