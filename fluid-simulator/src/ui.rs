use crate::{action::Action, form, raster, state::*};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph},
    Frame,
};

pub const BACKGROUND: Color = Color::Rgb(23, 24, 31);
pub const SURFACE: Color = Color::Rgb(35, 35, 45);
pub const MINT: Color = Color::Rgb(107, 173, 150);
pub const MUTED: Color = Color::Rgb(132, 139, 157);
pub const TEXT: Color = Color::Rgb(230, 230, 238);

#[derive(Default)]
pub struct Ui {
    form: form::Ui,
}

fn point(area: Rect, s: &AppState, x: u16, y: u16) -> Option<(f32, f32)> {
    let c = area;
    if !c.contains((x, y).into()) || c.is_empty() {
        return None;
    }
    Some((
        (1. + (x - c.x) as f32 / CELL_ZOOM).min(s.fluid.width as f32),
        (1. + (y - c.y) as f32 * 2. / CELL_ZOOM).min(s.fluid.height as f32),
    ))
}
fn line(frame: &mut Frame, area: Rect, y: u16, text: Line<'_>) {
    if y < area.bottom() {
        frame.render_widget(Paragraph::new(text), Rect::new(area.x, y, area.width, 1));
    }
}
fn hud(frame: &mut Frame, area: Rect, y: u16, text: Line<'_>, centered: bool) {
    let width = (text.width() as u16).min(area.width);
    let x = area.x
        + if centered {
            (area.width - width) / 2
        } else {
            0
        };
    frame.render_widget(
        Paragraph::new(text).style(Style::default().bg(BACKGROUND)),
        Rect::new(x, y, width, 1),
    );
}
impl Ui {
    pub fn event(&mut self, event: &Event, area: Rect, s: &AppState) -> Vec<Action> {
        if let Event::Key(k) = event {
            if k.kind == KeyEventKind::Release {
                return vec![];
            }
            if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                return vec![Action::Quit];
            }
        }
        if let Some(f) = &s.settings {
            if matches!(event, Event::Key(_)) {
                return self.form.key(event, f);
            }
            if let Event::Mouse(m) = event {
                if m.kind == MouseEventKind::Down(MouseButton::Left) {
                    return self
                        .form
                        .click(area, f, m.column, m.row)
                        .into_iter()
                        .collect();
                }
                if m.kind == MouseEventKind::ScrollDown {
                    return vec![Action::SettingsField(1)];
                }
                if m.kind == MouseEventKind::ScrollUp {
                    return vec![Action::SettingsField(-1)];
                }
            }
            return vec![];
        }
        if s.help {
            return match event {
                Event::Key(k) if matches!(k.code, KeyCode::Esc | KeyCode::Char('?')) => {
                    vec![Action::Cancel]
                }
                Event::Key(k) if k.code == KeyCode::Char('q') => vec![Action::Quit],
                Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                    vec![Action::Cancel]
                }
                _ => vec![],
            };
        }
        let action = match event {
            Event::Key(k) => match k.code {
                KeyCode::Char('q') => Some(Action::Quit),
                KeyCode::Char(' ') => Some(Action::Pause),
                KeyCode::Char('n') => Some(Action::Step),
                KeyCode::Char('c') => Some(Action::Clear),
                KeyCode::Char('r') => Some(Action::Reset),
                KeyCode::Char('e') => Some(Action::Emitters),
                KeyCode::Char('p') => Some(Action::Preset(s.preset.next())),
                KeyCode::Char('v') => {
                    self.form = form::Ui::default();
                    Some(Action::SettingsOpen)
                }
                KeyCode::Char('?') => Some(Action::Help),
                KeyCode::Char(c @ '1'..='5') => Some(Action::Color(c as usize - '1' as usize)),
                KeyCode::Char('[') => Some(Action::Radius(-1)),
                KeyCode::Char(']') => Some(Action::Radius(1)),
                KeyCode::Left => Some(Action::Cursor(-2, 0)),
                KeyCode::Right => Some(Action::Cursor(2, 0)),
                KeyCode::Up => Some(Action::Cursor(0, -2)),
                KeyCode::Down => Some(Action::Cursor(0, 2)),
                KeyCode::Enter => Some(Action::Inject),
                KeyCode::Esc => Some(Action::StrokeEnd),
                _ => None,
            },
            Event::Mouse(m) => {
                let x = m.column;
                let y = m.row;
                match m.kind {
                    MouseEventKind::Up(_) => Some(Action::StrokeEnd),
                    MouseEventKind::Down(MouseButton::Left)
                        if y == area.y && x >= area.right().saturating_sub(20) =>
                    {
                        if x >= area.right().saturating_sub(6) {
                            Some(Action::Help)
                        } else {
                            self.form = form::Ui::default();
                            Some(Action::SettingsOpen)
                        }
                    }
                    MouseEventKind::Down(MouseButton::Left)
                        if y == area.bottom().saturating_sub(4)
                            && x >= area.x + area.width.saturating_sub(35) / 2
                            && x < area.x + area.width.saturating_sub(35) / 2 + 35 =>
                    {
                        let start = area.x + area.width.saturating_sub(35) / 2;
                        Some(Action::Color(((x - start) / 7) as usize))
                    }
                    MouseEventKind::Down(button) | MouseEventKind::Drag(button)
                        if matches!(button, MouseButton::Left | MouseButton::Right) =>
                    {
                        if let Some((x, y)) = point(area, s, x, y) {
                            Some(Action::Stroke {
                                x,
                                y,
                                dye: button == MouseButton::Left,
                            })
                        } else {
                            Some(Action::StrokeEnd)
                        }
                    }
                    MouseEventKind::ScrollUp => Some(Action::Radius(1)),
                    MouseEventKind::ScrollDown => Some(Action::Radius(-1)),
                    _ => None,
                }
            }
            Event::FocusLost => Some(Action::StrokeEnd),
            _ => None,
        };
        action.into_iter().collect()
    }

    pub fn render(&mut self, frame: &mut Frame, area: Rect, s: &AppState) {
        frame.render_widget(
            Block::default().style(Style::default().bg(BACKGROUND)),
            area,
        );
        if area.width < 48 || area.height < 18 {
            line(
                frame,
                area,
                area.y,
                Line::from("Fluid · resize to 48 × 18 · q quit").style(Style::default().fg(MUTED)),
            );
            return;
        }
        let c = area;
        for y in 0..c.height {
            for x in 0..c.width {
                let gx = 1. + x as f32 / CELL_ZOOM;
                let gy = 1. + y as f32 * 2. / CELL_ZOOM;
                let dy = 1. / CELL_ZOOM;
                let pixels = display_pixels(s, x, y, gx, gy, dy);
                raster::paint(&mut frame.buffer_mut()[(c.x + x, c.y + y)], pixels);
            }
        }
        if s.cursor_visible && !c.is_empty() {
            let x = ((s.cursor.0 - 1.) * CELL_ZOOM) as u16;
            let y = ((s.cursor.1 - 1.) * CELL_ZOOM / 2.) as u16;
            frame.buffer_mut()[(c.x + x.min(c.width - 1), c.y + y.min(c.height - 1))]
                .set_char('+')
                .set_fg(TEXT);
        }
        hud(
            frame,
            area,
            area.y,
            Line::from("‹ Fluid").style(Style::default().fg(MINT).add_modifier(Modifier::BOLD)),
            false,
        );
        frame.render_widget(
            Paragraph::new("v variables   ? help").style(
                Style::default()
                    .bg(BACKGROUND)
                    .fg(if s.settings.is_some() { MINT } else { MUTED }),
            ),
            Rect::new(area.right() - 20, area.y, 20, 1),
        );
        hud(
            frame,
            area,
            area.y + 1,
            Line::from(format!(
                "{} · {} × {} · {} · {}",
                s.preset.name(),
                s.fluid.width,
                s.fluid.height,
                s.backend_name(),
                if s.settings.is_some() || s.help {
                    "editing"
                } else if s.paused {
                    "paused"
                } else {
                    "flowing"
                }
            ))
            .style(Style::default().fg(MUTED)),
            false,
        );
        let palette: Vec<Span> = COLOR_NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let rgb = COLORS[i].map(|v| (v * 255.) as u8);
                Span::styled(
                    format!("{name:^7}"),
                    Style::default()
                        .fg(Color::Rgb(rgb[0], rgb[1], rgb[2]))
                        .add_modifier(if s.color == i {
                            Modifier::UNDERLINED | Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                )
            })
            .collect();
        hud(frame, area, area.bottom() - 4, Line::from(palette), true);
        hud(
            frame,
            area,
            area.bottom() - 2,
            Line::from("drag ink   right-drag stir   space pause   v variables")
                .style(Style::default().fg(MUTED)),
            true,
        );
        hud(
            frame,
            area,
            area.bottom() - 1,
            Line::from(format!(
                "{} · brush {:.0} · sources {} · {:.1}× · {:.1}s",
                COLOR_NAMES[s.color],
                s.parameters.radius,
                if s.emitters { "on" } else { "off" },
                s.parameters.speed,
                s.time
            ))
            .style(Style::default().fg(MUTED)),
            true,
        );
        if let Some(form) = &s.settings {
            self.form.render(frame, area, form);
        }
        if s.help {
            render_help(frame, area);
        }
    }
}

fn render_help(frame: &mut Frame, area: Rect) {
    let width = area.width.saturating_sub(2).min(58);
    let height = area.height.saturating_sub(2).min(23);
    let p = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, p);
    frame.render_widget(Block::default().style(Style::default().bg(SURFACE)), p);
    let inner = p.inner(ratatui::layout::Margin::new(2, 1));
    line(
        frame,
        inner,
        inner.y,
        Line::from("A little fluid laboratory").style(Style::default().fg(MINT)),
    );
    let entries = [
        ("left drag", "add dye and push the flow"),
        ("right drag", "stir without adding dye"),
        ("arrows / enter", "move cursor / inject dye"),
        ("1–5", "choose dye color"),
        ("[ ] / wheel", "decrease / increase radius"),
        ("space / n", "pause / advance one frame"),
        ("v", "edit nine flow variables"),
        ("p", "next preset (resets the field)"),
        ("e", "toggle automatic sources"),
        ("c", "clear field & turn sources off"),
        ("r", "restart current preset"),
        ("`", "tui-dispatch inspector"),
        ("q / ctrl-c", "quit"),
        ("esc / ?", "close help"),
    ];
    for (i, (key, label)) in entries
        .iter()
        .enumerate()
        .take(inner.height.saturating_sub(3) as usize)
    {
        line(
            frame,
            inner,
            inner.y + 2 + i as u16,
            Line::from(vec![
                Span::styled(format!("{key:<17}"), Style::default().fg(TEXT)),
                Span::styled(*label, Style::default().fg(MUTED)),
            ]),
        );
    }
    line(
        frame,
        inner,
        inner.bottom() - 1,
        Line::from("Closed walls · clock paused · esc close").style(Style::default().fg(MUTED)),
    );
}

fn display_pixels(s: &AppState, _x: u16, _y: u16, gx: f32, gy: f32, dy: f32) -> [[u8; 3]; 2] {
    #[cfg(feature = "gpu")]
    if let Some(gpu) = &s.gpu {
        return std::array::from_fn(|row| {
            gpu.frame()
                .filter(|f| u32::from(_x) < f.width && u32::from(_y) * 2 + (row as u32) < f.height)
                .map(|f| {
                    let [r, g, b, _] = f.rgba
                        [((u32::from(_y) * 2 + row as u32) * f.width + u32::from(_x)) as usize];
                    [r, g, b]
                })
                .unwrap_or([23, 24, 31])
        });
    }
    [
        raster::sample(&s.fluid, gx, gy),
        raster::sample(&s.fluid, gx, gy + dy),
    ]
}
