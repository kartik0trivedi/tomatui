//! Goals tab, goal editor modal, live goal tracking, and the Stats Insights
//! view state. Split out of `app.rs` as a separate `impl App` block.

use crate::app::{ActiveTab, App, ModalState, PendingDelete, StatsView};
use crate::db::SessionFilter;
use crate::goals::{self, Goal, GoalProgress, LiveWork, Metric, Period, Scope};
use crate::timer::{PomodoroPhase, TimerStatus};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Scope choice in the goal editor: 0 = all work, 1 = Space, 2 = project.
pub const SCOPE_KINDS: [&str; 3] = ["All work", "Space", "Project"];

/// Goal editor fields, in Tab order.
pub const GOAL_FIELDS: usize = 5; // period, metric, target, scope kind, scope name

/// Recompute live goal progress every N ticks (100ms each).
const LIVE_GOAL_TICKS: u32 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalEditorState {
    /// `None` = adding a new goal.
    pub edit_id: Option<String>,
    pub focus: usize,
    pub period: Period,
    pub metric: Metric,
    pub target_buf: String,
    pub scope_kind: usize,
    pub scope_name: String,
    pub error: Option<String>,
}

impl App {
    /// The running work session's contribution to goals, if any.
    pub fn live_work(&self) -> Option<LiveWork> {
        let running = matches!(
            self.timer.status(),
            TimerStatus::Running | TimerStatus::Paused
        );
        if !running || self.timer.phase != PomodoroPhase::Work || self.active_session_id.is_none() {
            return None;
        }
        Some(LiveWork {
            elapsed_secs: self.timer.elapsed_secs(),
            space: self.active_project.as_ref().and_then(|p| p.space.clone()),
            project: self.active_project.as_ref().map(|p| p.name.clone()),
        })
    }

    /// Reloads goals and this period's sessions from the DB, then recomputes.
    pub fn reload_goals(&mut self) {
        self.goals = self.db.load_goals();
        let week_start = self.config.week_start;
        let today = chrono::Local::now().date_naive();
        let earliest = self
            .goals
            .iter()
            .map(|g| goals::period_start(g.period, today, week_start))
            .min();
        self.goal_sessions = match earliest {
            Some(d) => self
                .db
                .list_sessions(&SessionFilter {
                    from_date: Some(d.format("%Y-%m-%d").to_string()),
                    work_only: true,
                    ..Default::default()
                })
                .unwrap_or_default(),
            None => Vec::new(),
        };
        self.update_goal_progress();
    }

    /// Recomputes progress (including the live session) and fires
    /// `goal_reached` for goals that just crossed their target.
    pub fn update_goal_progress(&mut self) {
        let live = self.live_work();
        let today = chrono::Local::now().date_naive();
        self.goal_progress = self
            .goals
            .iter()
            .map(|g| {
                goals::compute_progress(
                    g,
                    &self.goal_sessions,
                    live.as_ref(),
                    today,
                    self.config.week_start,
                )
            })
            .collect();
        let key = |p: &GoalProgress| format!("{}@{}", p.goal.id, p.period_key);
        let pending: Vec<GoalProgress> = self
            .goal_progress
            .iter()
            .filter(|p| p.goal.enabled && p.reached && !self.reached_goal_keys.contains(&key(p)))
            .cloned()
            .collect();
        if pending.is_empty() {
            return;
        }
        let newly = goals::record_newly_reached(&self.db, &pending);
        // Recorded now or previously: either way, don't check these again.
        self.reached_goal_keys.extend(pending.iter().map(key));
        if let Some(first) = newly.first() {
            let msg = format!(
                "Goal reached: {} {}",
                first.period_label,
                first.goal.describe()
            );
            self.notify_goal(&msg);
            self.set_status(msg);
        }
    }

    fn notify_goal(&self, msg: &str) {
        if !self.config.desktop_notifications {
            return;
        }
        let body = msg.to_string();
        std::thread::spawn(move || {
            let _ = notify_rust::Notification::new()
                .summary("tomatui — Goal reached")
                .body(&body)
                .appname("tomatui")
                .show();
        });
    }

    /// Called from `on_tick`.
    pub fn tick_goals(&mut self) {
        if !self.goals.is_empty() && self.tick_count.is_multiple_of(LIVE_GOAL_TICKS) {
            self.update_goal_progress();
        }
    }

    /// Progress for the goal shown on the Time tab.
    pub fn primary_goal(&self) -> Option<&GoalProgress> {
        let enabled: Vec<&GoalProgress> = self
            .goal_progress
            .iter()
            .filter(|p| p.goal.enabled)
            .collect();
        enabled
            .iter()
            .find(|p| p.goal.period == Period::Daily)
            .or_else(|| enabled.first())
            .copied()
    }

    // --- Stats: Overview / Insights ---

    pub fn toggle_stats_view(&mut self) {
        self.stats_view = match self.stats_view {
            StatsView::Overview => StatsView::Insights,
            StatsView::Insights => StatsView::Overview,
        };
        self.insights_scroll = 0;
        self.refresh_insights();
    }

    pub fn refresh_insights(&mut self) {
        if self.stats_view != StatsView::Insights {
            return;
        }
        let space = self.active_stats_space().map(ToString::to_string);
        self.insights =
            crate::insights::build(&self.db, self.stats_range, space.as_deref(), None).ok();
    }

    // --- Goals tab ---

    pub fn handle_goals_key(&mut self, key: KeyEvent) {
        let n = self.goals.len();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') if n > 0 => {
                self.selected_goal_idx = (self.selected_goal_idx + n - 1) % n;
            }
            KeyCode::Down | KeyCode::Char('j') if n > 0 => {
                self.selected_goal_idx = (self.selected_goal_idx + 1) % n;
            }
            KeyCode::Char('a') => self.open_goal_editor(None),
            KeyCode::Char('e') | KeyCode::Enter if n > 0 => {
                self.open_goal_editor(Some(self.selected_goal_idx));
            }
            KeyCode::Char(' ') if n > 0 => {
                let mut list = self.db.load_goals();
                if let Some(g) = list.get_mut(self.selected_goal_idx) {
                    g.enabled = !g.enabled;
                    let msg = format!(
                        "Goal {}: {}",
                        if g.enabled { "enabled" } else { "paused" },
                        g.describe()
                    );
                    let _ = self.db.save_goals(&list);
                    self.set_status(msg);
                }
                self.reload_goals();
            }
            KeyCode::Char('d') if n > 0 => {
                let Some(id) = self.goals.get(self.selected_goal_idx).map(|g| g.id.clone()) else {
                    return;
                };
                let target = PendingDelete::Goal(id.clone());
                if self.pending_delete.as_ref() == Some(&target) {
                    self.pending_delete = None;
                    let list: Vec<Goal> = self
                        .db
                        .load_goals()
                        .into_iter()
                        .filter(|g| g.id != id)
                        .collect();
                    let _ = self.db.save_goals(&list);
                    self.set_status("Goal deleted");
                    self.reload_goals();
                    if self.selected_goal_idx >= self.goals.len() {
                        self.selected_goal_idx = self.goals.len().saturating_sub(1);
                    }
                } else {
                    self.pending_delete = Some(target);
                    self.set_status("Press d again to delete this goal");
                }
            }
            _ => {}
        }
    }

    /// Opens the goal editor for a new goal (`None`) or the goal at `idx`.
    pub fn open_goal_editor(&mut self, idx: Option<usize>) {
        let state = match idx.and_then(|i| self.goals.get(i)) {
            Some(g) => {
                let (scope_kind, scope_name) = match &g.scope {
                    Scope::All => (0, String::new()),
                    Scope::Space(s) => (1, s.clone()),
                    Scope::Project(p) => (2, p.clone()),
                };
                GoalEditorState {
                    edit_id: Some(g.id.clone()),
                    focus: 2,
                    period: g.period,
                    metric: g.metric,
                    target_buf: goals::target_input(g.metric, g.target),
                    scope_kind,
                    scope_name,
                    error: None,
                }
            }
            None => GoalEditorState {
                edit_id: None,
                focus: 0,
                period: Period::Daily,
                metric: Metric::FocusMins,
                target_buf: "4h".to_string(),
                scope_kind: 0,
                scope_name: String::new(),
                error: None,
            },
        };
        // Editing jumps to the target with its text selected; adding starts at Period.
        self.modal_field_selected = state.focus == 2;
        self.modal = ModalState::GoalEditor(state);
    }

    /// Names offered for the scope picker (Spaces or projects).
    pub fn goal_scope_choices(&self, kind: usize) -> Vec<String> {
        match kind {
            1 => self.spaces.clone(),
            2 => self.projects.iter().map(|p| p.name.clone()).collect(),
            _ => Vec::new(),
        }
    }

    fn cycle_scope_name(&self, st: &mut GoalEditorState, delta: i32) {
        let choices = self.goal_scope_choices(st.scope_kind);
        if choices.is_empty() {
            st.scope_name.clear();
            return;
        }
        let cur = choices
            .iter()
            .position(|c| c.eq_ignore_ascii_case(&st.scope_name));
        let n = choices.len() as i32;
        let next = match cur {
            None => 0,
            Some(i) => (i as i32 + delta).rem_euclid(n),
        };
        st.scope_name = choices[next as usize].clone();
    }

    pub fn handle_goal_editor_key(&mut self, key: KeyEvent) {
        let ModalState::GoalEditor(mut st) = std::mem::replace(&mut self.modal, ModalState::None)
        else {
            return;
        };
        let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // Skip the scope-name field when the scope is "All work".
        let fields = if st.scope_kind == 0 {
            GOAL_FIELDS - 1
        } else {
            GOAL_FIELDS
        };
        st.error = None;
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Char('u') | KeyCode::Char('U') if is_ctrl && st.focus == 2 => {
                st.target_buf.clear();
                self.modal_field_selected = false;
            }
            KeyCode::Tab | KeyCode::Down => {
                st.focus = (st.focus + 1) % fields;
                self.modal_field_selected = st.focus == 2;
            }
            KeyCode::BackTab | KeyCode::Up => {
                st.focus = (st.focus + fields - 1) % fields;
                self.modal_field_selected = st.focus == 2;
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') if st.focus != 2 => {
                let delta = if key.code == KeyCode::Left { -1 } else { 1 };
                match st.focus {
                    0 => st.period = st.period.toggle(),
                    1 => {
                        st.metric = st.metric.toggle();
                        st.target_buf = match st.metric {
                            Metric::FocusMins => "4h".to_string(),
                            Metric::Pomodoros => "8".to_string(),
                        };
                    }
                    3 => {
                        st.scope_kind = (st.scope_kind as i32 + delta).rem_euclid(3) as usize;
                        st.scope_name.clear();
                        self.cycle_scope_name(&mut st, 0);
                    }
                    4 => self.cycle_scope_name(&mut st, delta),
                    _ => {}
                }
            }
            KeyCode::Left | KeyCode::Right if st.focus == 2 => {
                self.modal_field_selected = false;
            }
            KeyCode::Backspace if st.focus == 2 => {
                if self.modal_field_selected {
                    st.target_buf.clear();
                } else {
                    st.target_buf.pop();
                }
                self.modal_field_selected = false;
            }
            KeyCode::Char(ch) if st.focus == 2 && !is_ctrl => {
                if self.modal_field_selected {
                    st.target_buf.clear();
                    self.modal_field_selected = false;
                }
                if st.target_buf.len() < 10 && (ch.is_ascii_alphanumeric() || ch == '.') {
                    st.target_buf.push(ch);
                }
            }
            KeyCode::Enter => match self.save_goal_from_editor(&st) {
                Ok(msg) => {
                    self.set_status(msg);
                    self.reload_goals();
                    return;
                }
                Err(e) => st.error = Some(e),
            },
            _ => {}
        }
        self.modal = ModalState::GoalEditor(st);
    }

    fn save_goal_from_editor(&mut self, st: &GoalEditorState) -> Result<String, String> {
        let target = goals::parse_target(st.metric, &st.target_buf)?;
        let scope = match st.scope_kind {
            0 => Scope::All,
            kind => {
                let name = st.scope_name.trim();
                if name.is_empty() {
                    return Err(format!(
                        "No {} to pick yet. Create one first, or choose All work.",
                        if kind == 1 { "Space" } else { "project" }
                    ));
                }
                if kind == 1 {
                    Scope::Space(name.to_string())
                } else {
                    Scope::Project(name.to_string())
                }
            }
        };
        let mut list = self.db.load_goals();
        let saved = match st
            .edit_id
            .as_ref()
            .and_then(|id| list.iter_mut().find(|g| &g.id == id))
        {
            Some(g) => {
                g.period = st.period;
                g.metric = st.metric;
                g.target = target;
                g.scope = scope;
                format!("Goal updated: {}", g.describe())
            }
            None => {
                let g = Goal::new(st.period, st.metric, target, scope);
                let msg = format!("Goal added: {}", g.describe());
                list.push(g);
                self.selected_goal_idx = list.len() - 1;
                msg
            }
        };
        self.db.save_goals(&list).map_err(|e| e.to_string())?;
        Ok(saved)
    }

    pub fn goals_tab_active(&self) -> bool {
        self.active_tab == ActiveTab::Goals
    }
}
