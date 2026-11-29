use super::{
    form::{ElementKind, Field, FieldInput, Form},
    mouse::{handles, Hit, HitMap},
    Builder, Dialog, Focus,
};
use crate::{
    art::{fit_aspect, Art, CellSize},
    deck::{Accent, Element},
    ui::{self, center, fill, first_line, row, BASE, INK, MUTED, PANEL, SELECTION, SOFT, TRACK},
};
use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{
    layout::{Margin, Rect},
    style::{Color, Stylize},
    text::{Line, Span},
    widgets::{Clear, Paragraph},
    Frame,
};
use std::ops::Range;

pub fn render(
    frame: &mut Frame,
    builder: &Builder,
    art: &mut Art,
    cell: CellSize,
    hits: &mut HitMap,
) {
    *hits = HitMap::default();
    art.begin_frame();
    let area = frame.area();
    fill(frame, area, BASE);
    if area.width < 55 || area.height < 16 {
        frame.render_widget(
            Paragraph::new("Resize to 55 × 16").centered().fg(SOFT),
            area,
        );
        return;
    }

    let screen = area.inner(Margin::new(2, 1));
    let accent = builder.player.deck.accent.terminal();
    let header = Line::from(vec![
        Span::raw("▰ Build   ").fg(accent).bold(),
        Span::raw(first_line(&builder.player.deck.title)).fg(INK),
    ]);
    let state = if builder.dirty { "Unsaved" } else { "Saved" };
    let header_area = row(screen, 0);
    let state_width = state.len() as u16;
    let title = Rect::new(
        header_area.x,
        header_area.y,
        header_area.width - state_width - 2,
        1,
    );
    frame.render_widget(header, title);
    hits.push(title, key(KeyCode::Char('d')));
    frame.render_widget(
        Line::from(state)
            .right_aligned()
            .fg(if builder.dirty { accent } else { MUTED }),
        Rect::new(
            header_area.right() - state_width,
            header_area.y,
            state_width,
            1,
        ),
    );

    let workspace = Rect::new(screen.x, screen.y + 2, screen.width, screen.height - 4);
    let side_width = (workspace.width / 4).clamp(18, 34);
    let sidebar = Rect::new(workspace.x, workspace.y, side_width, workspace.height);
    render_sidebar(frame, sidebar, builder, accent, hits);

    let divider = Rect::new(sidebar.right(), workspace.y, 1, workspace.height);
    frame.render_widget(
        Paragraph::new(vec!["│"; usize::from(divider.height)].join("\n")).fg(TRACK),
        divider,
    );
    let available = Rect::new(
        divider.right() + 1,
        workspace.y,
        workspace.right() - divider.right() - 1,
        workspace.height,
    );
    let stage = fit_aspect(available, (16.0 / 9.0) / cell.aspect());
    hits.stage = stage;
    ui::render_stage(frame, stage, &builder.player, art, cell);
    if builder.slide().elements.is_empty() {
        let message = row(stage, stage.height / 2);
        frame.render_widget(
            Line::from("Add an element to start").centered().fg(MUTED),
            message,
        );
    } else if builder.focus == Focus::Elements {
        if let Some(element) = builder.selected_element() {
            for (pos, corner, glyph) in handles(stage, element.bounds().area(stage)) {
                frame.buffer_mut()[(pos.x, pos.y)]
                    .set_char(glyph)
                    .set_fg(accent);
                hits.push(Rect::new(pos.x, pos.y, 1, 1), Hit::Resize(corner));
            }
        }
    }

    let detail = builder.notice.clone().unwrap_or_else(|| {
        match (builder.focus, builder.selected_element()) {
            (Focus::Elements, Some(element)) => {
                let [x, y, w, h] = element.bounds().percentages();
                let [x, y, w, h] = [x, y, w, h].map(|value| {
                    format!("{value:.2}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned()
                });
                let bounds = format!("x {x}%   y {y}%   w {w}%   h {h}%");
                if screen.width >= 80 {
                    format!("{bounds}   Drag to move · corners resize")
                } else {
                    bounds
                }
            }
            _ => builder.file.path.display().to_string(),
        }
    });
    frame.render_widget(Line::from(detail).fg(SOFT), row(screen, screen.height - 2));
    let wide = screen.width >= 80;
    buttons(
        frame,
        row(screen, screen.height - 1),
        hits,
        &[
            (
                if wide { "+ Slide" } else { "+Slide" },
                Hit::Add(Focus::Slides),
            ),
            (
                if wide { "+ Element" } else { "+Elem" },
                Hit::Add(Focus::Elements),
            ),
            ("Edit", key(KeyCode::Enter)),
            ("↑", Hit::Key(KeyCode::Up, KeyModifiers::CONTROL)),
            ("↓", Hit::Key(KeyCode::Down, KeyModifiers::CONTROL)),
            (if wide { "Delete" } else { "Del" }, key(KeyCode::Delete)),
            ("Save", Hit::Key(KeyCode::Char('s'), KeyModifiers::CONTROL)),
            (if wide { "Present" } else { "Play" }, key(KeyCode::F(5))),
            ("?", key(KeyCode::Char('?'))),
        ],
    );

    if let Some(dialog) = &builder.dialog {
        *hits = HitMap::default();
        render_dialog(frame, screen, dialog, accent, hits);
    }
}

fn render_sidebar(
    frame: &mut Frame,
    area: Rect,
    builder: &Builder,
    accent: Color,
    hits: &mut HitMap,
) {
    let deck = &builder.player.deck;
    let slide_limit = ((area.height * 2) / 5).max(3);
    let slide_height = (deck.slides.len() + 1).clamp(3, usize::from(slide_limit)) as u16;
    let slides = Rect::new(area.x, area.y, area.width - 1, slide_height);
    let elements = Rect::new(
        area.x,
        area.y + slide_height + 1,
        area.width - 1,
        area.height - slide_height - 1,
    );
    let slide_items = deck
        .slides
        .iter()
        .enumerate()
        .map(|(index, slide)| format!("{:02}  {}", index + 1, first_line(&slide.title)))
        .collect::<Vec<_>>();
    hits.slides = slides;
    hits.elements = elements;
    let visible = render_list(
        frame,
        slides,
        &slide_items,
        builder.player.current,
        "Slides",
        builder.focus == Focus::Slides,
        accent,
    );
    hits.rows(slides, 1, visible, |index| {
        Hit::Select(Focus::Slides, index)
    });

    let element_items = builder
        .slide()
        .elements
        .iter()
        .map(element_label)
        .collect::<Vec<_>>();
    let visible = render_list(
        frame,
        elements,
        &element_items,
        builder.element,
        "Elements",
        builder.focus == Focus::Elements,
        accent,
    );
    hits.rows(elements, 1, visible, |index| {
        Hit::Select(Focus::Elements, index)
    });
    if element_items.is_empty() {
        frame.render_widget(Line::from("  No elements").fg(MUTED), row(elements, 1));
    }
}

fn element_label(element: &Element) -> String {
    let (label, summary) = match element {
        Element::Text { text, .. } => ("Text", first_line(text).to_owned()),
        Element::Code { code, language, .. } => (
            "Code",
            language
                .as_deref()
                .filter(|lang| !lang.is_empty())
                .unwrap_or_else(|| first_line(code))
                .to_owned(),
        ),
        Element::Sprite { variants, .. } => ("Sprite", format!("{} variants", variants.len())),
        Element::Image { src, .. } => (
            "Image",
            src.file_name()
                .unwrap_or(src.as_os_str())
                .to_string_lossy()
                .into_owned(),
        ),
    };
    format!("{label}  {summary}")
}

fn render_list(
    frame: &mut Frame,
    area: Rect,
    items: &[String],
    selected: usize,
    heading: &str,
    focused: bool,
    accent: Color,
) -> Range<usize> {
    let heading_style = if focused { accent } else { SOFT };
    frame.render_widget(Line::from(heading).fg(heading_style).bold(), row(area, 0));
    let visible = usize::from(area.height - 1).min(items.len());
    let start = selected
        .saturating_sub(visible / 2)
        .min(items.len() - visible);
    for (offset, item) in items[start..start + visible].iter().enumerate() {
        let line = row(area, offset as u16 + 1);
        let selected = start + offset == selected;
        if selected && focused {
            fill(frame, line, SELECTION);
        }
        let indicator = if selected { "▸ " } else { "  " };
        frame.render_widget(
            Line::from(vec![
                Span::raw(indicator).fg(if focused { accent } else { MUTED }),
                Span::raw(item).fg(if selected { INK } else { SOFT }),
            ]),
            line,
        );
    }
    start..start + visible
}

fn key(code: KeyCode) -> Hit {
    Hit::Key(code, KeyModifiers::NONE)
}

fn buttons(frame: &mut Frame, area: Rect, hits: &mut HitMap, choices: &[(&str, Hit)]) {
    draw_buttons(frame, area, hits, choices, None);
}

fn draw_buttons(
    frame: &mut Frame,
    area: Rect,
    hits: &mut HitMap,
    choices: &[(&str, Hit)],
    selected: Option<usize>,
) {
    let mut x = area.x;
    let mut y = area.y;
    for (index, &(label, hit)) in choices.iter().enumerate() {
        let width = label.chars().count() as u16 + if area.width >= 70 { 2 } else { 1 };
        if x + width > area.right() {
            x = area.x;
            y += 1;
        }
        if y >= area.bottom() || width > area.width {
            break;
        }
        let button = Rect::new(x, y, width, 1);
        let active = selected == Some(index);
        fill(frame, button, if active { SELECTION } else { TRACK });
        let label = Line::from(label).fg(INK).centered();
        frame.render_widget(if active { label.bold() } else { label }, button);
        hits.push(button, hit);
        x += width + 1;
    }
}

fn render_dialog(
    frame: &mut Frame,
    screen: Rect,
    dialog: &Dialog,
    accent: Color,
    hits: &mut HitMap,
) {
    let (width, content_height): (u16, u16) = match dialog {
        Dialog::Form(form) if form.fields.len() > 7 => (80, 17),
        Dialog::Form(form) if form.fields.iter().any(Field::multiline) => (80, 14),
        Dialog::Form(_) => (61, 9),
        Dialog::AddElement(_) => (54, 8),
        Dialog::Help => (54, 12),
        Dialog::Exit => (54, 5),
    };
    let panel = center(
        screen,
        width.min(screen.width),
        content_height.saturating_add(2).min(screen.height),
    );
    frame.render_widget(Clear, panel);
    fill(frame, panel, PANEL);
    let inner = panel.inner(Margin::new(2, 1));
    match dialog {
        Dialog::Form(form) => render_form(frame, inner, form, accent, hits),
        Dialog::AddElement(selected) => {
            let choices = ElementKind::ALL
                .into_iter()
                .enumerate()
                .map(|(index, kind)| format!("{}  {}", index + 1, kind.label()))
                .collect::<Vec<_>>();
            let rows = render_list(
                frame,
                inner,
                &choices,
                *selected,
                "Add element",
                true,
                accent,
            );
            hits.rows(inner, 1, rows, |index| {
                key(KeyCode::Char(char::from(b'1' + index as u8)))
            });
            buttons(
                frame,
                row(inner, inner.height - 1),
                hits,
                &[("Cancel (Esc)", key(KeyCode::Esc))],
            );
        }
        Dialog::Help => {
            let help = [
                "Tab              Slides / Elements",
                "↑ ↓              Select",
                "N / Enter        Add / edit selection",
                "Ctrl+↑ / Ctrl+↓  Reorder selection",
                "Shift+arrows     Move element by 1%",
                "Alt+Shift+arrows Resize element by 1%",
                "Drag element or grab a corner to resize",
                "D / Ctrl+S       Deck settings / save",
                "F5 / Q           Present / quit",
                "Delete           Remove selection",
            ];
            frame.render_widget(
                Line::from("Build shortcuts").fg(accent).bold(),
                row(inner, 0),
            );
            for (index, line) in help.iter().enumerate() {
                frame.render_widget(Line::from(*line).fg(INK), row(inner, index as u16 + 1));
            }
            buttons(
                frame,
                row(inner, inner.height - 1),
                hits,
                &[("Close", key(KeyCode::Esc))],
            );
        }
        Dialog::Exit => {
            frame.render_widget(
                Line::from("Save changes before quitting?").fg(INK).bold(),
                row(inner, 0),
            );
            buttons(
                frame,
                row(inner, 2),
                hits,
                &[
                    ("Save and quit", key(KeyCode::Char('s'))),
                    ("Discard", key(KeyCode::Char('d'))),
                    ("Cancel", key(KeyCode::Esc)),
                ],
            );
        }
    }
}

fn render_form(frame: &mut Frame, area: Rect, form: &Form, accent: Color, hits: &mut HitMap) {
    frame.render_widget(
        Line::from(form.title.as_str()).fg(accent).bold(),
        row(area, 0),
    );
    let fields = Rect::new(
        area.x,
        area.y + 2,
        (area.width * 2 / 5).min(27),
        area.height - 4,
    );
    hits.fields = fields;
    let visible = usize::from(fields.height).min(form.fields.len());
    let start = form
        .selected
        .saturating_sub(visible / 2)
        .min(form.fields.len() - visible);
    hits.rows(fields, 0, start..start + visible, Hit::Field);
    for (offset, field) in form.fields[start..start + visible].iter().enumerate() {
        let line = row(fields, offset as u16);
        let selected = start + offset == form.selected;
        if selected {
            fill(frame, line, SELECTION);
        }
        let foreground = if selected { INK } else { SOFT };
        if let FieldInput::Choice { options, index } = &field.input {
            let value = options[*index];
            let width = value.len() as u16 + 1;
            frame.render_widget(
                Line::from(format!("  {}", field.label)).fg(foreground),
                Rect::new(line.x, line.y, line.width - width - 1, 1),
            );
            frame.render_widget(
                Line::from(value)
                    .fg(if selected { accent } else { MUTED })
                    .right_aligned(),
                Rect::new(line.right() - width - 1, line.y, width, 1),
            );
        } else {
            frame.render_widget(
                Line::from(format!("  {}", field.label)).fg(foreground),
                line,
            );
        }
    }
    let field = &form.fields[form.selected];
    let editor = Rect::new(
        fields.right() + 2,
        fields.y,
        area.right() - fields.right() - 2,
        fields.height,
    );
    render_field(frame, editor, field, hits);
    if let Some(error) = &form.error {
        frame.render_widget(
            Line::from(error.as_str()).fg(Color::Rgb(250, 179, 135)),
            row(area, area.height - 2),
        );
    }
    let mut footer = vec![
        ("Apply (F2)", key(KeyCode::F(2))),
        ("Cancel", key(KeyCode::Esc)),
    ];
    if form.sprite() {
        footer.push((
            "+ Variant",
            Hit::Key(KeyCode::Char('n'), KeyModifiers::CONTROL),
        ));
    }
    buttons(frame, row(area, area.height - 1), hits, &footer);
}

fn render_field(frame: &mut Frame, area: Rect, field: &Field, hits: &mut HitMap) {
    match &field.input {
        FieldInput::Text {
            editor,
            multiline,
            color,
        } => {
            let input = Rect::new(
                area.x,
                area.y,
                area.width,
                if *multiline { area.height } else { 1 },
            );
            fill(frame, input, BASE);
            let mut text = input.inner(Margin::new(1, 0));
            if *color {
                text.width -= 3;
                if let Some(color) = editor
                    .lines()
                    .first()
                    .and_then(|line| Accent::parse(line).ok())
                {
                    fill(
                        frame,
                        Rect::new(input.right() - 3, input.y, 2, 1),
                        color.terminal(),
                    );
                }
                render_swatches(frame, area, hits);
            }
            frame.render_widget(editor.as_ref(), text);
            hits.editor = text;
        }
        FieldInput::Choice { options, index } => {
            let choices = options
                .iter()
                .enumerate()
                .map(|(index, label)| (*label, Hit::Choice(index)))
                .collect::<Vec<_>>();
            draw_buttons(
                frame,
                Rect::new(area.x, area.y, area.width, 2),
                hits,
                &choices,
                Some(*index),
            );
            frame.render_widget(Line::from("← → or click to choose").fg(MUTED), row(area, 2));
        }
    }
}

fn render_swatches(frame: &mut Frame, area: Rect, hits: &mut HitMap) {
    const COLORS: [Accent; 8] = [
        Accent::rgb(246, 244, 250),
        Accent::rgb(23, 26, 35),
        Accent::rgb(94, 104, 131),
        Accent::rgb(185, 174, 248),
        Accent::rgb(139, 203, 255),
        Accent::rgb(129, 221, 179),
        Accent::rgb(246, 205, 132),
        Accent::rgb(247, 156, 158),
    ];
    for (index, color) in COLORS.iter().take(usize::from(area.width / 3)).enumerate() {
        let swatch = Rect::new(area.x + index as u16 * 3, area.y + 2, 2, 1);
        fill(frame, swatch, color.terminal());
        hits.push(swatch, Hit::Swatch(Some(*color)));
    }
    buttons(frame, row(area, 3), hits, &[("Default", Hit::Swatch(None))]);
}
