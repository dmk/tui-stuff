use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture,
    },
    execute,
};
use modular_synth::{
    action::{Action, ModuleEvent},
    audio::{self, Audio, Shared},
    export,
    midi::{self, MidiClip, MidiSource},
    reducer::reducer,
    state::{AppState, Overlay},
    ui::Ui,
};
use ratatui::{backend::TestBackend, Terminal};
use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};
use tui_dispatch::Store;

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableMouseCapture,
            DisableFocusChange,
            DisableBracketedPaste
        );
        ratatui::restore();
    }
}
fn midi_path(value: &str) -> PathBuf {
    let value = value.trim();
    if let Some(relative) = value.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(relative);
        }
    }
    value.into()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut patch_path = PathBuf::from("rack.patch.json");
    let mut silent = false;
    let mut autosave = true;
    let (mut svg, mut wav) = (None, None);
    let (mut width, mut height) = (140_u16, 62_u16);
    let (mut seconds, mut audio_check) = (8_f32, None);
    let (mut overview, mut menu) = (false, false);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--patch" => patch_path = args.next().ok_or("--patch needs a path")?.into(),
            "--silent" => silent = true,
            "--no-autosave" => autosave = false,
            "--render-svg" => {
                svg = Some(PathBuf::from(
                    args.next().ok_or("--render-svg needs a path")?,
                ))
            }
            "--render-wav" => {
                wav = Some(PathBuf::from(
                    args.next().ok_or("--render-wav needs a path")?,
                ))
            }
            "--width" => width = args.next().ok_or("--width needs a number")?.parse()?,
            "--height" => height = args.next().ok_or("--height needs a number")?.parse()?,
            "--seconds" => seconds = args.next().ok_or("--seconds needs a number")?.parse()?,
            "--audio-check" => {
                audio_check = Some(
                    args.next()
                        .ok_or("--audio-check needs seconds")?
                        .parse::<f32>()?,
                )
            }
            "--overview" => overview = true,
            "--menu" => menu = true,
            "--help" | "-h" => {
                println!("Modular Synth\n\nRun with cargo run --release. Esc opens the rack menu; ? opens controls.\n\n--patch PATH       Load/save patch (default rack.patch.json)\n--silent           Edit without opening an audio device\n--no-autosave      Save only with ctrl-s or the menu\n--render-svg PATH  Capture a terminal frame without audio\n--width N          Capture columns (default 140)\n--height N         Capture rows (default 62)\n--overview         Capture a zoomed-out rack\n--menu             Capture the rack menu\n--render-wav PATH  Render the patch to mono 48 kHz PCM WAV\n--seconds N        WAV duration, 0.01–300 (default 8)\n--audio-check N    Play for N seconds and report stream status");
                return Ok(());
            }
            _ => return Err(format!("Unknown option: {arg}").into()),
        }
    }
    let mut state = AppState::default();
    if patch_path.exists() {
        let json = std::fs::read_to_string(&patch_path)?;
        let patch = serde_json::from_str::<modular_synth::model::Patch>(&json)?;
        patch.validate()?;
        reducer(&mut state, Action::Load(json));
        state.notice.clear();
    }
    if let Some(path) = wav {
        audio::write_wav(&path, &state.patch, seconds)?;
        println!("Rendered {}", path.display());
        return Ok(());
    }
    if let Some(path) = svg {
        if width < 20 || height < 10 || width > 500 || height > 200 {
            return Err("Capture size must be 20–500 columns and 10–200 rows".into());
        }
        if overview {
            reducer(&mut state, Action::Fit(width, height));
            reducer(
                &mut state,
                Action::Zoom(
                    1,
                    modular_synth::model::Point::new(width as f32 / 2., height as f32 / 2.),
                ),
            );
        }
        if menu {
            state.overlay = Overlay::Menu;
        }
        let mut terminal = Terminal::new(TestBackend::new(width, height))?;
        let mut ui = Ui::default();
        let shared = Shared::default();
        terminal.draw(|f| ui.render(f, f.area(), &state, &shared))?;
        export::svg(terminal.backend().buffer(), &path)?;
        println!("Rendered {}", path.display());
        return Ok(());
    }
    let mut audio = if silent {
        None
    } else {
        match Audio::start(&state) {
            Ok(a) => Some(a),
            Err(error) => {
                state.notice = format!("Audio unavailable: {error}");
                None
            }
        }
    };
    if let Some(seconds) = audio_check {
        if !seconds.is_finite() || !(0.01..=30.).contains(&seconds) {
            return Err("Audio check duration must be 0.01–30 seconds".into());
        }
        let a = audio.as_ref().ok_or_else(|| state.notice.clone())?;
        std::thread::sleep(Duration::from_secs_f32(seconds));
        if a.shared.failed.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Audio stream reported an error".into());
        }
        println!("Audio stream running; peak {:.4}", a.shared.peak());
        return Ok(());
    }
    let mut terminal = ratatui::try_init()?;
    let _restore = Restore;
    execute!(io::stdout(), EnableMouseCapture, EnableFocusChange)?;
    match execute!(io::stdout(), EnableBracketedPaste) {
        Err(error) if error.kind() == io::ErrorKind::Unsupported => {}
        result => result?,
    }
    let mut ui = Ui::default();
    let silent_shared = Shared::default();
    let mut saved_revision = state.revision;
    let mut audio_revision = state.revision;
    let mut audio_topology = state.topology;
    let mut store = Store::new(state, reducer);
    let mut last_edit = Instant::now();
    let mut previous_revision = store.state().revision;
    let mut last_draw = Instant::now() - Duration::from_secs(1);
    let mut dirty = true;
    'rack: loop {
        if last_draw.elapsed() >= Duration::from_millis(33)
            && (dirty || ui.needs_animation(store.state(), audio.is_some()))
        {
            let shared = audio
                .as_ref()
                .map(|a| a.shared.as_ref())
                .unwrap_or(&silent_shared);
            terminal.draw(|f| {
                ui.render_with_scopes(
                    f,
                    f.area(),
                    store.state(),
                    shared,
                    audio.as_ref().map(|a| &a.scopes),
                )
            })?;
            last_draw = Instant::now();
            dirty = false;
        }
        if event::poll(Duration::from_millis(8))? {
            let event = event::read()?;
            let area = terminal.get_frame().area();
            for action in ui.event(&event, area, store.state()) {
                match action {
                    Action::Quit => {
                        store.dispatch(Action::CommitGesture);
                        break 'rack;
                    }
                    Action::Save => match export::save_patch(&store.state().patch, &patch_path) {
                        Ok(()) => {
                            saved_revision = store.state().revision;
                            store.dispatch(Action::Notice(format!(
                                "Saved {}",
                                patch_path.display()
                            )));
                        }
                        Err(e) => {
                            store.dispatch(Action::Notice(e.to_string()));
                        }
                    },
                    Action::Open => match std::fs::read_to_string(&patch_path) {
                        Ok(json) => {
                            store.dispatch(Action::Load(json));
                        }
                        Err(e) => {
                            store.dispatch(Action::Notice(e.to_string()));
                        }
                    },
                    Action::ImportMidi(id, path) => match MidiClip::load(&midi_path(&path)) {
                        Ok(clip) => {
                            store.dispatch(Action::Module(
                                id,
                                ModuleEvent::MidiSource(Some(MidiSource::File(clip))),
                            ));
                        }
                        Err(error) => {
                            store.dispatch(Action::Notice(error));
                        }
                    },
                    Action::DiscoverMidi => match midi::devices() {
                        Ok(devices) => {
                            store.dispatch(Action::MidiDevices(devices));
                        }
                        Err(error) => {
                            store.dispatch(Action::Notice(format!(
                                "MIDI inputs unavailable: {error}"
                            )));
                        }
                    },
                    _ => {
                        store.dispatch(action);
                    }
                }
            }
            dirty = true;
        }
        if previous_revision != store.state().revision {
            previous_revision = store.state().revision;
            last_edit = Instant::now();
        }
        if let Some(a) = &mut audio {
            a.poll_midi();
            if audio_revision != store.state().revision || audio_topology != store.state().topology
            {
                match a.update(store.state(), audio_topology != store.state().topology) {
                    Ok(true) => {
                        audio_revision = store.state().revision;
                        audio_topology = store.state().topology;
                    }
                    Ok(false) => {}
                    Err(error) => {
                        store.dispatch(Action::Notice(error));
                        audio_revision = store.state().revision;
                        audio_topology = store.state().topology;
                    }
                }
            }
            if a.shared
                .failed
                .swap(false, std::sync::atomic::Ordering::Relaxed)
            {
                store.dispatch(Action::Notice(
                    "Audio device disconnected or stream failed".into(),
                ));
            }
        }
        if autosave
            && saved_revision != store.state().revision
            && store.state().gesture.is_none()
            && last_edit.elapsed() > Duration::from_millis(800)
        {
            match export::save_patch(&store.state().patch, &patch_path) {
                Ok(()) => saved_revision = store.state().revision,
                Err(error) => {
                    store.dispatch(Action::Notice(format!("Autosave: {error}")));
                    last_edit = Instant::now() + Duration::from_secs(5);
                }
            }
        }
    }
    if autosave && saved_revision != store.state().revision {
        export::save_patch(&store.state().patch, &patch_path)?;
    }
    Ok(())
}
