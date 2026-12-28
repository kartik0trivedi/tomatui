use clap::Parser;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::{
    error::Error,
    io::stdout,
    panic,
    time::{Duration, Instant},
};
use tomatui::{
    app::App,
    cli::{execute_cli, normalize_shorthand_args, Cli, CliDispatch},
    db::Database,
    ics_server::IcsServerHandle,
    ipc::IpcServer,
    term_osc::TermOsc,
    ui,
};

struct TerminalGuard;

impl TerminalGuard {
    fn acquire() -> Result<Self, Box<dyn Error>> {
        enable_raw_mode()?;
        execute!(
            stdout(),
            EnterAlternateScreen,
            EnableMouseCapture,
            crossterm::cursor::Hide
        )?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        TermOsc::clear();
        let _ = disable_raw_mode();
        let _ = execute!(
            stdout(),
            DisableMouseCapture,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
    }
}

fn setup_panic_hook() {
    let orig = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        TermOsc::clear();
        let _ = disable_raw_mode();
        let _ = execute!(
            stdout(),
            DisableMouseCapture,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
        orig(info);
    }));
}

fn main() -> Result<(), Box<dyn Error>> {
    tomatui::updater::cleanup_old_binary();
    let normalized = normalize_shorthand_args(std::env::args());
    let cli = Cli::parse_from(normalized);

    let db = match &cli.db {
        Some(path) => Database::open(path)?,
        None => Database::open_default()?,
    };

    let launch = match execute_cli(cli, &db) {
        Ok(CliDispatch::Handled) => return Ok(()),
        Ok(CliDispatch::LaunchTui(opts)) => opts,
        Err(msg) => {
            eprintln!("error: {}", msg);
            std::process::exit(1);
        }
    };

    // Daily automatic snapshot (cheap no-op if today's already exists or it's disabled).
    let auto_backup_err = tomatui::backup::auto_backup_if_due(&db).err();

    setup_panic_hook();
    let _guard = TerminalGuard::acquire()?;
    let ipc_server = IpcServer::bind_default();
    let mut term_osc = TermOsc::new();

    let autostart = launch.autostart;
    let backend = CrosstermBackend::new(stdout());
    let mut terminal = Terminal::new(backend)?;
    let mut app = App::new(db, launch);
    app.record_app_opened(autostart);
    if let Some(e) = auto_backup_err {
        app.set_status(format!("Automatic backup failed: {}", e));
    }

    let res = run_loop(&mut terminal, &mut app, ipc_server.as_ref(), &mut term_osc);
    app.record_app_closed();
    res
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
    ipc_server: Option<&IpcServer>,
    term_osc: &mut TermOsc,
) -> Result<(), Box<dyn Error>> {
    const TICK_RATE: Duration = Duration::from_millis(100);
    let mut last_tick = Instant::now();
    let mut ics_server: Option<IcsServerHandle> = None;

    loop {
        // Keep the optional 127.0.0.1 iCalendar feed synced with Settings & DB path
        if app.config.calendar_feed_enabled {
            let need_start = ics_server.as_ref().is_none_or(|s| {
                s.port != app.config.calendar_feed_port || s.db_path != app.db.path()
            });
            if need_start {
                ics_server = None;
                match IcsServerHandle::start(
                    app.db.path().to_path_buf(),
                    app.config.calendar_feed_port,
                ) {
                    Ok(handle) => ics_server = Some(handle),
                    Err(e) => {
                        app.config.calendar_feed_enabled = false;
                        let _ = app.db.save_config(&app.config);
                        app.set_status(format!("Calendar feed bind failed: {}", e));
                    }
                }
            }
        } else if ics_server.is_some() {
            ics_server = None;
        }

        if let Some(server) = ipc_server {
            server.poll(|req| app.handle_ipc(req));
        }

        term_osc.sync(app);
        terminal.draw(|f| ui::render(f, app))?;

        let timeout = TICK_RATE
            .checked_sub(last_tick.elapsed())
            .unwrap_or_else(|| Duration::from_secs(0));

        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key)
                    if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
                {
                    app.on_key(key);
                }
                Event::Mouse(mouse) => app.on_mouse(mouse),
                _ => {}
            }
        }

        if last_tick.elapsed() >= TICK_RATE {
            last_tick = Instant::now();
            app.on_tick();
        }

        if app.should_quit {
            break;
        }
    }
    Ok(())
}
