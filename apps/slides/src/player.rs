use crate::deck::Deck;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use tui_dispatch::ReducerResult;

pub struct Player {
    pub deck: Deck,
    pub current: usize,
    pub scroll: u16,
    pub chrome: bool,
    pub blank: bool,
    pub overlay: Option<Overlay>,
    pub revision: u64,
}

impl Player {
    pub fn new(deck: Deck) -> Self {
        Self {
            deck,
            current: 0,
            scroll: 0,
            chrome: true,
            blank: false,
            overlay: None,
            revision: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Overlay {
    Help,
    Index { selected: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, tui_dispatch::Action)]
pub enum Action {
    GoTo(usize),
    ScrollTo(u16),
    Select(usize),
    OpenIndex,
    OpenHelp,
    CloseOverlay,
    ToggleBlank,
    ToggleChrome,
    Quit,
}

pub fn reduce(state: &mut Player, action: Action) -> ReducerResult {
    match action {
        Action::GoTo(index) => {
            let next = index.min(state.deck.slides.len() - 1);
            let overlay_closed = state.overlay.take().is_some();
            if next != state.current {
                state.current = next;
                state.scroll = 0;
            } else if !overlay_closed {
                return ReducerResult::unchanged();
            }
        }
        Action::ScrollTo(scroll) => {
            if state.scroll == scroll {
                return ReducerResult::unchanged();
            }
            state.scroll = scroll;
        }
        Action::Select(index) => {
            state.overlay = Some(Overlay::Index {
                selected: index.min(state.deck.slides.len() - 1),
            });
        }
        Action::OpenIndex => {
            state.overlay = Some(Overlay::Index {
                selected: state.current,
            });
        }
        Action::OpenHelp => state.overlay = Some(Overlay::Help),
        Action::CloseOverlay => state.overlay = None,
        Action::ToggleBlank => state.blank = !state.blank,
        Action::ToggleChrome => state.chrome = !state.chrome,
        Action::Quit => return ReducerResult::unchanged(),
    }
    ReducerResult::changed()
}

pub fn action_for(key: KeyEvent, state: &Player, max_scroll: u16) -> Option<Action> {
    use Action::*;
    use KeyCode::*;

    if key.kind == KeyEventKind::Release {
        return None;
    }
    let press = key.kind == KeyEventKind::Press;
    if key.code == Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        return Some(Quit);
    }
    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    if press && key.code == Char('q') {
        return Some(Quit);
    }
    if state.blank {
        return (press && matches!(key.code, Esc | Char('b'))).then_some(ToggleBlank);
    }

    let last = state.deck.slides.len() - 1;
    let scroll = state.scroll.min(max_scroll);
    match state.overlay {
        Some(Overlay::Help) => match key.code {
            Esc | Char('?') if press => Some(CloseOverlay),
            _ => None,
        },
        Some(Overlay::Index { selected }) => match key.code {
            Esc | Tab if press => Some(CloseOverlay),
            Enter if press => Some(GoTo(selected)),
            Up => Some(Select(selected.saturating_sub(1))),
            Down => Some(Select((selected + 1).min(last))),
            Home => Some(Select(0)),
            End => Some(Select(last)),
            _ => None,
        },
        None => match key.code {
            Right | PageDown | Char(' ') | Enter => Some(GoTo((state.current + 1).min(last))),
            Left | PageUp | Backspace => Some(GoTo(state.current.saturating_sub(1))),
            Home => Some(GoTo(0)),
            End => Some(GoTo(last)),
            Up => Some(ScrollTo(scroll.saturating_sub(1))),
            Down => Some(ScrollTo(scroll.saturating_add(1).min(max_scroll))),
            Tab if press => Some(OpenIndex),
            Char('?') if press => Some(OpenHelp),
            Char('b') if press => Some(ToggleBlank),
            Char('h') if press => Some(ToggleChrome),
            Esc if press => Some(Quit),
            _ => None,
        },
    }
}
