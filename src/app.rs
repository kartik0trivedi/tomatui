use crate::audio;
use crate::cli::LaunchOptions;
use crate::config::{BackupSettings, Config};
use crate::db::{
    parse_manual_start_time, Activity, Database, Project, SessionFilter, SessionFinishMeta,
    SessionRecord, SessionStartMeta, SessionStatus, StatsRange, StatsReport,
};
use crate::ids::{ActivityId, ProjectId, SessionId};
use crate::ipc::{IpcRequest, IpcResponse, LiveStatus};
use crate::timer::{PomodoroPhase, PomodoroTimer, SessionPlan, TimerEvent, TimerMode, TimerStatus};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use std::io::{stdout, Write};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Timer,
    Projects,
    History,
    Stats,
    Goals,
    Settings,
}

/// Which lens the Stats tab shows (`i` toggles).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatsView {
    #[default]
    Overview,
    Insights,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalState {
    None,
    Help,
    /// Plan editor: presets or 3 manual numeric inputs (work, break=5, batches=1)
    PlanEditor {
        focus: usize, // 0=work, 1=break, 2=batches
        work_buf: String,
        break_buf: String,
        batches_buf: String,
    },
    /// Space, Project & Activity picker (works in Opening View, mid-session, or History Edit)
    ContextPicker {
        /// None = editing active timer context; Some(session_id) = editing historical session
        session_id: Option<SessionId>,
        focus: usize, // 0=space, 1=project, 2=activity, 3=status (history only), 4=notes (history only)
        space_input: String,
        project_input: String,
        activity_input: String,
        status: SessionStatus,
        notes_input: String,
        /// Highlighted index in the active field's live filtered dropdown (None = raw typed text)
        suggestion_idx: Option<usize>,
    },
    /// Quick note editor for active/upcoming session
    NoteEditor {
        buf: String,
    },
    /// Add or rename a space from Spaces pane in Projects tab
    SpaceEditor {
        original_name: Option<String>,
        name_buf: String,
    },
    /// Add or edit a project (name + optional space) or activity (name + est) from Projects tab
    ItemEditor {
        edit_project_id: Option<ProjectId>,
        edit_activity_id: Option<ActivityId>,
        is_activity: bool,
        name_buf: String,
        space_buf: String,
        est_buf: String,
        focus: usize,
        space_suggestion_idx: Option<usize>,
    },
    /// Edit SQLite database file location from Settings
    DbPathEditor {
        buf: String,
    },
    /// Edit local 127.0.0.1 iCalendar feed port from Settings
    CalendarPortEditor {
        buf: String,
    },
    /// Add or edit a goal from the Goals tab
    GoalEditor(crate::app_goals::GoalEditorState),
    /// Log a retroactive/manual focus session from History (`a`)
    LogSession {
        focus: usize, // 0=space, 1=project, 2=activity, 3=duration(m), 4=when, 5=notes
        space_input: String,
        project_input: String,
        activity_input: String,
        duration_buf: String,
        when_buf: String,
        notes_input: String,
        suggestion_idx: Option<usize>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingDelete {
    Space(String),
    Project(ProjectId),
    Activity(ActivityId),
    Session(SessionId),
    Goal(String),
}

#[derive(Debug, Clone, Default)]
pub struct ClickTargets {
    pub tab_timer: Rect,
    pub tab_projects: Rect,
    pub tab_history: Rect,
    pub tab_stats: Rect,
    pub tab_goals: Rect,
    pub tab_settings: Rect,
    pub stats_overview_btn: Rect,
    pub stats_insights_btn: Rect,
    pub opening_mode_timer_btn: Rect,
    pub opening_mode_track_btn: Rect,
    pub opening_project_row: Rect,
    pub opening_plan_row: Rect,
    pub opening_start_btn: Rect,
    pub active_pause_btn: Rect,
    pub active_stop_btn: Rect,
    pub stats_space_pills: Vec<(Rect, usize)>,
    pub stats_range_pills: Vec<(Rect, StatsRange)>,
    pub history_space_pills: Vec<(Rect, usize)>,
    pub history_unassigned_btn: Rect,
    pub history_list_area: Rect,
    pub projects_space_area: Rect,
    pub projects_list_area: Rect,
    pub projects_act_area: Rect,
    pub settings_list_area: Rect,
    pub goals_list_area: Rect,
    /// Index of the first goal card drawn (the list scrolls to keep the selection visible).
    pub goals_first_visible: usize,
}

/// Number of rows on the Settings screen (see `ui::settings_view`).
pub const SETTINGS_ROWS: usize = 17;
/// Row index of the interactive "Updates" action in Settings.
pub const SETTINGS_UPDATES_ROW: usize = 16;

pub struct App {
    pub db: Database,
    pub config: Config,
    pub timer: PomodoroTimer,
    pub active_tab: ActiveTab,
    pub previous_tab: ActiveTab,
    pub modal: ModalState,
    /// True when the currently focused modal input is in "select-all" state
    /// (typing replaces the existing text; Backspace clears; Left/Right deselects).
    pub modal_field_selected: bool,
    pub should_quit: bool,
    pub exit_on_batch_done: bool,

    // Active timer context
    pub active_project: Option<Project>,
    pub active_activity: Option<Activity>,
    pub active_note: String,
    pub active_session_id: Option<SessionId>,

    // Passive per-session telemetry counters (in-memory only, zero per-tick DB writes)
    current_batch_id: Option<String>,
    active_paused_at: Option<Instant>,
    active_pause_count: u32,
    active_paused_secs: u32,
    active_adjusted_secs: i32,
    active_context_switches: u32,

    // Opening view row focus (0=Project, 1=Plan, 2=Start)
    pub opening_focus: usize,

    // Cached views refreshed from SQLite
    pub spaces: Vec<String>,
    pub projects: Vec<Project>,
    pub filtered_projects: Vec<Project>,
    pub open_activities: Vec<(ProjectId, String)>,
    pub project_activities: Vec<Activity>,
    pub selected_space_idx: usize, // 0 = All, 1..=spaces.len() = specific space
    pub selected_project_idx: usize,
    pub selected_activity_idx: usize,
    pub projects_pane_focus: usize, // 0=spaces, 1=projects, 2=activities

    pub sessions: Vec<SessionRecord>,
    pub selected_session_idx: usize,
    pub history_space_idx: usize, // 0 = All, 1..=spaces.len() = specific space
    pub history_unassigned_only: bool,

    pub stats_range: StatsRange,
    pub stats_space_idx: usize, // 0 = All, 1..=spaces.len() = specific space
    pub stats_report: StatsReport,
    pub stats_view_report: StatsReport,

    pub stats_view: StatsView,
    pub insights: Option<crate::insights::InsightsReport>,
    pub insights_scroll: u16,

    // Goals (loaded from the DB; progress includes the live session)
    pub goals: Vec<crate::goals::Goal>,
    pub goal_sessions: Vec<SessionRecord>,
    pub goal_progress: Vec<crate::goals::GoalProgress>,
    pub selected_goal_idx: usize,
    /// `goal_id@period_key` already recorded as reached (skips repeat DB checks).
    pub reached_goal_keys: std::collections::HashSet<String>,

    pub settings_idx: usize,
    /// Cached from the DB (own key, also editable via `tomatui backup auto`).
    pub backup_settings: BackupSettings,
    /// (enabled, total) hooks, cached from the DB for the Settings screen.
    pub hooks_summary: (usize, usize),
    /// Manual update check/install status for the Settings "Updates" row (never runs automatically).
    pub update_status: crate::updater::UpdateStatus,
    update_rx: Option<std::sync::mpsc::Receiver<crate::updater::UpdateOutcome>>,
    pub pending_delete: Option<PendingDelete>,
    pub status_message: Option<String>,
    pub status_ticks: usize,
    pub tick_count: u32,
    pub click_targets: ClickTargets,
}

impl App {
    pub fn new(db: Database, launch: LaunchOptions) -> Self {
        let recovered_stale = db.recover_stale_sessions().unwrap_or(0);
        let config = db.load_config();
        let work_mins = launch.work_mins.unwrap_or(config.work_duration_mins);
        let break_mins = launch.break_mins.unwrap_or(config.short_break_mins);
        let batches = launch.batches.unwrap_or(1);
        let plan = SessionPlan::new(work_mins, break_mins, batches);
        let mut timer = PomodoroTimer::with_plan(plan);
        if launch.track {
            timer.set_mode(TimerMode::Track);
        }

        let (active_project, active_activity) = if let Some(name) = launch.project.as_deref() {
            let proj = db
                .get_or_create_project_in_space(name, launch.space.as_deref(), None)
                .ok();
            let act = match (&proj, launch.activity.as_deref()) {
                (Some(p), Some(act_name)) => db.get_or_create_activity(&p.id, act_name, 1).ok(),
                _ => None,
            };
            let _ = db.save_last_context(proj.as_ref().map(|p| &p.id), act.as_ref().map(|a| &a.id));
            (proj, act)
        } else {
            db.load_last_context()
        };

        let stats_report = db
            .get_stats(StatsRange::Week, None, None)
            .unwrap_or_else(|_| empty_stats(StatsRange::Week));
        let stats_view_report = stats_report.clone();

        let mut app = Self {
            db,
            config,
            timer,
            active_tab: ActiveTab::Timer,
            previous_tab: ActiveTab::Timer,
            modal: ModalState::None,
            modal_field_selected: false,
            should_quit: false,
            exit_on_batch_done: launch.exit_on_done,
            active_project,
            active_activity,
            active_note: String::new(),
            active_session_id: None,
            current_batch_id: None,
            active_paused_at: None,
            active_pause_count: 0,
            active_paused_secs: 0,
            active_adjusted_secs: 0,
            active_context_switches: 0,
            opening_focus: 2, // Highlight Start Focus by default for 1-keystroke start
            spaces: Vec::new(),
            projects: Vec::new(),
            filtered_projects: Vec::new(),
            open_activities: Vec::new(),
            project_activities: Vec::new(),
            selected_space_idx: 0,
            selected_project_idx: 0,
            selected_activity_idx: 0,
            projects_pane_focus: 0,
            sessions: Vec::new(),
            selected_session_idx: 0,
            history_space_idx: 0,
            history_unassigned_only: false,
            stats_range: StatsRange::Week,
            stats_space_idx: 0,
            stats_report,
            stats_view_report,
            stats_view: StatsView::Overview,
            insights: None,
            insights_scroll: 0,
            goals: Vec::new(),
            goal_sessions: Vec::new(),
            goal_progress: Vec::new(),
            selected_goal_idx: 0,
            reached_goal_keys: Default::default(),
            settings_idx: 0,
            backup_settings: BackupSettings::default(),
            hooks_summary: (0, 0),
            update_status: crate::updater::UpdateStatus::Idle,
            update_rx: None,
            pending_delete: None,
            status_message: None,
            status_ticks: 0,
            tick_count: 0,
            click_targets: ClickTargets::default(),
        };
        app.refresh_settings_extras();
        app.reload_goals();

        app.refresh_data();

        if recovered_stale > 0 {
            app.set_status(format!(
                "Recovered {} interrupted session(s)",
                recovered_stale
            ));
        }

        if launch.autostart {
            app.start_focus_session_with_source("cli_quick");
        }
        app
    }

    pub fn selected_projects_space(&self) -> Option<&str> {
        if self.selected_space_idx == 0 {
            None
        } else {
            self.spaces
                .get(self.selected_space_idx - 1)
                .map(String::as_str)
        }
    }

    pub fn active_history_space(&self) -> Option<&str> {
        if self.history_space_idx == 0 {
            None
        } else {
            self.spaces
                .get(self.history_space_idx - 1)
                .map(String::as_str)
        }
    }

    pub fn active_stats_space(&self) -> Option<&str> {
        if self.stats_space_idx == 0 {
            None
        } else {
            self.spaces
                .get(self.stats_space_idx - 1)
                .map(String::as_str)
        }
    }

    pub fn refresh_data(&mut self) {
        self.spaces = self.db.list_spaces().unwrap_or_default();
        if self.selected_space_idx > self.spaces.len() {
            self.selected_space_idx = 0;
        }
        if self.history_space_idx > self.spaces.len() {
            self.history_space_idx = 0;
        }
        if self.stats_space_idx > self.spaces.len() {
            self.stats_space_idx = 0;
        }
        self.projects = self.db.list_projects(false).unwrap_or_default();
        self.open_activities = self.db.list_open_activity_names().unwrap_or_default();
        self.filtered_projects = match self.selected_projects_space() {
            None => self.projects.clone(),
            Some(sp) => self
                .projects
                .iter()
                .filter(|p| {
                    p.space
                        .as_deref()
                        .map(|s| s.eq_ignore_ascii_case(sp))
                        .unwrap_or(false)
                })
                .cloned()
                .collect(),
        };
        if self.selected_project_idx >= self.filtered_projects.len() {
            self.selected_project_idx = self.filtered_projects.len().saturating_sub(1);
        }
        let sel_proj_id = self
            .filtered_projects
            .get(self.selected_project_idx)
            .map(|p| p.id.clone());
        self.project_activities = match sel_proj_id.as_ref() {
            Some(pid) => self.db.list_activities(Some(pid), true).unwrap_or_default(),
            None => Vec::new(),
        };
        if self.selected_activity_idx >= self.project_activities.len() {
            self.selected_activity_idx = self.project_activities.len().saturating_sub(1);
        }

        let hist_space = if self.history_unassigned_only {
            None
        } else {
            self.active_history_space().map(ToString::to_string)
        };
        self.sessions = self
            .db
            .list_sessions(&SessionFilter {
                space: hist_space,
                unassigned_only: self.history_unassigned_only,
                limit: Some(100),
                ..Default::default()
            })
            .unwrap_or_default();
        if self.selected_session_idx >= self.sessions.len() {
            self.selected_session_idx = self.sessions.len().saturating_sub(1);
        }

        if let Ok(report) = self.db.get_stats(self.stats_range, None, None) {
            self.stats_report = report;
        }
        let space_filter = self.active_stats_space().map(ToString::to_string);
        if let Ok(filtered) = self.db.get_stats_with_week(
            self.stats_range,
            None,
            space_filter.as_deref(),
            self.config.week_start,
        ) {
            self.stats_view_report = filtered;
        }
        self.refresh_insights();
        self.reload_goals();
    }

    pub fn persist_last_context(&self) {
        let _ = self.db.save_last_context(
            self.active_project.as_ref().map(|p| &p.id),
            self.active_activity.as_ref().map(|a| &a.id),
        );
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some(msg.into());
        self.status_ticks = 80; // ~8 seconds at 100ms ticks
    }

    pub fn live_status(&self) -> LiveStatus {
        let pct = (self.timer.progress_ratio() * 100.0)
            .round()
            .clamp(0.0, 100.0) as u8;
        LiveStatus {
            mode: self.timer.mode.as_str().to_string(),
            status: self.timer.status().as_str().to_string(),
            phase: self.timer.phase,
            current_batch: self.timer.current_batch,
            total_batches: self.timer.plan.batches,
            elapsed_secs: self.timer.elapsed_secs(),
            remaining_secs: self.timer.time_remaining_secs(),
            total_secs: self.timer.total_duration_secs(),
            progress_pct: pct,
            space: self.active_project.as_ref().and_then(|p| p.space.clone()),
            project: self.active_project.as_ref().map(|p| p.name.clone()),
            activity: self.active_activity.as_ref().map(|a| a.name.clone()),
            note: self.active_note.clone(),
            active_session_id: self.active_session_id.clone(),
            goals: self
                .goal_progress
                .iter()
                .filter(|p| p.goal.enabled)
                .cloned()
                .collect(),
            db_path: Some(self.db.path().display().to_string()),
        }
    }

    pub fn record_app_opened(&self, autostart: bool) {
        let _ = self.db.record_event(
            None,
            "app_opened",
            None,
            Some(serde_json::json!({
                "autostart": autostart,
                "version": env!("CARGO_PKG_VERSION"),
                "env": crate::db::detect_terminal_env(),
            })),
        );
    }

    pub fn record_app_closed(&self) {
        let _ = self.db.record_event(
            None,
            "app_closed",
            None,
            Some(serde_json::json!({
                "version": env!("CARGO_PKG_VERSION"),
            })),
        );
    }

    fn reset_active_telemetry(&mut self) {
        self.active_paused_at = None;
        self.active_pause_count = 0;
        self.active_paused_secs = 0;
        self.active_adjusted_secs = 0;
        self.active_context_switches = 0;
    }

    fn flush_pause_duration(&mut self) -> Option<u32> {
        self.active_paused_at.take().map(|started| {
            let dur = started.elapsed().as_secs().min(u64::from(u32::MAX)) as u32;
            self.active_paused_secs = self.active_paused_secs.saturating_add(dur);
            dur
        })
    }

    fn take_finish_meta(&mut self) -> SessionFinishMeta {
        let _ = self.flush_pause_duration();
        let meta = SessionFinishMeta {
            pause_count: self.active_pause_count,
            paused_secs: self.active_paused_secs,
            adjusted_secs: self.active_adjusted_secs,
            context_switches: self.active_context_switches,
        };
        self.reset_active_telemetry();
        meta
    }

    fn open_work_session_row(&mut self, source: &str) {
        self.reset_active_telemetry();
        let is_track = self.timer.is_track();
        let resolved_source = if is_track {
            if source == "tui" {
                "track".to_string()
            } else {
                format!("track_{}", source)
            }
        } else {
            source.to_string()
        };
        let planned_mins = if is_track {
            0
        } else {
            self.timer.plan.work_mins
        };
        let meta = SessionStartMeta {
            source: resolved_source,
            batch_id: if is_track {
                None
            } else {
                self.current_batch_id.clone()
            },
            batch_index: if is_track {
                None
            } else {
                Some(self.timer.current_batch)
            },
            batch_total: if is_track {
                None
            } else {
                Some(self.timer.plan.batches)
            },
        };
        if let Ok(rec) = self.db.start_session_with_meta(
            PomodoroPhase::Work,
            planned_mins,
            self.active_project.as_ref().map(|p| &p.id),
            self.active_activity.as_ref().map(|a| &a.id),
            &self.active_note,
            &meta,
        ) {
            self.active_session_id = Some(rec.id);
        }
    }

    fn pause_timer(&mut self, via: &str) {
        if self.timer.status() != TimerStatus::Running {
            return;
        }
        let elapsed = self
            .timer
            .total_duration_secs()
            .saturating_sub(self.timer.time_remaining_secs());
        self.timer.pause();
        self.active_paused_at = Some(Instant::now());
        self.active_pause_count = self.active_pause_count.saturating_add(1);
        let _ = self.db.record_event(
            self.active_session_id.as_ref(),
            "paused",
            Some(i64::from(elapsed)),
            Some(serde_json::json!({
                "via": via,
                "phase": self.timer.phase.as_str(),
                "pause_count": self.active_pause_count,
            })),
        );
    }

    fn resume_timer(&mut self, via: &str) {
        if self.timer.status() != TimerStatus::Paused {
            return;
        }
        self.timer.resume();
        let paused_dur = self.flush_pause_duration();
        let opened_new =
            self.active_session_id.is_none() && self.timer.phase == PomodoroPhase::Work;
        self.ensure_active_work_session_with_source(via);
        if !opened_new {
            let _ = self.db.record_event(
                self.active_session_id.as_ref(),
                "resumed",
                paused_dur.map(i64::from),
                Some(serde_json::json!({
                    "via": via,
                    "phase": self.timer.phase.as_str(),
                })),
            );
        }
    }

    fn toggle_timer_pause(&mut self, via: &str) {
        match self.timer.status() {
            TimerStatus::Running => self.pause_timer(via),
            TimerStatus::Paused => self.resume_timer(via),
            TimerStatus::Idle => {}
        }
    }

    fn record_context_switch(
        &mut self,
        prev_proj: Option<&str>,
        prev_act: Option<&str>,
        via: &str,
    ) {
        let Some(ref sid) = self.active_session_id else {
            return;
        };
        let next_proj = self.active_project.as_ref().map(|p| p.name.as_str());
        let next_act = self.active_activity.as_ref().map(|a| a.name.as_str());
        if prev_proj == next_proj && prev_act == next_act {
            return;
        }
        self.active_context_switches = self.active_context_switches.saturating_add(1);
        let _ = self.db.record_event(
            Some(sid),
            "context_switched",
            None,
            Some(serde_json::json!({
                "via": via,
                "from_project": prev_proj,
                "to_project": next_proj,
                "from_activity": prev_act,
                "to_activity": next_act,
            })),
        );
    }

    fn record_timer_adjustment(&mut self, delta_secs: i32) {
        self.active_adjusted_secs = self.active_adjusted_secs.saturating_add(delta_secs);
        let ev_type = if delta_secs >= 0 {
            "extended"
        } else {
            "trimmed"
        };
        let _ = self.db.record_event(
            self.active_session_id.as_ref(),
            ev_type,
            Some(i64::from(delta_secs)),
            Some(serde_json::json!({
                "phase": self.timer.phase.as_str(),
                "net_adjusted_secs": self.active_adjusted_secs,
            })),
        );
    }

    pub fn handle_ipc(&mut self, req: IpcRequest) -> IpcResponse {
        match req {
            IpcRequest::Status => IpcResponse {
                ok: true,
                message: None,
                live: Some(self.live_status()),
            },
            IpcRequest::Pause => {
                self.pause_timer("ipc");
                self.set_status("Paused via CLI");
                IpcResponse {
                    ok: true,
                    message: Some("Timer paused".to_string()),
                    live: Some(self.live_status()),
                }
            }
            IpcRequest::Resume => {
                if self.timer.status() == TimerStatus::Idle {
                    self.start_focus_session_with_source("ipc");
                } else {
                    self.resume_timer("ipc");
                }
                self.set_status("Resumed via CLI");
                IpcResponse {
                    ok: true,
                    message: Some("Timer running".to_string()),
                    live: Some(self.live_status()),
                }
            }
            IpcRequest::Toggle => {
                if self.timer.status() == TimerStatus::Idle {
                    self.start_focus_session_with_source("ipc");
                } else {
                    self.toggle_timer_pause("ipc");
                }
                IpcResponse {
                    ok: true,
                    message: Some(format!("Timer {}", self.timer.status().as_str())),
                    live: Some(self.live_status()),
                }
            }
            IpcRequest::Skip => {
                if self.timer.is_track() {
                    return IpcResponse {
                        ok: false,
                        message: Some("Skip is not available in Track mode (use stop)".to_string()),
                        live: Some(self.live_status()),
                    };
                }
                if self.timer.status() != TimerStatus::Idle {
                    let (_, spent, batch_done) = self.timer.skip(&self.config);
                    if let Some(sid) = self.active_session_id.take() {
                        let meta = self.take_finish_meta();
                        let _ = self.db.finish_session_with_meta(
                            &sid,
                            SessionStatus::Skipped,
                            spent,
                            &meta,
                        );
                    }
                    if batch_done {
                        self.current_batch_id = None;
                    } else if self.timer.phase == PomodoroPhase::Work
                        && self.timer.status() == TimerStatus::Running
                    {
                        self.open_work_session_row("ipc");
                    }
                    self.set_status("Skipped phase via CLI");
                    self.refresh_data();
                }
                IpcResponse {
                    ok: true,
                    message: Some("Skipped phase".to_string()),
                    live: Some(self.live_status()),
                }
            }
            IpcRequest::Stop => {
                self.stop_active_session();
                IpcResponse {
                    ok: true,
                    message: Some("Stopped session".to_string()),
                    live: Some(self.live_status()),
                }
            }
            IpcRequest::Switch {
                space,
                project,
                activity,
            } => {
                let prev_proj = self.active_project.as_ref().map(|p| p.name.clone());
                let prev_act = self.active_activity.as_ref().map(|a| a.name.clone());
                let resolved_proj = project.as_deref().and_then(|p| {
                    let trimmed = p.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        self.db
                            .get_or_create_project_in_space(trimmed, space.as_deref(), None)
                            .ok()
                    }
                });
                let resolved_act = match (&resolved_proj, activity.as_deref()) {
                    (Some(p), Some(a)) if !a.trim().is_empty() => {
                        self.db.get_or_create_activity(&p.id, a.trim(), 1).ok()
                    }
                    _ => None,
                };
                self.active_project = resolved_proj.clone();
                self.active_activity = resolved_act.clone();
                self.persist_last_context();
                if let Some(ref sid) = self.active_session_id {
                    let _ = self.db.edit_session(
                        sid.as_str(),
                        Some(resolved_proj.as_ref().map(|p| &p.id)),
                        Some(resolved_act.as_ref().map(|a| &a.id)),
                        None,
                        None,
                    );
                }
                self.record_context_switch(prev_proj.as_deref(), prev_act.as_deref(), "ipc");
                self.set_status(format!("Switched: {}", self.active_context_label()));
                self.refresh_data();
                IpcResponse {
                    ok: true,
                    message: Some(format!("Switched to {}", self.active_context_label())),
                    live: Some(self.live_status()),
                }
            }
        }
    }

    pub fn active_context_label(&self) -> String {
        match (&self.active_project, &self.active_activity) {
            (Some(p), Some(a)) => match p.space.as_deref().filter(|s| !s.is_empty()) {
                Some(sp) => format!("{} · {} / {}", sp, p.name, a.name),
                None => format!("{} / {}", p.name, a.name),
            },
            (Some(p), None) => match p.space.as_deref().filter(|s| !s.is_empty()) {
                Some(sp) => format!("{} · {}", sp, p.name),
                None => p.name.clone(),
            },
            (None, _) => "Unassigned (tag later)".to_string(),
        }
    }

    fn ensure_active_work_session_with_source(&mut self, source: &str) {
        if self.timer.status() == TimerStatus::Running
            && self.timer.phase == PomodoroPhase::Work
            && self.active_session_id.is_none()
        {
            self.open_work_session_row(source);
        }
    }

    pub fn start_focus_session(&mut self) {
        self.start_focus_session_with_source("tui");
    }

    pub fn start_focus_session_with_source(&mut self, source: &str) {
        self.current_batch_id = Some(uuid::Uuid::new_v4().to_string());
        self.timer.start();
        if self.timer.phase == PomodoroPhase::Work {
            self.open_work_session_row(source);
            self.refresh_data();
        }
    }

    pub fn stop_active_session(&mut self) {
        let phase = self.timer.phase;
        let is_track = self.timer.is_track();
        let spent = self.timer.stop_to_idle();
        self.current_batch_id = None;
        if let Some(sid) = self.active_session_id.take() {
            let status = if spent >= 60 {
                if is_track {
                    SessionStatus::Completed
                } else {
                    SessionStatus::Partial
                }
            } else {
                SessionStatus::Skipped
            };
            let meta = self.take_finish_meta();
            let _ = self.db.finish_session_with_meta(&sid, status, spent, &meta);
            if is_track {
                if spent >= 60 {
                    self.set_status(format!("Saved {}m tracked session", (spent + 30) / 60));
                } else {
                    self.set_status("Stopped tracking (<1m skipped)");
                }
            } else if phase == PomodoroPhase::Work {
                self.set_status(format!(
                    "Stopped ({}m logged as {})",
                    (spent + 30) / 60,
                    status.as_str()
                ));
            }
            self.refresh_data();
        } else {
            self.reset_active_telemetry();
        }
    }

    pub fn on_tick(&mut self) {
        self.tick_count = self.tick_count.wrapping_add(1);
        self.tick_timer();
        self.tick_goals();
        self.poll_update_worker();
        // Pick up `tomatui backup auto` / `tomatui hooks` changes made from the CLI.
        if self.active_tab == ActiveTab::Settings && self.tick_count.is_multiple_of(10) {
            self.refresh_settings_extras();
        }
        if self.status_ticks > 0 {
            self.status_ticks -= 1;
            if self.status_ticks == 0 {
                self.status_message = None;
            }
        }
    }

    fn poll_update_worker(&mut self) {
        let Some(ref rx) = self.update_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(outcome) => {
                self.update_rx = None;
                match outcome {
                    crate::updater::UpdateOutcome::Checked(Ok(info)) => {
                        if info.update_available {
                            self.set_status(format!(
                                "Update v{} available — press Enter or click Updates to install",
                                info.latest
                            ));
                            self.update_status = crate::updater::UpdateStatus::Available {
                                latest: info.latest,
                                url: info.url,
                            };
                        } else {
                            self.set_status(format!(
                                "You're on the latest version (v{})",
                                info.current
                            ));
                            self.update_status = crate::updater::UpdateStatus::UpToDate {
                                version: info.current,
                            };
                        }
                    }
                    crate::updater::UpdateOutcome::Checked(Err(err)) => {
                        self.set_status(format!("Update check failed: {}", err));
                        self.update_status = crate::updater::UpdateStatus::Error(err);
                    }
                    crate::updater::UpdateOutcome::Installed(Ok(res)) => {
                        self.set_status(format!(
                            "Updated v{} → v{} — restart tomatui to use the new version",
                            res.from, res.to
                        ));
                        self.update_status =
                            crate::updater::UpdateStatus::Updated { version: res.to };
                    }
                    crate::updater::UpdateOutcome::Installed(Err(err)) => {
                        self.set_status(format!("Update failed: {}", err));
                        self.update_status = crate::updater::UpdateStatus::Error(err);
                    }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.update_rx = None;
                self.update_status =
                    crate::updater::UpdateStatus::Error("Update worker stopped".to_string());
            }
        }
    }

    /// Triggered only by explicit user action (Enter/Space/click on Settings -> Updates).
    pub fn trigger_update_action(&mut self) {
        use crate::updater::{UpdateOutcome, UpdateStatus};
        if self.update_rx.is_some() {
            return;
        }
        match &self.update_status {
            UpdateStatus::Checking
            | UpdateStatus::Updating { .. }
            | UpdateStatus::Updated { .. } => {}
            UpdateStatus::Available { latest, .. } => {
                let target = latest.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                self.update_rx = Some(rx);
                self.update_status = UpdateStatus::Updating {
                    target: target.clone(),
                };
                self.set_status(format!("Downloading & verifying v{}…", target));
                std::thread::spawn(move || {
                    let res = crate::updater::install_update(&target);
                    let _ = tx.send(UpdateOutcome::Installed(res));
                });
            }
            UpdateStatus::Idle | UpdateStatus::UpToDate { .. } | UpdateStatus::Error(_) => {
                let (tx, rx) = std::sync::mpsc::channel();
                self.update_rx = Some(rx);
                self.update_status = UpdateStatus::Checking;
                self.set_status("Checking GitHub for updates…");
                std::thread::spawn(move || {
                    let res = crate::updater::check_for_update();
                    let _ = tx.send(UpdateOutcome::Checked(res));
                });
            }
        }
    }

    fn tick_timer(&mut self) {
        if let Some(TimerEvent::PhaseCompleted {
            finished_phase,
            next_phase,
            actual_secs,
            batch_finished,
        }) = self.timer.tick(&self.config)
        {
            if let Some(sid) = self.active_session_id.take() {
                let meta = self.take_finish_meta();
                let _ = self.db.finish_session_with_meta(
                    &sid,
                    SessionStatus::Completed,
                    actual_secs,
                    &meta,
                );
            } else {
                let start_meta = SessionStartMeta {
                    source: "tui".to_string(),
                    batch_id: self.current_batch_id.clone(),
                    batch_index: Some(self.timer.current_batch),
                    batch_total: Some(self.timer.plan.batches),
                };
                if let Ok(rec) = self.db.start_session_with_meta(
                    finished_phase,
                    (actual_secs / 60).max(1),
                    self.active_project.as_ref().map(|p| &p.id),
                    self.active_activity.as_ref().map(|a| &a.id),
                    "",
                    &start_meta,
                ) {
                    let meta = self.take_finish_meta();
                    let _ = self.db.finish_session_with_meta(
                        &rec.id,
                        SessionStatus::Completed,
                        actual_secs,
                        &meta,
                    );
                }
            }

            self.notify_phase(finished_phase, next_phase, batch_finished);

            if batch_finished {
                self.current_batch_id = None;
                self.set_status(format!(
                    "Batch complete! ({} × {}m)",
                    self.timer.plan.batches, self.timer.plan.work_mins
                ));
                self.refresh_data();
                if self.exit_on_batch_done {
                    self.should_quit = true;
                }
                return;
            }

            // If next phase auto-started as Work, open a fresh DB session row
            if next_phase == PomodoroPhase::Work && self.timer.status() == TimerStatus::Running {
                self.open_work_session_row("tui");
            }

            self.set_status(format!(
                "{} finished · Next: {}",
                finished_phase.label(),
                next_phase.label()
            ));
            self.refresh_data();
        }
    }

    fn notify_phase(&self, finished: PomodoroPhase, next: PomodoroPhase, batch_finished: bool) {
        if self.config.sound_enabled {
            audio::play_phase_chime(finished);
            let mut out = stdout();
            let _ = out.write_all(b"\x07");
            let _ = out.flush();
        }
        if self.config.desktop_notifications {
            let summary = if batch_finished {
                "tomatui — Batch Complete!".to_string()
            } else {
                format!("tomatui — {} Finished", finished.label())
            };
            let body = if batch_finished {
                format!(
                    "Finished {} × {}m focus sessions.",
                    self.timer.plan.batches, self.timer.plan.work_mins
                )
            } else {
                format!("Next up: {}", next.label())
            };
            std::thread::spawn(move || {
                let _ = notify_rust::Notification::new()
                    .summary(&summary)
                    .body(&body)
                    .appname("tomatui")
                    .show();
            });
        }
    }

    pub fn open_plan_modal(&mut self) {
        self.modal = ModalState::PlanEditor {
            focus: 0,
            work_buf: self.timer.plan.work_mins.to_string(),
            break_buf: self.timer.plan.break_mins.to_string(),
            batches_buf: self.timer.plan.batches.to_string(),
        };
        self.modal_field_selected = true;
    }

    pub fn space_suggestions(&self, query: &str) -> Vec<String> {
        filter_ranked_matches(self.spaces.iter().cloned(), query)
    }

    pub fn project_suggestions(&self, space_query: &str, proj_query: &str) -> Vec<String> {
        let sp_trim = space_query.trim();
        let scoped: Vec<String> = if sp_trim.is_empty() {
            self.projects.iter().map(|p| p.name.clone()).collect()
        } else {
            let in_space: Vec<String> = self
                .projects
                .iter()
                .filter(|p| {
                    p.space
                        .as_deref()
                        .map(|s| s.eq_ignore_ascii_case(sp_trim))
                        .unwrap_or(false)
                })
                .map(|p| p.name.clone())
                .collect();
            if in_space.is_empty() {
                self.projects.iter().map(|p| p.name.clone()).collect()
            } else {
                in_space
            }
        };
        filter_ranked_matches(scoped, proj_query)
    }

    pub fn activity_suggestions(&self, proj_query: &str, act_query: &str) -> Vec<String> {
        let p_trim = proj_query.trim();
        if p_trim.is_empty() {
            return Vec::new();
        }
        let Some(proj) = self
            .projects
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(p_trim) || p.id.as_str() == p_trim)
        else {
            return Vec::new();
        };
        let open_for_proj = self
            .open_activities
            .iter()
            .filter(|(pid, _)| pid == &proj.id)
            .map(|(_, name)| name.clone());
        filter_ranked_matches(open_for_proj, act_query)
    }

    pub fn open_context_picker(&mut self, session_id: Option<SessionId>) {
        self.refresh_data();
        let (space_input, proj_input, act_input, status, notes) = if let Some(ref sid) = session_id
        {
            if let Ok(Some(s)) = self.db.get_session_by_id(sid.as_str()) {
                (
                    s.space.unwrap_or_default(),
                    s.project_name.unwrap_or_default(),
                    s.activity_name.unwrap_or_default(),
                    s.status,
                    s.notes,
                )
            } else {
                (
                    String::new(),
                    String::new(),
                    String::new(),
                    SessionStatus::Completed,
                    String::new(),
                )
            }
        } else {
            (
                self.active_project
                    .as_ref()
                    .and_then(|p| p.space.clone())
                    .unwrap_or_default(),
                self.active_project
                    .as_ref()
                    .map(|p| p.name.clone())
                    .unwrap_or_default(),
                self.active_activity
                    .as_ref()
                    .map(|a| a.name.clone())
                    .unwrap_or_default(),
                SessionStatus::Completed,
                self.active_note.clone(),
            )
        };

        self.modal_field_selected = !space_input.is_empty();
        self.modal = ModalState::ContextPicker {
            session_id,
            focus: 0,
            space_input,
            project_input: proj_input,
            activity_input: act_input,
            status,
            notes_input: notes,
            suggestion_idx: None,
        };
    }

    pub fn on_mouse(&mut self, mouse: MouseEvent) {
        if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        if !matches!(self.modal, ModalState::None) {
            return;
        }
        let col = mouse.column;
        let row = mouse.row;
        let hit = |r: Rect| col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height;

        if hit(self.click_targets.tab_timer) {
            self.switch_tab(ActiveTab::Timer);
        } else if hit(self.click_targets.tab_projects) {
            self.switch_tab(ActiveTab::Projects);
            self.refresh_data();
        } else if hit(self.click_targets.tab_history) {
            self.switch_tab(ActiveTab::History);
            self.refresh_data();
        } else if hit(self.click_targets.tab_stats) {
            self.switch_tab(ActiveTab::Stats);
            self.refresh_data();
        } else if hit(self.click_targets.tab_goals) {
            self.switch_tab(ActiveTab::Goals);
            self.refresh_data();
        } else if hit(self.click_targets.tab_settings) {
            self.switch_tab(ActiveTab::Settings);
        } else {
            self.pending_delete = None;
            match self.active_tab {
                ActiveTab::Timer => {
                    if self.timer.status() == TimerStatus::Idle {
                        if hit(self.click_targets.opening_mode_timer_btn) {
                            self.timer.set_mode(TimerMode::Countdown);
                        } else if hit(self.click_targets.opening_mode_track_btn) {
                            self.timer.set_mode(TimerMode::Track);
                        } else if hit(self.click_targets.opening_project_row) {
                            self.opening_focus = 0;
                            self.open_context_picker(None);
                        } else if hit(self.click_targets.opening_plan_row) {
                            self.opening_focus = 1;
                            if self.timer.is_track() {
                                self.modal_field_selected = false;
                                self.modal = ModalState::NoteEditor {
                                    buf: self.active_note.clone(),
                                };
                            } else {
                                self.open_plan_modal();
                            }
                        } else if hit(self.click_targets.opening_start_btn) {
                            self.opening_focus = 2;
                            self.start_focus_session();
                        }
                    } else if hit(self.click_targets.active_pause_btn) {
                        self.toggle_timer_pause("mouse");
                    } else if hit(self.click_targets.active_stop_btn) {
                        self.stop_active_session();
                    }
                }
                ActiveTab::Projects => {
                    if hit(self.click_targets.projects_space_area) {
                        self.projects_pane_focus = 0;
                        let idx = (row - self.click_targets.projects_space_area.y) as usize;
                        if idx <= self.spaces.len() {
                            self.selected_space_idx = idx;
                            self.selected_project_idx = 0;
                            self.selected_activity_idx = 0;
                            self.refresh_data();
                        }
                    } else if hit(self.click_targets.projects_list_area) {
                        self.projects_pane_focus = 1;
                        let idx = (row - self.click_targets.projects_list_area.y) as usize;
                        if idx < self.filtered_projects.len() {
                            self.selected_project_idx = idx;
                            self.selected_activity_idx = 0;
                            self.refresh_data();
                        }
                    } else if hit(self.click_targets.projects_act_area) {
                        self.projects_pane_focus = 2;
                        let idx = (row - self.click_targets.projects_act_area.y) as usize;
                        if idx < self.project_activities.len() {
                            self.selected_activity_idx = idx;
                        }
                    }
                }
                ActiveTab::History => {
                    if hit(self.click_targets.history_unassigned_btn) {
                        self.history_unassigned_only = !self.history_unassigned_only;
                        if self.history_unassigned_only {
                            self.history_space_idx = 0;
                        }
                        self.selected_session_idx = 0;
                        self.refresh_data();
                    } else if let Some(&(_, idx)) = self
                        .click_targets
                        .history_space_pills
                        .iter()
                        .find(|(r, _)| hit(*r))
                    {
                        self.history_unassigned_only = false;
                        self.history_space_idx = idx;
                        self.selected_session_idx = 0;
                        self.refresh_data();
                    } else if hit(self.click_targets.history_list_area) {
                        let idx = (row - self.click_targets.history_list_area.y) as usize;
                        if idx < self.sessions.len() {
                            self.selected_session_idx = idx;
                        }
                    }
                }
                ActiveTab::Stats
                    if hit(self.click_targets.stats_overview_btn)
                        || hit(self.click_targets.stats_insights_btn) =>
                {
                    let want = if hit(self.click_targets.stats_insights_btn) {
                        StatsView::Insights
                    } else {
                        StatsView::Overview
                    };
                    if self.stats_view != want {
                        self.toggle_stats_view();
                    }
                }
                ActiveTab::Goals => {
                    if hit(self.click_targets.goals_list_area) {
                        // Each goal card is CARD_ROWS tall.
                        let idx = self.click_targets.goals_first_visible
                            + ((row - self.click_targets.goals_list_area.y)
                                / crate::ui::goals_view::CARD_ROWS)
                                as usize;
                        if idx < self.goals.len() {
                            self.selected_goal_idx = idx;
                        }
                    }
                }
                ActiveTab::Stats => {
                    if let Some(&(_, idx)) = self
                        .click_targets
                        .stats_space_pills
                        .iter()
                        .find(|(r, _)| hit(*r))
                    {
                        self.stats_space_idx = idx;
                        self.refresh_data();
                    } else if let Some(&(_, range)) = self
                        .click_targets
                        .stats_range_pills
                        .iter()
                        .find(|(r, _)| hit(*r))
                    {
                        self.stats_range = range;
                        self.refresh_data();
                    }
                }
                ActiveTab::Settings => {
                    if hit(self.click_targets.settings_list_area) {
                        let idx = (row - self.click_targets.settings_list_area.y) as usize;
                        if idx < SETTINGS_ROWS {
                            self.settings_idx = idx;
                            if idx == SETTINGS_UPDATES_ROW {
                                self.trigger_update_action();
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.stop_active_session();
            self.should_quit = true;
            return;
        }

        if matches!(self.modal, ModalState::GoalEditor(_)) {
            self.handle_goal_editor_key(key);
            return;
        }
        if !matches!(self.modal, ModalState::None) {
            self.pending_delete = None;
            self.handle_modal_key(key);
            return;
        }

        // Any key other than 'd' cancels a pending delete confirmation
        if key.code != KeyCode::Char('d') && self.pending_delete.is_some() {
            self.pending_delete = None;
        }

        // Global navigation keys (never conflict with sub-view filters!)
        match key.code {
            KeyCode::Char('q') => {
                if self.timer.status() != TimerStatus::Idle {
                    self.stop_active_session();
                }
                self.should_quit = true;
                return;
            }
            KeyCode::Char('?') => {
                self.modal = ModalState::Help;
                return;
            }
            KeyCode::Char('1') | KeyCode::Char('T') => {
                self.switch_tab(ActiveTab::Timer);
                return;
            }
            KeyCode::Char('2') | KeyCode::Char('P') => {
                self.switch_tab(ActiveTab::Projects);
                self.refresh_data();
                return;
            }
            KeyCode::Char('3') | KeyCode::Char('H') => {
                self.switch_tab(ActiveTab::History);
                self.refresh_data();
                return;
            }
            KeyCode::Char('4') | KeyCode::Char('S') => {
                self.switch_tab(ActiveTab::Stats);
                self.refresh_data();
                return;
            }
            KeyCode::Char('5') | KeyCode::Char('G') => {
                self.switch_tab(ActiveTab::Goals);
                self.refresh_data();
                return;
            }
            KeyCode::Char(',') => {
                self.switch_tab(ActiveTab::Settings);
                return;
            }
            KeyCode::Tab => {
                let next = match self.active_tab {
                    ActiveTab::Timer => ActiveTab::Projects,
                    ActiveTab::Projects => ActiveTab::History,
                    ActiveTab::History => ActiveTab::Stats,
                    ActiveTab::Stats => ActiveTab::Goals,
                    ActiveTab::Goals => ActiveTab::Settings,
                    ActiveTab::Settings => ActiveTab::Timer,
                };
                self.switch_tab(next);
                self.refresh_data();
                return;
            }
            KeyCode::BackTab => {
                let prev = match self.active_tab {
                    ActiveTab::Timer => ActiveTab::Settings,
                    ActiveTab::Projects => ActiveTab::Timer,
                    ActiveTab::History => ActiveTab::Projects,
                    ActiveTab::Stats => ActiveTab::History,
                    ActiveTab::Goals => ActiveTab::Stats,
                    ActiveTab::Settings => ActiveTab::Goals,
                };
                self.switch_tab(prev);
                self.refresh_data();
                return;
            }
            _ => {}
        }

        match self.active_tab {
            ActiveTab::Timer => self.handle_timer_key(key),
            ActiveTab::Projects => self.handle_projects_key(key),
            ActiveTab::History => self.handle_history_key(key),
            ActiveTab::Stats => self.handle_stats_key(key),
            ActiveTab::Goals => self.handle_goals_key(key),
            ActiveTab::Settings => self.handle_settings_key(key),
        }
    }

    fn handle_timer_key(&mut self, key: KeyEvent) {
        if self.timer.status() == TimerStatus::Idle {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.opening_focus = self.opening_focus.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.opening_focus = (self.opening_focus + 1).min(2);
                }
                KeyCode::Char('p') => self.open_context_picker(None),
                KeyCode::Char('m') => {
                    self.timer.toggle_mode();
                }
                KeyCode::Char('t') => {
                    self.timer.set_mode(TimerMode::Countdown);
                    self.open_plan_modal();
                }
                KeyCode::Char('n') => {
                    self.modal_field_selected = false;
                    self.modal = ModalState::NoteEditor {
                        buf: self.active_note.clone(),
                    };
                }
                KeyCode::Char(' ') => self.start_focus_session(),
                KeyCode::Enter => match self.opening_focus {
                    0 => self.open_context_picker(None),
                    1 => {
                        if self.timer.is_track() {
                            self.modal_field_selected = false;
                            self.modal = ModalState::NoteEditor {
                                buf: self.active_note.clone(),
                            };
                        } else {
                            self.open_plan_modal();
                        }
                    }
                    _ => self.start_focus_session(),
                },
                _ => {}
            }
        } else {
            match key.code {
                KeyCode::Char(' ') => {
                    self.toggle_timer_pause("tui");
                }
                KeyCode::Char('s') if !self.timer.is_track() => {
                    let (_, spent, batch_done) = self.timer.skip(&self.config);
                    if let Some(sid) = self.active_session_id.take() {
                        let meta = self.take_finish_meta();
                        let _ = self.db.finish_session_with_meta(
                            &sid,
                            SessionStatus::Skipped,
                            spent,
                            &meta,
                        );
                    }
                    if batch_done {
                        self.current_batch_id = None;
                    } else if self.timer.phase == PomodoroPhase::Work
                        && self.timer.status() == TimerStatus::Running
                    {
                        self.open_work_session_row("tui");
                    }
                    self.set_status("Skipped phase");
                    self.refresh_data();
                }
                KeyCode::Esc => self.stop_active_session(),
                KeyCode::Char('+') | KeyCode::Char('=') if self.timer.adjust_remaining(300) => {
                    self.record_timer_adjustment(300);
                    let (m, s) = self.timer.formatted_time();
                    self.set_status(format!("+5m ({:02}:{:02} left)", m, s));
                }
                KeyCode::Char('-') if self.timer.adjust_remaining(-300) => {
                    self.record_timer_adjustment(-300);
                    let (m, s) = self.timer.formatted_time();
                    self.set_status(format!("-5m ({:02}:{:02} left)", m, s));
                }
                KeyCode::Char('p') => self.open_context_picker(None),
                KeyCode::Char('n') => {
                    self.modal_field_selected = false;
                    self.modal = ModalState::NoteEditor {
                        buf: self.active_note.clone(),
                    };
                }
                _ => {}
            }
        }
    }

    fn handle_projects_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Left | KeyCode::Char('h') => {
                self.projects_pane_focus = self.projects_pane_focus.saturating_sub(1);
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.projects_pane_focus = (self.projects_pane_focus + 1).min(2);
            }
            KeyCode::Up | KeyCode::Char('k') => match self.projects_pane_focus {
                0 => {
                    let total = self.spaces.len() + 1;
                    self.selected_space_idx = (self.selected_space_idx + total - 1) % total;
                    self.selected_project_idx = 0;
                    self.selected_activity_idx = 0;
                    self.refresh_data();
                }
                1 => {
                    if !self.filtered_projects.is_empty() {
                        self.selected_project_idx = if self.selected_project_idx == 0 {
                            self.filtered_projects.len() - 1
                        } else {
                            self.selected_project_idx - 1
                        };
                        self.selected_activity_idx = 0;
                        self.refresh_data();
                    }
                }
                _ => {
                    if !self.project_activities.is_empty() {
                        self.selected_activity_idx = if self.selected_activity_idx == 0 {
                            self.project_activities.len() - 1
                        } else {
                            self.selected_activity_idx - 1
                        };
                    }
                }
            },
            KeyCode::Down | KeyCode::Char('j') => match self.projects_pane_focus {
                0 => {
                    let total = self.spaces.len() + 1;
                    self.selected_space_idx = (self.selected_space_idx + 1) % total;
                    self.selected_project_idx = 0;
                    self.selected_activity_idx = 0;
                    self.refresh_data();
                }
                1 => {
                    if !self.filtered_projects.is_empty() {
                        self.selected_project_idx =
                            (self.selected_project_idx + 1) % self.filtered_projects.len();
                        self.selected_activity_idx = 0;
                        self.refresh_data();
                    }
                }
                _ => {
                    if !self.project_activities.is_empty() {
                        self.selected_activity_idx =
                            (self.selected_activity_idx + 1) % self.project_activities.len();
                    }
                }
            },
            KeyCode::Char('a') => {
                self.modal_field_selected = false;
                match self.projects_pane_focus {
                    0 => {
                        self.modal = ModalState::SpaceEditor {
                            original_name: None,
                            name_buf: String::new(),
                        };
                    }
                    1 => {
                        let default_space = self
                            .selected_projects_space()
                            .unwrap_or_default()
                            .to_string();
                        self.modal = ModalState::ItemEditor {
                            edit_project_id: None,
                            edit_activity_id: None,
                            is_activity: false,
                            name_buf: String::new(),
                            space_buf: default_space,
                            est_buf: "2".to_string(),
                            focus: 0,
                            space_suggestion_idx: None,
                        };
                    }
                    _ => {
                        if !self.filtered_projects.is_empty() {
                            self.modal = ModalState::ItemEditor {
                                edit_project_id: None,
                                edit_activity_id: None,
                                is_activity: true,
                                name_buf: String::new(),
                                space_buf: String::new(),
                                est_buf: "2".to_string(),
                                focus: 0,
                                space_suggestion_idx: None,
                            };
                        }
                    }
                }
            }
            KeyCode::Char('e') => {
                self.modal_field_selected = false;
                match self.projects_pane_focus {
                    0 => {
                        if let Some(sp) = self.selected_projects_space().map(ToString::to_string) {
                            self.modal = ModalState::SpaceEditor {
                                original_name: Some(sp.clone()),
                                name_buf: sp,
                            };
                        }
                    }
                    1 => {
                        if let Some(proj) = self.filtered_projects.get(self.selected_project_idx) {
                            self.modal = ModalState::ItemEditor {
                                edit_project_id: Some(proj.id.clone()),
                                edit_activity_id: None,
                                is_activity: false,
                                name_buf: proj.name.clone(),
                                space_buf: proj.space.clone().unwrap_or_default(),
                                est_buf: "2".to_string(),
                                focus: 0,
                                space_suggestion_idx: None,
                            };
                        }
                    }
                    _ => {
                        if let Some(act) = self.project_activities.get(self.selected_activity_idx) {
                            self.modal = ModalState::ItemEditor {
                                edit_project_id: None,
                                edit_activity_id: Some(act.id.clone()),
                                is_activity: true,
                                name_buf: act.name.clone(),
                                space_buf: String::new(),
                                est_buf: act.estimated_pomodoros.to_string(),
                                focus: 0,
                                space_suggestion_idx: None,
                            };
                        }
                    }
                }
            }
            KeyCode::Char(' ') if self.projects_pane_focus == 2 => {
                if let Some(act) = self.project_activities.get(self.selected_activity_idx) {
                    let id = act.id.clone();
                    let _ = self.db.toggle_activity_completed(id.as_str());
                    self.refresh_data();
                }
            }
            KeyCode::Enter => {
                if self.projects_pane_focus == 0 {
                    self.projects_pane_focus = 1;
                } else if let Some(proj) = self
                    .filtered_projects
                    .get(self.selected_project_idx)
                    .cloned()
                {
                    self.active_project = Some(proj);
                    self.active_activity = if self.projects_pane_focus == 2 {
                        self.project_activities
                            .get(self.selected_activity_idx)
                            .cloned()
                    } else {
                        None
                    };
                    self.active_tab = ActiveTab::Timer;
                    self.opening_focus = 2;
                    self.persist_last_context();
                    self.set_status(format!("Selected: {}", self.active_context_label()));
                }
            }
            KeyCode::Char('d') => match self.projects_pane_focus {
                0 => {
                    if let Some(sp) = self.selected_projects_space().map(ToString::to_string) {
                        let target = PendingDelete::Space(sp.clone());
                        if self.pending_delete.as_ref() == Some(&target) {
                            self.pending_delete = None;
                            let _ = self.db.delete_space(&sp);
                            if let Some(ref mut ap) = self.active_project {
                                if ap
                                    .space
                                    .as_deref()
                                    .is_some_and(|s| s.eq_ignore_ascii_case(&sp))
                                {
                                    ap.space = None;
                                }
                            }
                            self.selected_space_idx = 0;
                            self.set_status(format!("Removed space: {}", sp));
                            self.refresh_data();
                        } else {
                            self.pending_delete = Some(target);
                            self.set_status(format!(
                                "Press 'd' again to remove space '{}' (projects kept)",
                                sp
                            ));
                        }
                    }
                }
                1 => {
                    if let Some(proj) = self.filtered_projects.get(self.selected_project_idx) {
                        let id = proj.id.clone();
                        let name = proj.name.clone();
                        let target = PendingDelete::Project(id.clone());
                        if self.pending_delete.as_ref() == Some(&target) {
                            self.pending_delete = None;
                            let _ = self.db.set_project_archived(id.as_str(), true);
                            if self.active_project.as_ref().is_some_and(|p| p.id == id) {
                                self.active_project = None;
                                self.active_activity = None;
                                self.persist_last_context();
                            }
                            self.set_status(format!("Archived project: {}", name));
                            self.refresh_data();
                        } else {
                            self.pending_delete = Some(target);
                            self.set_status(format!(
                                "Press 'd' again to archive project '{}'",
                                name
                            ));
                        }
                    }
                }
                _ => {
                    if let Some(act) = self.project_activities.get(self.selected_activity_idx) {
                        let id = act.id.clone();
                        let name = act.name.clone();
                        let target = PendingDelete::Activity(id.clone());
                        if self.pending_delete.as_ref() == Some(&target) {
                            self.pending_delete = None;
                            let _ = self.db.delete_activity(id.as_str());
                            if self.active_activity.as_ref().is_some_and(|a| a.id == id) {
                                self.active_activity = None;
                                self.persist_last_context();
                            }
                            self.set_status(format!("Deleted activity: {}", name));
                            self.refresh_data();
                        } else {
                            self.pending_delete = Some(target);
                            self.set_status(format!(
                                "Press 'd' again to delete activity '{}'",
                                name
                            ));
                        }
                    }
                }
            },
            _ => {}
        }
    }

    fn handle_history_key(&mut self, key: KeyEvent) {
        let total_filters = self.spaces.len() + 1;
        match key.code {
            KeyCode::Right | KeyCode::Char('l') if total_filters > 1 => {
                self.history_unassigned_only = false;
                self.history_space_idx = (self.history_space_idx + 1) % total_filters;
                self.selected_session_idx = 0;
                self.refresh_data();
            }
            KeyCode::Left | KeyCode::Char('h') if total_filters > 1 => {
                self.history_unassigned_only = false;
                self.history_space_idx =
                    (self.history_space_idx + total_filters - 1) % total_filters;
                self.selected_session_idx = 0;
                self.refresh_data();
            }
            KeyCode::Up | KeyCode::Char('k') if !self.sessions.is_empty() => {
                self.selected_session_idx = if self.selected_session_idx == 0 {
                    self.sessions.len() - 1
                } else {
                    self.selected_session_idx - 1
                };
            }
            KeyCode::Down | KeyCode::Char('j') if !self.sessions.is_empty() => {
                self.selected_session_idx = (self.selected_session_idx + 1) % self.sessions.len();
            }
            KeyCode::Char('u') => {
                self.history_unassigned_only = !self.history_unassigned_only;
                if self.history_unassigned_only {
                    self.history_space_idx = 0;
                }
                self.selected_session_idx = 0;
                self.refresh_data();
            }
            KeyCode::Char('a') => {
                self.refresh_data();
                let default_space = self
                    .active_history_space()
                    .map(ToString::to_string)
                    .or_else(|| self.active_project.as_ref().and_then(|p| p.space.clone()))
                    .unwrap_or_default();
                let default_proj = if self.active_history_space().is_some() {
                    String::new()
                } else {
                    self.active_project
                        .as_ref()
                        .map(|p| p.name.clone())
                        .unwrap_or_default()
                };
                self.modal_field_selected = !default_space.is_empty();
                self.modal = ModalState::LogSession {
                    focus: 0,
                    space_input: default_space,
                    project_input: default_proj,
                    activity_input: String::new(),
                    duration_buf: self.config.work_duration_mins.to_string(),
                    when_buf: "now".to_string(),
                    notes_input: String::new(),
                    suggestion_idx: None,
                };
            }
            KeyCode::Char('e') | KeyCode::Enter => {
                if let Some(sess) = self.sessions.get(self.selected_session_idx) {
                    let sid = sess.id.clone();
                    self.open_context_picker(Some(sid));
                }
            }
            KeyCode::Char('d') => {
                if let Some(sess) = self.sessions.get(self.selected_session_idx) {
                    let sid = sess.id.clone();
                    let short = sess.short_id().to_string();
                    let target = PendingDelete::Session(sid.clone());
                    if self.pending_delete.as_ref() == Some(&target) {
                        self.pending_delete = None;
                        let _ = self.db.delete_session(sid.as_str());
                        self.set_status(format!("Deleted session {}", short));
                        self.refresh_data();
                    } else {
                        self.pending_delete = Some(target);
                        self.set_status(format!("Press 'd' again to delete session {}", short));
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_stats_key(&mut self, key: KeyEvent) {
        let total_filters = self.spaces.len() + 1; // 0 = All, 1..=N = spaces
        match key.code {
            KeyCode::Right | KeyCode::Char('l') if total_filters > 1 => {
                self.stats_space_idx = (self.stats_space_idx + 1) % total_filters;
                self.refresh_data();
            }
            KeyCode::Left | KeyCode::Char('h') if total_filters > 1 => {
                self.stats_space_idx = (self.stats_space_idx + total_filters - 1) % total_filters;
                self.refresh_data();
            }
            KeyCode::Char('r') => {
                self.stats_range = self.stats_range.next();
                self.refresh_data();
            }
            KeyCode::Char('R') => {
                self.stats_range = self.stats_range.prev();
                self.refresh_data();
            }
            KeyCode::Char('i') => self.toggle_stats_view(),
            KeyCode::Down | KeyCode::Char('j') if self.stats_view == StatsView::Insights => {
                self.insights_scroll = self.insights_scroll.saturating_add(1).min(40);
            }
            KeyCode::Up | KeyCode::Char('k') if self.stats_view == StatsView::Insights => {
                self.insights_scroll = self.insights_scroll.saturating_sub(1);
            }
            _ => {}
        }
    }

    fn switch_tab(&mut self, next: ActiveTab) {
        self.pending_delete = None;
        if self.active_tab != next {
            self.previous_tab = self.active_tab;
            self.active_tab = next;
        }
    }

    /// Reloads settings that live outside `Config` (backups, hooks).
    pub fn refresh_settings_extras(&mut self) {
        self.backup_settings = self.db.load_backup_settings();
        let hooks = self.db.load_hooks();
        self.hooks_summary = (hooks.iter().filter(|h| h.enabled).count(), hooks.len());
    }

    fn handle_settings_key(&mut self, key: KeyEvent) {
        const TOTAL_ITEMS: usize = SETTINGS_ROWS;
        match key.code {
            KeyCode::Esc => {
                let target = if self.previous_tab == ActiveTab::Settings {
                    ActiveTab::Timer
                } else {
                    self.previous_tab
                };
                self.active_tab = target;
                self.refresh_data();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.settings_idx = if self.settings_idx == 0 {
                    TOTAL_ITEMS - 1
                } else {
                    self.settings_idx - 1
                };
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.settings_idx = (self.settings_idx + 1) % TOTAL_ITEMS;
            }
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Char('-') => {
                self.adjust_setting(-1);
            }
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Char('+') | KeyCode::Char('=') => {
                self.adjust_setting(1);
            }
            KeyCode::Char('e') if self.settings_idx == 10 => {
                self.modal_field_selected = false;
                self.modal = ModalState::DbPathEditor {
                    buf: Database::display_short_path(self.db.path()),
                };
            }
            KeyCode::Char('e') if self.settings_idx == 11 => {
                self.modal_field_selected = true;
                self.modal = ModalState::CalendarPortEditor {
                    buf: self.config.calendar_feed_port.to_string(),
                };
            }
            KeyCode::Char(' ') | KeyCode::Enter => {
                if self.settings_idx == 10 {
                    self.modal_field_selected = false;
                    self.modal = ModalState::DbPathEditor {
                        buf: Database::display_short_path(self.db.path()),
                    };
                } else if self.settings_idx == SETTINGS_UPDATES_ROW {
                    self.trigger_update_action();
                } else {
                    self.adjust_setting(1);
                }
            }
            _ => {}
        }
    }

    fn adjust_setting(&mut self, delta: i32) {
        match self.settings_idx {
            0 => {
                self.config.work_duration_mins =
                    (self.config.work_duration_mins as i32 + delta).clamp(1, 120) as u32;
                if self.timer.status() == TimerStatus::Idle {
                    let plan = SessionPlan::new(
                        self.config.work_duration_mins,
                        self.timer.plan.break_mins,
                        self.timer.plan.batches,
                    );
                    self.timer.set_plan(plan);
                }
            }
            1 => {
                self.config.short_break_mins =
                    (self.config.short_break_mins as i32 + delta).clamp(1, 60) as u32;
                if self.timer.status() == TimerStatus::Idle {
                    let plan = SessionPlan::new(
                        self.timer.plan.work_mins,
                        self.config.short_break_mins,
                        self.timer.plan.batches,
                    );
                    self.timer.set_plan(plan);
                }
            }
            2 => {
                self.config.long_break_mins =
                    (self.config.long_break_mins as i32 + delta).clamp(1, 90) as u32;
            }
            3 => {
                self.config.long_break_interval =
                    (self.config.long_break_interval as i32 + delta).clamp(1, 24) as u32;
            }
            4 => self.config.auto_start_breaks = !self.config.auto_start_breaks,
            5 => self.config.auto_start_work = !self.config.auto_start_work,
            6 => self.config.sound_enabled = !self.config.sound_enabled,
            7 => self.config.desktop_notifications = !self.config.desktop_notifications,
            8 => self.config.transparent_background = !self.config.transparent_background,
            9 => {
                self.config.theme = if delta >= 0 {
                    self.config.theme.next()
                } else {
                    self.config.theme.prev()
                };
            }
            11 => {
                self.config.calendar_feed_enabled = !self.config.calendar_feed_enabled;
                if self.config.calendar_feed_enabled {
                    self.set_status(format!(
                        "Calendar feed: http://127.0.0.1:{}/tomatui.ics",
                        self.config.calendar_feed_port
                    ));
                } else {
                    self.set_status("Local calendar feed stopped");
                }
            }
            12 => {
                self.backup_settings.enabled = !self.backup_settings.enabled;
                let _ = self.db.save_backup_settings(&self.backup_settings);
                self.set_status(if self.backup_settings.enabled {
                    "Daily backups on (taken when tomatui launches)"
                } else {
                    "Daily backups off"
                });
                return;
            }
            13 => {
                self.backup_settings.keep = (self.backup_settings.keep as i32 + delta)
                    .clamp(1, BackupSettings::MAX_KEEP as i32)
                    as u32;
                let _ = self.db.save_backup_settings(&self.backup_settings);
                return;
            }
            14 => {
                self.set_status("Manage hooks from the CLI: tomatui hooks list | add | test");
                return;
            }
            15 => {
                self.config.week_start =
                    (self.config.week_start as i32 + delta).rem_euclid(7) as u8;
                let _ = self.db.save_config(&self.config);
                self.reload_goals();
                return;
            }
            _ => {}
        }
        let _ = self.db.save_config(&self.config);
    }

    fn handle_modal_key(&mut self, key: KeyEvent) {
        let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let is_ctrl_u = is_ctrl && matches!(key.code, KeyCode::Char('u') | KeyCode::Char('U'));
        let mut modal = std::mem::replace(&mut self.modal, ModalState::None);
        match &mut modal {
            ModalState::None => {}
            // Handled in `handle_goal_editor_key` before we get here.
            ModalState::GoalEditor(_) => self.modal = modal,
            ModalState::Help => {
                if matches!(
                    key.code,
                    KeyCode::Esc | KeyCode::Char('?') | KeyCode::Enter | KeyCode::Char('q')
                ) {
                    return;
                }
                self.modal = modal;
            }
            ModalState::PlanEditor {
                focus,
                work_buf,
                break_buf,
                batches_buf,
            } => {
                if is_ctrl_u {
                    let target = match *focus {
                        0 => work_buf,
                        1 => break_buf,
                        _ => batches_buf,
                    };
                    target.clear();
                    self.modal_field_selected = false;
                    self.modal = modal;
                } else {
                    match key.code {
                        KeyCode::Esc => (),
                        KeyCode::Tab | KeyCode::Right => {
                            *focus = (*focus + 1) % 3;
                            self.modal_field_selected = match *focus {
                                0 => !work_buf.is_empty(),
                                1 => !break_buf.is_empty(),
                                _ => !batches_buf.is_empty(),
                            };
                            self.modal = modal;
                        }
                        KeyCode::BackTab | KeyCode::Left => {
                            *focus = (*focus + 2) % 3;
                            self.modal_field_selected = match *focus {
                                0 => !work_buf.is_empty(),
                                1 => !break_buf.is_empty(),
                                _ => !batches_buf.is_empty(),
                            };
                            self.modal = modal;
                        }
                        KeyCode::Char('a') if !is_ctrl => {
                            // Quick preset 1: 25m x 1
                            self.timer.set_plan(SessionPlan::new(25, 5, 1));
                            self.opening_focus = 2;
                            self.set_status("Plan: 25m × 1");
                        }
                        KeyCode::Char('b') if !is_ctrl => {
                            // Quick preset 2: 25m x 2
                            self.timer.set_plan(SessionPlan::new(25, 5, 2));
                            self.opening_focus = 2;
                            self.set_status("Plan: 25m × 2 (5m break)");
                        }
                        KeyCode::Char('c') if !is_ctrl => {
                            // Quick preset 3: 50m x 2
                            self.timer.set_plan(SessionPlan::new(50, 10, 2));
                            self.opening_focus = 2;
                            self.set_status("Plan: 50m × 2 (10m break)");
                        }
                        KeyCode::Backspace => {
                            let target = match *focus {
                                0 => work_buf,
                                1 => break_buf,
                                _ => batches_buf,
                            };
                            if self.modal_field_selected {
                                target.clear();
                                self.modal_field_selected = false;
                            } else {
                                target.pop();
                            }
                            self.modal = modal;
                        }
                        KeyCode::Char(ch) if !is_ctrl && ch.is_ascii_digit() => {
                            let target = match *focus {
                                0 => work_buf,
                                1 => break_buf,
                                _ => batches_buf,
                            };
                            if self.modal_field_selected {
                                target.clear();
                                self.modal_field_selected = false;
                            }
                            if target.len() < 3 {
                                target.push(ch);
                            }
                            self.modal = modal;
                        }
                        KeyCode::Enter => {
                            let w = work_buf
                                .parse::<u32>()
                                .unwrap_or(self.config.work_duration_mins);
                            let b = break_buf
                                .parse::<u32>()
                                .unwrap_or(self.config.short_break_mins);
                            let n = batches_buf.parse::<u32>().unwrap_or(1);
                            let plan = SessionPlan::new(w, b, n);
                            self.timer.set_plan(plan);
                            self.opening_focus = 2;
                            self.set_status(format!("Plan set: {}", plan.label()));
                        }
                        _ => self.modal = modal,
                    }
                }
            }
            ModalState::NoteEditor { buf } => {
                if is_ctrl_u {
                    buf.clear();
                    self.modal = modal;
                } else {
                    match key.code {
                        KeyCode::Esc => (),
                        KeyCode::Backspace => {
                            buf.pop();
                            self.modal = modal;
                        }
                        KeyCode::Char(ch) if !is_ctrl => {
                            buf.push(ch);
                            self.modal = modal;
                        }
                        KeyCode::Enter => {
                            let note = buf.trim().to_string();
                            self.active_note = note.clone();
                            if let Some(ref sid) = self.active_session_id {
                                let _ = self.db.edit_session(
                                    sid.as_str(),
                                    None,
                                    None,
                                    None,
                                    Some(&note),
                                );
                                let _ = self.db.record_event(
                                    Some(sid),
                                    "note_updated",
                                    None,
                                    Some(serde_json::json!({ "len": note.chars().count() })),
                                );
                                self.refresh_data();
                            }
                            self.set_status("Note updated");
                        }
                        _ => self.modal = modal,
                    }
                }
            }
            ModalState::DbPathEditor { buf } => {
                if is_ctrl_u {
                    buf.clear();
                    self.modal = modal;
                } else {
                    match key.code {
                        KeyCode::Esc => (),
                        KeyCode::Backspace => {
                            buf.pop();
                            self.modal = modal;
                        }
                        KeyCode::Char(ch) if !is_ctrl => {
                            buf.push(ch);
                            self.modal = modal;
                        }
                        KeyCode::Enter => match self.db.relocate(buf) {
                            Ok(new_db) => {
                                let display = Database::display_short_path(new_db.path());
                                self.db = new_db;
                                let _ = self.db.save_config(&self.config);
                                self.refresh_data();
                                self.set_status(format!("Data moved to {}", display));
                            }
                            Err(err) => {
                                self.set_status(format!("Could not change path: {}", err));
                            }
                        },
                        _ => self.modal = modal,
                    }
                }
            }
            ModalState::CalendarPortEditor { buf } => {
                if is_ctrl_u {
                    buf.clear();
                    self.modal_field_selected = false;
                    self.modal = modal;
                } else {
                    match key.code {
                        KeyCode::Esc => (),
                        KeyCode::Left | KeyCode::Right => {
                            self.modal_field_selected = false;
                            self.modal = modal;
                        }
                        KeyCode::Backspace => {
                            if self.modal_field_selected {
                                buf.clear();
                                self.modal_field_selected = false;
                            } else {
                                buf.pop();
                            }
                            self.modal = modal;
                        }
                        KeyCode::Char(ch) if !is_ctrl && ch.is_ascii_digit() => {
                            if self.modal_field_selected {
                                buf.clear();
                                self.modal_field_selected = false;
                            }
                            if buf.len() < 5 {
                                buf.push(ch);
                            }
                            self.modal = modal;
                        }
                        KeyCode::Enter => {
                            let trimmed = buf.trim();
                            let next_port = if trimmed.is_empty() {
                                Some(crate::ics_server::DEFAULT_CALENDAR_PORT)
                            } else {
                                trimmed.parse::<u16>().ok().filter(|&p| p >= 1024)
                            };
                            if let Some(port) = next_port {
                                self.config.calendar_feed_port = port;
                                let _ = self.db.save_config(&self.config);
                                self.set_status(format!(
                                    "Calendar feed port set to {} (http://127.0.0.1:{}/tomatui.ics)",
                                    port, port
                                ));
                            } else {
                                self.set_status("Port must be between 1024 and 65535");
                            }
                        }
                        _ => self.modal = modal,
                    }
                }
            }
            ModalState::LogSession {
                focus,
                space_input,
                project_input,
                activity_input,
                duration_buf,
                when_buf,
                notes_input,
                suggestion_idx,
            } => {
                let accept_selected = |app: &App,
                                       focus_val: usize,
                                       s_idx: &mut Option<usize>,
                                       sp_in: &mut String,
                                       pr_in: &mut String,
                                       ac_in: &mut String| {
                    let Some(idx) = s_idx.take() else {
                        return;
                    };
                    match focus_val {
                        0 => {
                            let m = app.space_suggestions(sp_in);
                            if let Some(chosen) = m.get(idx) {
                                *sp_in = chosen.clone();
                            }
                        }
                        1 => {
                            let m = app.project_suggestions(sp_in, pr_in);
                            if let Some(chosen) = m.get(idx) {
                                *pr_in = chosen.clone();
                                if sp_in.trim().is_empty() {
                                    if let Some(p) = app
                                        .projects
                                        .iter()
                                        .find(|p| p.name.eq_ignore_ascii_case(chosen))
                                    {
                                        if let Some(ref psp) = p.space {
                                            *sp_in = psp.clone();
                                        }
                                    }
                                }
                            }
                        }
                        2 => {
                            let m = app.activity_suggestions(pr_in, ac_in);
                            if let Some(chosen) = m.get(idx) {
                                *ac_in = chosen.clone();
                            }
                        }
                        _ => {}
                    }
                };

                if is_ctrl_u {
                    match *focus {
                        0 => {
                            space_input.clear();
                            *suggestion_idx = None;
                        }
                        1 => {
                            project_input.clear();
                            *suggestion_idx = None;
                        }
                        2 => {
                            activity_input.clear();
                            *suggestion_idx = None;
                        }
                        3 => duration_buf.clear(),
                        4 => when_buf.clear(),
                        5 => notes_input.clear(),
                        _ => {}
                    }
                    self.modal_field_selected = false;
                    self.modal = modal;
                } else {
                    match key.code {
                        KeyCode::Esc => (),
                        KeyCode::Tab => {
                            accept_selected(
                                self,
                                *focus,
                                suggestion_idx,
                                space_input,
                                project_input,
                                activity_input,
                            );
                            *focus = (*focus + 1) % 6;
                            self.modal_field_selected = match *focus {
                                0 => !space_input.is_empty(),
                                1 => !project_input.is_empty(),
                                2 => !activity_input.is_empty(),
                                3 => !duration_buf.is_empty(),
                                4 => !when_buf.is_empty(),
                                _ => false,
                            };
                            self.modal = modal;
                        }
                        KeyCode::BackTab => {
                            accept_selected(
                                self,
                                *focus,
                                suggestion_idx,
                                space_input,
                                project_input,
                                activity_input,
                            );
                            *focus = (*focus + 5) % 6;
                            self.modal_field_selected = match *focus {
                                0 => !space_input.is_empty(),
                                1 => !project_input.is_empty(),
                                2 => !activity_input.is_empty(),
                                3 => !duration_buf.is_empty(),
                                4 => !when_buf.is_empty(),
                                _ => false,
                            };
                            self.modal = modal;
                        }
                        KeyCode::Down if *focus <= 2 => {
                            self.modal_field_selected = false;
                            let len = match *focus {
                                0 => self.space_suggestions(space_input).len(),
                                1 => self.project_suggestions(space_input, project_input).len(),
                                2 => self
                                    .activity_suggestions(project_input, activity_input)
                                    .len(),
                                _ => 0,
                            };
                            if len > 0 {
                                *suggestion_idx = Some(match *suggestion_idx {
                                    None => 0,
                                    Some(i) => (i + 1) % len,
                                });
                            }
                            self.modal = modal;
                        }
                        KeyCode::Up if *focus <= 2 => {
                            self.modal_field_selected = false;
                            let len = match *focus {
                                0 => self.space_suggestions(space_input).len(),
                                1 => self.project_suggestions(space_input, project_input).len(),
                                2 => self
                                    .activity_suggestions(project_input, activity_input)
                                    .len(),
                                _ => 0,
                            };
                            if len > 0 {
                                *suggestion_idx = Some(match *suggestion_idx {
                                    None => len - 1,
                                    Some(i) => (i + len - 1) % len,
                                });
                            }
                            self.modal = modal;
                        }
                        KeyCode::Right if *focus <= 2 => {
                            accept_selected(
                                self,
                                *focus,
                                suggestion_idx,
                                space_input,
                                project_input,
                                activity_input,
                            );
                            self.modal_field_selected = false;
                            self.modal = modal;
                        }
                        KeyCode::Left if *focus <= 2 || *focus == 4 => {
                            self.modal_field_selected = false;
                            self.modal = modal;
                        }
                        KeyCode::Right if *focus == 4 => {
                            self.modal_field_selected = false;
                            self.modal = modal;
                        }
                        KeyCode::Up | KeyCode::Right if *focus == 3 => {
                            self.modal_field_selected = false;
                            let cur = duration_buf.parse::<u32>().unwrap_or(25);
                            *duration_buf = (cur + 5).min(480).to_string();
                            self.modal = modal;
                        }
                        KeyCode::Down | KeyCode::Left if *focus == 3 => {
                            self.modal_field_selected = false;
                            let cur = duration_buf.parse::<u32>().unwrap_or(25);
                            *duration_buf = cur.saturating_sub(5).max(1).to_string();
                            self.modal = modal;
                        }
                        KeyCode::Backspace => {
                            let clear_all = self.modal_field_selected;
                            self.modal_field_selected = false;
                            match *focus {
                                0 => {
                                    if clear_all {
                                        space_input.clear();
                                    } else {
                                        space_input.pop();
                                    }
                                    *suggestion_idx = None;
                                }
                                1 => {
                                    if clear_all {
                                        project_input.clear();
                                    } else {
                                        project_input.pop();
                                    }
                                    *suggestion_idx = None;
                                }
                                2 => {
                                    if clear_all {
                                        activity_input.clear();
                                    } else {
                                        activity_input.pop();
                                    }
                                    *suggestion_idx = None;
                                }
                                3 => {
                                    if clear_all {
                                        duration_buf.clear();
                                    } else {
                                        duration_buf.pop();
                                    }
                                }
                                4 => {
                                    if clear_all {
                                        when_buf.clear();
                                    } else {
                                        when_buf.pop();
                                    }
                                }
                                5 => {
                                    notes_input.pop();
                                }
                                _ => {}
                            }
                            self.modal = modal;
                        }
                        KeyCode::Char(ch) if !is_ctrl => {
                            match *focus {
                                0 => {
                                    if self.modal_field_selected {
                                        space_input.clear();
                                        self.modal_field_selected = false;
                                    }
                                    space_input.push(ch);
                                    *suggestion_idx = None;
                                }
                                1 => {
                                    if self.modal_field_selected {
                                        project_input.clear();
                                        self.modal_field_selected = false;
                                    }
                                    project_input.push(ch);
                                    *suggestion_idx = None;
                                }
                                2 => {
                                    if self.modal_field_selected {
                                        activity_input.clear();
                                        self.modal_field_selected = false;
                                    }
                                    activity_input.push(ch);
                                    *suggestion_idx = None;
                                }
                                3 if ch.is_ascii_digit() => {
                                    if self.modal_field_selected {
                                        duration_buf.clear();
                                        self.modal_field_selected = false;
                                    }
                                    if duration_buf.len() < 3 {
                                        duration_buf.push(ch);
                                    }
                                }
                                4 => {
                                    if self.modal_field_selected {
                                        when_buf.clear();
                                        self.modal_field_selected = false;
                                    }
                                    when_buf.push(ch);
                                }
                                5 => notes_input.push(ch),
                                _ => {}
                            }
                            self.modal = modal;
                        }
                        KeyCode::Enter => {
                            accept_selected(
                                self,
                                *focus,
                                suggestion_idx,
                                space_input,
                                project_input,
                                activity_input,
                            );
                            let mins = duration_buf
                                .trim()
                                .parse::<u32>()
                                .unwrap_or(self.config.work_duration_mins)
                                .clamp(1, 480);
                            match parse_manual_start_time(when_buf, mins) {
                                Ok(started_at) => {
                                    let s_trim = space_input.trim();
                                    let sp_opt = if s_trim.is_empty() {
                                        None
                                    } else {
                                        Some(s_trim)
                                    };
                                    let p_trim = project_input.trim();
                                    let a_trim = activity_input.trim();
                                    let resolved_proj = if p_trim.is_empty() {
                                        None
                                    } else {
                                        self.db
                                            .get_or_create_project_in_space(p_trim, sp_opt, None)
                                            .ok()
                                    };
                                    let resolved_act = match (&resolved_proj, a_trim.is_empty()) {
                                        (Some(p), false) => {
                                            self.db.get_or_create_activity(&p.id, a_trim, 1).ok()
                                        }
                                        _ => None,
                                    };
                                    if let Ok(rec) = self.db.log_manual_session(
                                        mins,
                                        started_at,
                                        resolved_proj.as_ref().map(|p| &p.id),
                                        resolved_act.as_ref().map(|a| &a.id),
                                        SessionStatus::Completed,
                                        notes_input,
                                    ) {
                                        self.set_status(format!(
                                            "Logged {}m session ({})",
                                            rec.actual_mins(),
                                            rec.short_id()
                                        ));
                                        self.refresh_data();
                                    }
                                }
                                Err(msg) => {
                                    self.set_status(msg);
                                    self.modal = modal;
                                }
                            }
                        }
                        _ => self.modal = modal,
                    }
                }
            }
            ModalState::SpaceEditor {
                original_name,
                name_buf,
            } => {
                if is_ctrl_u {
                    name_buf.clear();
                    self.modal = modal;
                } else {
                    match key.code {
                        KeyCode::Esc => (),
                        KeyCode::Backspace => {
                            name_buf.pop();
                            self.modal = modal;
                        }
                        KeyCode::Char(ch) if !is_ctrl => {
                            name_buf.push(ch);
                            self.modal = modal;
                        }
                        KeyCode::Enter => {
                            let name = name_buf.trim().to_string();
                            if !name.is_empty() {
                                let stored_opt = if let Some(ref orig) = original_name {
                                    match self.db.rename_space(orig, &name) {
                                        Ok(stored) => {
                                            if let Some(ref mut ap) = self.active_project {
                                                if ap
                                                    .space
                                                    .as_deref()
                                                    .map(|s| s.eq_ignore_ascii_case(orig))
                                                    .unwrap_or(false)
                                                {
                                                    ap.space = Some(stored.clone());
                                                }
                                            }
                                            self.set_status(format!("Renamed space → {}", stored));
                                            Some(stored)
                                        }
                                        Err(e) => {
                                            self.set_status(format!(
                                                "Could not rename space: {}",
                                                e
                                            ));
                                            None
                                        }
                                    }
                                } else {
                                    match self.db.add_space(&name) {
                                        Ok(stored) => {
                                            self.set_status(format!("Added space: {}", stored));
                                            Some(stored)
                                        }
                                        Err(e) => {
                                            self.set_status(format!("Could not add space: {}", e));
                                            None
                                        }
                                    }
                                };
                                if let Some(stored) = stored_opt {
                                    self.refresh_data();
                                    if let Some(idx) = self
                                        .spaces
                                        .iter()
                                        .position(|s| s.eq_ignore_ascii_case(&stored))
                                    {
                                        self.selected_space_idx = idx + 1;
                                        self.selected_project_idx = 0;
                                        self.selected_activity_idx = 0;
                                        self.refresh_data();
                                    }
                                }
                            }
                        }
                        _ => self.modal = modal,
                    }
                }
            }
            ModalState::ItemEditor {
                edit_project_id,
                edit_activity_id,
                is_activity,
                name_buf,
                space_buf,
                est_buf,
                focus,
                space_suggestion_idx,
            } => {
                if is_ctrl_u {
                    if *focus == 0 {
                        name_buf.clear();
                    } else if *is_activity {
                        est_buf.clear();
                    } else {
                        space_buf.clear();
                        *space_suggestion_idx = None;
                    }
                    self.modal_field_selected = false;
                    self.modal = modal;
                } else {
                    match key.code {
                        KeyCode::Esc => (),
                        KeyCode::Tab | KeyCode::BackTab => {
                            if !*is_activity && *focus == 1 {
                                if let Some(idx) = space_suggestion_idx.take() {
                                    let matches = self.space_suggestions(space_buf);
                                    if let Some(chosen) = matches.get(idx) {
                                        *space_buf = chosen.clone();
                                    }
                                }
                            }
                            *focus = 1 - *focus;
                            *space_suggestion_idx = None;
                            self.modal_field_selected = if *focus == 1 {
                                if *is_activity {
                                    !est_buf.is_empty()
                                } else {
                                    !space_buf.is_empty()
                                }
                            } else {
                                false
                            };
                            self.modal = modal;
                        }
                        KeyCode::Down if !*is_activity && *focus == 1 => {
                            self.modal_field_selected = false;
                            let matches = self.space_suggestions(space_buf);
                            if !matches.is_empty() {
                                *space_suggestion_idx = Some(match *space_suggestion_idx {
                                    None => 0,
                                    Some(i) => (i + 1) % matches.len(),
                                });
                            }
                            self.modal = modal;
                        }
                        KeyCode::Up if !*is_activity && *focus == 1 => {
                            self.modal_field_selected = false;
                            let matches = self.space_suggestions(space_buf);
                            if !matches.is_empty() {
                                *space_suggestion_idx = Some(match *space_suggestion_idx {
                                    None => matches.len() - 1,
                                    Some(i) => (i + matches.len() - 1) % matches.len(),
                                });
                            }
                            self.modal = modal;
                        }
                        KeyCode::Right if !*is_activity && *focus == 1 => {
                            if let Some(idx) = space_suggestion_idx.take() {
                                let matches = self.space_suggestions(space_buf);
                                if let Some(chosen) = matches.get(idx) {
                                    *space_buf = chosen.clone();
                                }
                            }
                            self.modal_field_selected = false;
                            self.modal = modal;
                        }
                        KeyCode::Left if !*is_activity && *focus == 1 => {
                            self.modal_field_selected = false;
                            self.modal = modal;
                        }
                        KeyCode::Up | KeyCode::Right if *is_activity && *focus == 1 => {
                            self.modal_field_selected = false;
                            let cur = est_buf.parse::<u32>().unwrap_or(1);
                            *est_buf = (cur + 1).min(50).to_string();
                            self.modal = modal;
                        }
                        KeyCode::Down | KeyCode::Left if *is_activity && *focus == 1 => {
                            self.modal_field_selected = false;
                            let cur = est_buf.parse::<u32>().unwrap_or(1);
                            *est_buf = cur.saturating_sub(1).max(1).to_string();
                            self.modal = modal;
                        }
                        KeyCode::Backspace => {
                            let clear_all = self.modal_field_selected;
                            self.modal_field_selected = false;
                            if *focus == 0 {
                                name_buf.pop();
                            } else if *is_activity {
                                if clear_all {
                                    est_buf.clear();
                                } else {
                                    est_buf.pop();
                                }
                            } else {
                                if clear_all {
                                    space_buf.clear();
                                } else {
                                    space_buf.pop();
                                }
                                *space_suggestion_idx = None;
                            }
                            self.modal = modal;
                        }
                        KeyCode::Char(ch) if !is_ctrl => {
                            if *focus == 0 {
                                name_buf.push(ch);
                            } else if *is_activity {
                                if ch.is_ascii_digit() {
                                    if self.modal_field_selected {
                                        est_buf.clear();
                                        self.modal_field_selected = false;
                                    }
                                    if est_buf.len() < 2 {
                                        est_buf.push(ch);
                                    }
                                }
                            } else {
                                if self.modal_field_selected {
                                    space_buf.clear();
                                    self.modal_field_selected = false;
                                }
                                space_buf.push(ch);
                                *space_suggestion_idx = None;
                            }
                            self.modal = modal;
                        }
                        KeyCode::Enter => {
                            if !*is_activity && *focus == 1 {
                                if let Some(idx) = space_suggestion_idx.take() {
                                    let matches = self.space_suggestions(space_buf);
                                    if let Some(chosen) = matches.get(idx) {
                                        *space_buf = chosen.clone();
                                    }
                                }
                            }
                            let name = name_buf.trim().to_string();
                            if !name.is_empty() {
                                if *is_activity {
                                    let est = est_buf.parse::<u32>().unwrap_or(1).max(1);
                                    if let Some(ref aid) = edit_activity_id {
                                        match self.db.update_activity(aid, &name, est) {
                                            Ok(Some(updated)) => {
                                                if let Some(ref mut aa) = self.active_activity {
                                                    if aa.id == updated.id {
                                                        *aa = updated.clone();
                                                    }
                                                }
                                                self.set_status(format!(
                                                    "Updated activity: {}",
                                                    name
                                                ));
                                            }
                                            Ok(None) => {}
                                            Err(e) => {
                                                self.set_status(format!(
                                                    "Could not update activity: {}",
                                                    e
                                                ));
                                            }
                                        }
                                    } else if let Some(proj) =
                                        self.filtered_projects.get(self.selected_project_idx)
                                    {
                                        let _ =
                                            self.db.get_or_create_activity(&proj.id, &name, est);
                                        self.set_status(format!("Added activity: {}", name));
                                    }
                                } else {
                                    let sp = space_buf.trim();
                                    let sp_opt = if sp.is_empty() { None } else { Some(sp) };
                                    if let Some(ref pid) = edit_project_id {
                                        match self.db.update_project(pid, &name, sp_opt) {
                                            Ok(Some(updated)) => {
                                                if let Some(ref mut ap) = self.active_project {
                                                    if ap.id == updated.id {
                                                        *ap = updated.clone();
                                                    }
                                                }
                                                self.set_status(format!(
                                                    "Updated project: {}",
                                                    name
                                                ));
                                            }
                                            Ok(None) => {}
                                            Err(e) => {
                                                self.set_status(format!(
                                                    "Could not update project: {}",
                                                    e
                                                ));
                                            }
                                        }
                                    } else {
                                        let _ = self
                                            .db
                                            .get_or_create_project_in_space(&name, sp_opt, None);
                                        if let Some(s) = sp_opt {
                                            self.set_status(format!(
                                                "Added project: {} ({})",
                                                name, s
                                            ));
                                        } else {
                                            self.set_status(format!("Added project: {}", name));
                                        }
                                    }
                                }
                                self.refresh_data();
                            }
                        }
                        _ => self.modal = modal,
                    }
                }
            }
            ModalState::ContextPicker {
                session_id,
                focus,
                space_input,
                project_input,
                activity_input,
                status,
                notes_input,
                suggestion_idx,
            } => {
                let is_history = session_id.is_some();
                let max_focus = if is_history { 5 } else { 3 };
                let accept_selected = |app: &App,
                                       focus_val: usize,
                                       s_idx: &mut Option<usize>,
                                       sp_in: &mut String,
                                       pr_in: &mut String,
                                       ac_in: &mut String| {
                    let Some(idx) = s_idx.take() else {
                        return;
                    };
                    match focus_val {
                        0 => {
                            let m = app.space_suggestions(sp_in);
                            if let Some(chosen) = m.get(idx) {
                                *sp_in = chosen.clone();
                            }
                        }
                        1 => {
                            let m = app.project_suggestions(sp_in, pr_in);
                            if let Some(chosen) = m.get(idx) {
                                *pr_in = chosen.clone();
                                if sp_in.trim().is_empty() {
                                    if let Some(p) = app
                                        .projects
                                        .iter()
                                        .find(|p| p.name.eq_ignore_ascii_case(chosen))
                                    {
                                        if let Some(ref psp) = p.space {
                                            *sp_in = psp.clone();
                                        }
                                    }
                                }
                            }
                        }
                        2 => {
                            let m = app.activity_suggestions(pr_in, ac_in);
                            if let Some(chosen) = m.get(idx) {
                                *ac_in = chosen.clone();
                            }
                        }
                        _ => {}
                    }
                };

                if is_ctrl_u {
                    match *focus {
                        0 => {
                            space_input.clear();
                            *suggestion_idx = None;
                        }
                        1 => {
                            project_input.clear();
                            *suggestion_idx = None;
                        }
                        2 => {
                            activity_input.clear();
                            *suggestion_idx = None;
                        }
                        4 => notes_input.clear(),
                        _ => {}
                    }
                    self.modal_field_selected = false;
                    self.modal = modal;
                } else {
                    match key.code {
                        KeyCode::Esc => (),
                        KeyCode::Tab => {
                            accept_selected(
                                self,
                                *focus,
                                suggestion_idx,
                                space_input,
                                project_input,
                                activity_input,
                            );
                            *focus = (*focus + 1) % max_focus;
                            self.modal_field_selected = match *focus {
                                0 => !space_input.is_empty(),
                                1 => !project_input.is_empty(),
                                2 => !activity_input.is_empty(),
                                _ => false,
                            };
                            self.modal = modal;
                        }
                        KeyCode::BackTab => {
                            accept_selected(
                                self,
                                *focus,
                                suggestion_idx,
                                space_input,
                                project_input,
                                activity_input,
                            );
                            *focus = (*focus + max_focus - 1) % max_focus;
                            self.modal_field_selected = match *focus {
                                0 => !space_input.is_empty(),
                                1 => !project_input.is_empty(),
                                2 => !activity_input.is_empty(),
                                _ => false,
                            };
                            self.modal = modal;
                        }
                        KeyCode::Down if *focus <= 2 => {
                            self.modal_field_selected = false;
                            let len = match *focus {
                                0 => self.space_suggestions(space_input).len(),
                                1 => self.project_suggestions(space_input, project_input).len(),
                                2 => self
                                    .activity_suggestions(project_input, activity_input)
                                    .len(),
                                _ => 0,
                            };
                            if len > 0 {
                                *suggestion_idx = Some(match *suggestion_idx {
                                    None => 0,
                                    Some(i) => (i + 1) % len,
                                });
                            }
                            self.modal = modal;
                        }
                        KeyCode::Up if *focus <= 2 => {
                            self.modal_field_selected = false;
                            let len = match *focus {
                                0 => self.space_suggestions(space_input).len(),
                                1 => self.project_suggestions(space_input, project_input).len(),
                                2 => self
                                    .activity_suggestions(project_input, activity_input)
                                    .len(),
                                _ => 0,
                            };
                            if len > 0 {
                                *suggestion_idx = Some(match *suggestion_idx {
                                    None => len - 1,
                                    Some(i) => (i + len - 1) % len,
                                });
                            }
                            self.modal = modal;
                        }
                        KeyCode::Right if *focus <= 2 => {
                            accept_selected(
                                self,
                                *focus,
                                suggestion_idx,
                                space_input,
                                project_input,
                                activity_input,
                            );
                            self.modal_field_selected = false;
                            self.modal = modal;
                        }
                        KeyCode::Left if *focus <= 2 => {
                            self.modal_field_selected = false;
                            self.modal = modal;
                        }
                        KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') if *focus == 3 => {
                            *status = status.next_editable();
                            self.modal = modal;
                        }
                        KeyCode::Backspace => {
                            let clear_all = self.modal_field_selected;
                            self.modal_field_selected = false;
                            match *focus {
                                0 => {
                                    if clear_all {
                                        space_input.clear();
                                    } else {
                                        space_input.pop();
                                    }
                                    *suggestion_idx = None;
                                }
                                1 => {
                                    if clear_all {
                                        project_input.clear();
                                    } else {
                                        project_input.pop();
                                    }
                                    *suggestion_idx = None;
                                }
                                2 => {
                                    if clear_all {
                                        activity_input.clear();
                                    } else {
                                        activity_input.pop();
                                    }
                                    *suggestion_idx = None;
                                }
                                4 => {
                                    notes_input.pop();
                                }
                                _ => {}
                            }
                            self.modal = modal;
                        }
                        KeyCode::Char(ch) if !is_ctrl => {
                            match *focus {
                                0 => {
                                    if self.modal_field_selected {
                                        space_input.clear();
                                        self.modal_field_selected = false;
                                    }
                                    space_input.push(ch);
                                    *suggestion_idx = None;
                                }
                                1 => {
                                    if self.modal_field_selected {
                                        project_input.clear();
                                        self.modal_field_selected = false;
                                    }
                                    project_input.push(ch);
                                    *suggestion_idx = None;
                                }
                                2 => {
                                    if self.modal_field_selected {
                                        activity_input.clear();
                                        self.modal_field_selected = false;
                                    }
                                    activity_input.push(ch);
                                    *suggestion_idx = None;
                                }
                                4 => notes_input.push(ch),
                                _ => {}
                            }
                            self.modal = modal;
                        }
                        KeyCode::Enter => {
                            accept_selected(
                                self,
                                *focus,
                                suggestion_idx,
                                space_input,
                                project_input,
                                activity_input,
                            );
                            let s_trim = space_input.trim().to_string();
                            let sp_opt = if s_trim.is_empty() {
                                None
                            } else {
                                Some(s_trim.as_str())
                            };
                            let p_trim = project_input.trim().to_string();
                            let a_trim = activity_input.trim().to_string();
                            let resolved_proj = if p_trim.is_empty() {
                                None
                            } else {
                                let proj = self
                                    .db
                                    .get_or_create_project_in_space(&p_trim, sp_opt, None)
                                    .ok();
                                if let Some(mut p) = proj {
                                    if sp_opt.is_none() && p.space.is_some() {
                                        let _ = self.db.set_project_space(p.id.as_str(), None);
                                        p.space = None;
                                    }
                                    Some(p)
                                } else {
                                    None
                                }
                            };
                            let resolved_act = match (&resolved_proj, a_trim.is_empty()) {
                                (Some(p), false) => {
                                    self.db.get_or_create_activity(&p.id, &a_trim, 1).ok()
                                }
                                _ => None,
                            };

                            if let Some(sid) = session_id.clone() {
                                let _ = self.db.edit_session(
                                    sid.as_str(),
                                    Some(resolved_proj.as_ref().map(|p| &p.id)),
                                    Some(resolved_act.as_ref().map(|a| &a.id)),
                                    Some(*status),
                                    Some(notes_input.trim()),
                                );
                                self.set_status("Session updated");
                            } else {
                                let prev_proj =
                                    self.active_project.as_ref().map(|p| p.name.clone());
                                let prev_act =
                                    self.active_activity.as_ref().map(|a| a.name.clone());
                                self.active_project = resolved_proj.clone();
                                self.active_activity = resolved_act.clone();
                                self.opening_focus = 2;
                                self.persist_last_context();
                                if let Some(ref sid) = self.active_session_id {
                                    let _ = self.db.edit_session(
                                        sid.as_str(),
                                        Some(resolved_proj.as_ref().map(|p| &p.id)),
                                        Some(resolved_act.as_ref().map(|a| &a.id)),
                                        None,
                                        None,
                                    );
                                }
                                self.record_context_switch(
                                    prev_proj.as_deref(),
                                    prev_act.as_deref(),
                                    "tui",
                                );
                                self.set_status(format!(
                                    "Context: {}",
                                    self.active_context_label()
                                ));
                            }
                            self.refresh_data();
                        }
                        _ => self.modal = modal,
                    }
                }
            }
        }
        if matches!(self.modal, ModalState::None) {
            self.modal_field_selected = false;
        }
    }
}

fn filter_ranked_matches<I>(candidates: I, query: &str) -> Vec<String>
where
    I: IntoIterator<Item = String>,
{
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return candidates.into_iter().collect();
    }
    let mut prefix = Vec::new();
    let mut substring = Vec::new();
    for item in candidates {
        let lower = item.to_ascii_lowercase();
        if lower.starts_with(&q) {
            prefix.push(item);
        } else if lower.contains(&q) {
            substring.push(item);
        }
    }
    prefix.extend(substring);
    prefix
}

fn empty_stats(range: StatsRange) -> StatsReport {
    StatsReport {
        range,
        space_filter: None,
        today_sessions: 0,
        today_focus_mins: 0,
        range_sessions: 0,
        range_focus_mins: 0,
        current_streak_days: 0,
        best_streak_days: 0,
        unassigned_sessions: 0,
        last_7_days: Vec::new(),
        chart: Vec::new(),
        chart_bucket: Default::default(),
        by_project: Vec::new(),
        by_activity: Vec::new(),
    }
}
