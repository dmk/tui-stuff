use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode},
    execute,
};
use fluid_simulator::{
    action::Action,
    reducer::reducer,
    state::{AppState, Preset},
    ui::Ui,
};
use ratatui::{
    backend::TestBackend,
    style::{Color, Modifier},
    Terminal,
};
use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};
use tui_dispatch::{debug::DebugLayer, process_raw_event, RawEvent, Store};

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        ratatui::restore();
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut render = None;
    let mut backend = "auto".to_string();
    let mut steps = 240;
    let mut width = 120;
    let mut height = 42;
    let mut settings = false;
    let mut preset = Preset::Ink;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--backend" => {
                backend = args.next().ok_or("--backend requires auto, cpu, or gpu")?;
                if !matches!(backend.as_str(), "auto" | "cpu" | "gpu") {
                    return Err("--backend must be auto, cpu, or gpu".into());
                }
            }
            "--render-svg" => {
                render = Some(PathBuf::from(
                    args.next().ok_or("--render-svg requires a path")?,
                ))
            }
            "--steps" => {
                steps = args
                    .next()
                    .ok_or("--steps requires a number")?
                    .parse::<u32>()?
            }
            "--width" => {
                width = args
                    .next()
                    .ok_or("--width requires a number")?
                    .parse::<u16>()?
                    .clamp(1, 512)
            }
            "--height" => {
                height = args
                    .next()
                    .ok_or("--height requires a number")?
                    .parse::<u16>()?
                    .clamp(1, 256)
            }
            "--settings" => settings = true,
            "--preset" => {
                preset = match args.next().as_deref() {
                    Some("ink") => Preset::Ink,
                    Some("smoke") => Preset::Smoke,
                    Some("whirlpool") => Preset::Whirlpool,
                    _ => return Err("--preset must be ink, smoke, or whirlpool".into()),
                }
            }
            "--help" | "-h" => {
                println!("Fluid — an interactive dye laboratory\n\nRun with --release for smooth flow. Press ? for controls.\n\n--backend auto|cpu|gpu  Simulation backend (captures default to cpu)\n--preset ink|smoke|whirlpool\n--render-svg PATH   Save a deterministic terminal frame and exit\n--steps N           Frames before SVG capture (default 240)\n--width N           SVG terminal columns (default 120)\n--height N          SVG terminal rows (default 42)\n--settings          Open the variables overlay");
                return Ok(());
            }
            _ => return Err(format!("Unknown option: {arg}").into()),
        }
    }
    let mut state = AppState::default();
    let (columns, rows) = if render.is_some() {
        (width, height)
    } else {
        crossterm::terminal::size()?
    };
    reducer(&mut state, Action::Resize(columns, rows));
    state.cursor = (
        state.fluid.width as f32 / 2.,
        state.fluid.height as f32 / 2.,
    );
    reducer(&mut state, Action::Preset(preset));
    if backend == "gpu" || (backend == "auto" && render.is_none()) {
        #[cfg(feature = "gpu")]
        if let Err(error) = pollster::block_on(state.enable_gpu()) {
            if backend == "gpu" {
                return Err(error.into());
            }
            eprintln!("GPU unavailable; using CPU: {error}");
        }
        #[cfg(not(feature = "gpu"))]
        if backend == "gpu" {
            return Err("this build has no gpu feature".into());
        }
    }
    for _ in 0..if render.is_some() { steps } else { 60 } {
        state.simulate(1. / 30.);
    }
    if settings {
        reducer(&mut state, Action::SettingsOpen);
    }
    #[cfg(feature = "gpu")]
    if render.is_some() && state.gpu.is_some() {
        state.update_gpu_display(width, height)?;
        // Explicit GPU captures may wait. The interactive loop never does.
        let gpu = state.gpu.as_mut().unwrap();
        gpu.device().poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(30)),
        })?;
        gpu.poll_frame()?;
    }
    let mut store = Store::new(state, reducer);
    let mut ui = Ui::default();
    if let Some(path) = render {
        let mut terminal = Terminal::new(TestBackend::new(width, height))?;
        terminal.draw(|frame| ui.render(frame, frame.area(), store.state()))?;
        std::fs::write(path, svg(terminal.backend().buffer()))?;
        return Ok(());
    }
    let mut terminal = ratatui::try_init()?;
    let _restore = Restore;
    execute!(io::stdout(), EnableMouseCapture)?;
    let mut debug = DebugLayer::<Action>::simple_with_toggle_key(KeyCode::Char('`'));
    let interval = Duration::from_secs_f64(1. / 60.);
    let mut next = Instant::now() + interval;
    let mut dirty = true;
    'app: loop {
        // Collect input between frames. A burst of mouse events must not cause
        // a full terminal repaint for every individual motion event.
        if event::poll(next.saturating_duration_since(Instant::now()))? {
            for _ in 0..64 {
                let event = event::read()?;
                if let Event::Resize(width, height) = event {
                    store.dispatch(Action::Resize(width, height));
                    dirty = true;
                }
                let raw = match event {
                    Event::Key(k) => Some(RawEvent::Key(k)),
                    Event::Mouse(m) => Some(RawEvent::Mouse(m)),
                    _ => None,
                };
                let intercepted = raw.is_some_and(|raw| {
                    debug.intercepts_with_state(&process_raw_event(raw), store.state())
                });
                dirty |= intercepted;
                if !intercepted && !debug.is_enabled() {
                    for action in ui.event(&event, terminal.get_frame().area(), store.state()) {
                        debug.log_action(&action);
                        if action == Action::Quit {
                            break 'app;
                        }
                        dirty |= store.dispatch(action).changed;
                    }
                }
                if Instant::now() >= next || !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        if Instant::now() >= next {
            let area = terminal.get_frame().area();
            if !debug.is_enabled() && area.width >= 48 && area.height >= 18 {
                // Physics is a direct update, not a dispatched/logged action.
                dirty |= store.state_mut().simulate(1. / 60.);
            }
            #[cfg(feature = "gpu")]
            {
                dirty |= store
                    .state_mut()
                    .update_gpu_display(area.width, area.height)?;
            }
            if dirty {
                terminal.draw(|frame| {
                    debug.render_state(frame, store.state(), |frame, area| {
                        ui.render(frame, area, store.state())
                    })
                })?;
                dirty = false;
            }
            next += interval;
            if next <= Instant::now() {
                // Drop missed deadlines instead of accumulating catch-up work.
                next = Instant::now();
            }
        }
    }
    Ok(())
}

fn svg(buffer: &ratatui::buffer::Buffer) -> String {
    let width = buffer.area.width;
    let height = buffer.area.height;
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\"><g font-family=\"Menlo,monospace\" font-size=\"16\">", width * 10, height * 20, width * 10, height * 20);
    for y in 0..height {
        for x in 0..width {
            let cell = &buffer[(x, y)];
            let rgb = |color| match color {
                Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
                Color::LightRed => "#ff7777".into(),
                _ => "#e6e6ee".into(),
            };
            out.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"10\" height=\"20\" fill=\"{}\"/>",
                x * 10,
                y * 20,
                rgb(cell.bg)
            ));
            if cell.symbol() == "▀" {
                out.push_str(&format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"10\" height=\"10\" fill=\"{}\"/>",
                    x * 10,
                    y * 20,
                    rgb(cell.fg)
                ));
            } else if cell.symbol() != " " {
                let symbol = cell
                    .symbol()
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('"', "&quot;");
                out.push_str(&format!("<text x=\"{}\" y=\"{}\" fill=\"{}\" font-weight=\"{}\" text-decoration=\"{}\">{}</text>", x * 10, y * 20 + 16, rgb(cell.fg),
                    if cell.modifier.contains(Modifier::BOLD) { "bold" } else { "normal" }, if cell.modifier.contains(Modifier::UNDERLINED) { "underline" } else { "none" }, symbol));
            }
        }
    }
    out.push_str("</g></svg>");
    out
}
