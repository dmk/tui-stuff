//! Artwork-led battlefield, compact HUD, one contextual hint and a quiet footer.
use crate::{
    action::Action, combat, command::GameAction, reducer::pointed_action, sprites, state::*,
};
use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
    Frame,
};
use tui_dispatch::{EventKind, EventOutcome};

const BG: Color = Color::Rgb(9, 13, 19);
const TEXT: Color = Color::Rgb(218, 224, 233);
const MUTED: Color = Color::Rgb(112, 130, 148);
const GOLD: Color = Color::Rgb(230, 193, 117);
const BLUE: Color = Color::Rgb(124, 199, 228);
const RED: Color = Color::Rgb(236, 143, 126);

pub fn map_event(event: &EventKind, state: &AppState) -> EventOutcome<Action> {
    if let EventKind::Resize(width, height) = event {
        return EventOutcome::action(Action::ViewportResize {
            width: *width,
            height: *height,
        });
    }
    let EventKind::Key(key) = event else {
        return EventOutcome::ignored();
    };
    if key.kind == KeyEventKind::Release {
        return EventOutcome::ignored();
    }
    let action = if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c')
    {
        Some(Action::OpenQuit)
    } else {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => Some(Action::CursorMove { dx: 0, dy: -1 }),
            KeyCode::Down | KeyCode::Char('j') => Some(Action::CursorMove { dx: 0, dy: 1 }),
            KeyCode::Left | KeyCode::Char('h') => Some(Action::CursorMove { dx: -1, dy: 0 }),
            KeyCode::Right | KeyCode::Char('l') => Some(Action::CursorMove { dx: 1, dy: 0 }),
            KeyCode::Enter => Some(Action::Confirm),
            KeyCode::Esc => Some(Action::Cancel),
            KeyCode::Tab => Some(if state.intro.active {
                Action::SkipIntro
            } else {
                Action::CycleUnit
            }),
            KeyCode::Char(' ') => Some(Action::EndTurnRequested),
            KeyCode::Char('q' | 'Q') => Some(Action::OpenQuit),
            KeyCode::Char('r' | 'R') => Some(Action::Restart),
            KeyCode::Char('s' | 'S') => Some(Action::Save),
            KeyCode::Char('L') => Some(Action::Continue),
            KeyCode::Char('?') => Some(Action::Help),
            _ => None,
        }
    };
    action.map_or_else(EventOutcome::ignored, EventOutcome::action)
}

#[derive(Clone, Copy, Debug)]
pub struct BoardLayout {
    pub rect: Rect,
    pub tile_w: u16,
    pub tile_h: u16,
}
impl BoardLayout {
    pub fn fit(area: Rect) -> Option<Self> {
        for (w, h) in [(10, 5), (8, 4), (6, 3)] {
            let (width, height) = (w * 12, h * 8);
            if area.width >= width && area.height >= height {
                return Some(Self {
                    rect: Rect::new(
                        area.x + (area.width - width) / 2,
                        area.y + (area.height - height) / 2,
                        width,
                        height,
                    ),
                    tile_w: w,
                    tile_h: h,
                });
            }
        }
        None
    }
    pub fn tile(self, pos: Pos) -> Rect {
        Rect::new(
            self.rect.x + pos.x * self.tile_w,
            self.rect.y + pos.y * self.tile_h,
            self.tile_w,
            self.tile_h,
        )
    }
}
#[derive(Default)]
pub struct GameUi;
fn line(frame: &mut Frame, area: Rect, text: impl Into<String>, color: Color) {
    frame.render_widget(
        Paragraph::new(text.into()).style(Style::default().fg(color)),
        area,
    );
}
fn put(frame: &mut Frame, x: u16, y: u16, ch: char, fg: Color, bg: Color) {
    if let Some(c) = frame.buffer_mut().cell_mut((x, y)) {
        c.set_char(ch).set_fg(fg).set_bg(bg);
    }
}
impl GameUi {
    pub fn render(&mut self, frame: &mut Frame, area: Rect, s: &AppState) {
        frame.render_widget(
            Block::default().style(Style::default().bg(BG).fg(TEXT)),
            area,
        );
        if area.width < crate::MIN_WIDTH || area.height < crate::MIN_HEIGHT {
            line(
                frame,
                Rect::new(area.x, area.y + area.height / 2, area.width, 2),
                "IRON PROVINCES\nResize to at least 80×34. Q then Enter quits.",
                GOLD,
            );
            return;
        }
        let b = &s.game.battle;
        let view = Rect::new(area.x + 2, area.y + 3, area.width - 4, area.height - 7);
        let layout = BoardLayout::fit(view);
        let hud = layout.map_or(Rect::new(area.x + 2, area.y + 1, area.width - 4, 1), |l| {
            Rect::new(l.rect.x, area.y + 1, l.rect.width, 1)
        });
        self.header(frame, hud, s);
        if let Some(layout) = layout {
            let reachable = s
                .selected
                .map(|id| combat::destinations(b, id))
                .unwrap_or_default();
            for i in 0..96 {
                let pos = Pos::new(i % 12, i / 12);
                let tile = layout.tile(pos);
                let terrain = b.terrain[i as usize];
                let ground = match terrain {
                    Terrain::Water => Color::Rgb(17, 34, 47),
                    Terrain::Forest => Color::Rgb(13, 28, 24),
                    Terrain::Hill => Color::Rgb(32, 32, 27),
                    Terrain::Bridge => Color::Rgb(53, 45, 32),
                    Terrain::Plains => {
                        if (pos.x + pos.y).is_multiple_of(2) {
                            Color::Rgb(17, 27, 25)
                        } else {
                            Color::Rgb(18, 29, 26)
                        }
                    }
                };
                let bg = if pos == s.cursor {
                    Color::Rgb(67, 61, 42)
                } else if reachable.contains(&pos) {
                    Color::Rgb(23, 52, 42)
                } else {
                    ground
                };
                for y in tile.y..tile.bottom() {
                    for x in tile.x..tile.right() {
                        let ch = if x == tile.x + tile.width / 2 && y == tile.y + tile.height / 2 {
                            match terrain {
                                Terrain::Forest => '♣',
                                Terrain::Hill => '^',
                                Terrain::Water => '~',
                                Terrain::Bridge => '=',
                                _ => '·',
                            }
                        } else {
                            ' '
                        };
                        put(frame, x, y, ch, Color::Rgb(39, 58, 43), bg);
                    }
                }
            }
            for (index, terrain) in b.terrain.iter().enumerate() {
                if *terrain == Terrain::Forest {
                    sprites::forest(
                        frame,
                        layout.tile(Pos::new((index % 12) as u16, (index / 12) as u16)),
                    );
                }
            }
            for u in b.units.iter().filter(|u| u.regiment.strength > 0) {
                let tile = layout.tile(u.pos);
                let color = if u.faction == Faction::Player {
                    BLUE
                } else {
                    RED
                };
                sprites::draw(frame, tile, u, s.tick);
                let marker = if Some(u.regiment.id) == s.selected {
                    "▶"
                } else if u.done {
                    "·"
                } else {
                    " "
                };
                // A small strength marker below the figures; full names and
                // capabilities belong in the contextual bottom ribbon.
                line(
                    frame,
                    Rect::new(tile.x, tile.bottom() - 1, tile.width, 1),
                    format!("{marker}{}", u.regiment.strength),
                    color,
                );
            }
        }
        self.footer(frame, area, s);
        if s.prompt == Prompt::Help {
            self.help(frame, area);
        }
    }

    fn header(&self, frame: &mut Frame, area: Rect, s: &AppState) {
        let b = &s.game.battle;
        let left = b
            .units
            .iter()
            .filter(|u| u.faction == Faction::Player && u.regiment.strength > 0)
            .count();
        let enemies = b
            .units
            .iter()
            .filter(|u| u.faction == Faction::Rival && u.regiment.strength > 0)
            .count();
        let faction = if b.side == Faction::Player { BLUE } else { RED };
        let name_width = (area.width / 3).min(28);
        line(
            frame,
            Rect::new(area.x, area.y, name_width, 1),
            b.name.to_uppercase(),
            MUTED,
        );
        let turn = format!("{} TURN {:02}", b.side.name(), b.round);
        frame.render_widget(
            Paragraph::new(turn)
                .centered()
                .style(Style::default().fg(faction)),
            Rect::new(area.x + name_width, area.y, area.width - name_width - 19, 1),
        );
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("YOU ", Style::default().fg(MUTED)),
                Span::styled(format!("{left:02}"), Style::default().fg(BLUE)),
                Span::raw("   "),
                Span::styled("FOE ", Style::default().fg(MUTED)),
                Span::styled(format!("{enemies:02}"), Style::default().fg(RED)),
            ]))
            .right_aligned(),
            Rect::new(area.right() - 18, area.y, 18, 1),
        );
    }

    fn footer(&self, frame: &mut Frame, area: Rect, s: &AppState) {
        let mut hint = String::new();
        let mut controls = if s.selected.is_some() {
            "↑↓←→ aim   ↵ act   Esc cancel   SPACE end turn"
        } else {
            "↑↓←→ cursor   ↵ select   SPACE end turn   ? help"
        }
        .to_string();
        let mut tint = MUTED;
        if s.prompt != Prompt::None {
            hint = match s.prompt {
                Prompt::EndTurn => {
                    let count = s
                        .game
                        .battle
                        .units
                        .iter()
                        .filter(|u| {
                            u.faction == Faction::Player && u.regiment.strength > 0 && !u.done
                        })
                        .count();
                    format!(
                        "End turn?  {count} {} will wait.",
                        if count == 1 { "unit" } else { "units" }
                    )
                }
                Prompt::Restart => "Start a new battle?".into(),
                Prompt::Quit => "Leave the battlefield?".into(),
                _ => String::new(),
            };
            controls = if s.prompt == Prompt::Quit {
                "↵ save & quit   Q quit without saving   Esc back"
            } else {
                "↵ confirm   Esc back"
            }
            .into();
            tint = TEXT;
        } else if s.game.scene != Scene::Battle {
            hint = if s.game.scene == Scene::Victory {
                "VICTORY"
            } else {
                "DEFEAT"
            }
            .into();
            tint = GOLD;
            controls = "↵ play again   Q quit".into();
        } else {
            if s.intro.active {
                hint = s.intro.lesson().1.into();
                tint = TEXT;
                controls = if s.intro.welcome {
                    "↵ learn to play   Tab skip intro"
                } else if s.selected.is_some() {
                    "↑↓←→ aim   ↵ act   SPACE end turn   Tab skip intro"
                } else {
                    "↑↓←→ cursor   ↵ select   SPACE end turn   Tab skip intro"
                }
                .into();
            }
            if !s.intro.welcome || !s.intro.active {
                match pointed_action(s) {
                    Some(GameAction::Move { unit, to }) => {
                        let u = combat::unit(&s.game.battle, unit).unwrap();
                        hint = format!(
                            "{}  ·  move {}",
                            u.regiment.kind.name(),
                            combat::distances(&s.game.battle, unit)[to.index()]
                        );
                        controls = if s.intro.active {
                            "↑↓←→ aim   ↵ move   Esc cancel   Tab skip intro"
                        } else {
                            "↑↓←→ aim   ↵ move   Esc cancel   SPACE end turn"
                        }
                        .into();
                        tint = BLUE;
                    }
                    Some(GameAction::Attack { unit, target }) => {
                        let (lo, hi) = combat::damage_range(&s.game.battle, unit, target).unwrap();
                        hint = format!("Attack  ·  {lo}–{hi} damage");
                        tint = RED;
                        controls = if s.intro.active {
                            "↑↓←→ aim   ↵ attack   Esc cancel   Tab skip intro"
                        } else {
                            "↑↓←→ aim   ↵ attack   Esc cancel   SPACE end turn"
                        }
                        .into();
                    }
                    _ if !s.game.pending.is_empty() || s.game.battle.side == Faction::Rival => {
                        hint = "Enemy turn".into();
                    }
                    _ if !s.intro.active => {
                        if let Some(u) = s
                            .game
                            .battle
                            .units
                            .iter()
                            .find(|u| u.pos == s.cursor && u.regiment.strength > 0)
                        {
                            hint = format!(
                                "{}  ·  {}/{}{}",
                                u.regiment.kind.name(),
                                u.regiment.strength,
                                u.regiment.kind.max_strength(),
                                if u.done { "  ·  acted" } else { "" }
                            );
                        }
                    }
                    _ => {}
                }
            }
            if !s.status.is_empty() {
                hint = s.status.clone();
                tint = GOLD;
            }
        }
        let hint_area = Rect::new(area.x + 2, area.bottom() - 4, area.width - 4, 1);
        let controls_area = Rect::new(area.x + 2, area.bottom() - 2, area.width - 4, 1);
        frame.render_widget(
            Paragraph::new(hint)
                .centered()
                .style(Style::default().fg(tint)),
            hint_area,
        );
        frame.render_widget(
            Paragraph::new(controls)
                .centered()
                .style(Style::default().fg(MUTED)),
            controls_area,
        );
    }

    fn help(&self, frame: &mut Frame, area: Rect) {
        // On-demand notes are the only extended text. No panel borders.
        for cell in &mut frame.buffer_mut().content {
            if let Color::Rgb(r, g, b) = cell.fg {
                cell.fg = Color::Rgb(r / 3, g / 3, b / 3);
            }
            if let Color::Rgb(r, g, b) = cell.bg {
                cell.bg = Color::Rgb(r / 2, g / 2, b / 2);
            }
        }
        let width = 58.min(area.width - 8);
        let height = 14;
        let notes = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        frame.render_widget(
            Block::default().style(Style::default().bg(BG).fg(TEXT)),
            notes,
        );
        let entries = [
            ("FIELD NOTES", TEXT),
            ("", MUTED),
            ("↑↓←→  cursor       ↵  select, move, attack", TEXT),
            ("SPACE  end turn    Esc  back / pause", TEXT),
            ("Tab  next unit    S  save    Shift-L  load", MUTED),
            ("R  restart        Q  quit", MUTED),
            ("", MUTED),
            ("One move, then one attack per unit.", TEXT),
            ("Infantry: range 1.  Archers: range 2–3.", MUTED),
            ("Forest / hills: 2 movement, −1 incoming damage.", MUTED),
            ("Win by defeating the enemy force.", MUTED),
            ("", MUTED),
            ("↵ / Esc  return", TEXT),
        ];
        for (row, (text, color)) in entries.into_iter().enumerate() {
            frame.render_widget(
                Paragraph::new(text)
                    .centered()
                    .style(Style::default().fg(color)),
                Rect::new(notes.x, notes.y + row as u16, notes.width, 1),
            );
        }
    }
}
