use crate::{
    art::{fit_aspect, Art, CellSize},
    player::{Overlay, Player},
};
use ratatui::{
    layout::{Margin, Rect},
    style::{Color, Stylize},
    text::{Line, Span, Text},
    widgets::{Block, Clear, Paragraph},
    Frame,
};

pub(crate) const BASE: Color = Color::Rgb(13, 15, 21);
const STAGE: Color = Color::Rgb(23, 26, 35);
pub(crate) const PANEL: Color = Color::Rgb(34, 37, 49);
pub(crate) const SELECTION: Color = Color::Rgb(55, 53, 74);
pub(crate) const INK: Color = Color::Rgb(246, 244, 250);
pub(crate) const SOFT: Color = Color::Rgb(177, 182, 199);
pub(crate) const MUTED: Color = Color::Rgb(143, 150, 170);
pub(crate) const TRACK: Color = Color::Rgb(48, 52, 66);

pub fn render(frame: &mut Frame, player: &Player, art: &mut Art, cell: CellSize) -> u16 {
    art.begin_frame();
    let area = frame.area();
    if player.blank {
        fill(frame, area, Color::Rgb(0, 0, 0));
        return 0;
    }
    fill(frame, area, BASE);
    if area.width < 24 || area.height < 8 {
        frame.render_widget(
            Paragraph::new("Resize to 24 × 8\nq to quit")
                .centered()
                .fg(SOFT),
            area,
        );
        return 0;
    }

    let field = area.inner(Margin::new(
        (f64::from(area.width) * 0.04).round().max(1.0) as u16,
        (f64::from(area.height) * 0.09).round().max(1.0) as u16,
    ));
    let stage = fit_aspect(field, (16.0 / 9.0) / cell.aspect());
    let accent = player.deck.accent.terminal();
    let max_scroll = render_stage(frame, stage, player, art, cell);
    if player.chrome {
        render_chrome(frame, stage, player, max_scroll, accent);
    }
    match player.overlay {
        Some(Overlay::Help) => render_help(frame, area, accent),
        Some(Overlay::Index { selected }) => render_index(frame, area, player, selected, accent),
        None => {}
    }
    max_scroll
}

pub(crate) fn render_stage(
    frame: &mut Frame,
    stage: Rect,
    player: &Player,
    art: &mut Art,
    cell: CellSize,
) -> u16 {
    let deck = &player.deck;
    let background = deck.slides[player.current].background.or(deck.background);
    fill(
        frame,
        stage,
        background.map_or(STAGE, crate::deck::Accent::terminal),
    );
    art.render(frame, stage, player, cell)
}

fn render_chrome(frame: &mut Frame, stage: Rect, player: &Player, max_scroll: u16, accent: Color) {
    let total = player.deck.slides.len();
    let digits = total.to_string().len().max(2);
    let count = format!("{:0digits$} / {total:0digits$}", player.current + 1);
    let title_width = stage.width.saturating_sub(count.len() as u16 + 2);
    let y = stage.y.saturating_sub(if stage.y >= 2 { 2 } else { 1 });
    frame.render_widget(
        Line::from(vec![
            Span::raw("▰ ").fg(accent),
            Span::raw(first_line(&player.deck.title)).fg(SOFT),
        ]),
        Rect::new(stage.x, y, title_width, 1),
    );
    frame.render_widget(
        Line::from(count).fg(SOFT).right_aligned(),
        Rect::new(stage.x + title_width, y, stage.width - title_width, 1),
    );

    let footer_y = stage.bottom();
    let show_track = footer_y + 1 < frame.area().bottom();
    if show_track {
        let progress = (usize::from(stage.width) * (player.current + 1)).div_ceil(total);
        let track = Line::from(vec![
            Span::raw("━".repeat(progress)).fg(accent),
            Span::raw("─".repeat(usize::from(stage.width) - progress)).fg(TRACK),
        ]);
        frame.render_widget(track, Rect::new(stage.x, footer_y, stage.width, 1));
    }

    let hints = if stage.width >= 51 {
        "← → navigate   Tab slides   ? keys"
    } else {
        "← →   Tab   ?"
    };
    let y = footer_y + u16::from(show_track);
    let scroll_hint = if max_scroll > 0 { "↑ ↓ scroll" } else { "" };
    let hint_width = stage
        .width
        .saturating_sub(scroll_hint.chars().count() as u16);
    frame.render_widget(
        Line::from(hints).fg(MUTED),
        Rect::new(stage.x, y, hint_width, 1),
    );
    frame.render_widget(
        Line::from(scroll_hint).fg(MUTED).right_aligned(),
        Rect::new(stage.x + hint_width, y, stage.width - hint_width, 1),
    );
}

fn render_index(frame: &mut Frame, area: Rect, player: &Player, selected: usize, accent: Color) {
    let slides = &player.deck.slides;
    let panel = panel(frame, area, (slides.len().min(13) + 4) as u16);
    frame.render_widget(Line::from("Slides").fg(INK).bold(), row(panel, 0));

    let visible = usize::from(panel.height - 2).min(slides.len());
    let start = selected
        .saturating_sub(visible / 2)
        .min(slides.len() - visible);
    let digits = slides.len().to_string().len().max(2);
    for (offset, slide) in slides[start..start + visible].iter().enumerate() {
        let index = start + offset;
        let label = Line::from(vec![
            Span::raw(if index == player.current {
                " ▸ "
            } else {
                "   "
            })
            .fg(accent),
            Span::raw(format!("{:0digits$}  ", index + 1)).fg(MUTED),
            Span::raw(first_line(&slide.title)),
        ])
        .fg(if index == selected { INK } else { SOFT });
        let line = row(panel, offset as u16 + 1);
        if index == selected {
            fill(frame, line, SELECTION);
        }
        frame.render_widget(label, line);
    }
    frame.render_widget(
        Line::from("↑ ↓   Enter open   Esc").fg(MUTED),
        row(panel, panel.height - 1),
    );
}

fn render_help(frame: &mut Frame, area: Rect, accent: Color) {
    let panel = panel(frame, area, 11);
    let keys = [
        ("← → / PgUp PgDn", "Change slide"),
        ("Home / End", "First / last slide"),
        ("↑ ↓", "Scroll long slides"),
        ("Tab", "Slide picker"),
        ("B", "Black screen"),
        ("H", "Hide or show controls"),
        ("Q / Esc", "Close presentation"),
    ];
    let heading = Line::from("Keyboard shortcuts").fg(INK).bold();
    if panel.height >= 9 && panel.width >= 38 {
        frame.render_widget(heading, row(panel, 0));
        for (offset, (key, action)) in keys.into_iter().enumerate() {
            frame.render_widget(
                Line::from(vec![
                    Span::raw(format!("{key:<18}")).fg(accent),
                    Span::raw(action).fg(SOFT),
                ]),
                row(panel, offset as u16 + 1),
            );
        }
        frame.render_widget(Line::from("? / Esc close").fg(MUTED), row(panel, 8));
    } else {
        let compact = Text::from(vec![
            heading,
            Line::from("← → change   ↑ ↓ scroll"),
            Line::from("Tab slides   B black"),
            Line::from("H controls   Q quit"),
            Line::from("? / Esc close"),
        ]);
        frame.render_widget(Paragraph::new(compact).fg(SOFT), panel);
    }
}

pub(crate) fn first_line(text: &str) -> &str {
    text.trim().lines().next().unwrap_or_default()
}

fn panel(frame: &mut Frame, area: Rect, height: u16) -> Rect {
    let panel = center(
        area,
        area.width.saturating_sub(2).min(58),
        height.min(area.height - 1),
    );
    frame.render_widget(Clear, panel);
    fill(frame, panel, PANEL);
    panel.inner(Margin::new(2, 1))
}

pub(crate) fn center(area: Rect, width: u16, height: u16) -> Rect {
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

pub(crate) fn row(area: Rect, offset: u16) -> Rect {
    Rect::new(area.x, area.y + offset, area.width, 1)
}

pub(crate) fn fill(frame: &mut Frame, area: Rect, background: Color) {
    frame.render_widget(Block::new().bg(background), area);
}
