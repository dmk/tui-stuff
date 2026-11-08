use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode},
    execute,
};
use pixel_painter::{action::Action, export, reducer::reducer, state::AppState, ui};
use ratatui::{backend::TestBackend, Terminal};
use std::{env, io, path::PathBuf, time::Duration};
use tui_dispatch::{debug::DebugLayer, process_raw_event, RawEvent, Store};

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        ratatui::restore();
    }
}

fn svg_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn svg_color(color: ratatui::style::Color, background: bool) -> String {
    use ratatui::style::Color;
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::DarkGray => "#757988".into(),
        Color::Reset if background => "#17181f".into(),
        _ => "#dddde5".into(),
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut project = PathBuf::from("drawing.pixel.json");
    let mut png_path = PathBuf::from("drawing.png");
    let mut render_svg = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--project" => project = args.next().ok_or("--project requires a path")?.into(),
            "--png" => png_path = args.next().ok_or("--png requires a path")?.into(),
            "--render-svg" => {
                render_svg = Some(PathBuf::from(
                    args.next().ok_or("--render-svg requires a path")?,
                ))
            }
            "--help" | "-h" => {
                println!("Pixel Painter\n\n--project PATH   Load/save a layered .pixel.json project\n--png PATH       PNG export destination (default drawing.png)\n--render-svg PATH  Render one 120×42 terminal frame and exit\n\nPress ? in the editor for all controls. Backtick opens tui-dispatch debug.");
                return Ok(());
            }
            _ => return Err(format!("Unknown option: {arg}").into()),
        }
    }
    let mut state = AppState::default();
    if project.exists() {
        reducer(
            &mut state,
            Action::ProjectLoad(std::fs::read_to_string(&project)?),
        );
    }
    let mut store = Store::new(state, reducer);
    let mut editor_ui = ui::Ui::default();
    if let Some(path) = render_svg {
        let mut terminal = Terminal::new(TestBackend::new(120, 42))?;
        terminal.draw(|frame| editor_ui.render(frame, frame.area(), store.state()))?;
        let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1200\" height=\"840\" viewBox=\"0 0 1200 840\"><rect width=\"1200\" height=\"840\" fill=\"#17181f\"/><g font-family=\"Menlo,monospace\" font-size=\"16\">");
        let buffer = terminal.backend().buffer();
        for y in 0..42 {
            for x in 0..120 {
                let cell = &buffer[(x, y)];
                let bg = svg_color(cell.bg, true);
                let fg = svg_color(cell.fg, false);
                svg.push_str(&format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"10\" height=\"20\" fill=\"{}\"/>",
                    x * 10,
                    y * 20,
                    bg
                ));
                if cell.symbol() != " " {
                    svg.push_str(&format!(
                        "<text x=\"{}\" y=\"{}\" fill=\"{}\">{}</text>",
                        x * 10,
                        y * 20 + 16,
                        fg,
                        svg_escape(cell.symbol())
                    ));
                }
            }
        }
        svg.push_str("</g></svg>");
        std::fs::write(path, svg)?;
        return Ok(());
    }
    let mut terminal = ratatui::try_init()?;
    let _restore = Restore;
    execute!(io::stdout(), EnableMouseCapture)?;
    let mut debug = DebugLayer::<Action>::simple_with_toggle_key(KeyCode::Char('`'));
    'editor: loop {
        terminal.draw(|frame| {
            debug.render_state(frame, store.state(), |frame, area| {
                editor_ui.render(frame, area, store.state())
            })
        })?;
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        let event = event::read()?;
        if let Event::Resize(..) = event {
            continue;
        }
        let raw = match event {
            Event::Key(key) => Some(RawEvent::Key(key)),
            Event::Mouse(mouse) => Some(RawEvent::Mouse(mouse)),
            _ => None,
        };
        if let Some(raw) = raw {
            if debug.intercepts_with_state(&process_raw_event(raw), store.state())
                || debug.is_enabled()
            {
                continue;
            }
        }
        let area = terminal.get_frame().area();
        for action in editor_ui.event(&event, area, store.state()) {
            debug.log_action(&action);
            if action == Action::Quit {
                store.dispatch(Action::StrokeEnd);
                break 'editor;
            }
            store.dispatch(action.clone());
            let result = match action {
                Action::SaveProject => Some(
                    std::fs::write(&project, store.state().doc.to_json())
                        .map(|_| format!("Saved {}", project.display())),
                ),
                Action::ExportPng => Some(
                    std::fs::write(&png_path, export::png(&store.state().doc))
                        .map(|_| format!("Exported {}", png_path.display())),
                ),
                Action::OpenProject => {
                    match std::fs::read_to_string(&project) {
                        Ok(json) => {
                            store.dispatch(Action::ProjectLoad(json));
                        }
                        Err(error) => {
                            store.dispatch(Action::Notice(error.to_string()));
                        }
                    }
                    None
                }
                _ => None,
            };
            if let Some(result) = result {
                store.dispatch(Action::Notice(
                    result.unwrap_or_else(|error| error.to_string()),
                ));
            }
        }
    }
    Ok(())
}
