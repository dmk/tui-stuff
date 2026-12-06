mod form;
mod mouse;
mod view;

use self::form::{Edit, ElementKind, Form};
use self::mouse::{Drag, HitMap};
use crate::{
    art::{Art, CellSize, GraphicsMode, KittyLayer},
    deck::{read_image, Deck, Element, Slide},
    player::{self, Action, Player},
    ui, RestoreTerminal,
};
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
    },
    execute,
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub fn run(path: PathBuf, graphics: GraphicsMode) -> io::Result<()> {
    let mut builder = Builder::open(path)?;
    let _restore = RestoreTerminal;
    let mut terminal = ratatui::try_init()?;
    let _input = RestoreInput;
    execute!(io::stdout(), EnableBracketedPaste, EnableMouseCapture)?;
    let mut edit_art = Art::new(false);
    let mut present_art = Art::new(graphics.use_kitty());
    let mut kitty = KittyLayer::new();
    let mut redraw = true;
    let mut max_scroll = 0;
    let mut hits = HitMap::default();
    loop {
        if redraw {
            kitty.hide()?;
            let cell = CellSize::detect();
            if builder.presenting {
                terminal.draw(|frame| {
                    max_scroll = ui::render(frame, &builder.player, &mut present_art, cell)
                })?;
                kitty.show(&present_art)?;
            } else {
                terminal
                    .draw(|frame| view::render(frame, &builder, &mut edit_art, cell, &mut hits))?;
            }
        }
        let was_presenting = builder.presenting;
        match builder.event(event::read()?, max_scroll, &hits) {
            Outcome::Quit => return Ok(()),
            Outcome::Redraw => redraw = true,
            Outcome::Unchanged => redraw = false,
        }
        if was_presenting != builder.presenting {
            if builder.presenting {
                execute!(io::stdout(), DisableMouseCapture)?;
            } else {
                execute!(io::stdout(), EnableMouseCapture)?;
            }
        }
    }
}

struct RestoreInput;

impl Drop for RestoreInput {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture, DisableBracketedPaste);
    }
}

struct Builder {
    player: Player,
    file: DeckFile,
    focus: Focus,
    element: usize,
    dialog: Option<Dialog>,
    presenting: bool,
    notice: Option<String>,
    dirty: bool,
    drag: Option<Drag>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Slides,
    Elements,
}

enum Dialog {
    Form(Form),
    AddElement(usize),
    Help,
    Exit,
}

enum Outcome {
    Unchanged,
    Redraw,
    Quit,
}

impl Builder {
    fn open(path: PathBuf) -> io::Result<Self> {
        let file = DeckFile::open(path)?;
        let deck = match &file.original {
            Some(source) => Deck::load(source, |path| fs::read(directory(&file.path).join(path)))
                .map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{}: {error}", file.path.display()),
                )
            })?,
            None => Deck::new(
                file.path
                    .file_stem()
                    .filter(|name| !name.is_empty())
                    .map_or_else(
                        || "Untitled deck".into(),
                        |name| name.to_string_lossy().into_owned(),
                    ),
            ),
        };
        let dirty = file.original.is_none();
        Ok(Self {
            player: Player::new(deck),
            file,
            focus: Focus::Slides,
            element: 0,
            dialog: None,
            presenting: false,
            notice: None,
            dirty,
            drag: None,
        })
    }

    fn slide(&self) -> &Slide {
        &self.player.deck.slides[self.player.current]
    }

    fn selected_element(&self) -> Option<&Element> {
        self.slide().elements.get(self.element)
    }

    fn event(&mut self, event: Event, max_scroll: u16, hits: &HitMap) -> Outcome {
        use Outcome::*;
        match event {
            Event::Resize(..) => {
                self.drag = None;
                Redraw
            }
            Event::Mouse(event) if !self.presenting => self.mouse(event, hits),
            Event::Paste(text) if !self.presenting => {
                if let Some(Dialog::Form(form)) = &mut self.dialog {
                    if form.paste(&text) {
                        return Redraw;
                    }
                }
                Unchanged
            }
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if self.presenting {
                    if key.code == KeyCode::F(5) && key.kind == KeyEventKind::Press {
                        self.leave_preview();
                        return Redraw;
                    }
                    match player::action_for(key, &self.player, max_scroll) {
                        Some(Action::Quit) => {
                            self.leave_preview();
                            Redraw
                        }
                        Some(action) if player::reduce(&mut self.player, action).changed => Redraw,
                        _ => Unchanged,
                    }
                } else {
                    if key.code == KeyCode::Esc && self.cancel_drag() {
                        return Redraw;
                    }
                    self.drag = None;
                    self.key(key)
                }
            }
            _ => Unchanged,
        }
    }

    fn key(&mut self, key: KeyEvent) -> Outcome {
        use KeyCode::*;
        use Outcome::*;

        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let save = ctrl && key.code == Char('s');
        let press = key.kind == KeyEventKind::Press;
        if let Some(dialog) = &mut self.dialog {
            if key.code == Esc && press {
                self.dialog = None;
                return Redraw;
            }
            return match dialog {
                Dialog::Form(_) if press && (key.code == F(2) || save) => {
                    if self.apply_form() && save {
                        self.save();
                    }
                    Redraw
                }
                Dialog::Form(form) => {
                    if form.key(key) {
                        Redraw
                    } else {
                        Unchanged
                    }
                }
                Dialog::AddElement(selected) => {
                    let last = ElementKind::ALL.len() - 1;
                    let open = match key.code {
                        Up => {
                            *selected = selected.saturating_sub(1);
                            None
                        }
                        Down => {
                            *selected = (*selected + 1).min(last);
                            None
                        }
                        Enter if press => Some(*selected),
                        Char(number @ '1'..='4') if press => Some(usize::from(number as u8 - b'1')),
                        _ => return Unchanged,
                    };
                    if let Some(index) = open {
                        self.dialog =
                            Some(Dialog::Form(Form::element(ElementKind::ALL[index], None)));
                    }
                    Redraw
                }
                Dialog::Help if key.code == Char('?') && press => {
                    self.dialog = None;
                    Redraw
                }
                Dialog::Exit if press && key.code == Char('d') => Quit,
                Dialog::Exit if press && key.code == Char('s') => {
                    self.dialog = None;
                    if self.save() {
                        Quit
                    } else {
                        Redraw
                    }
                }
                _ => Unchanged,
            };
        }

        if !ctrl
            && key
                .modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT)
        {
            let delta = match key.code {
                Left => Some((-1.0, 0.0)),
                Right => Some((1.0, 0.0)),
                Up => Some((0.0, -1.0)),
                Down => Some((0.0, 1.0)),
                _ => None,
            };
            if let Some((dx, dy)) = delta {
                let resize = key
                    .modifiers
                    .contains(KeyModifiers::ALT | KeyModifiers::SHIFT);
                return if self.focus == Focus::Elements && self.nudge(dx, dy, resize) {
                    Redraw
                } else {
                    Unchanged
                };
            }
        }
        if ctrl {
            return match key.code {
                Char('s') if press => {
                    self.save();
                    Redraw
                }
                Up | Down => {
                    self.reorder(if key.code == Up { -1 } else { 1 });
                    Redraw
                }
                Char('c' | 'q') if press => self.quit(),
                _ => Unchanged,
            };
        }
        if !press && !matches!(key.code, Up | Down) {
            return Unchanged;
        }
        self.notice = None;
        match key.code {
            Tab | BackTab => {
                self.focus = match self.focus {
                    Focus::Slides => Focus::Elements,
                    Focus::Elements => Focus::Slides,
                }
            }
            Up | Down => self.select(if key.code == Up { -1 } else { 1 }),
            Char('n') => {
                self.dialog = Some(match self.focus {
                    Focus::Slides => Dialog::Form(Form::slide("", None, true)),
                    Focus::Elements => Dialog::AddElement(0),
                })
            }
            Enter => {
                self.dialog = match self.focus {
                    Focus::Slides => Some(Dialog::Form(Form::slide(
                        &self.slide().title,
                        self.slide().background,
                        false,
                    ))),
                    Focus::Elements => self.selected_element().map(|element| {
                        Dialog::Form(Form::element(ElementKind::of(element), Some(element)))
                    }),
                }
            }
            Char('d') => self.dialog = Some(Dialog::Form(Form::deck(&self.player.deck))),
            Delete | Backspace => self.delete(),
            F(5) => {
                self.presenting = true;
                self.player.scroll = 0;
            }
            Char('?') => self.dialog = Some(Dialog::Help),
            Char('q') | Esc => return self.quit(),
            _ => return Unchanged,
        }
        Redraw
    }

    fn leave_preview(&mut self) {
        self.presenting = false;
        self.player.blank = false;
        self.player.overlay = None;
        self.player.scroll = 0;
        self.element = self
            .element
            .min(self.slide().elements.len().saturating_sub(1));
    }

    fn quit(&mut self) -> Outcome {
        if self.dirty {
            self.dialog = Some(Dialog::Exit);
            Outcome::Redraw
        } else {
            Outcome::Quit
        }
    }

    fn select(&mut self, delta: isize) {
        match self.focus {
            Focus::Slides => {
                let next = step(self.player.current, delta, self.player.deck.slides.len());
                self.select_slide(next);
            }
            Focus::Elements => {
                self.element = step(self.element, delta, self.slide().elements.len())
            }
        }
    }

    fn select_slide(&mut self, index: usize) {
        if index != self.player.current {
            self.player.current = index;
            self.element = 0;
        }
    }

    fn reorder(&mut self, delta: isize) {
        match self.focus {
            Focus::Slides => {
                let from = self.player.current;
                let to = step(from, delta, self.player.deck.slides.len());
                if from == to {
                    return;
                }
                self.player.deck.slides.swap(from, to);
                self.player.current = to;
            }
            Focus::Elements => {
                let from = self.element;
                let elements = &mut self.player.deck.slides[self.player.current].elements;
                let to = step(from, delta, elements.len());
                if from == to {
                    return;
                }
                elements.swap(from, to);
                self.element = to;
            }
        }
        self.changed();
    }

    fn nudge(&mut self, dx: f64, dy: f64, resize: bool) -> bool {
        let changed = self.player.deck.slides[self.player.current]
            .elements
            .get_mut(self.element)
            .is_some_and(|element| element.bounds_mut().nudge(dx, dy, resize));
        if changed {
            self.dirty = true;
            self.notice = None;
        }
        changed
    }

    fn delete(&mut self) {
        match self.focus {
            Focus::Slides if self.player.deck.slides.len() == 1 => {
                self.notice = Some("A deck needs at least one slide".into());
                return;
            }
            Focus::Slides => {
                self.player.deck.slides.remove(self.player.current);
                self.player.current = self.player.current.min(self.player.deck.slides.len() - 1);
                self.element = 0;
            }
            Focus::Elements => {
                let elements = &mut self.player.deck.slides[self.player.current].elements;
                if elements.is_empty() {
                    return;
                }
                elements.remove(self.element);
                self.element = self.element.min(elements.len().saturating_sub(1));
            }
        }
        self.changed();
    }

    fn apply_form(&mut self) -> bool {
        let Some(Dialog::Form(form)) = self.dialog.take() else {
            return false;
        };
        let mut form = form;
        match form.edit().and_then(|edit| self.apply(edit)) {
            Ok(()) => {
                self.changed();
                true
            }
            Err(error) => {
                form.error = Some(error);
                self.dialog = Some(Dialog::Form(form));
                false
            }
        }
    }

    fn apply(&mut self, edit: Edit) -> Result<(), String> {
        match edit {
            Edit::Deck {
                title,
                accent,
                background,
            } => {
                self.player.deck.title = title;
                self.player.deck.accent = accent;
                self.player.deck.background = background;
            }
            Edit::Slide {
                title,
                background,
                insert: true,
            } => {
                self.player.current += 1;
                self.player.deck.slides.insert(
                    self.player.current,
                    Slide {
                        title,
                        background,
                        elements: Vec::new(),
                    },
                );
                self.element = 0;
            }
            Edit::Slide {
                title,
                background,
                insert: false,
            } => {
                let slide = &mut self.player.deck.slides[self.player.current];
                slide.title = title;
                slide.background = background;
            }
            Edit::Element { element, insert } => {
                if let Some(src) = element.image_source() {
                    let raster =
                        read_image(src, |path| fs::read(directory(&self.file.path).join(path)))?;
                    self.player.deck.images.insert(src.to_path_buf(), raster);
                }
                let elements = &mut self.player.deck.slides[self.player.current].elements;
                if insert {
                    self.element = elements.len();
                    elements.push(element);
                } else {
                    elements[self.element] = element;
                }
            }
        }
        Ok(())
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.player.revision = self.player.revision.wrapping_add(1);
        self.notice = None;
    }

    fn save(&mut self) -> bool {
        if !self.dirty {
            self.notice = Some("Already saved".into());
            return true;
        }
        match self.file.save(&self.player.deck) {
            Ok(()) => {
                self.dirty = false;
                self.notice = Some(format!("Saved {}", self.file.path.display()));
                true
            }
            Err(error) => {
                self.notice = Some(format!("Could not save · {error}"));
                false
            }
        }
    }
}

fn step(index: usize, delta: isize, length: usize) -> usize {
    index
        .saturating_add_signed(delta)
        .min(length.saturating_sub(1))
}

struct DeckFile {
    path: PathBuf,
    original: Option<String>,
}

impl DeckFile {
    fn open(path: PathBuf) -> io::Result<Self> {
        let original = read_optional(&path)?;
        Ok(Self { path, original })
    }

    fn save(&mut self, deck: &Deck) -> io::Result<()> {
        let source = serde_json::to_string_pretty(deck)? + "\n";
        let path = if self.original.is_some() {
            fs::canonicalize(&self.path)?
        } else {
            self.path.clone()
        };
        let mut pending = NamedTempFile::new_in(directory(&path))?;
        pending.write_all(source.as_bytes())?;
        if self.original.is_some() {
            pending
                .as_file()
                .set_permissions(fs::metadata(&path)?.permissions())?;
        }
        pending.as_file().sync_all()?;

        if read_optional(&self.path)? != self.original {
            return Err(io::Error::other(
                "the deck changed on disk. Reopen it before saving",
            ));
        }
        if self.original.is_some() {
            pending.persist(path)?;
        } else {
            pending.persist_noclobber(path)?;
        }
        self.original = Some(source);
        Ok(())
    }
}

fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(source) => Ok(Some(source)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::{Bounds, TextStyle};

    #[test]
    fn saved_deck_reopens_with_edited_content_and_relative_bounds() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("deck.json");
        let mut builder = Builder::open(path.clone()).unwrap();
        let bounds = Bounds::try_from([10.5, 20.0, 70.0, 30.0]).unwrap();
        builder
            .apply(Edit::Element {
                insert: true,
                element: Element::Text {
                    bounds,
                    text: "Hello\nslides".into(),
                    style: TextStyle::Display,
                    format: Default::default(),
                },
            })
            .unwrap();
        builder.changed();
        assert!(!path.exists());
        assert!(builder.save());

        let reopened = Builder::open(path).unwrap();
        let [Element::Text {
            bounds,
            text,
            style,
            ..
        }] = reopened.slide().elements.as_slice()
        else {
            panic!("saved text element could not be reopened");
        };
        assert_eq!(bounds.percentages(), [10.5, 20.0, 70.0, 30.0]);
        assert_eq!(text, "Hello\nslides");
        assert!(matches!(style, TextStyle::Display));
    }

    #[test]
    fn saving_does_not_overwrite_a_changed_or_newly_created_file() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("deck.json");
        let mut new = DeckFile::open(path.clone()).unwrap();
        let mut existing = DeckFile::open(path.clone()).unwrap();
        existing.save(&Deck::new("Other deck".into())).unwrap();
        let expected = fs::read_to_string(&path).unwrap();

        assert!(new.save(&Deck::new("New deck".into())).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);

        fs::write(&path, "edited outside slides").unwrap();
        assert!(existing.save(&Deck::new("Old deck".into())).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "edited outside slides");
    }

    #[test]
    fn nudging_keeps_fractional_elements_inside_the_slide() {
        let mut bounds = Bounds::try_from([50.25, 20.0, 49.25, 10.0]).unwrap();
        assert!(bounds.nudge(1.0, 0.0, false));
        assert_eq!(bounds.percentages(), [50.75, 20.0, 49.25, 10.0]);
        assert!(!bounds.nudge(1.0, 0.0, true));
        assert!(bounds.nudge(-1.0, 0.0, true));
        assert_eq!(bounds.percentages(), [50.75, 20.0, 48.25, 10.0]);
    }
}
