//! Run with `cargo run --release --example benchmark`.
use fluid_simulator::{action::Action, reducer::reducer, state::AppState, ui::Ui};
use ratatui::{backend::TestBackend, Terminal};
use std::time::Instant;

fn main() {
    for (width, height) in [(120, 42), (240, 58), (360, 100)] {
        measure(width, height, false);
        #[cfg(feature = "gpu")]
        measure(width, height, true);
    }
}
fn measure(width: u16, height: u16, _gpu: bool) {
    let mut state = AppState::default();
    reducer(&mut state, Action::Resize(width, height));
    #[cfg(feature = "gpu")]
    if _gpu {
        if let Err(error) = pollster::block_on(state.enable_gpu()) {
            eprintln!("GPU benchmark unavailable: {error}");
            return;
        }
    }
    for _ in 0..30 {
        state.simulate(1. / 30.);
    }
    finish_gpu(&state);
    let start = Instant::now();
    for _ in 0..120 {
        state.simulate(1. / 30.);
        // Include GPU completion, not just CPU command submission time.
        finish_gpu(&state);
    }
    let simulation = start.elapsed().as_secs_f64() * 1000. / 120.;
    #[cfg(feature = "gpu")]
    if state.gpu.is_some() {
        state.update_gpu_display(width, height).unwrap();
        finish_gpu(&state);
        state.update_gpu_display(width, height).unwrap();
    }
    let mut ui = Ui::default();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let start = Instant::now();
    for _ in 0..120 {
        terminal.draw(|f| ui.render(f, f.area(), &state)).unwrap();
        std::hint::black_box(terminal.backend().buffer());
    }
    let render = start.elapsed().as_secs_f64() * 1000. / 120.;
    print!(
        "{width}x{height} {}: simulation {simulation:.3} ms, buffer render {render:.3} ms",
        state.backend_name()
    );
    #[cfg(feature = "gpu")]
    if let Some(gpu) = &mut state.gpu {
        let start = Instant::now();
        for _ in 0..120 {
            gpu.request_frame(
                u32::from(width),
                u32::from(height) * 2,
                fluid_simulator::state::CELL_ZOOM,
            )
            .unwrap();
            finish_device(gpu);
            gpu.poll_frame().unwrap();
        }
        print!(
            ", display readback {:.3} ms",
            start.elapsed().as_secs_f64() * 1000. / 120.
        );
    }
    println!();
}
fn finish_gpu(_state: &AppState) {
    #[cfg(feature = "gpu")]
    if let Some(gpu) = &_state.gpu {
        finish_device(gpu);
    }
}
#[cfg(feature = "gpu")]
fn finish_device(gpu: &fluid_simulator::gpu::GpuFluid) {
    gpu.device()
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        })
        .unwrap();
}
