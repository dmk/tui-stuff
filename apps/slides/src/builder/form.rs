use crate::{
    deck::{Accent, Bounds, Deck, Element, TextFormat, TextStyle},
    ui::{BASE, INK},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    layout::{Position, Rect},
    style::Style,
};
use ratatui_textarea::{CursorMove, TextArea};

#[derive(Clone, Copy)]
pub enum ElementKind {
    Text,
    Code,
    Sprite,
    Image,
}

impl ElementKind {
    pub const ALL: [Self; 4] = [Self::Text, Self::Code, Self::Sprite, Self::Image];

    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Code => "Code",
            Self::Sprite => "ASCII sprite",
            Self::Image => "Image",
        }
    }

    pub fn of(element: &Element) -> Self {
        match element {
            Element::Text { .. } => Self::Text,
            Element::Code { .. } => Self::Code,
            Element::Sprite { .. } => Self::Sprite,
            Element::Image { .. } => Self::Image,
        }
    }
}

enum Target {
    Deck,
    Slide { insert: bool },
    Element { kind: ElementKind, insert: bool },
}

pub enum Edit {
    Deck {
        title: String,
        accent: Accent,
        background: Option<Accent>,
    },
    Slide {
        title: String,
        background: Option<Accent>,
        insert: bool,
    },
    Element {
        element: Element,
        insert: bool,
    },
}

pub struct Form {
    target: Target,
    pub title: String,
    pub fields: Vec<Field>,
    pub selected: usize,
    pub error: Option<String>,
    mouse_anchor: Option<Position>,
}

pub struct Field {
    pub label: String,
    pub input: FieldInput,
}

pub enum FieldInput {
    Text {
        editor: Box<TextArea<'static>>,
        multiline: bool,
        color: bool,
    },
    Choice {
        options: &'static [&'static str],
        index: usize,
    },
}

impl Field {
    fn new(label: impl Into<String>, value: &str, multiline: bool) -> Self {
        Self {
            label: label.into(),
            input: FieldInput::Text {
                editor: editor(value, multiline),
                multiline,
                color: false,
            },
        }
    }

    fn color(label: &str, value: Option<Accent>) -> Self {
        let value = value.map(Accent::hex).unwrap_or_default();
        Self {
            label: label.into(),
            input: FieldInput::Text {
                editor: color_editor(&value),
                multiline: false,
                color: true,
            },
        }
    }

    fn choice(label: &str, options: &'static [&'static str], value: &str) -> Self {
        let index = options
            .iter()
            .position(|choice| *choice == value)
            .unwrap_or(0);
        Self {
            label: label.into(),
            input: FieldInput::Choice { options, index },
        }
    }

    fn emphasis(label: &str, value: Option<bool>) -> Self {
        Self::choice(
            label,
            &["preset", "on", "off"],
            match value {
                None => "preset",
                Some(true) => "on",
                Some(false) => "off",
            },
        )
    }

    fn value(&self) -> String {
        match &self.input {
            FieldInput::Text { editor, .. } => editor.lines().join("\n"),
            FieldInput::Choice { options, index } => options[*index].into(),
        }
    }

    pub fn multiline(&self) -> bool {
        matches!(
            self.input,
            FieldInput::Text {
                multiline: true,
                ..
            }
        )
    }
}

fn editor(value: &str, multiline: bool) -> Box<TextArea<'static>> {
    let mut editor = TextArea::new(value.split('\n').map(str::to_owned).collect());
    editor.set_style(Style::new().fg(INK));
    editor.set_cursor_style(Style::new().fg(BASE).bg(INK));
    editor.set_cursor_line_style(Style::new());
    if !multiline {
        editor.move_cursor(CursorMove::End);
    }
    Box::new(editor)
}

fn color_editor(value: &str) -> Box<TextArea<'static>> {
    let mut editor = editor(value, false);
    editor.set_placeholder_text("Default · #RRGGBB");
    editor
}

fn token(value: impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .expect("choice serializes")
        .as_str()
        .expect("choice is a string")
        .to_owned()
}

impl Form {
    pub fn deck(deck: &Deck) -> Self {
        Self::new(
            Target::Deck,
            "Deck settings",
            vec![
                Field::new("Title", &deck.title, false),
                Field::color("Accent color", Some(deck.accent)),
                Field::color("Slide background", deck.background),
            ],
        )
    }

    pub fn slide(title: &str, background: Option<Accent>, insert: bool) -> Self {
        Self::new(
            Target::Slide { insert },
            if insert {
                "New slide"
            } else {
                "Slide settings"
            },
            vec![
                Field::new("Title", title, false),
                Field::color("Background", background),
            ],
        )
    }

    pub fn element(kind: ElementKind, old: Option<&Element>) -> Self {
        let bounds = old.map_or(
            match kind {
                ElementKind::Text => [9.0, 14.0, 82.0, 20.0],
                ElementKind::Code => [9.0, 42.0, 82.0, 32.0],
                ElementKind::Sprite | ElementKind::Image => [21.0, 19.0, 58.0, 62.0],
            },
            |element| element.bounds().percentages(),
        );
        let bounds = bounds.map(|value| value.to_string()).join(", ");
        let mut fields = vec![Field::new("Bounds · x, y, w, h (%)", &bounds, false)];
        match kind {
            ElementKind::Text => {
                let (text, style, format) = match old {
                    Some(Element::Text {
                        text,
                        style,
                        format,
                        ..
                    }) => (text.as_str(), *style, *format),
                    _ => ("", TextStyle::Body, TextFormat::default()),
                };
                fields.extend([
                    Field::new("Text", text, true),
                    Field::choice(
                        "Preset",
                        &["body", "heading", "display", "accent", "quote"],
                        &token(style),
                    ),
                    Field::color("Text color", format.foreground),
                    Field::color("Box background", format.background),
                    Field::choice(
                        "Horizontal align",
                        &["left", "center", "right"],
                        &token(format.horizontal),
                    ),
                    Field::choice(
                        "Vertical align",
                        &["top", "center", "bottom"],
                        &token(format.vertical),
                    ),
                    Field::emphasis("Bold", format.bold),
                    Field::emphasis("Italic", format.italic),
                    Field::emphasis("Underline", format.underline),
                    Field::emphasis("Strikethrough", format.strikethrough),
                ]);
            }
            ElementKind::Code => {
                let (source, language) = match old {
                    Some(Element::Code { code, language, .. }) => {
                        (code.as_str(), language.as_deref().unwrap_or(""))
                    }
                    _ => ("", ""),
                };
                fields.extend([
                    Field::new("Code", source, true),
                    Field::new("Language · optional", language, false),
                ]);
            }
            ElementKind::Sprite => {
                let (color, variants) = match old {
                    Some(Element::Sprite {
                        color, variants, ..
                    }) => (*color, variants.as_slice()),
                    _ => (None, &[][..]),
                };
                fields.push(Field::color("Color", color));
                for (i, variant) in variants.iter().enumerate() {
                    fields.push(Field::new(format!("Variant {}", i + 1), variant, true));
                }
                if variants.is_empty() {
                    fields.push(Field::new("Variant 1", "", true));
                }
            }
            ElementKind::Image => {
                let path = old
                    .and_then(Element::image_source)
                    .map(|path| path.to_string_lossy());
                fields.push(Field::new(
                    "Path relative to deck",
                    path.as_deref().unwrap_or(""),
                    false,
                ));
            }
        }
        let insert = old.is_none();
        let title = format!("{} {}", if insert { "Add" } else { "Edit" }, kind.label());
        let mut form = Self::new(Target::Element { kind, insert }, title, fields);
        if insert {
            form.selected = if matches!(kind, ElementKind::Sprite) {
                2
            } else {
                1
            };
        }
        form
    }

    fn new(target: Target, title: impl Into<String>, fields: Vec<Field>) -> Self {
        Self {
            target,
            title: title.into(),
            fields,
            selected: 0,
            error: None,
            mouse_anchor: None,
        }
    }

    pub fn sprite(&self) -> bool {
        matches!(
            self.target,
            Target::Element {
                kind: ElementKind::Sprite,
                ..
            }
        )
    }

    pub fn key(&mut self, key: KeyEvent) -> bool {
        self.mouse_anchor = None;
        match (key.code, key.modifiers.contains(KeyModifiers::CONTROL)) {
            (KeyCode::BackTab, _) => {
                self.selected = (self.selected + self.fields.len() - 1) % self.fields.len();
            }
            (KeyCode::Tab, false) => self.selected = (self.selected + 1) % self.fields.len(),
            (KeyCode::Char('n'), true) if self.sprite() => {
                self.fields.push(Field::new(
                    format!("Variant {}", self.fields.len() - 1),
                    "",
                    true,
                ));
                self.selected = self.fields.len() - 1;
            }
            _ => match &mut self.fields[self.selected].input {
                FieldInput::Text {
                    editor, multiline, ..
                } => {
                    if key.code == KeyCode::Char('a')
                        && key.modifiers.contains(KeyModifiers::CONTROL)
                    {
                        editor.select_all();
                    } else if !*multiline
                        && matches!(key.code, KeyCode::Enter | KeyCode::Up | KeyCode::Down)
                    {
                        return false;
                    } else {
                        editor.input(key);
                    }
                }
                FieldInput::Choice { options, index } => {
                    let delta = match key.code {
                        KeyCode::Left => options.len() - 1,
                        KeyCode::Right | KeyCode::Char(' ') | KeyCode::Enter => 1,
                        _ => return false,
                    };
                    *index = (*index + delta) % options.len();
                }
            },
        }
        true
    }

    pub fn paste(&mut self, input: &str) -> bool {
        self.mouse_anchor = None;
        let FieldInput::Text {
            editor, multiline, ..
        } = &mut self.fields[self.selected].input
        else {
            return false;
        };
        if *multiline {
            editor.insert_str(input.replace("\r\n", "\n").replace('\r', "\n"))
        } else {
            editor.insert_str(input.lines().collect::<Vec<_>>().join(" "))
        }
    }

    pub fn choose(&mut self, choice: usize) {
        if let FieldInput::Choice { options, index } = &mut self.fields[self.selected].input {
            if choice < options.len() {
                *index = choice;
            }
        }
    }

    pub fn pick_color(&mut self, color: Option<Accent>) {
        if let FieldInput::Text {
            editor: input,
            color: true,
            ..
        } = &mut self.fields[self.selected].input
        {
            *input = color_editor(&color.map(Accent::hex).unwrap_or_default());
        }
    }

    pub fn mouse(&mut self, event: MouseEvent, area: Rect) -> bool {
        use MouseEventKind::*;
        let point = Position::new(event.column, event.row);
        let FieldInput::Text { editor, .. } = &mut self.fields[self.selected].input else {
            return false;
        };
        let extend = match event.kind {
            Down(MouseButton::Left) => {
                self.mouse_anchor = area.contains(point).then_some(point);
                if self.mouse_anchor.is_none() {
                    return false;
                }
                editor.cancel_selection();
                false
            }
            Drag(MouseButton::Left) if self.mouse_anchor.is_some() => true,
            Up(MouseButton::Left) => {
                let Some(start) = self.mouse_anchor.take() else {
                    return false;
                };
                if start == point && editor.selection_range().is_none() {
                    return false;
                }
                true
            }
            ScrollUp | ScrollDown if area.contains(point) => {
                editor.input(event);
                return true;
            }
            _ => return false,
        };
        if area.is_empty() {
            return false;
        }
        if extend && editor.selection_range().is_none() {
            editor.start_selection();
        }
        let x = point.x.clamp(area.left(), area.right() - 1) - area.x;
        let y = point.y.clamp(area.top(), area.bottom() - 1) - area.y;
        let (row, col) = editor.scroll_offset();
        let location = editor.screen_to_data(
            usize::from(row) + usize::from(y),
            usize::from(col) + usize::from(x),
        );
        editor.move_cursor(CursorMove::Jump(
            location.0.min(u16::MAX as usize) as u16,
            location.1.min(u16::MAX as usize) as u16,
        ));
        true
    }

    pub fn edit(&self) -> Result<Edit, String> {
        let value = |index: usize| self.fields[index].value();
        let color = |index: usize| -> Result<Option<Accent>, String> {
            let value = value(index);
            let value = value.trim();
            if value.is_empty() {
                Ok(None)
            } else {
                Accent::parse(value)
                    .map(Some)
                    .map_err(|error| format!("{} {error}", self.fields[index].label))
            }
        };
        let emphasis = |index| match value(index).as_str() {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        };
        let required_title = || {
            let title = value(0).trim().to_owned();
            if title.is_empty() {
                Err("Enter a title".to_owned())
            } else {
                Ok(title)
            }
        };
        match self.target {
            Target::Deck => Ok(Edit::Deck {
                title: required_title()?,
                accent: color(1)?.unwrap_or_default(),
                background: color(2)?,
            }),
            Target::Slide { insert } => Ok(Edit::Slide {
                title: required_title()?,
                background: color(1)?,
                insert,
            }),
            Target::Element { kind, insert } => {
                let values: [f64; 4] =
                    serde_json::from_str(&format!("[{}]", value(0))).map_err(|_| {
                        "Enter four comma-separated percentages for the bounds".to_owned()
                    })?;
                let bounds = Bounds::try_from(values)?;
                let element = match kind {
                    ElementKind::Text => Element::Text {
                        bounds,
                        text: value(1),
                        style: parse_choice(value(2))?,
                        format: TextFormat {
                            foreground: color(3)?,
                            background: color(4)?,
                            horizontal: parse_choice(value(5))?,
                            vertical: parse_choice(value(6))?,
                            bold: emphasis(7),
                            italic: emphasis(8),
                            underline: emphasis(9),
                            strikethrough: emphasis(10),
                        },
                    },
                    ElementKind::Code => {
                        let language = value(2).trim().to_owned();
                        Element::Code {
                            bounds,
                            code: value(1),
                            language: (!language.is_empty()).then_some(language),
                        }
                    }
                    ElementKind::Sprite => {
                        let color = color(1)?;
                        let variants = self.fields[2..]
                            .iter()
                            .map(Field::value)
                            .filter(|variant| !variant.trim().is_empty())
                            .collect();
                        Element::Sprite {
                            bounds,
                            variants,
                            color,
                        }
                    }
                    ElementKind::Image => Element::Image {
                        bounds,
                        src: value(1).into(),
                    },
                };
                element
                    .validate()
                    .map_err(|error| format!("{} {error}", kind.label()))?;
                Ok(Edit::Element { element, insert })
            }
        }
    }
}

fn parse_choice<T: serde::de::DeserializeOwned>(value: String) -> Result<T, String> {
    serde_json::from_value(value.into()).map_err(|error| error.to_string())
}
