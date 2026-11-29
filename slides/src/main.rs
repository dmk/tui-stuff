mod art;
mod builder;
mod code;
mod deck;
mod player;
mod ui;

use art::{Art, CellSize, GraphicsMode, KittyLayer};
use clap::Parser;
use crossterm::event::{self, Event};
use deck::Deck;
use player::{Action, Player};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
};
use tui_dispatch::Store;

const DEMO: &str = include_str!("../examples/room-to-think.json");
const DEMO_IMAGE: &[u8] = include_bytes!("../examples/orbit.png");

#[derive(Parser)]
#[command(about = "Present a JSON slide deck in the terminal")]
struct Args {
    /// JSON deck to open. Omit to present the included demo.
    deck: Option<PathBuf>,
    /// Validate the deck and exit.
    #[arg(long)]
    check: bool,
    /// Open or create a deck in build mode.
    #[arg(long, requires = "deck", conflicts_with = "check")]
    build: bool,
    /// Image output. Auto uses Kitty graphics where Artbox detects support.
    #[arg(long, value_enum, default_value = "auto")]
    graphics: GraphicsMode,
}

struct RestoreTerminal;

impl Drop for RestoreTerminal {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("slides: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    if args.build {
        builder::run(
            args.deck.expect("build mode needs a deck path"),
            args.graphics,
        )?;
        return Ok(());
    }
    let deck = match args.deck {
        Some(path) => fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))
            .and_then(|source| {
                let directory = path.parent().unwrap_or_else(|| Path::new(""));
                Deck::load(&source, |asset| fs::read(directory.join(asset)))
                    .map_err(|error| format!("{}: {error}", path.display()))
            })?,
        None => Deck::load(DEMO, |asset| match asset.to_str() {
            Some("orbit.png") => Ok(DEMO_IMAGE.to_vec()),
            _ => Err(io::ErrorKind::NotFound.into()),
        })?,
    };
    if args.check {
        println!("{} ({} slides)", deck.title, deck.slides.len());
        return Ok(());
    }
    present(deck, args.graphics)?;
    Ok(())
}

fn present(deck: Deck, graphics: GraphicsMode) -> io::Result<()> {
    let mut store = Store::new(Player::new(deck), player::reduce);
    let mut art = Art::new(graphics.use_kitty());
    let _restore = RestoreTerminal;
    let mut terminal = ratatui::try_init()?;
    let mut kitty = KittyLayer::new();
    let mut max_scroll = 0;
    let mut redraw = true;
    loop {
        if redraw {
            kitty.hide()?;
            let cell = CellSize::detect();
            terminal.draw(|frame| max_scroll = ui::render(frame, store.state(), &mut art, cell))?;
            kitty.show(&art)?;
        }
        redraw = match event::read()? {
            Event::Resize(..) => true,
            Event::Key(key) => match player::action_for(key, store.state(), max_scroll) {
                Some(Action::Quit) => return Ok(()),
                Some(action) => store.dispatch(action).changed,
                None => false,
            },
            _ => false,
        };
    }
}
