use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};
use tomatui::{
    app::{ActiveTab, App, ModalState, StatsView},
    cli::LaunchOptions,
    db::{Database, SessionStatus},
    goals::{Metric, Period, Scope},
    ui,
};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn screen(app: &mut App, w: u16, h: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| ui::render(f, app)).unwrap();
    let buf = t.backend().buffer();
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn type_text(app: &mut App, s: &str) {
    for ch in s.chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
}

#[test]
fn test_goal_lifecycle_in_tui() {
    tomatui::audio::set_audio_muted(true);
    let db = Database::open_in_memory().unwrap();
    db.add_space("Work").unwrap();
    db.get_or_create_project_in_space("api", Some("Work"), None)
        .unwrap();
    let mut app = App::new(db, LaunchOptions::default());

    app.on_key(key(KeyCode::Char('5')));
    assert_eq!(app.active_tab, ActiveTab::Goals);
    assert!(screen(&mut app, 100, 30).contains("No goals yet."));

    // Add: weekly · pomodoros · 12 · Space Work
    app.on_key(key(KeyCode::Char('a')));
    assert!(matches!(app.modal, ModalState::GoalEditor(_)));
    app.on_key(key(KeyCode::Right)); // period → Weekly
    app.on_key(key(KeyCode::Down));
    app.on_key(key(KeyCode::Right)); // metric → Pomodoros (target resets to 8)
    app.on_key(key(KeyCode::Down)); // target (text selected)
    type_text(&mut app, "12");
    app.on_key(key(KeyCode::Down));
    app.on_key(key(KeyCode::Right)); // scope → Space (first Space picked)
    app.on_key(key(KeyCode::Enter));
    assert!(matches!(app.modal, ModalState::None));
    let goals = app.db.load_goals();
    assert_eq!(goals.len(), 1);
    assert_eq!(goals[0].period, Period::Weekly);
    assert_eq!(goals[0].metric, Metric::Pomodoros);
    assert_eq!(goals[0].target, 12);
    assert_eq!(goals[0].scope, Scope::Space("Work".into()));

    // Invalid target keeps the editor open with an error.
    app.on_key(key(KeyCode::Char('a')));
    app.on_key(key(KeyCode::Down));
    app.on_key(key(KeyCode::Down));
    type_text(&mut app, "lots");
    app.on_key(key(KeyCode::Enter));
    match &app.modal {
        ModalState::GoalEditor(st) => {
            assert!(st.error.as_deref().unwrap().contains("Invalid duration"))
        }
        other => panic!("editor closed: {:?}", other),
    }
    app.on_key(key(KeyCode::Esc));
    assert_eq!(app.db.load_goals().len(), 1);

    // Edit: Enter opens on the target with text selected; typing replaces it.
    app.on_key(key(KeyCode::Enter));
    type_text(&mut app, "20");
    app.on_key(key(KeyCode::Enter));
    assert_eq!(app.db.load_goals()[0].target, 20);

    // Space pauses; the Time tab hides paused goals.
    app.on_key(key(KeyCode::Char(' ')));
    assert!(!app.db.load_goals()[0].enabled);
    assert!(app.primary_goal().is_none());
    app.on_key(key(KeyCode::Char(' ')));
    assert!(app.primary_goal().is_some());

    // Delete needs two presses.
    app.on_key(key(KeyCode::Char('d')));
    assert_eq!(app.db.load_goals().len(), 1);
    assert!(screen(&mut app, 100, 30).contains("press d again"));
    app.on_key(key(KeyCode::Char('d')));
    assert!(app.db.load_goals().is_empty());
}

#[test]
fn test_live_goal_progress_and_reached_event() {
    tomatui::audio::set_audio_muted(true);
    let db = Database::open_in_memory().unwrap();
    db.save_goals(&[tomatui::goals::Goal::new(
        Period::Daily,
        Metric::FocusMins,
        30,
        Scope::All,
    )])
    .unwrap();
    db.log_manual_session(
        25,
        // Early today, so the test also passes just after midnight.
        chrono::Local::now()
            .date_naive()
            .and_hms_opt(0, 1, 0)
            .unwrap()
            .and_local_timezone(chrono::Local)
            .earliest()
            .unwrap()
            .with_timezone(&chrono::Utc),
        None,
        None,
        SessionStatus::Completed,
        "",
    )
    .unwrap();
    let mut app = App::new(db, LaunchOptions::default());
    let p = app.primary_goal().unwrap();
    assert_eq!((p.progress, p.reached), (25, false));
    assert!(screen(&mut app, 100, 30).contains("25m / 30m"));

    // Log 10 more minutes from "another process" and refresh: goal reached once.
    app.db
        .log_manual_session(
            10,
            chrono::Utc::now(),
            None,
            None,
            SessionStatus::Completed,
            "",
        )
        .unwrap();
    app.refresh_data();
    assert!(app.primary_goal().unwrap().reached);
    assert!(app
        .status_message
        .as_deref()
        .unwrap()
        .starts_with("Goal reached"));
    app.refresh_data();
    let events = app
        .db
        .list_events(&tomatui::db::EventFilter {
            event_type: Some("goal_reached".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(events.len(), 1);
}

#[test]
fn test_stats_insights_toggle_and_week_start_setting() {
    tomatui::audio::set_audio_muted(true);
    let db = Database::open_in_memory().unwrap();
    let mut app = App::new(db, LaunchOptions::default());

    app.on_key(key(KeyCode::Char('4')));
    assert!(screen(&mut app, 100, 30).contains("Overview │ Insights"));
    app.on_key(key(KeyCode::Char('i')));
    assert_eq!(app.stats_view, StatsView::Insights);
    let view = screen(&mut app, 100, 30);
    assert!(view.contains("Focus quality"));
    assert!(view.contains("Needs 5+ work sessions"));
    let narrow = screen(&mut app, 80, 24);
    assert!(narrow.contains("Peak hours"));
    app.on_key(key(KeyCode::Char('i')));
    assert_eq!(app.stats_view, StatsView::Overview);

    // Settings row 15: week start cycles and persists.
    app.on_key(key(KeyCode::Char(',')));
    app.settings_idx = 15;
    assert!(screen(&mut app, 100, 34).contains("◀ Monday ▶"));
    app.on_key(key(KeyCode::Left));
    assert_eq!(app.db.load_config().week_start, 6);
    assert!(screen(&mut app, 100, 34).contains("◀ Sunday ▶"));
}

#[test]
fn test_tabs_cycle_through_goals() {
    let db = Database::open_in_memory().unwrap();
    let mut app = App::new(db, LaunchOptions::default());
    app.on_key(key(KeyCode::Char('4')));
    app.on_key(key(KeyCode::Tab));
    assert_eq!(app.active_tab, ActiveTab::Goals);
    app.on_key(key(KeyCode::Tab));
    assert_eq!(app.active_tab, ActiveTab::Settings);
    app.on_key(key(KeyCode::BackTab));
    assert_eq!(app.active_tab, ActiveTab::Goals);
    app.on_key(key(KeyCode::Char('G')));
    assert_eq!(app.active_tab, ActiveTab::Goals);
}
