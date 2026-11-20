//! Build a playable two-voice patch and capture the actual terminal renderer.
use modular_synth::{
    action::Action,
    audio::{Engine, Shared, BLOCK, SCOPE},
    export,
    model::{Endpoint, ModuleId, ModuleKind, Patch, PortId},
    reducer::reducer,
    state::AppState,
    ui::Ui,
};
use ratatui::{backend::TestBackend, Terminal};
use std::{path::Path, sync::atomic::Ordering};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut state = AppState::default();
    for (kind, x, row) in [
        (ModuleKind::Oscillator, 98, 0),
        (ModuleKind::Filter, 124, 0),
        (ModuleKind::Amplifier, 94, 1),
        (ModuleKind::Envelope, 116, 1),
    ] {
        reducer(&mut state, Action::Add(kind, x, row));
    }
    let second_oscillator = state.patch.module_mut(ModuleId(8)).unwrap();
    second_oscillator.values[0] = second_oscillator.kind.spec().parameters[0]
        .scale
        .normalized(220.);
    second_oscillator.values[2] = 1.; // Triangle, one octave above the first voice.
    state.patch.module_mut(ModuleId(9)).unwrap().values[0] = 0.48;
    state.patch.module_mut(ModuleId(10)).unwrap().values[0] = 0.55;
    state.patch.module_mut(ModuleId(11)).unwrap().values[2] = 0.65;
    for (from, output, to, input) in [
        (5, 0, 8, 0),
        (8, 2, 9, 0),
        (7, 1, 9, 1),
        (9, 2, 10, 0),
        (5, 1, 11, 0),
        (11, 1, 10, 1),
        (10, 2, 4, 0),
    ] {
        state.patch.connect(
            Endpoint {
                module: ModuleId(from),
                port: PortId(output),
            },
            Endpoint {
                module: ModuleId(to),
                port: PortId(input),
            },
            state.next_cable,
        )?;
        state.next_cable += 1;
    }
    state.patch.validate()?;
    export::save_patch(&state.patch, &root.join("examples/showcase.patch.json"))?;

    let shared = telemetry(&state.patch)?;
    state.selected = Some(ModuleId(9));
    let mut ui = Ui::default();
    let mut terminal = Terminal::new(TestBackend::new(156, 78))?;
    terminal.draw(|f| ui.render(f, f.area(), &state, &shared))?;
    export::svg(
        terminal.backend().buffer(),
        &root.join("assets/showcase.svg"),
    )?;
    state.focused = Some(0);
    terminal.draw(|f| ui.render(f, f.area(), &state, &shared))?;
    export::svg(
        terminal.backend().buffer(),
        &root.join("assets/showcase-inspect.svg"),
    )?;
    state.focused = None;
    state.selected = Some(ModuleId(2));
    state.camera.x = 24.;
    state.camera.y = -2.;
    let mut detail = Terminal::new(TestBackend::new(74, 30))?;
    detail.draw(|f| ui.render(f, f.area(), &state, &shared))?;
    export::svg(detail.backend().buffer(), &root.join("assets/controls.svg"))?;
    println!(
        "Captured {} modules and {} cables; saved examples/showcase.patch.json",
        state.patch.modules.len(),
        state.patch.cables.len()
    );
    Ok(())
}

fn telemetry(patch: &Patch) -> Result<Shared, String> {
    let mut engine = Engine::compile(patch, 48000.)?;
    let shared = Shared::default();
    let mut scope = [0_f32; SCOPE];
    for i in 0..800 {
        let samples = engine.process(true, false);
        if i >= 798 {
            let offset = (i - 798) * BLOCK;
            scope[offset..offset + BLOCK].copy_from_slice(&samples);
        }
    }
    shared.step.store(engine.step, Ordering::Relaxed);
    let peak = scope.iter().fold(0_f32, |peak, v| peak.max(v.abs()));
    shared.peak.store(peak.to_bits(), Ordering::Relaxed);
    for (i, sample) in scope.into_iter().enumerate() {
        shared.scope[i].store(sample.to_bits(), Ordering::Relaxed);
    }
    Ok(shared)
}
