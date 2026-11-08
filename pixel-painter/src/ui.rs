use super::{action::Action, reducer::shape_points, size_form, state::*};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{
    layout::{Alignment, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
    Frame,
};
use std::borrow::Cow;
use tui_dispatch::Component;
use tui_dispatch_components::{Modal, ModalBehavior, ModalProps, ModalStyle};

const MINT: Color = Color::Rgb(107, 173, 150);
const MUTED: Color = Color::DarkGray;
const GOLD: Color = Color::Rgb(250, 175, 98);
const SURFACE: Color = Color::Rgb(35, 35, 45);

#[derive(Default)]
pub struct Ui {
    size: size_form::Ui,
}
impl Ui {
    pub fn event(&mut self, event: &Event, area: Rect, state: &AppState) -> Vec<Action> {
        if let Some(form) = &state.new_canvas {
            if matches!(event, Event::Key(_)) {
                return self.size.key(event, form);
            }
        }
        let action = map_event(event, area, state);
        if action == Some(Action::NewOpen) {
            self.size = size_form::Ui::default();
        }
        action.into_iter().collect()
    }
    pub fn render(&mut self, frame: &mut Frame, area: Rect, state: &AppState) {
        render_editor(frame, area, state);
        if area.width >= 34 && area.height >= 24 && state.modal() {
            self.render_modal(frame, area, state);
        }
    }
    fn render_modal(&mut self, frame: &mut Frame, area: Rect, state: &AppState) {
        let panel = modal_rect(area, state);
        let mut content = |frame: &mut Frame, panel: Rect| {
            if let Some(form) = &state.new_canvas {
                self.size.render(frame, panel, form);
                return;
            }
            let inner = panel.inner(Margin::new(2, 1));
            if let Some(name) = &state.rename {
                text(
                    frame,
                    row(inner, 0),
                    Line::from("Name this layer").style(Style::default().fg(MINT)),
                );
                text(
                    frame,
                    row(inner, 2),
                    Line::from(format!("{}▏", name))
                        .style(Style::default().fg(Color::Rgb(230, 230, 238))),
                );
                text(
                    frame,
                    row(inner, 4),
                    Line::from("enter save · esc cancel")
                        .style(Style::default().fg(Color::Rgb(183, 185, 198))),
                );
                return;
            }
            let (title, entries) = help_page(state.help_page);
            text(
                frame,
                row(inner, 0),
                Line::from(title).style(Style::default().fg(MINT).add_modifier(Modifier::BOLD)),
            );
            for (i, (key, label)) in entries.iter().enumerate() {
                text(
                    frame,
                    row(inner, i as u16 + 2),
                    Line::from(vec![
                        Span::styled(
                            format!("{key:<10}"),
                            Style::default().fg(Color::Rgb(230, 230, 238)),
                        ),
                        Span::styled(*label, Style::default().fg(Color::Rgb(183, 185, 198))),
                    ]),
                );
            }
            for (i, title) in ["Draw", "Layers", "Files"].into_iter().enumerate() {
                let width = inner.width / 3;
                text(
                    frame,
                    Rect::new(inner.x + i as u16 * width, inner.y + 11, width, 1),
                    Line::from(title).centered().style(Style::default().fg(
                        if i == state.help_page {
                            MINT
                        } else {
                            Color::Rgb(183, 185, 198)
                        },
                    )),
                );
            }
            text(
                frame,
                row(inner, 13),
                Line::from("← → pages · esc close")
                    .style(Style::default().fg(Color::Rgb(183, 185, 198))),
            );
        };
        Modal.render(
            frame,
            area,
            ModalProps {
                is_open: true,
                is_focused: true,
                area: panel,
                style: ModalStyle::with_bg(SURFACE),
                behavior: ModalBehavior {
                    close_on_backdrop: true,
                    ..Default::default()
                },
                on_close: std::rc::Rc::new(|| Action::Cancel),
                render_content: &mut content,
            },
        );
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ScreenLayout {
    pub canvas: Rect,
    pub palette: Rect,
    pub tools: Rect,
    pub status: Rect,
}
impl ScreenLayout {
    pub fn new(area: Rect) -> Self {
        let cell = if area.width >= 60 { 7 } else { 4 };
        Self {
            canvas: Rect::new(
                area.x,
                area.y + 2,
                area.width,
                area.height.saturating_sub(6),
            ),
            palette: Rect::new(
                area.x + area.width.saturating_sub(32) / 2,
                area.bottom().saturating_sub(4),
                area.width.min(32),
                2,
            ),
            tools: Rect::new(
                area.x + area.width.saturating_sub(cell * 7) / 2,
                area.bottom().saturating_sub(2),
                area.width.min(cell * 7),
                1,
            ),
            status: Rect::new(area.x, area.bottom().saturating_sub(1), area.width, 1),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BoardView {
    pub area: Rect,
    pub origin: (usize, usize),
    pub cell: (u16, u16),
    pub cols: usize,
    pub rows: usize,
    extent: (usize, usize),
}
impl BoardView {
    pub fn new(state: &AppState, field: Rect) -> Self {
        let fit = state.zoom == 0;
        let fit_scale = (field.width as usize / (state.doc.width * 2))
            .min(field.height as usize / state.doc.height)
            .max(1);
        let scale = (fit_scale
            * if fit {
                1
            } else {
                [1, 2, 4, 8][state.zoom.min(3)]
            })
        .min((field.width as usize / 2).max(1))
        .min((field.height as usize).max(1));
        let cell = (scale as u16 * 2, scale as u16);
        let (cols, rows) = if fit
            && (state.doc.width * 2 > field.width as usize
                || state.doc.height > field.height as usize)
        {
            let factor = (field.width as f64 / (state.doc.width * 2) as f64)
                .min(field.height as f64 / state.doc.height as f64);
            (
                (state.doc.width as f64 * factor).floor().max(1.0) as usize,
                (state.doc.height as f64 * factor).floor().max(1.0) as usize,
            )
        } else {
            (
                ((field.width / cell.0) as usize).min(state.doc.width),
                ((field.height / cell.1) as usize).min(state.doc.height),
            )
        };
        let width = (cols as u16 * cell.0).min(field.width);
        let height = (rows as u16 * cell.1).min(field.height);
        let origin = if fit {
            (0, 0)
        } else {
            (
                state
                    .camera
                    .0
                    .saturating_sub(cols / 2)
                    .min(state.doc.width.saturating_sub(cols)),
                state
                    .camera
                    .1
                    .saturating_sub(rows / 2)
                    .min(state.doc.height.saturating_sub(rows)),
            )
        };
        Self {
            area: Rect::new(
                field.x + (field.width - width) / 2,
                field.y + (field.height - height) / 2,
                width,
                height,
            ),
            origin,
            cell,
            cols,
            rows,
            extent: if fit {
                (state.doc.width, state.doc.height)
            } else {
                (cols, rows)
            },
        }
    }
    pub fn at(self, x: u16, y: u16) -> Option<(usize, usize)> {
        self.area.contains((x, y).into()).then(|| {
            (
                self.origin.0
                    + usize::from((x - self.area.x) / self.cell.0) * self.extent.0
                        / self.cols.max(1),
                self.origin.1
                    + usize::from((y - self.area.y) / self.cell.1) * self.extent.1
                        / self.rows.max(1),
            )
        })
    }
    pub fn visible(self, x: usize, y: usize) -> bool {
        x >= self.origin.0
            && y >= self.origin.1
            && x < self.origin.0 + self.extent.0
            && y < self.origin.1 + self.extent.1
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MiniMap {
    pub area: Rect,
}
impl MiniMap {
    pub fn new(state: &AppState, canvas: Rect) -> Option<Self> {
        if state.zoom == 0 || canvas.width < 16 || canvas.height < 8 {
            return None;
        }
        let width = (canvas.width / 3).clamp(8, 20);
        let height = ((state.doc.height * width as usize).div_ceil(state.doc.width * 2) as u16)
            .clamp(2, 9)
            .min(canvas.height / 3);
        Some(Self {
            area: Rect::new(
                canvas.right() - width - 1,
                canvas.bottom() - height - 1,
                width,
                height,
            ),
        })
    }
    pub fn at(self, state: &AppState, x: u16, y: u16) -> Option<(usize, usize)> {
        self.area.contains((x, y).into()).then(|| {
            (
                ((x - self.area.x) as usize * state.doc.width / self.area.width as usize)
                    .min(state.doc.width - 1),
                ((y - self.area.y) as usize * state.doc.height / self.area.height as usize)
                    .min(state.doc.height - 1),
            )
        })
    }
}

#[derive(Clone, Debug)]
pub struct LayerPanel {
    pub area: Rect,
    pub indices: Vec<usize>,
}
impl LayerPanel {
    pub fn new(state: &AppState, canvas: Rect) -> Option<Self> {
        if !state.layers_visible {
            return None;
        }
        let board = BoardView::new(state, canvas).area;
        let anchor = if board.width >= 27 && board.height >= 8 {
            board
        } else {
            canvas
        };
        let width = anchor.width.min(25);
        let count = state
            .doc
            .layers
            .len()
            .min(anchor.height.saturating_sub(4) as usize / 2)
            .max(1);
        let selected = state.doc.layers.len() - 1 - state.doc.active;
        let first = selected
            .saturating_sub(count / 2)
            .min(state.doc.layers.len().saturating_sub(count));
        Some(Self {
            area: Rect::new(
                anchor.right().saturating_sub(width + 1),
                anchor.y + 1,
                width,
                count as u16 + 2,
            ),
            indices: (first..first + count)
                .map(|i| state.doc.layers.len() - 1 - i)
                .collect(),
        })
    }
}

fn rgb(c: [u8; 3]) -> Color {
    Color::Rgb(c[0], c[1], c[2])
}
fn text(frame: &mut Frame, area: Rect, line: Line<'_>) {
    if area.width > 0 && area.height > 0 {
        frame.render_widget(Paragraph::new(line), area);
    }
}
fn row(area: Rect, y: u16) -> Rect {
    Rect::new(area.x, area.y + y, area.width, 1)
}
fn preview(state: &AppState) -> Cow<'_, Document> {
    let Some(stroke) = state
        .stroke
        .as_ref()
        .filter(|s| matches!(s.tool, Tool::Line | Tool::Rectangle | Tool::FilledRectangle))
    else {
        return Cow::Borrowed(&state.doc);
    };
    let mut doc = state.doc.clone();
    for (x, y) in shape_points(stroke.tool, stroke.start, stroke.last) {
        let radius = (state.brush - 1) / 2;
        for py in y.saturating_sub(radius)..(y.saturating_sub(radius) + state.brush).min(doc.height)
        {
            for px in
                x.saturating_sub(radius)..(x.saturating_sub(radius) + state.brush).min(doc.width)
            {
                doc.layers[doc.active].pixels[py * doc.width + px] = if stroke.erase {
                    None
                } else {
                    Some(state.color)
                };
            }
        }
    }
    Cow::Owned(doc)
}
fn color_at(doc: &Document, x: usize, y: usize) -> [u8; 3] {
    let checker = if (x + y).is_multiple_of(2) {
        [33_u8, 35, 44]
    } else {
        [39_u8, 42, 52]
    };
    let rgba = doc.composite(x, y);
    std::array::from_fn(|i| {
        ((u32::from(rgba[i]) * u32::from(rgba[3])
            + u32::from(checker[i]) * (255 - u32::from(rgba[3])))
            / 255) as u8
    })
}
fn zoom_label(state: &AppState, canvas: Rect) -> String {
    if state.zoom == 0 {
        "fit".into()
    } else {
        format!("{}×", BoardView::new(state, canvas).cell.1)
    }
}
fn header_actions(area: Rect) -> [(&'static str, Rect, Action); 3] {
    let x = area.right().saturating_sub(19);
    [
        ("n new", Rect::new(x, area.y, 6, 1), Action::NewOpen),
        (
            "s save",
            Rect::new(x + 6, area.y, 7, 1),
            Action::SaveProject,
        ),
        (
            "? help",
            Rect::new(x + 13, area.y, 6, 1),
            Action::HelpToggle,
        ),
    ]
}
#[cfg(test)]
pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    Ui::default().render(frame, area, state);
}
fn render_editor(frame: &mut Frame, area: Rect, state: &AppState) {
    if area.width < 34 || area.height < 24 {
        frame.render_widget(
            Paragraph::new("Pixel Painter\n\nMake room: 34 × 24 cells.")
                .alignment(Alignment::Center)
                .style(Style::default().fg(MUTED)),
            area,
        );
        return;
    }
    let layout = ScreenLayout::new(area);
    text(
        frame,
        Rect::new(area.x, area.y, 15, 1),
        Line::from("‹ Pixel Painter").style(Style::default().fg(MINT).add_modifier(Modifier::BOLD)),
    );
    for (label, bounds, _) in header_actions(area) {
        text(
            frame,
            bounds,
            Line::from(label).style(Style::default().fg(MUTED)),
        );
    }
    text(
        frame,
        row(area, 1),
        Line::from(format!(
            "{} × {} · {}",
            state.doc.width,
            state.doc.height,
            zoom_label(state, layout.canvas)
        ))
        .style(Style::default().fg(MUTED)),
    );
    text(
        frame,
        Rect::new(area.right() - 10, area.y + 1, 10, 1),
        Line::from(if state.layers_visible {
            "L layers ▾"
        } else {
            "L layers ▸"
        })
        .style(Style::default().fg(MUTED)),
    );
    let view = BoardView::new(state, layout.canvas);
    let doc = preview(state);
    for dy in 0..view.area.height {
        for dx in 0..view.area.width {
            let (x, y) = view.at(view.area.x + dx, view.area.y + dy).unwrap();
            let color = color_at(&doc, x, y);
            let cursor = (x, y) == state.cursor && state.zoom > 0;
            frame.buffer_mut()[(view.area.x + dx, view.area.y + dy)]
                .set_char(
                    if cursor && dx % view.cell.0 == 0 && dy % view.cell.1 == 0 {
                        '·'
                    } else {
                        ' '
                    },
                )
                .set_bg(rgb(color))
                .set_fg(if cursor { GOLD } else { rgb(color) });
        }
    }
    if let Some(mini) = MiniMap::new(state, layout.canvas) {
        for dy in 0..mini.area.height {
            for dx in 0..mini.area.width {
                let x = dx as usize * state.doc.width / mini.area.width as usize;
                let top_y = dy as usize * state.doc.height / mini.area.height as usize;
                let bottom_y = ((dy as usize * 2 + 1) * state.doc.height
                    / (mini.area.height as usize * 2))
                    .min(state.doc.height - 1);
                let tint = |mut color: [u8; 3], y| {
                    if view.visible(x, y) {
                        for (i, v) in [107_u16, 173, 150].into_iter().enumerate() {
                            color[i] = ((u16::from(color[i]) * 2 + v) / 3) as u8;
                        }
                    }
                    color
                };
                frame.buffer_mut()[(mini.area.x + dx, mini.area.y + dy)]
                    .set_char('▀')
                    .set_fg(rgb(tint(color_at(&doc, x, top_y), top_y)))
                    .set_bg(rgb(tint(color_at(&doc, x, bottom_y), bottom_y)));
            }
        }
    }
    if let Some(layers) = LayerPanel::new(state, layout.canvas) {
        render_layers(frame, &layers, state);
    }
    for (i, &color) in PALETTE.iter().enumerate() {
        let x = layout.palette.x + i as u16 * 2;
        if x + 1 >= layout.palette.right() {
            break;
        }
        text(
            frame,
            Rect::new(x, layout.palette.y, 2, 1),
            Line::from(Span::styled("  ", Style::default().bg(rgb(color)))),
        );
        if i == state.color as usize {
            text(
                frame,
                Rect::new(x, layout.palette.y + 1, 2, 1),
                Line::from("▔▔").style(Style::default().fg(rgb(color))),
            );
        }
    }
    let width = layout.tools.width / 7;
    for (i, tool) in Tool::ALL.iter().enumerate() {
        text(
            frame,
            Rect::new(layout.tools.x + i as u16 * width, layout.tools.y, width, 1),
            Line::from(if width >= 7 {
                tool.label().to_lowercase()
            } else {
                tool.key().to_string()
            })
            .centered()
            .style(Style::default().fg(if *tool == state.tool { MINT } else { MUTED })),
        );
    }
    let status = format!(
        "{} {}px · {}",
        state.tool.label().to_lowercase(),
        state.brush,
        state.status
    );
    text(
        frame,
        layout.status,
        Line::from(status.chars().take(area.width as usize).collect::<String>())
            .centered()
            .style(Style::default().fg(MUTED)),
    );
}
fn render_layers(frame: &mut Frame, panel: &LayerPanel, state: &AppState) {
    let area = panel.area;
    frame.render_widget(
        Block::default().style(Style::default().bg(SURFACE).fg(Color::Rgb(183, 185, 198))),
        area,
    );
    text(
        frame,
        row(area, 0),
        Line::from(format!(" layers {}             ×", state.doc.layers.len()))
            .style(Style::default().fg(MINT)),
    );
    text(
        frame,
        row(area, 1),
        Line::from(format!(
            " +  dup  ↑  ↓  ×   {}%",
            state.doc.layers[state.doc.active].opacity
        ))
        .style(Style::default().fg(Color::Rgb(183, 185, 198))),
    );
    for (i, &index) in panel.indices.iter().enumerate() {
        let layer = &state.doc.layers[index];
        let name = layer
            .name
            .chars()
            .take(area.width.saturating_sub(6) as usize)
            .collect::<String>();
        text(
            frame,
            row(area, i as u16 + 2),
            Line::from(vec![
                Span::styled(
                    if index == state.doc.active {
                        "› "
                    } else {
                        "  "
                    },
                    Style::default().fg(MINT),
                ),
                Span::styled(
                    if layer.visible { "● " } else { "○ " },
                    Style::default().fg(MINT),
                ),
                Span::styled(
                    if layer.locked { "▪ " } else { "  " },
                    Style::default().fg(GOLD),
                ),
                Span::styled(
                    name,
                    Style::default().fg(if index == state.doc.active {
                        Color::Rgb(230, 230, 238)
                    } else {
                        Color::Rgb(183, 185, 198)
                    }),
                ),
            ]),
        );
    }
}
pub(crate) fn modal_rect(area: Rect, state: &AppState) -> Rect {
    if state.new_canvas.is_some() {
        return size_form::panel(area);
    }
    let (max_width, max_height) = if state.help { (46, 17) } else { (48, 9) };
    let width = area.width.saturating_sub(2).min(max_width);
    let height = area.height.saturating_sub(2).min(max_height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}
type HelpEntries = &'static [(&'static str, &'static str)];
fn help_page(page: usize) -> (&'static str, HelpEntries) {
    match page {
        0 => (
            "Drawing",
            &[
                ("b / e", "brush / erase"),
                ("f / i", "fill / pick"),
                ("l r t", "line / rect / solid"),
                ("space", "draw / set point"),
                ("arrows", "move cursor"),
                ("[ ] / x", "color / swap"),
                ("- +", "brush size"),
            ],
        ),
        1 => (
            "Layers",
            &[
                ("pgup pgdn", "select"),
                ("a / d", "add / duplicate"),
                ("v / k", "visibility / lock"),
                ("o", "opacity"),
                ("< > / m", "reorder / merge"),
                ("F2 / c", "rename / clear"),
                ("delete", "remove"),
            ],
        ),
        _ => (
            "View & files",
            &[
                ("z / 0", "zoom / fit"),
                ("shift ↑↓←→", "pan"),
                ("minimap", "jump to position"),
                ("u / y", "undo / redo"),
                ("n", "new image"),
                ("s / O", "save / open"),
                ("p", "export PNG"),
            ],
        ),
    }
}

pub fn map_event(event: &Event, area: Rect, state: &AppState) -> Option<Action> {
    match event {
        Event::Key(key) if key.kind != KeyEventKind::Release => {
            let code = key.code;
            if state.rename.is_some() {
                return match code {
                    KeyCode::Esc => Some(Action::Cancel),
                    KeyCode::Enter => Some(Action::Confirm),
                    KeyCode::Backspace => Some(Action::Backspace),
                    KeyCode::Char(c) => Some(Action::Text(c)),
                    _ => None,
                };
            }
            if state.new_canvas.is_some() {
                return match code {
                    KeyCode::Esc => Some(Action::Cancel),
                    KeyCode::Enter => Some(Action::Confirm),
                    KeyCode::Tab | KeyCode::Down => Some(Action::SizeField(1)),
                    KeyCode::BackTab | KeyCode::Up => Some(Action::SizeField(-1)),
                    _ => None,
                };
            }
            if state.help {
                return match code {
                    KeyCode::Esc | KeyCode::Char('?') => Some(Action::Cancel),
                    KeyCode::Left => Some(Action::HelpPage(-1)),
                    KeyCode::Right | KeyCode::Tab => Some(Action::HelpPage(1)),
                    KeyCode::Char('s') => Some(Action::SaveProject),
                    KeyCode::Char('O') => Some(Action::OpenProject),
                    KeyCode::Char('p') => Some(Action::ExportPng),
                    KeyCode::Char('n') => Some(Action::NewOpen),
                    _ => None,
                };
            }
            if key.modifiers.contains(KeyModifiers::CONTROL) {
                return match code {
                    KeyCode::Char('z') if key.modifiers.contains(KeyModifiers::SHIFT) => {
                        Some(Action::Redo)
                    }
                    KeyCode::Char('z') => Some(Action::Undo),
                    KeyCode::Char('y') => Some(Action::Redo),
                    KeyCode::Char('s') => Some(Action::SaveProject),
                    _ => None,
                };
            }
            let movement = match code {
                KeyCode::Left => Some((-1, 0)),
                KeyCode::Right => Some((1, 0)),
                KeyCode::Up => Some((0, -1)),
                KeyCode::Down => Some((0, 1)),
                _ => None,
            };
            if let Some((dx, dy)) = movement {
                return Some(if key.modifiers.contains(KeyModifiers::SHIFT) {
                    Action::CameraPan(dx * 4, dy * 4)
                } else {
                    Action::CursorMove(dx, dy)
                });
            }
            match code {
                KeyCode::Char('q') => Some(Action::Quit),
                KeyCode::Esc => Some(if state.stroke.is_some() {
                    Action::Cancel
                } else {
                    Action::Quit
                }),
                KeyCode::Char(' ') | KeyCode::Enter => Some(Action::Paint),
                KeyCode::Char(c) if Tool::ALL.iter().any(|t| t.key() == c) => Some(
                    Action::ToolSelect(*Tool::ALL.iter().find(|t| t.key() == c).unwrap()),
                ),
                KeyCode::Char('[') => Some(Action::ColorCycle(-1)),
                KeyCode::Char(']') => Some(Action::ColorCycle(1)),
                KeyCode::Char('x') => Some(Action::ColorSwap),
                KeyCode::Char('-') => Some(Action::BrushChange(-1)),
                KeyCode::Char('+' | '=') => Some(Action::BrushChange(1)),
                KeyCode::Char('z') => Some(Action::ZoomCycle),
                KeyCode::Char('0') => Some(Action::ZoomFit),
                KeyCode::Char('L') => Some(Action::LayersToggle),
                KeyCode::PageUp => Some(Action::LayerCycle(1)),
                KeyCode::PageDown => Some(Action::LayerCycle(-1)),
                KeyCode::Char('a') => Some(Action::LayerAdd),
                KeyCode::Char('d') => Some(Action::LayerDuplicate),
                KeyCode::Delete => Some(Action::LayerDelete),
                KeyCode::Char('v') => Some(Action::LayerVisible),
                KeyCode::Char('k') => Some(Action::LayerLock),
                KeyCode::Char('o') => Some(Action::LayerOpacity),
                KeyCode::Char('<') => Some(Action::LayerMove(-1)),
                KeyCode::Char('>') => Some(Action::LayerMove(1)),
                KeyCode::Char('m') => Some(Action::LayerMerge),
                KeyCode::Char('c') => Some(Action::LayerClear),
                KeyCode::F(2) => Some(Action::RenameOpen),
                KeyCode::Char('u') => Some(Action::Undo),
                KeyCode::Char('y') => Some(Action::Redo),
                KeyCode::Char('n') => Some(Action::NewOpen),
                KeyCode::Char('?') => Some(Action::HelpToggle),
                KeyCode::Char('s') => Some(Action::SaveProject),
                KeyCode::Char('O') => Some(Action::OpenProject),
                KeyCode::Char('p') => Some(Action::ExportPng),
                _ => None,
            }
        }
        Event::Mouse(mouse) => {
            if area.width < 34 || area.height < 24 {
                return None;
            }
            let left = mouse.kind == MouseEventKind::Down(MouseButton::Left);
            if state.modal() {
                if !left {
                    return None;
                }
                let panel = modal_rect(area, state);
                if !panel.contains((mouse.column, mouse.row).into()) {
                    return Some(Action::Cancel);
                }
                if state.new_canvas.is_some() {
                    return size_form::click(area, mouse.column, mouse.row);
                }
                let inner = panel.inner(Margin::new(2, 1));
                let y = mouse.row.saturating_sub(inner.y);
                if state.help {
                    if y == 11 && inner.contains((mouse.column, mouse.row).into()) {
                        let page = ((mouse.column - inner.x) / (inner.width / 3)).min(2) as i8;
                        return Some(Action::HelpPage(page - state.help_page as i8));
                    }
                    if y == 13 {
                        return Some(Action::Cancel);
                    }
                    if state.help_page == 2 {
                        return match y {
                            5 => Some(Action::Undo),
                            6 => Some(Action::NewOpen),
                            7 => Some(Action::SaveProject),
                            8 => Some(Action::ExportPng),
                            _ => None,
                        };
                    }
                }
                return None;
            }
            let layout = ScreenLayout::new(area);
            if matches!(
                mouse.kind,
                MouseEventKind::Up(MouseButton::Left | MouseButton::Right)
            ) {
                return Some(Action::StrokeEnd);
            }
            if let Some(panel) = LayerPanel::new(state, layout.canvas) {
                if panel.area.contains((mouse.column, mouse.row).into()) {
                    if !left {
                        return None;
                    }
                    let (x, y) = (mouse.column - panel.area.x, mouse.row - panel.area.y);
                    if y == 0 {
                        return Some(Action::LayersToggle);
                    }
                    if y == 1 {
                        return match x {
                            0..=3 => Some(Action::LayerAdd),
                            4..=7 => Some(Action::LayerDuplicate),
                            8..=10 => Some(Action::LayerMove(1)),
                            11..=13 => Some(Action::LayerMove(-1)),
                            14..=16 => Some(Action::LayerDelete),
                            _ => Some(Action::LayerOpacity),
                        };
                    }
                    if let Some(&index) = panel.indices.get((y - 2) as usize) {
                        return Some(if index == state.doc.active && (2..4).contains(&x) {
                            Action::LayerVisible
                        } else if index == state.doc.active && (4..6).contains(&x) {
                            Action::LayerLock
                        } else {
                            Action::LayerSelect(index)
                        });
                    }
                }
            }
            if let Some(mini) = MiniMap::new(state, layout.canvas) {
                if let Some((x, y)) = mini.at(state, mouse.column, mouse.row) {
                    return if left || mouse.kind == MouseEventKind::Drag(MouseButton::Left) {
                        Some(Action::CameraCenter(x, y))
                    } else {
                        None
                    };
                }
            }
            let view = BoardView::new(state, layout.canvas);
            match mouse.kind {
                MouseEventKind::Up(MouseButton::Left | MouseButton::Right) => {
                    return Some(Action::StrokeEnd)
                }
                MouseEventKind::Drag(MouseButton::Left | MouseButton::Right) => {
                    return view
                        .at(mouse.column, mouse.row)
                        .map(|(x, y)| Action::StrokeMove { x, y })
                }
                MouseEventKind::ScrollUp => return Some(Action::CameraPan(0, -3)),
                MouseEventKind::ScrollDown => return Some(Action::CameraPan(0, 3)),
                MouseEventKind::Down(MouseButton::Left | MouseButton::Right) => {}
                _ => return None,
            }
            if left {
                if Rect::new(area.x, area.y, 15, 1).contains((mouse.column, mouse.row).into()) {
                    return Some(Action::Quit);
                }
                for (_, bounds, action) in header_actions(area) {
                    if bounds.contains((mouse.column, mouse.row).into()) {
                        return Some(action);
                    }
                }
                if mouse.row == area.y + 1 {
                    return Some(if mouse.column >= area.right() - 10 {
                        Action::LayersToggle
                    } else {
                        Action::ZoomCycle
                    });
                }
                if layout.palette.contains((mouse.column, mouse.row).into()) {
                    return Some(Action::ColorSelect(
                        ((mouse.column - layout.palette.x) / 2) as u8,
                    ));
                }
                if layout.tools.contains((mouse.column, mouse.row).into()) {
                    return Tool::ALL
                        .get(((mouse.column - layout.tools.x) / (layout.tools.width / 7)) as usize)
                        .copied()
                        .map(Action::ToolSelect);
                }
            }
            view.at(mouse.column, mouse.row)
                .map(|(x, y)| Action::StrokeBegin {
                    x,
                    y,
                    erase: mouse.kind == MouseEventKind::Down(MouseButton::Right),
                })
        }
        _ => None,
    }
}
