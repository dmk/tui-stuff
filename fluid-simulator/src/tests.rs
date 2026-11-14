use crate::{
    action::Action,
    fluid::{project, Fluid},
    reducer::reducer,
    state::*,
    ui::{self, Ui},
};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{backend::TestBackend, layout::Rect, Terminal};

fn small() -> AppState {
    AppState {
        fluid: Fluid::new(32, 24),
        cursor: (16., 12.),
        ..AppState::default()
    }
}
fn key(ui: &mut Ui, state: &mut AppState, code: KeyCode) {
    let event = Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    for action in ui.event(&event, Rect::new(0, 0, 100, 40), state) {
        reducer(state, action);
    }
}
fn divergence(f: &Fluid) -> f32 {
    let stride = f.width + 2;
    let mut sum = 0.;
    for y in 2..f.height {
        for x in 2..f.width {
            let i = f.index(x, y);
            sum += (f.u[i + 1] - f.u[i - 1] + f.v[i + stride] - f.v[i - stride]).powi(2);
        }
    }
    sum.sqrt()
}

#[test]
fn pressure_reduces_divergence_and_closes_walls() {
    let mut f = Fluid::new(32, 24);
    f.splat((16., 12.), (30., -20.), COLORS[0], 4., 3.);
    let before = divergence(&f);
    let mut pressure = vec![0.; f.u.len()];
    let mut div = pressure.clone();
    project(
        f.width,
        f.height,
        &mut f.u,
        &mut f.v,
        &mut pressure,
        &mut div,
    );
    assert!(divergence(&f) < before * 0.8);
    for y in 1..=f.height {
        assert_eq!(f.u[f.index(0, y)], -f.u[f.index(1, y)]);
        assert_eq!(f.u[f.index(f.width + 1, y)], -f.u[f.index(f.width, y)]);
    }
    for x in 1..=f.width {
        assert_eq!(f.v[f.index(x, 0)], -f.v[f.index(x, 1)]);
    }
}

#[test]
fn rest_stays_at_rest_and_dye_advects_with_velocity() {
    let p = Parameters {
        viscosity: 0.,
        diffusion: 0.,
        vorticity: 0.,
        buoyancy: 0.,
        fade: 0.,
        ..Parameters::default()
    };
    let mut f = Fluid::new(48, 32);
    f.step(1. / 60., &p);
    assert!(f
        .u
        .iter()
        .chain(&f.v)
        .chain(f.dye.iter().flatten())
        .all(|v| *v == 0.));
    f.u.fill(15.);
    f.splat((20., 16.), (0., 0.), COLORS[0], 4., 2.);
    let center = |f: &Fluid| {
        let mut mass = 0.;
        let mut weighted = 0.;
        for y in 1..=f.height {
            for x in 1..=f.width {
                let v = f.dye[0][f.index(x, y)];
                mass += v;
                weighted += v * x as f32;
            }
        }
        weighted / mass
    };
    let start = center(&f);
    for _ in 0..12 {
        f.step(1. / 60., &p);
    }
    assert!(center(&f) > start + 1.);
}

#[test]
fn diffusion_spreads_dye_and_fade_removes_it() {
    let mut a = Fluid::new(24, 24);
    let i = a.index(12, 12);
    a.dye[0][i] = 10.;
    let mut b = a.clone();
    let p = Parameters {
        diffusion: 0.,
        buoyancy: 0.,
        fade: 0.,
        ..Parameters::default()
    };
    a.step(1. / 30., &p);
    b.step(
        1. / 30.,
        &Parameters {
            diffusion: 0.01,
            fade: 3.,
            ..p
        },
    );
    assert_eq!(a.dye[0][i - 1], 0.);
    assert!(b.dye[0][i - 1] > 0.);
    assert!(b.dye[0][i] < a.dye[0][i]);
    assert!(b.dye[0].iter().sum::<f32>() < a.dye[0].iter().sum::<f32>());
}

#[test]
fn presets_and_extreme_parameters_remain_finite() {
    for preset in [Preset::Ink, Preset::Smoke, Preset::Whirlpool] {
        let mut s = small();
        reducer(&mut s, Action::Preset(preset));
        s.parameters = Parameters {
            viscosity: 0.01,
            diffusion: 0.01,
            vorticity: 40.,
            buoyancy: -3.,
            fade: 0.,
            force: 200.,
            dye: 12.,
            radius: 12.,
            speed: 2.,
        };
        for _ in 0..90 {
            s.simulate(1. / 30.);
        }
        assert!(s.fluid.u.iter().chain(&s.fluid.v).all(|v| v.is_finite()));
        assert!(s
            .fluid
            .dye
            .iter()
            .flatten()
            .all(|v| v.is_finite() && (0. ..=24.).contains(v)));
        assert!(s.fluid.dye.iter().flatten().sum::<f32>() > 0.);
    }
}

#[test]
fn settings_replace_edit_validate_apply_and_cancel_atomically() {
    let mut s = small();
    let mut ui = Ui::default();
    let original = s.parameters.clone();
    key(&mut ui, &mut s, KeyCode::Char('v'));
    for c in "0.005".chars() {
        key(&mut ui, &mut s, KeyCode::Char(c));
    }
    assert_eq!(s.settings.as_ref().unwrap().values[0], "0.005");
    key(&mut ui, &mut s, KeyCode::Down);
    key(&mut ui, &mut s, KeyCode::Char('9'));
    key(&mut ui, &mut s, KeyCode::Enter);
    assert!(s.settings.as_ref().unwrap().error.is_some());
    assert_eq!(s.parameters, original);
    // Invalid field is selected for replacement; decimal cursor editing is supported.
    for c in "0.001".chars() {
        key(&mut ui, &mut s, KeyCode::Char(c));
    }
    key(&mut ui, &mut s, KeyCode::Left);
    key(&mut ui, &mut s, KeyCode::Char('2'));
    key(&mut ui, &mut s, KeyCode::Delete);
    assert_eq!(s.settings.as_ref().unwrap().values[1], "0.002");
    key(&mut ui, &mut s, KeyCode::Enter);
    assert!(s.settings.is_none());
    assert_eq!(s.parameters.viscosity, 0.005);
    assert_eq!(s.parameters.diffusion, 0.002);
    let applied = s.parameters.clone();
    key(&mut ui, &mut s, KeyCode::Char('v'));
    key(&mut ui, &mut s, KeyCode::Char('0'));
    key(&mut ui, &mut s, KeyCode::Esc);
    assert_eq!(s.parameters, applied);
    for invalid in ["NaN", "inf", "-0.1", "", "1e9"] {
        reducer(&mut s, Action::SettingsOpen);
        s.settings.as_mut().unwrap().values[0] = invalid.into();
        reducer(&mut s, Action::SettingsApply);
        assert!(s.settings.as_ref().unwrap().error.is_some());
        assert_eq!(s.parameters, applied);
    }
}

#[test]
fn pause_forms_step_clear_and_restart_have_consistent_clocks() {
    let mut s = small();
    s.simulate(1. / 30.);
    assert_eq!(s.steps, 1);
    reducer(&mut s, Action::Pause);
    s.simulate(1. / 30.);
    assert_eq!(s.steps, 1);
    reducer(&mut s, Action::Step);
    assert!(s.paused);
    assert_eq!(s.steps, 2);
    reducer(&mut s, Action::SettingsOpen);
    reducer(&mut s, Action::Pause);
    s.simulate(1. / 30.);
    assert_eq!(s.steps, 2);
    reducer(&mut s, Action::Cancel);
    s.simulate(1. / 30.);
    assert_eq!(s.steps, 3);
    reducer(&mut s, Action::Clear);
    s.simulate(1. / 30.);
    assert!(!s.emitters);
    assert!(s.fluid.dye.iter().flatten().all(|v| *v == 0.));
    reducer(&mut s, Action::Reset);
    assert!(s.emitters);
    assert_eq!(s.steps, 0);
}

#[test]
fn sixty_hz_updates_match_thirty_hz_capture_physics() {
    for preset in [Preset::Ink, Preset::Smoke, Preset::Whirlpool] {
        let mut interactive = small();
        let mut capture = small();
        reducer(&mut interactive, Action::Preset(preset));
        reducer(&mut capture, Action::Preset(preset));
        for _ in 0..15 {
            assert!(capture.simulate(1. / 30.));
            assert!(interactive.simulate(1. / 60.));
            assert!(interactive.simulate(1. / 60.));
        }
        assert_eq!(interactive.time, capture.time);
        assert_eq!(interactive.fluid.u, capture.fluid.u);
        assert_eq!(interactive.fluid.v, capture.fluid.v);
        assert_eq!(interactive.fluid.dye, capture.fluid.dye);
        for dt in [0., -1., f32::NAN, f32::INFINITY] {
            assert!(!interactive.simulate(dt));
        }
        assert_eq!(interactive.time, capture.time);
    }
}

#[test]
fn mouse_strokes_map_to_canvas_and_forms_capture_input() {
    let mut s = AppState::default();
    let mut ui = Ui::default();
    let area = Rect::new(0, 0, 120, 42);
    let c = area;
    let mouse = |kind, x, y| {
        Event::Mouse(MouseEvent {
            kind,
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        })
    };
    for event in [
        mouse(MouseEventKind::Down(MouseButton::Left), c.x + 10, c.y + 10),
        mouse(MouseEventKind::Drag(MouseButton::Left), c.x + 20, c.y + 10),
        mouse(MouseEventKind::Up(MouseButton::Left), 0, 0),
    ] {
        for a in ui.event(&event, area, &s) {
            reducer(&mut s, a);
        }
    }
    assert!(s.fluid.dye.iter().flatten().sum::<f32>() > 0.);
    assert!(s.stroke.is_none());
    let mass: f32 = s.fluid.dye.iter().flatten().sum();
    let event = mouse(MouseEventKind::Down(MouseButton::Right), c.x + 30, c.y + 10);
    for a in ui.event(&event, area, &s) {
        reducer(&mut s, a);
    }
    assert_eq!(s.fluid.dye.iter().flatten().sum::<f32>(), mass);
    reducer(&mut s, Action::SettingsOpen);
    assert!(ui.event(&event, area, &s).is_empty());
}

#[test]
fn rendering_handles_tiny_offset_and_resized_areas_with_scrolling_form() {
    let mut s = small();
    let mut ui = Ui::default();
    for mode in 0..3 {
        if mode == 1 {
            reducer(&mut s, Action::SettingsOpen);
            reducer(&mut s, Action::SettingsSelect(8));
        }
        if mode == 2 {
            reducer(&mut s, Action::Help);
        }
        for (w, h) in [(1, 1), (20, 8), (48, 18), (80, 24), (120, 42)] {
            let mut terminal = Terminal::new(TestBackend::new(w + 6, h + 4)).unwrap();
            terminal
                .draw(|f| ui.render(f, Rect::new(3, 2, w, h), &s))
                .unwrap();
            if mode == 1 && w >= 48 {
                let cells = &terminal.backend().buffer().content;
                let text: String = cells.iter().map(|c| c.symbol()).collect();
                assert!(text.contains("Time scale"));
                assert!(cells.iter().any(|c| c.bg == ui::SURFACE));
            }
        }
    }
}

#[test]
fn resizing_preserves_world_cells_and_only_adds_empty_space() {
    let mut s = small();
    let original = s.fluid.index(12, 8);
    s.fluid.dye[0][original] = 3.;
    s.fluid.u[original] = 2.;
    s.fluid.v[original] = -4.;
    s.steps = 17;
    s.time = 1.5;
    reducer(&mut s, Action::Resize(160, 60));
    assert!(s.fluid.width as f32 * CELL_ZOOM >= 160.);
    assert!(s.fluid.height as f32 * CELL_ZOOM / 2. >= 60.);
    let moved = s.fluid.index(12, 8);
    assert_eq!(s.fluid.dye[0][moved], 3.);
    assert_eq!(s.fluid.u[moved], 2.);
    assert_eq!(s.fluid.v[moved], -4.);
    assert_eq!(s.fluid.dye[0][s.fluid.index(100, 100)], 0.);
    assert!(!reducer(&mut s, Action::Resize(160, 60)).changed);
    s.cursor = (180., 120.);
    s.stroke = Some(s.cursor);
    reducer(&mut s, Action::Resize(48, 18));
    assert_eq!(s.fluid.dye[0][s.fluid.index(12, 8)], 3.);
    assert_eq!(s.cursor, (s.fluid.width as f32, s.fluid.height as f32));
    assert!(s.stroke.is_none());
    assert_eq!((s.steps, s.time), (17, 1.5));
    let dimensions = (s.fluid.width, s.fluid.height);
    reducer(&mut s, Action::Resize(1, 1));
    assert_eq!((s.fluid.width, s.fluid.height), dimensions);
}

#[test]
fn fullscreen_resize_keeps_dye_scale_and_mouse_coordinates() {
    let mut s = AppState::default();
    let mut ui = Ui::default();
    let mut reference = None;
    let mut reference_action = None;
    for (width, height) in [(80, 30), (160, 60)] {
        reducer(&mut s, Action::Resize(width, height));
        if reference.is_none() {
            s.fluid.splat((20., 30.), (0., 0.), COLORS[0], 4., 3.);
        }
        let area = Rect::new(3, 2, width, height);
        let mut terminal = Terminal::new(TestBackend::new(width + 6, height + 4)).unwrap();
        terminal.draw(|frame| ui.render(frame, area, &s)).unwrap();
        // This dye patch must occupy the same screen pixels after growing.
        let buffer = terminal.backend().buffer();
        let patch: Vec<_> = (5..20)
            .flat_map(|y| {
                (5..30).map(move |x| {
                    let cell = &buffer[(area.x + x, area.y + y)];
                    (cell.fg, cell.bg)
                })
            })
            .collect();
        let event = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: area.x + 16,
            row: area.y + 12,
            modifiers: KeyModifiers::NONE,
        });
        let action = ui.event(&event, area, &s);
        assert!(matches!(action.as_slice(), [Action::Stroke { .. }]));
        if let Some(expected) = &reference {
            assert_eq!(&patch, expected);
            assert_eq!(Some(&action), reference_action.as_ref());
        } else {
            assert!(patch.iter().any(|(fg, _)| *fg != ui::BACKGROUND));
            reference = Some(patch);
            reference_action = Some(action);
        }
    }
}

#[test]
fn fluid_pixels_never_split_into_narrow_quadrants() {
    let mut s = AppState::default();
    let mut ui = Ui::default();
    reducer(&mut s, Action::Resize(96, 36));
    s.fluid.splat((40.5, 32.5), (0., 0.), COLORS[2], 5., 4.);
    let mut terminal = Terminal::new(TestBackend::new(96, 36)).unwrap();
    terminal.draw(|f| ui.render(f, f.area(), &s)).unwrap();
    let buffer = terminal.backend().buffer();
    let mut colored_squares = 0;
    // Exclude the text controls: the fluid itself may only use full-column
    // top/bottom squares, never left/right halves or quarter-cell glyphs.
    for y in 2..32 {
        for x in 0..96 {
            let cell = &buffer[(x, y)];
            assert!(matches!(cell.symbol(), " " | "▀"), "{}", cell.symbol());
            if cell.symbol() == " " {
                assert_eq!(cell.fg, cell.bg);
            } else {
                colored_squares += 1;
            }
        }
    }
    assert!(colored_squares > 0);
}
