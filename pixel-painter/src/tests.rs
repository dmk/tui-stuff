use super::{
    action::Action,
    export,
    reducer::{line_points, update as reducer},
    state::*,
    ui::*,
};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{backend::TestBackend, layout::Rect, Terminal};
use tui_dispatch::Store;

fn paint(s: &mut AppState, x: usize, y: usize) {
    reducer(s, Action::StrokeBegin { x, y, erase: false });
    reducer(s, Action::StrokeEnd);
}
#[test]
fn continuous_strokes_are_one_undo_step_and_redo_is_invalidated_by_edits() {
    let mut s = AppState::new(16, 16);
    reducer(
        &mut s,
        Action::StrokeBegin {
            x: 0,
            y: 0,
            erase: false,
        },
    );
    reducer(&mut s, Action::StrokeMove { x: 15, y: 15 });
    reducer(&mut s, Action::StrokeEnd);
    assert_eq!(s.undo.len(), 1);
    for i in 0..16 {
        assert_eq!(s.doc.layers[0].pixels[i * 16 + i], Some(11));
    }
    reducer(&mut s, Action::Undo);
    assert!(s.doc.layers[0].pixels.iter().all(Option::is_none));
    reducer(&mut s, Action::Redo);
    assert_eq!(s.doc.layers[0].pixels[255], Some(11));
    reducer(&mut s, Action::Undo);
    paint(&mut s, 2, 0);
    assert!(s.redo.is_empty());
}
#[test]
fn fill_respects_boundaries_eraser_reveals_lower_layers_and_locked_layers_are_safe() {
    let mut s = AppState::new(5, 5);
    for y in 0..5 {
        paint(&mut s, 2, y);
    }
    reducer(&mut s, Action::ColorSelect(5));
    reducer(&mut s, Action::ToolSelect(Tool::Fill));
    paint(&mut s, 0, 0);
    assert_eq!(s.doc.layers[0].pixels[0], Some(5));
    assert_eq!(s.doc.layers[0].pixels[2], Some(11));
    assert_eq!(s.doc.layers[0].pixels[4], None);
    reducer(&mut s, Action::LayerAdd);
    reducer(&mut s, Action::ToolSelect(Tool::Pencil));
    paint(&mut s, 2, 0);
    assert_eq!(s.doc.composite(2, 0)[..3], PALETTE[5]);
    reducer(&mut s, Action::ToolSelect(Tool::Eraser));
    paint(&mut s, 2, 0);
    assert_eq!(s.doc.composite(2, 0)[..3], PALETTE[11]);
    reducer(&mut s, Action::LayerLock);
    let before = s.doc.clone();
    paint(&mut s, 2, 0);
    reducer(&mut s, Action::LayerClear);
    reducer(&mut s, Action::LayerDelete);
    assert_eq!(s.doc, before);
}
#[test]
fn layer_visibility_opacity_reorder_duplicate_and_merge_are_undoable() {
    let mut s = AppState::new(4, 4);
    paint(&mut s, 1, 1);
    reducer(&mut s, Action::LayerAdd);
    reducer(&mut s, Action::ColorSelect(4));
    paint(&mut s, 1, 1);
    let layered = s.doc.clone();
    reducer(&mut s, Action::LayerVisible);
    assert_eq!(s.doc.composite(1, 1)[..3], PALETTE[11]);
    reducer(&mut s, Action::Undo);
    assert_eq!(s.doc, layered);
    reducer(&mut s, Action::LayerOpacity);
    assert_eq!(s.doc.layers[1].opacity, 75);
    assert_ne!(s.doc.composite(1, 1)[..3], PALETTE[4]);
    reducer(&mut s, Action::Undo);
    reducer(&mut s, Action::LayerMove(-1));
    assert_eq!(s.doc.active, 0);
    assert_eq!(s.doc.composite(1, 1)[..3], PALETTE[11]);
    reducer(&mut s, Action::Undo);
    reducer(&mut s, Action::LayerDuplicate);
    assert_eq!(s.doc.layers.len(), 3);
    reducer(&mut s, Action::Undo);
    let before = s.doc.composite(1, 1);
    reducer(&mut s, Action::LayerMerge);
    assert_eq!(s.doc.layers.len(), 1);
    assert_eq!(s.doc.composite(1, 1), before);
    reducer(&mut s, Action::Undo);
    assert_eq!(s.doc, layered);
}
#[test]
fn keyboard_shapes_preview_cancel_and_commit_without_mutating_the_underlying_pixels() {
    let mut s = AppState::new(8, 8);
    s.cursor = (1, 1);
    reducer(&mut s, Action::ToolSelect(Tool::Rectangle));
    reducer(&mut s, Action::Paint);
    reducer(&mut s, Action::CursorMove(3, 3));
    assert!(s.stroke.is_some());
    assert!(s.doc.layers[0].pixels.iter().all(Option::is_none));
    reducer(&mut s, Action::Cancel);
    assert!(s.stroke.is_none());
    s.cursor = (1, 1);
    reducer(&mut s, Action::Paint);
    reducer(&mut s, Action::CursorMove(3, 3));
    reducer(&mut s, Action::Paint);
    assert_eq!(s.undo.len(), 1);
    assert_eq!(s.doc.layers[0].pixels[9], Some(11));
    assert_eq!(s.doc.layers[0].pixels[2 * 8 + 2], None);
    assert_eq!(s.doc.layers[0].pixels[4 * 8 + 4], Some(11));
    for a in [(0, 0), (7, 0), (0, 7), (7, 7)] {
        for b in [(0, 0), (7, 0), (0, 7), (7, 7)] {
            let points = line_points(a, b);
            assert_eq!(points.first(), Some(&a));
            assert_eq!(points.last(), Some(&b));
        }
    }
}
#[test]
fn project_roundtrip_and_rejection_keep_the_existing_drawing_intact() {
    let mut s = AppState::default();
    paint(&mut s, 0, 0);
    reducer(&mut s, Action::LayerAdd);
    reducer(&mut s, Action::LayerOpacity);
    let doc = s.doc.clone();
    assert_eq!(Document::from_json(&doc.to_json()).unwrap(), doc);
    for invalid in [
        "{}".to_string(),
        doc.to_json().replace("\"width\":32", "\"width\":999999"),
        doc.to_json().replace("\"opacity\":75", "\"opacity\":101"),
        doc.to_json().replace("\"active\":1", "\"active\":99"),
    ] {
        reducer(&mut s, Action::ProjectLoad(invalid));
        assert_eq!(s.doc, doc);
    }
    let mut bad = doc.clone();
    bad.layers[0].pixels[0] = Some(255);
    assert!(Document::from_json(&bad.to_json()).is_err());
    let transparent = Document::new(1, 1);
    assert_eq!(transparent.composite(0, 0), [0; 4]);
    assert!(export::png(&transparent).starts_with(b"\x89PNG\r\n\x1a\n"));
}
#[test]
fn adaptive_canvas_hits_match_rendering_at_every_zoom_and_small_viewports_do_not_panic() {
    let mut s = AppState::default();
    for (width, height) in [(1, 1), (20, 10), (34, 24), (38, 32), (80, 28), (120, 42)] {
        let area = Rect::new(0, 0, width, height);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        for zoom in 1..=3 {
            s.zoom = zoom;
            for cursor in [(0, 0), (31, 23), (16, 12)] {
                s.cursor = cursor;
                s.camera = cursor;
                terminal.draw(|f| render(f, area, &s)).unwrap();
                if width >= 34 && height >= 24 {
                    let view = BoardView::new(&s, ScreenLayout::new(area).canvas);
                    for y in view.area.y..view.area.bottom() {
                        for x in view.area.x..view.area.right() {
                            let (px, py) = view.at(x, y).unwrap();
                            assert!(px < 32 && py < 24);
                        }
                    }
                    if view.area.width > 0 && view.area.height > 0 {
                        assert_eq!(view.at(view.area.x, view.area.y), Some(view.origin));
                    }
                }
                s.help = true;
                terminal.draw(|f| render(f, area, &s)).unwrap();
                s.help = false;
            }
        }
    }
}
#[test]
fn dispatch_store_mouse_gestures_and_modals_follow_the_same_action_path() {
    let mut store = Store::new(AppState::default(), super::reducer::reducer);
    let area = Rect::new(0, 0, 120, 42);
    let view = BoardView::new(store.state(), ScreenLayout::new(area).canvas);
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Drag(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        let event = Event::Mouse(MouseEvent {
            kind,
            column: view.area.x + 2,
            row: view.area.y + 1,
            modifiers: KeyModifiers::NONE,
        });
        store.dispatch(map_event(&event, area, store.state()).unwrap());
    }
    assert_eq!(store.state().undo.len(), 1);
    store.dispatch(Action::HelpToggle);
    let before = store.state().doc.clone();
    assert!(!store.dispatch(Action::LayerClear).changed);
    assert_eq!(store.state().doc, before);
    let event = Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    store.dispatch(map_event(&event, area, store.state()).unwrap());
    assert!(!store.state().help);
}

#[test]
fn translucent_layers_export_straight_alpha_and_hidden_layers_are_not_picked() {
    let mut s = AppState::new(1, 1);
    paint(&mut s, 0, 0);
    s.doc.layers[0].opacity = 50;
    assert_eq!(s.doc.composite(0, 0), [94, 202, 193, 128]);
    reducer(&mut s, Action::LayerAdd);
    reducer(&mut s, Action::ColorSelect(4));
    paint(&mut s, 0, 0);
    s.doc.layers[1].opacity = 50;
    assert_eq!(s.doc.composite(0, 0), [157, 111, 123, 191]);
    reducer(&mut s, Action::LayerVisible);
    assert_eq!(s.doc.picked_color(0, 0), Some(11));
    assert_eq!(s.doc.composite(0, 0), [94, 202, 193, 128]);
}

#[test]
fn new_canvas_and_open_are_undoable_and_history_and_layer_counts_stay_bounded() {
    let mut s = AppState::default();
    paint(&mut s, 0, 0);
    let before = s.doc.clone();
    reducer(&mut s, Action::NewOpen);
    reducer(&mut s, Action::SizeValue("64".into()));
    reducer(&mut s, Action::SizeField(1));
    reducer(&mut s, Action::SizeValue("64".into()));
    reducer(&mut s, Action::Confirm);
    assert_eq!((s.doc.width, s.doc.height), (64, 64));
    reducer(&mut s, Action::Undo);
    assert_eq!(s.doc, before);
    reducer(&mut s, Action::ProjectLoad(Document::new(16, 16).to_json()));
    assert_eq!(s.doc.width, 16);
    reducer(&mut s, Action::Undo);
    assert_eq!(s.doc, before);
    for _ in 0..MAX_LAYERS + 3 {
        reducer(&mut s, Action::LayerAdd);
    }
    assert_eq!(s.doc.layers.len(), MAX_LAYERS);
    for _ in 0..HISTORY_LIMIT + 5 {
        reducer(&mut s, Action::LayerVisible);
    }
    assert_eq!(s.undo.len(), HISTORY_LIMIT);
    assert!(s.doc.validate().is_ok());
}

#[test]
fn dialogs_dim_the_canvas_and_use_an_opaque_readable_surface() {
    let mut state = AppState::default();
    paint(&mut state, 0, 0);
    let area = Rect::new(0, 0, 120, 42);
    let view = BoardView::new(&state, ScreenLayout::new(area).canvas);
    let mut terminal = Terminal::new(TestBackend::new(120, 42)).unwrap();
    terminal.draw(|frame| render(frame, area, &state)).unwrap();
    let plain = terminal.backend().buffer()[(view.area.x, view.area.y)].bg;
    for dialog in 0..3 {
        state.help = dialog == 0;
        state.rename = (dialog == 1).then(|| "Layer 1".into());
        state.new_canvas = (dialog == 2).then(|| NewCanvasForm::new(&state.doc));
        terminal.draw(|frame| render(frame, area, &state)).unwrap();
        let buffer = terminal.backend().buffer();
        assert_ne!(buffer[(view.area.x, view.area.y)].bg, plain);
        let panel = modal_rect(area, &state);
        assert_eq!(
            buffer[(panel.x + 1, panel.y + 1)].bg,
            ratatui::style::Color::Rgb(35, 35, 45)
        );
        let body_text = (panel.x + 2, panel.y + if dialog == 2 { 4 } else { 3 });
        assert_eq!(
            buffer[body_text].fg,
            if dialog == 2 {
                ratatui::style::Color::Rgb(183, 185, 198)
            } else {
                ratatui::style::Color::Rgb(230, 230, 238)
            }
        );
    }
    state.help = true;
    state.rename = None;
    state.new_canvas = None;
    let backdrop = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: view.area.x,
        row: view.area.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(map_event(&backdrop, area, &state), Some(Action::Cancel));
    let before = state.doc.clone();
    let action = map_event(&backdrop, area, &state).unwrap();
    reducer(&mut state, action);
    assert_eq!(state.doc, before);
    assert!(!state.modal());
}

#[test]
fn editor_fills_the_terminal_and_layers_float_over_the_canvas() {
    let state = AppState::default();
    for area in [Rect::new(0, 0, 38, 32), Rect::new(5, 3, 180, 70)] {
        let layout = ScreenLayout::new(area);
        assert_eq!(layout.canvas.width, area.width);
        assert_eq!(layout.canvas.height, area.height - 6);
        let layers = LayerPanel::new(&state, layout.canvas).unwrap();
        assert!(layout
            .canvas
            .contains((layers.area.x, layers.area.y).into()));
        assert!(layers.area.right() <= layout.canvas.right());
        let mut terminal = Terminal::new(TestBackend::new(area.right(), area.bottom())).unwrap();
        terminal.draw(|f| render(f, area, &state)).unwrap();
        assert!(terminal
            .backend()
            .buffer()
            .content
            .iter()
            .all(|cell| !["┌", "┐", "└", "┘", "│", "─"].contains(&cell.symbol())));
    }
}

#[test]
fn fit_shows_the_whole_image_and_zoom_enables_a_clickable_minimap() {
    let mut state = AppState::new(128, 128);
    let area = Rect::new(0, 0, 38, 32);
    let layout = ScreenLayout::new(area);
    let view = BoardView::new(&state, layout.canvas);
    assert_eq!(view.origin, (0, 0));
    assert!(view.visible(0, 0) && view.visible(127, 127));
    assert!(view.area.width <= layout.canvas.width && view.area.height <= layout.canvas.height);
    assert!(MiniMap::new(&state, layout.canvas).is_none());
    reducer(&mut state, Action::ZoomCycle);
    let map = MiniMap::new(&state, layout.canvas).unwrap();
    let before = state.doc.clone();
    let point = (map.area.right() - 1, map.area.bottom() - 1);
    let target = map.at(&state, point.0, point.1).unwrap();
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: point.0,
        row: point.1,
        modifiers: KeyModifiers::NONE,
    });
    let action = map_event(&click, area, &state).unwrap();
    assert_eq!(action, Action::CameraCenter(target.0, target.1));
    reducer(&mut state, action);
    assert_eq!(state.camera, target);
    assert_eq!(state.doc, before);
    assert!(state.stroke.is_none());
    reducer(&mut state, Action::ZoomFit);
    assert!(MiniMap::new(&state, layout.canvas).is_none());
}

#[test]
fn custom_image_form_replaces_values_validates_and_undoes_creation() {
    let area = Rect::new(0, 0, 120, 42);
    let mut state = AppState::default();
    paint(&mut state, 0, 0);
    let before = state.doc.clone();
    let mut ui = Ui::default();
    reducer(&mut state, Action::NewOpen);
    for code in [
        KeyCode::Char('7'),
        KeyCode::Char('3'),
        KeyCode::Down,
        KeyCode::Char('1'),
        KeyCode::Char('9'),
        KeyCode::Enter,
    ] {
        for action in ui.event(
            &Event::Key(KeyEvent::new(code, KeyModifiers::NONE)),
            area,
            &state,
        ) {
            reducer(&mut state, action);
        }
    }
    assert_eq!((state.doc.width, state.doc.height), (73, 19));
    assert!(state.new_canvas.is_none());
    assert_eq!(state.zoom, 0);
    reducer(&mut state, Action::Undo);
    assert_eq!(state.doc, before);
    reducer(&mut state, Action::NewOpen);
    reducer(&mut state, Action::SizeValue("0".into()));
    reducer(&mut state, Action::Confirm);
    assert!(state.new_canvas.as_ref().unwrap().error.is_some());
    assert_eq!(state.doc, before);
    reducer(&mut state, Action::SizeValue("129".into()));
    reducer(&mut state, Action::Confirm);
    assert!(state.new_canvas.as_ref().unwrap().error.is_some());
    reducer(&mut state, Action::Cancel);
    assert_eq!(state.doc, before);
}

#[test]
fn zooming_from_fit_enlarges_the_image_on_large_terminals() {
    let mut state = AppState::default();
    let canvas = ScreenLayout::new(Rect::new(0, 0, 180, 70)).canvas;
    let fit = BoardView::new(&state, canvas);
    reducer(&mut state, Action::ZoomCycle);
    let zoomed = BoardView::new(&state, canvas);
    assert!(zoomed.cell.0 > fit.cell.0 && zoomed.cell.1 > fit.cell.1);
}

#[test]
fn maximum_layered_project_fits_the_browser_file_limit() {
    let mut doc = Document::new(MAX_SIZE, MAX_SIZE);
    doc.layers.resize(MAX_LAYERS, doc.layers[0].clone());
    let json = doc.to_json();
    assert!(json.len() <= 1_000_000);
    assert_eq!(Document::from_json(&json).unwrap(), doc);
}

#[test]
fn title_click_returns_to_launcher_without_painting() {
    let state = AppState::default();
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 2,
        row: 0,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(
        map_event(&click, Rect::new(0, 0, 120, 42), &state),
        Some(Action::Quit)
    );
}
