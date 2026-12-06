use clap::Parser;
use iron_provinces::{
    action::Action,
    effect::Effect,
    persist,
    reducer::reducer,
    state::AppState,
    ui::{map_event, GameUi},
    DEFAULT_SEED, TICK_MS,
};
use ratatui::{
    backend::{Backend, TestBackend},
    Terminal,
};
use std::{io, path::PathBuf, time::Duration};
use tui_dispatch::{EffectContext, StoreWithMiddleware};
use tui_dispatch_debug::{debug::DebugLayer, DebugCliArgs, DebugSession};

#[derive(Parser, Debug)]
#[command(about = "Iron Provinces — one tactical battle")]
struct Args {
    #[arg(long, default_value_t = DEFAULT_SEED)]
    seed: u64,
    /// Start the same battle without guided instructions.
    #[arg(long)]
    skip_intro: bool,
    /// Normal battle save slot; debugging and replay never write to it.
    #[arg(long)]
    save: Option<PathBuf>,
    #[arg(long, default_value_t = 112, value_parser = clap::value_parser!(u16).range(1..=512))]
    width: u16,
    #[arg(long, default_value_t = 42, value_parser = clap::value_parser!(u16).range(1..=256))]
    height: u16,
    #[arg(long)]
    debug_state_out: Option<PathBuf>,
    #[command(flatten)]
    debug: DebugCliArgs,
}

struct RestoreTerminal;
impl Drop for RestoreTerminal {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = Args::parse();
    if args.debug.actions_out.is_some()
        && args.debug.actions_include.is_none()
        && args.debug.actions_exclude.is_none()
        && args.debug.actions_include_categories.is_none()
        && args.debug.actions_exclude_categories.is_none()
        && args.debug.actions_include_names.is_none()
        && args.debug.actions_exclude_names.is_none()
    {
        args.debug.actions_include = Some("*".into());
    }
    let session = DebugSession::new(args.debug.clone());
    session.save_state_schema::<AppState>()?;
    session.save_actions_schema::<Action>()?;
    if session.render_once() {
        let mut terminal = Terminal::new(TestBackend::new(args.width, args.height))?;
        run(&mut terminal, &session, &args).await?;
    } else {
        let mut terminal = ratatui::try_init()?;
        let _restore = RestoreTerminal;
        run(&mut terminal, &session, &args).await?;
    }
    Ok(())
}

async fn run<B: Backend>(
    terminal: &mut Terminal<B>,
    session: &DebugSession,
    args: &Args,
) -> Result<(), Box<dyn std::error::Error>>
where
    B::Error: Send + Sync + 'static,
{
    let scripted = args.debug.actions_in.is_some();
    let normal = !scripted && !session.render_once();
    let save_path = args.save.clone().unwrap_or_else(persist::default_path);
    let mut state = session.load_state_or_else(|| Ok::<_, io::Error>(AppState::new(args.seed)))?;
    persist::validate(&state.game).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if !state.cursor.valid() {
        return Err("Invalid UI state in debug snapshot.".into());
    }
    if args.skip_intro {
        state.intro.skip();
    }
    state.save_enabled = normal;
    state.save_busy = false;
    state.quit_after_save = false;
    let size = terminal.size()?;
    reducer(
        &mut state,
        Action::ViewportResize {
            width: size.width,
            height: size.height,
        },
    );
    let replay = session.load_replay_items::<Action>()?;
    let (middleware, recorder) = session.middleware_with_recorder();
    let mut store = StoreWithMiddleware::new(state, reducer, middleware);
    if session.render_once() {
        use std::collections::VecDeque;
        use tui_dispatch::{testing::RenderHarness, Action as _};
        use tui_dispatch_debug::{DebugRunOutput, ReplayItem};
        let mut names = Vec::new();
        for item in replay {
            match item {
                ReplayItem::Action(action) => {
                    let mut queue = VecDeque::from([action]);
                    while let Some(action) = queue.pop_front() {
                        if names.len() > 100_000 {
                            return Err("Replay exceeded 100000 actions.".into());
                        }
                        names.push(action.name().to_owned());
                        for effect in store.dispatch(action).effects {
                            match effect {
                                Effect::Dispatch(next) => queue.push_back(next),
                                Effect::Exit => {}
                                _ => {
                                    return Err(
                                        "Filesystem effects are disabled in headless replays."
                                            .into(),
                                    )
                                }
                            }
                        }
                    }
                }
                ReplayItem::AwaitOne { _await } => {
                    if !names.iter().any(|name| {
                        tui_dispatch_debug::debug::action_logger::glob_match(&_await, name)
                    }) {
                        return Err(format!("No dispatched action matched {_await}").into());
                    }
                }
                ReplayItem::AwaitAny { _await_any } => {
                    if !names.iter().any(|name| {
                        _await_any.iter().any(|pattern| {
                            tui_dispatch_debug::debug::action_logger::glob_match(pattern, name)
                        })
                    }) {
                        return Err("No dispatched action matched await_any".into());
                    }
                }
            }
        }
        let mut ui = GameUi;
        let mut harness = RenderHarness::new(size.width, size.height);
        let frame = harness.render_to_string_plain(|f| ui.render(f, f.area(), store.state()));
        DebugRunOutput::new(store.state().clone(), Some(frame)).write_render_output()?;
        session.save_actions(recorder.as_ref())?;
        if let Some(path) = &args.debug_state_out {
            std::fs::write(path, serde_json::to_string_pretty(store.state())?)?;
        }
        return Ok(());
    }
    let mut ui = GameUi;
    let output = session
        .run_effect_app(
            terminal,
            store,
            DebugLayer::simple(),
            replay,
            None,
            Some(Action::Quit),
            |runtime| {
                if normal {
                    runtime.enqueue(Action::ResumeProgress);
                    runtime.subscriptions().interval(
                        "banners",
                        Duration::from_millis(TICK_MS),
                        || Action::Tick,
                    );
                }
            },
            |frame, area, state, _ctx| ui.render(frame, area, state),
            map_event,
            |action| matches!(action, Action::Quit),
            |effect, ctx: &mut EffectContext<Action>| match effect {
                Effect::Dispatch(action) => ctx.emit(action),
                Effect::Save(game) if normal => ctx.emit(match persist::save(&save_path, &game) {
                    Ok(()) => Action::Saved,
                    Err(e) => Action::SaveFailed(e),
                }),
                Effect::Load if normal => ctx.emit(match persist::load(&save_path) {
                    Ok(game) => Action::Loaded(Box::new(game)),
                    Err(e) => Action::LoadFailed(e),
                }),
                Effect::Exit => ctx.emit(Action::Quit),
                _ => ctx.emit(Action::LoadFailed(
                    "Normal save slots are disabled during replays; use --debug-state-in.".into(),
                )),
            },
        )
        .await?;
    output.write_render_output()?;
    session.save_actions(recorder.as_ref())?;
    if let Some(path) = &args.debug_state_out {
        std::fs::write(path, serde_json::to_string_pretty(output.state())?)?;
    }
    Ok(())
}
