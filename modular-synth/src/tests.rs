use crate::{
    action::{Action, ControlEvent, ModuleEvent},
    audio::{Engine, Shared, BLOCK},
    model::*,
    reducer::reducer,
    state::{AppState, Overlay},
    ui::Ui,
};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{backend::TestBackend, layout::Rect, Terminal};

struct CountingAllocator;
thread_local! { static HEAP: std::cell::Cell<Option<(usize,usize)>> = const { std::cell::Cell::new(None) }; }
unsafe impl std::alloc::GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        let _ = HEAP.try_with(|h| {
            if let Some((a, d)) = h.get() {
                h.set(Some((a + 1, d)));
            }
        });
        std::alloc::GlobalAlloc::alloc(&std::alloc::System, layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        let _ = HEAP.try_with(|h| {
            if let Some((a, d)) = h.get() {
                h.set(Some((a, d + 1)));
            }
        });
        std::alloc::GlobalAlloc::dealloc(&std::alloc::System, ptr, layout)
    }
}
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;
pub(crate) fn count_heap(f: impl FnOnce()) -> (usize, usize) {
    HEAP.with(|h| h.set(Some((0, 0))));
    f();
    HEAP.with(|h| h.replace(None).unwrap())
}

fn set(id: u64, p: u8, v: f32) -> Action {
    Action::Module(
        ModuleId(id),
        ModuleEvent::Parameter(ParamId(p), ControlEvent::SetNormalized(v)),
    )
}
fn key(ui: &mut Ui, s: &mut AppState, code: KeyCode) {
    let event = Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    for a in ui.event(&event, Rect::new(0, 0, 140, 62), s) {
        reducer(s, a);
    }
}
fn mouse(ui: &mut Ui, s: &mut AppState, kind: MouseEventKind, x: u16, y: u16) {
    for a in ui.event(
        &Event::Mouse(MouseEvent {
            kind,
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        }),
        Rect::new(0, 0, 140, 62),
        s,
    ) {
        reducer(s, a);
    }
}

#[test]
fn catalog_geometry_and_demo_are_valid() {
    let patch = Patch::demo();
    patch.validate().unwrap();
    for kind in ModuleKind::ALL {
        let spec = kind.spec();
        assert!(spec.parameters.len() <= MAX_PARAMS);
        for c in spec.controls {
            let (w, h) = c.kind.size();
            assert!(
                c.x >= 0 && c.y >= 0 && c.x + w <= spec.width as i32 && c.y + h <= RACK_HEIGHT,
                "{kind:?} / {c:?}"
            );
        }
    }
}
#[test]
fn incompatible_connections_and_cycles_leave_patch_unchanged() {
    let mut patch = Patch::demo();
    let before = patch.clone();
    assert!(patch
        .connect(
            Endpoint {
                module: ModuleId(1),
                port: PortId(2)
            },
            Endpoint {
                module: ModuleId(6),
                port: PortId(0)
            },
            99
        )
        .is_err());
    assert_eq!(patch, before);
    // Oscillator audio can enter the filter; filter cannot feed an audio port upstream.
    let id = ModuleId(8);
    patch
        .modules
        .push(Module::new(id, 7, ModuleKind::Filter, 100, 0));
    patch
        .connect(
            Endpoint {
                module: ModuleId(2),
                port: PortId(2),
            },
            Endpoint {
                module: id,
                port: PortId(0),
            },
            100,
        )
        .unwrap();
    let before = patch.clone();
    assert!(patch
        .connect(
            Endpoint {
                module: id,
                port: PortId(2)
            },
            Endpoint {
                module: ModuleId(2),
                port: PortId(0)
            },
            101
        )
        .is_err());
    assert_eq!(patch, before);
}
#[test]
fn replacing_single_input_is_atomic_and_output_accepts_mixing() {
    let mut patch = Patch::demo();
    patch
        .connect(
            Endpoint {
                module: ModuleId(1),
                port: PortId(2),
            },
            Endpoint {
                module: ModuleId(4),
                port: PortId(0),
            },
            99,
        )
        .unwrap();
    assert_eq!(
        patch
            .cables
            .iter()
            .filter(|c| c.to.module == ModuleId(4))
            .count(),
        2
    );
    patch
        .connect(
            Endpoint {
                module: ModuleId(7),
                port: PortId(1),
            },
            Endpoint {
                module: ModuleId(3),
                port: PortId(1),
            },
            100,
        )
        .unwrap();
    assert_eq!(
        patch
            .cables
            .iter()
            .filter(|c| c.to
                == Endpoint {
                    module: ModuleId(3),
                    port: PortId(1)
                })
            .count(),
        1
    );
}
#[test]
fn complete_gesture_is_one_undo_and_cancel_restores_values() {
    let mut s = AppState::default();
    let before = s.patch.clone();
    reducer(&mut s, Action::BeginGesture);
    for i in 0..20 {
        reducer(&mut s, set(1, 0, i as f32 / 20.));
    }
    reducer(&mut s, Action::CommitGesture);
    assert_eq!(s.undo.len(), 1);
    let after = s.patch.clone();
    reducer(&mut s, Action::Undo);
    assert_eq!(s.patch, before);
    reducer(&mut s, Action::Redo);
    assert_eq!(s.patch, after);
    reducer(&mut s, Action::BeginGesture);
    reducer(&mut s, set(1, 0, 0.1));
    reducer(&mut s, Action::Cancel);
    assert_eq!(s.patch, after);
}
#[test]
fn ids_do_not_retarget_after_delete_and_undo() {
    let mut s = AppState::default();
    reducer(&mut s, Action::Add(ModuleKind::Lfo, 120, 0));
    let old = s.selected.unwrap();
    reducer(&mut s, Action::Undo);
    reducer(&mut s, Action::Add(ModuleKind::Lfo, 120, 0));
    let new = s.selected.unwrap();
    assert_ne!(old, new);
    let before = s.patch.clone();
    reducer(
        &mut s,
        Action::Module(
            old,
            ModuleEvent::Parameter(ParamId(0), ControlEvent::SetNormalized(0.9)),
        ),
    );
    assert_eq!(s.patch, before);
}
#[test]
fn loaded_patch_validation_rejects_bad_slots_values_and_cables() {
    for kind in 0..5 {
        let mut patch = Patch::demo();
        match kind {
            0 => patch.modules[1].slot = patch.modules[0].slot,
            1 => patch.modules[0].values[0] = f32::NAN,
            2 => patch.modules[0].values.clear(),
            3 => patch.cables[0].to.port = PortId(200),
            _ => patch.modules[0].id = ModuleId(u64::MAX),
        }
        assert!(patch.validate().is_err());
    }
    let s = AppState::default();
    let json = serde_json::to_string(&s.patch).unwrap();
    let loaded: Patch = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, s.patch);
    loaded.validate().unwrap();
}
#[test]
fn invalid_load_does_not_replace_patch() {
    let mut s = AppState::default();
    let before = s.patch.clone();
    reducer(&mut s, Action::Load("{}".into()));
    assert_eq!(s.patch, before);
    assert!(!s.notice.is_empty());
}
#[test]
fn zoom_keeps_anchor_world_position_and_pan_reveals_empty_space() {
    let mut s = AppState::default();
    let anchor = Point::new(50., 20.);
    let before = s.camera.world(anchor);
    reducer(&mut s, Action::Zoom(2, anchor));
    let after = s.camera.world(anchor);
    assert!((before.x - after.x).abs() < 0.001 && (before.y - after.y).abs() < 0.001);
    let patch = s.patch.clone();
    reducer(&mut s, Action::Pan(-1000., 500.));
    assert_eq!(s.patch, patch);
    assert!(s.camera.x < -500.);
}
#[test]
fn mouse_capture_does_not_switch_controls_and_focus_loss_cancels() {
    let mut s = AppState::default();
    let mut ui = Ui::default();
    let before = s.patch.clone();
    mouse(
        &mut ui,
        &mut s,
        MouseEventKind::Down(MouseButton::Left),
        10,
        9,
    );
    mouse(
        &mut ui,
        &mut s,
        MouseEventKind::Drag(MouseButton::Left),
        40,
        5,
    );
    assert_ne!(s.patch.modules[0].values[0], before.modules[0].values[0]);
    assert_eq!(s.patch.modules[1].values, before.modules[1].values);
    for a in ui.event(&Event::FocusLost, Rect::new(0, 0, 140, 62), &s) {
        reducer(&mut s, a);
    }
    assert_eq!(s.patch, before);
    assert!(s.gesture.is_none());
}
#[test]
fn keyboard_navigation_editing_and_menu_follow_dispatch() {
    let mut s = AppState::default();
    let mut ui = Ui::default();
    key(&mut ui, &mut s, KeyCode::Enter);
    assert_eq!(s.focused, Some(0));
    key(&mut ui, &mut s, KeyCode::Enter);
    let before = s.patch.modules[0].values[0];
    key(&mut ui, &mut s, KeyCode::Char('l'));
    assert!(s.patch.modules[0].values[0] > before);
    key(&mut ui, &mut s, KeyCode::Enter);
    assert_eq!(s.undo.len(), 1);
    key(&mut ui, &mut s, KeyCode::Esc);
    key(&mut ui, &mut s, KeyCode::Esc);
    assert_eq!(s.overlay, Overlay::Menu);
    let patch = s.patch.clone();
    mouse(
        &mut ui,
        &mut s,
        MouseEventKind::Down(MouseButton::Left),
        10,
        9,
    );
    assert_eq!(s.patch, patch);
}
#[test]
fn hit_testing_uses_fixed_world_geometry_with_offset_viewports() {
    let s = AppState::default();
    let ui = Ui::default();
    let area = Rect::new(7, 3, 140, 62);
    let hit = ui.hit(&s, area, 17, 12).unwrap();
    assert_eq!(hit.module, ModuleId(1));
    assert_eq!(hit.control, Some(0));
    assert!(ui.hit(&s, area, 0, 0).is_none());
}
#[test]
fn rendering_handles_all_zoom_levels_tiny_sizes_and_modals() {
    let mut s = AppState::default();
    let shared = Shared::default();
    let mut ui = Ui::default();
    for (width, height) in [(1, 1), (20, 10), (80, 24), (140, 62)] {
        let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
        for z in 0..=5 {
            for overlay in [
                Overlay::None,
                Overlay::Menu,
                Overlay::Picker,
                Overlay::Help,
                Overlay::Value,
            ] {
                s.camera.zoom = z;
                s.overlay = overlay;
                t.draw(|f| ui.render(f, f.area(), &s, &shared)).unwrap();
            }
        }
    }
}
#[test]
fn audio_demo_is_finite_audible_and_sequence_uses_sample_clock() {
    let mut e = Engine::compile(&Patch::demo(), 48000.).unwrap();
    let mut energy = 0.;
    let mut max = 0_f32;
    for _ in 0..1501 {
        for v in e.process(true, false) {
            assert!(v.is_finite());
            energy += v * v;
            max = max.max(v.abs());
        }
    }
    assert!(energy > 1. && max > 0.01, "energy {energy}, peak {max}");
    // 120 BPM at four steps per beat: a sixteen-step cycle in two seconds.
    assert_eq!(e.step, 0);
    for _ in 0..100 {
        e.process(false, false);
    }
    assert_eq!(e.step, 0);
}
#[test]
fn disconnected_master_is_silent_and_mute_fades_to_zero() {
    let mut patch = Patch::demo();
    patch.cables.retain(|c| c.to.module != ModuleId(4));
    let mut e = Engine::compile(&patch, 48000.).unwrap();
    assert_eq!(e.process(true, false), [0.; BLOCK]);
    let mut e = Engine::compile(&Patch::demo(), 48000.).unwrap();
    for _ in 0..100 {
        e.process(true, false);
    }
    for _ in 0..100 {
        e.process(true, true);
    }
    assert!(e.process(true, true).iter().all(|v| v.abs() < 0.000001));
}
#[test]
fn live_parameter_changes_reach_engine_without_graph_rebuild() {
    let mut s = AppState::default();
    let shared = Shared::default();
    shared.sync(&s);
    let mut engine = Engine::compile(&s.patch, 48000.).unwrap();
    for _ in 0..500 {
        engine.process(true, false);
    }
    let topology = s.topology;
    reducer(&mut s, set(4, 0, 0.));
    assert_eq!(s.topology, topology);
    shared.sync(&s);
    engine.refresh(&shared);
    for _ in 0..300 {
        engine.process(true, false);
    }
    assert!(engine
        .process(true, false)
        .iter()
        .all(|v| v.abs() < 0.000001));
}

#[test]
fn keyboard_can_patch_between_modules_and_edit_sequencer_values() {
    let mut s = AppState::default();
    let mut ui = Ui::default();
    s.focused = Some(5); // oscillator output
    key(&mut ui, &mut s, KeyCode::Enter);
    assert!(s.pending_port.is_some());
    key(&mut ui, &mut s, KeyCode::Tab);
    assert_eq!(s.selected, Some(ModuleId(2)));
    key(&mut ui, &mut s, KeyCode::Enter);
    assert!(s.pending_port.is_none());
    s.selected = Some(ModuleId(5));
    s.focused = Some(3);
    s.step_cursor = 4;
    reducer(&mut s, Action::ValueEditor);
    assert_eq!(s.overlay, Overlay::Value);
    reducer(&mut s, Action::ValueText("7".into()));
    reducer(&mut s, Action::ApplyValue);
    assert!((s.patch.module(ModuleId(5)).unwrap().values[6] - 7. / 24.).abs() < 0.0001);
}

#[test]
fn deleted_module_is_suppressed_before_graph_replacement() {
    let mut s = AppState::default();
    let shared = Shared::default();
    shared.sync(&s);
    let mut engine = Engine::compile(&s.patch, 48000.).unwrap();
    s.selected = Some(ModuleId(4));
    reducer(&mut s, Action::Delete);
    shared.sync(&s);
    engine.refresh(&shared);
    assert_eq!(engine.process(true, false), [0.; BLOCK]);
}

#[test]
fn control_popover_stays_legible_at_overview_scale() {
    let mut s = AppState {
        selected: Some(ModuleId(2)),
        focused: Some(0),
        ..AppState::default()
    };
    let shared = Shared::default();
    let mut ui = Ui::default();
    for zoom in [0, 2, 5] {
        s.camera.zoom = zoom;
        let mut terminal = Terminal::new(TestBackend::new(112, 40)).unwrap();
        terminal
            .draw(|f| ui.render(f, f.area(), &s, &shared))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let text = buffer
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.contains("FILTER · Cutoff"));
        assert!(text.contains("Hz"));
    }
}

#[test]
fn starter_reset_uses_new_identities_and_undo_restores_old_patch() {
    let mut s = AppState::default();
    let before = s.patch.clone();
    reducer(&mut s, Action::Demo);
    assert!(s
        .patch
        .modules
        .iter()
        .all(|m| before.module(m.id).is_none()));
    s.patch.validate().unwrap();
    reducer(&mut s, Action::Undo);
    assert_eq!(s.patch, before);
}

#[test]
fn cable_strokes_clip_and_cross_without_junction_glyphs() {
    use crate::components::{CableLayer, CABLE_COLORS};
    let area = Rect::new(0, 0, 20, 10);
    let mut layer = CableLayer::default();
    layer.clear(area);
    layer.stroke(
        Point::new(-1_000_000., 5.),
        Point::new(1_000_000., 5.),
        CABLE_COLORS[0],
        1,
    );
    layer.stroke(Point::new(10., 0.), Point::new(10., 9.), CABLE_COLORS[1], 2);
    let mut terminal = Terminal::new(TestBackend::new(20, 10)).unwrap();
    terminal.draw(|f| layer.render(f, area, false)).unwrap();
    let buffer = terminal.backend().buffer();
    assert_ne!(buffer[(0, 5)].symbol(), " ");
    assert_ne!(buffer[(19, 5)].symbol(), " ");
    assert_ne!(buffer[(10, 5)].symbol(), " ");
    assert_eq!(buffer[(10, 5)].fg, CABLE_COLORS[1]);
    assert!(buffer
        .content
        .iter()
        .all(|c| !matches!(c.symbol(), "┼" | "├" | "┤" | "┬" | "┴")));
}
