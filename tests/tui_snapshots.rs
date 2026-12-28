use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};
use tomatui::{
    app::{ActiveTab, App, ModalState},
    cli::LaunchOptions,
    db::Database,
    ipc::IpcRequest,
    term_osc::TermOsc,
    ui,
};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn buffer_to_lines(terminal: &Terminal<TestBackend>) -> Vec<String> {
    let buf = terminal.backend().buffer();
    let area = buf.area;
    let mut lines = Vec::with_capacity(area.height as usize);
    for y in 0..area.height {
        let mut row = String::with_capacity(area.width as usize);
        for x in 0..area.width {
            row.push_str(buf[(x, y)].symbol());
        }
        lines.push(row);
    }
    lines
}

fn build_seeded_app() -> App {
    tomatui::audio::set_audio_muted(true);
    let db = Database::open_in_memory().unwrap();
    let p_work = db
        .get_or_create_project_in_space("backend-api", Some("Work"), None)
        .unwrap();
    let a_schema = db
        .get_or_create_activity(&p_work.id, "API schema", 4)
        .unwrap();
    let _p_school = db
        .get_or_create_project_in_space("thesis", Some("School"), None)
        .unwrap();
    let sess = db
        .start_session(
            tomatui::timer::PomodoroPhase::Work,
            25,
            Some(&p_work.id),
            Some(&a_schema.id),
            "Initial endpoints",
        )
        .unwrap();
    db.finish_session(&sess.id, tomatui::db::SessionStatus::Completed, 1500)
        .unwrap();

    App::new(
        db,
        LaunchOptions {
            space: Some("Work".to_string()),
            project: Some("backend-api".to_string()),
            activity: Some("API schema".to_string()),
            work_mins: Some(25),
            break_mins: Some(5),
            batches: Some(2),
            autostart: false,
            exit_on_done: false,
            track: false,
        },
    )
}

#[test]
fn test_all_tabs_and_modals_fit_cleanly_at_compact_and_standard_viewports() {
    for (width, height) in [(80u16, 24u16), (120u16, 36u16)] {
        let mut app = build_seeded_app();
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

        // 1. Timer Idle
        terminal.draw(|f| ui::render(f, &mut app)).unwrap();
        let frame = buffer_to_lines(&terminal).join("\n");
        assert!(
            frame.contains("tomatui"),
            "header missing at {width}x{height}"
        );
        assert!(
            frame.contains("Work · backend-api"),
            "context missing at {width}x{height}"
        );
        assert!(
            frame.contains("Enter · Start Focus"),
            "CTA missing at {width}x{height}"
        );

        // 2. ContextPicker ('p') — verify live combobox dropdown renders and saving returns focus to Start
        app.opening_focus = 0;
        terminal.draw(|f| ui::render(f, &mut app)).unwrap();
        let unfocused = buffer_to_lines(&terminal).join("\n");
        assert!(
            unfocused.contains("Space · Start Focus"),
            "CTA should say Space when Focus row is selected at {width}x{height}"
        );
        app.on_key(key(KeyCode::Char('p')));
        terminal.draw(|f| ui::render(f, &mut app)).unwrap();
        let picker = buffer_to_lines(&terminal).join("\n");
        assert!(
            picker.contains("Tab Next/Pick"),
            "Picker footer clipped at {width}x{height}:\n{picker}"
        );
        app.on_key(key(KeyCode::Enter));
        assert_eq!(app.opening_focus, 2);

        // 3. Help modal ('?') — verify longest shortcut lines are NOT truncated
        app.on_key(key(KeyCode::Char('?')));
        terminal.draw(|f| ui::render(f, &mut app)).unwrap();
        let help = buffer_to_lines(&terminal).join("\n");
        assert!(
            help.contains("Assign or change Space / Project / Activity"),
            "Help 'p' line clipped at {width}x{height}:\n{help}"
        );
        assert!(
            help.contains("Set Plan (presets or focus, break, batches)"),
            "Help 't' line clipped at {width}x{height}:\n{help}"
        );
        app.on_key(key(KeyCode::Esc));

        // 4. PlanEditor ('t') — verify all 3 inputs render cleanly
        app.on_key(key(KeyCode::Char('t')));
        terminal.draw(|f| ui::render(f, &mut app)).unwrap();
        let plan = buffer_to_lines(&terminal).join("\n");
        assert!(plan.contains("Focus(m):"));
        assert!(plan.contains("Break(5):"));
        assert!(plan.contains("Batches(1):"));
        app.on_key(key(KeyCode::Esc));

        // 5. Projects, History, Stats, Settings tabs
        for (tab_key, expected_tab, expected_text) in [
            ('2', ActiveTab::Projects, "Spaces (2)"),
            ('3', ActiveTab::History, "Space"),
            ('4', ActiveTab::Stats, "Days"),
            (',', ActiveTab::Settings, "Data Location (SQLite)"),
        ] {
            app.on_key(key(KeyCode::Char(tab_key)));
            assert_eq!(app.active_tab, expected_tab);
            terminal.draw(|f| ui::render(f, &mut app)).unwrap();
            let view = buffer_to_lines(&terminal).join("\n");
            assert!(
                view.contains(expected_text),
                "Expected '{expected_text}' on {expected_tab:?} at {width}x{height}:\n{view}"
            );
            if expected_tab == ActiveTab::Stats {
                assert!(
                    view.contains("30 Days") && view.contains("All Time"),
                    "Range bar clipped on Stats at {width}x{height}:\n{view}"
                );
                if let Some(today_bucket) = app.stats_view_report.chart.last() {
                    assert!(
                        view.contains(&today_bucket.label),
                        "Expected latest day '{}' to remain visible on Stats at {width}x{height}:\n{view}",
                        today_bucket.label
                    );
                }
            }
            if expected_tab == ActiveTab::Settings {
                let ver = format!("tomatui v{}", env!("CARGO_PKG_VERSION"));
                assert!(
                    view.contains(&ver),
                    "Expected '{ver}' on Settings at {width}x{height}:\n{view}"
                );
                // Scroll to the Updates row and verify it renders cleanly without triggering network
                app.settings_idx = tomatui::app::SETTINGS_UPDATES_ROW;
                terminal.draw(|f| ui::render(f, &mut app)).unwrap();
                let scrolled = buffer_to_lines(&terminal).join("\n");
                assert!(
                    scrolled.contains("Updates") && scrolled.contains("Enter/click to check"),
                    "Expected Updates row on Settings at {width}x{height}:\n{scrolled}"
                );
                app.settings_idx = 0;
            }
        }

        // 6. Active Timer + OSC state + Live IPC steer
        app.on_key(key(KeyCode::Char('1')));
        let resp = app.handle_ipc(IpcRequest::Resume);
        assert!(resp.ok);
        assert_eq!(resp.live.as_ref().unwrap().status, "running");

        let (title, (osc_state, _pct)) = TermOsc::compute_state(&app);
        assert_eq!(osc_state, 1);
        assert!(title.contains("Work · backend-api"));

        let resp_pause = app.handle_ipc(IpcRequest::Pause);
        assert_eq!(resp_pause.live.as_ref().unwrap().status, "paused");
        let (paused_title, (paused_osc, _)) = TermOsc::compute_state(&app);
        assert_eq!(paused_osc, 4);
        assert!(paused_title.starts_with('⏸'));

        terminal.draw(|f| ui::render(f, &mut app)).unwrap();
        let active = buffer_to_lines(&terminal).join("\n");
        assert!(active.contains("Paused"));

        let resp_stop = app.handle_ipc(IpcRequest::Stop);
        assert_eq!(resp_stop.live.as_ref().unwrap().status, "idle");
        let (idle_title, (idle_osc, _)) = TermOsc::compute_state(&app);
        assert_eq!(idle_title, "tomatui");
        assert_eq!(idle_osc, 0);
        assert!(matches!(app.modal, ModalState::None));
    }
}

#[test]
fn test_combobox_type_to_filter_and_arrow_select_in_context_picker_and_item_editor() {
    tomatui::audio::set_audio_muted(true);
    let db = Database::open_in_memory().unwrap();
    let career = db
        .get_or_create_project_in_space("Career", Some("Personal"), None)
        .unwrap();
    db.get_or_create_activity(&career.id, "UMass Dartmouth Application", 2)
        .unwrap();
    db.get_or_create_activity(&career.id, "CSU East Bay CV", 1)
        .unwrap();
    db.get_or_create_activity(&career.id, "Dartmouth Follow-up Email", 1)
        .unwrap();
    let closed_act = db
        .get_or_create_activity(&career.id, "Dartmouth Archived Draft", 1)
        .unwrap();
    db.toggle_activity_completed(closed_act.id.as_str())
        .unwrap();
    db.add_space("School").unwrap();
    db.add_space("Work").unwrap();

    let mut app = App::new(
        db,
        LaunchOptions {
            space: Some("Personal".to_string()),
            project: Some("Career".to_string()),
            activity: None,
            work_mins: Some(25),
            break_mins: Some(5),
            batches: Some(1),
            autostart: false,
            exit_on_done: false,
            track: false,
        },
    );
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();

    // Open ContextPicker ('p'), Tab twice to Activity field, type "dartmouth"
    app.on_key(key(KeyCode::Char('p')));
    app.on_key(key(KeyCode::Tab)); // Project
    app.on_key(key(KeyCode::Tab)); // Activity
    for ch in "dartmouth".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    terminal.draw(|f| ui::render(f, &mut app)).unwrap();
    let frame = buffer_to_lines(&terminal).join("\n");
    assert!(frame.contains("Dartmouth Follow-up Email"));
    assert!(frame.contains("UMass Dartmouth Application"));
    assert!(!frame.contains("CSU East Bay CV"));
    assert!(!frame.contains("Dartmouth Archived Draft"));

    // Arrow down twice to highlight "UMass Dartmouth Application" (prefix match comes first, substring second)
    app.on_key(key(KeyCode::Down));
    app.on_key(key(KeyCode::Down));
    app.on_key(key(KeyCode::Enter));
    assert_eq!(
        app.active_activity.as_ref().map(|a| a.name.as_str()),
        Some("UMass Dartmouth Application")
    );

    // Also verify ItemEditor Space combobox filtering in Projects tab
    app.on_key(key(KeyCode::Char('2')));
    app.on_key(key(KeyCode::Right)); // Projects pane
    app.on_key(key(KeyCode::Char('a'))); // Add Project
    for ch in "new-course".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    app.on_key(key(KeyCode::Tab)); // Space field
    for ch in "choo".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    terminal.draw(|f| ui::render(f, &mut app)).unwrap();
    let item_frame = buffer_to_lines(&terminal).join("\n");
    assert!(item_frame.contains("School"));
    assert_eq!(app.space_suggestions("choo"), vec!["School"]);
    app.on_key(key(KeyCode::Down));
    app.on_key(key(KeyCode::Enter));
    let created = app
        .db
        .find_project_by_name_or_id("new-course")
        .unwrap()
        .unwrap();
    assert_eq!(created.space.as_deref(), Some("School"));
}

#[test]
fn test_audit_regressions_log_session_fit_and_delete_clears_active_context() {
    let mut app = build_seeded_app();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();

    // 1. LogSession ('a' in History) renders full Start format hint without clipping at 80x24
    app.on_key(key(KeyCode::Char('3')));
    app.on_key(key(KeyCode::Char('a')));
    terminal.draw(|f| ui::render(f, &mut app)).unwrap();
    let log_frame = buffer_to_lines(&terminal).join("\n");
    assert!(
        log_frame.contains("(now, HH:MM, YYYY-MM-DD HH:MM)"),
        "LogSession Start hint clipped at 80x24:\n{log_frame}"
    );
    app.on_key(key(KeyCode::Esc));

    // 2. Deleting the currently active activity clears app.active_activity
    assert_eq!(
        app.active_activity.as_ref().map(|a| a.name.as_str()),
        Some("API schema")
    );
    app.on_key(key(KeyCode::Char('2'))); // Projects tab
    app.on_key(key(KeyCode::Right)); // Projects pane (0="thesis" under School, 1="backend-api" under Work)
    app.on_key(key(KeyCode::Down)); // Select "backend-api"
    app.on_key(key(KeyCode::Right)); // Activities pane -> "API schema" is selected
    app.on_key(key(KeyCode::Char('d'))); // confirm prompt
    app.on_key(key(KeyCode::Char('d'))); // execute delete
    assert!(app.active_activity.is_none());

    // 3. Archiving the currently active project clears app.active_project
    app.on_key(key(KeyCode::Left)); // Projects pane
    app.on_key(key(KeyCode::Char('d')));
    app.on_key(key(KeyCode::Char('d')));
    assert!(app.active_project.is_none());
}

#[test]
fn test_select_on_focus_replace_deselect_and_ctrl_u_clear() {
    let mut app = build_seeded_app();
    let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);

    // 1. PlanEditor: Tab selects each numeric field so typing replaces instead of appending
    app.on_key(key(KeyCode::Char('t')));
    assert!(app.modal_field_selected);
    for ch in "50".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    assert!(!app.modal_field_selected);
    app.on_key(key(KeyCode::Tab)); // break_buf ("5") selected
    assert!(app.modal_field_selected);
    for ch in "10".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    app.on_key(key(KeyCode::Tab)); // batches_buf ("1") selected
    assert!(app.modal_field_selected);
    app.on_key(key(KeyCode::Char('3')));
    app.on_key(key(KeyCode::Enter));
    assert_eq!(app.timer.plan.work_mins, 50);
    assert_eq!(app.timer.plan.break_mins, 10);
    assert_eq!(app.timer.plan.batches, 3);

    // 2. ContextPicker: typing replaces selected Space; Right deselects Project to append; Ctrl+U clears
    app.on_key(key(KeyCode::Char('p')));
    assert!(app.modal_field_selected); // space_input is "Work"
    for ch in "School".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    app.on_key(key(KeyCode::Tab)); // project_input ("backend-api") selected
    assert!(app.modal_field_selected);
    app.on_key(key(KeyCode::Right)); // drop selection without clearing
    assert!(!app.modal_field_selected);
    for ch in "-v2".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    if let ModalState::ContextPicker {
        space_input,
        project_input,
        ..
    } = &app.modal
    {
        assert_eq!(space_input, "School");
        assert_eq!(project_input, "backend-api-v2");
    } else {
        panic!("expected ContextPicker");
    }
    app.on_key(ctrl_u);
    if let ModalState::ContextPicker { project_input, .. } = &app.modal {
        assert_eq!(project_input, "");
    } else {
        panic!("expected ContextPicker");
    }
    app.on_key(key(KeyCode::Esc));

    // 3. LogSession: duration ("25") and start ("now") replace on first keystroke; Backspace clears selected
    app.on_key(key(KeyCode::Char('3'))); // History tab
    app.on_key(key(KeyCode::Char('a'))); // LogSession
    app.on_key(key(KeyCode::Tab)); // project
    app.on_key(key(KeyCode::Tab)); // activity
    app.on_key(key(KeyCode::Tab)); // duration ("25")
    assert!(app.modal_field_selected);
    for ch in "45".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    app.on_key(key(KeyCode::Tab)); // when ("now")
    assert!(app.modal_field_selected);
    for ch in "09:30".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    if let ModalState::LogSession {
        duration_buf,
        when_buf,
        ..
    } = &app.modal
    {
        assert_eq!(duration_buf, "45");
        assert_eq!(when_buf, "09:30");
    } else {
        panic!("expected LogSession");
    }
    app.on_key(key(KeyCode::Esc));

    // 4. NoteEditor: appends by default and Ctrl+U clears the entire note
    app.on_key(key(KeyCode::Char('1'))); // Timer tab
    app.active_note = "initial".to_string();
    app.on_key(key(KeyCode::Char('n')));
    assert!(!app.modal_field_selected);
    for ch in " text".chars() {
        app.on_key(key(KeyCode::Char(ch)));
    }
    if let ModalState::NoteEditor { buf } = &app.modal {
        assert_eq!(buf, "initial text");
    } else {
        panic!("expected NoteEditor");
    }
    app.on_key(ctrl_u);
    if let ModalState::NoteEditor { buf } = &app.modal {
        assert_eq!(buf, "");
    } else {
        panic!("expected NoteEditor");
    }
    app.on_key(key(KeyCode::Esc));
}

#[test]
fn test_app_passive_telemetry_lifecycle() {
    let mut app = build_seeded_app();
    app.record_app_opened(false);

    // Start focus, pause, resume, extend (+5m), switch context via IPC, stop, close
    app.start_focus_session();
    let sid = app.active_session_id.clone().expect("active session id");
    app.on_key(key(KeyCode::Char(' '))); // pause
    app.on_key(key(KeyCode::Char(' '))); // resume
    app.on_key(key(KeyCode::Char('+'))); // extend +300s
    let _ = app.handle_ipc(IpcRequest::Switch {
        space: Some("School".to_string()),
        project: Some("thesis".to_string()),
        activity: None,
    });
    app.stop_active_session();
    app.record_app_closed();

    let rec = app.db.get_session_by_id(sid.as_str()).unwrap().unwrap();
    assert_eq!(rec.source, "tui");
    assert!(rec.batch_id.is_some());
    assert_eq!(rec.batch_index, Some(1));
    assert_eq!(rec.pause_count, 1);
    assert_eq!(rec.adjusted_secs, 300);
    assert_eq!(rec.context_switches, 1);

    let events = app
        .db
        .list_events(&tomatui::db::EventFilter::default())
        .unwrap();
    let types: Vec<&str> = events.iter().map(|e| e.event_type.as_str()).collect();
    for expected in [
        "app_opened",
        "session_started",
        "paused",
        "resumed",
        "extended",
        "context_switched",
        "skipped",
        "app_closed",
    ] {
        assert!(
            types.contains(&expected),
            "Missing telemetry event '{expected}' in {types:?}"
        );
    }
}

#[test]
fn test_track_mode_toggle_osc_ipc_history_and_recovery() {
    let mut app = build_seeded_app();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();

    // 1. Opening View shows "1 Time" and "[ Timer │ Track ]"; pressing 'm' switches to Track mode
    terminal.draw(|f| ui::render(f, &mut app)).unwrap();
    let timer_opening = buffer_to_lines(&terminal).join("\n");
    assert!(timer_opening.contains("1 Time"));
    assert!(timer_opening.contains("Timer"));
    assert!(timer_opening.contains("Track"));
    assert!(timer_opening.contains("Start Focus"));

    app.on_key(key(KeyCode::Char('m')));
    assert!(app.timer.is_track());
    terminal.draw(|f| ui::render(f, &mut app)).unwrap();
    let track_opening = buffer_to_lines(&terminal).join("\n");
    assert!(track_opening.contains("Note"));
    assert!(track_opening.contains("(n)"));
    assert!(track_opening.contains("Start Tracking"));

    // 2. Start tracking: OSC 0 has ⏱, OSC 9;4 is indeterminate (state 3), IPC reports mode="track"
    app.on_key(key(KeyCode::Enter));
    let sid = app.active_session_id.clone().expect("track session id");
    let (title, (osc_state, _)) = TermOsc::compute_state(&app);
    assert!(title.starts_with('⏱'), "Expected ⏱ OSC title, got: {title}");
    assert_eq!(osc_state, 3);

    let live = app.handle_ipc(IpcRequest::Status).live.unwrap();
    assert_eq!(live.mode, "track");
    assert_eq!(live.status, "running");

    // Skip is rejected cleanly in Track mode
    let skip_resp = app.handle_ipc(IpcRequest::Skip);
    assert!(!skip_resp.ok);

    // Active Track view renders cleanly at 80x24
    terminal.draw(|f| ui::render(f, &mut app)).unwrap();
    let active_track = buffer_to_lines(&terminal).join("\n");
    assert!(active_track.contains("Tracking · Count up"));
    assert!(active_track.contains("Started at "));
    assert!(active_track.contains("Esc · Save"));

    // Stop and verify History shows "track" badge
    app.on_key(key(KeyCode::Esc));
    let rec = app.db.get_session_by_id(sid.as_str()).unwrap().unwrap();
    assert!(rec.is_track());
    assert_eq!(rec.planned_mins, 0);

    app.on_key(key(KeyCode::Char('3'))); // History tab
    terminal.draw(|f| ui::render(f, &mut app)).unwrap();
    let hist = buffer_to_lines(&terminal).join("\n");
    assert!(
        hist.contains("track"),
        "Expected 'track' badge in History:\n{hist}"
    );
}
