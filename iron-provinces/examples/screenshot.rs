use iron_provinces::{action::Action, reducer::reducer, state::AppState, ui::GameUi};
use ratatui::{backend::TestBackend, style::Color, Terminal};
fn color(c: Color) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => "#e4e2cf".into(),
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let w = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(112);
    let h = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(42);
    let mut s = AppState::new(123);
    if args.get(3).map(String::as_str) == Some("play") {
        reducer(&mut s, Action::SkipIntro);
        reducer(&mut s, Action::Confirm);
    }
    if args.get(3).map(String::as_str) == Some("selected") {
        reducer(&mut s, Action::Confirm);
        reducer(&mut s, Action::Confirm);
    }
    let mut t = Terminal::new(TestBackend::new(w, h))?;
    let mut ui = GameUi;
    t.draw(|f| ui.render(f, f.area(), &s))?;
    let buffer = t.backend().buffer();
    let cells: Vec<_> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let c = &buffer[(x, y)];
            serde_json::json!({"x":x,"y":y,"ch":c.symbol(),"fg":color(c.fg),"bg":color(c.bg)})
        })
        .collect();
    println!(
        "{}",
        serde_json::json!({"width":w,"height":h,"cells":cells})
    );
    Ok(())
}
