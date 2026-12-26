//! Daily / weekly focus goals.
//!
//! A goal is a target (focus minutes or completed pomodoros) over a period
//! (today, or this week starting on the configured weekday), optionally scoped
//! to one Space or one project. Progress is computed from work sessions with the
//! same rules as Stats (completed + stopped-early sessions count, skipped and
//! breaks don't), plus the live running session when there is one.
//!
//! When a goal's progress first reaches its target in a period, a single
//! `goal_reached` lifecycle event is recorded (so hooks can react to it).

use crate::db::{Database, SessionFilter, SessionRecord, SessionStatus};
use crate::timer::PomodoroPhase;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

pub const GOAL_REACHED_EVENT: &str = "goal_reached";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Daily,
    Weekly,
}

impl Period {
    pub fn label(self) -> &'static str {
        match self {
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
        }
    }
    pub fn toggle(self) -> Self {
        match self {
            Self::Daily => Self::Weekly,
            Self::Weekly => Self::Daily,
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "daily" | "day" | "today" => Some(Self::Daily),
            "weekly" | "week" => Some(Self::Weekly),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// Target is in minutes of focus.
    FocusMins,
    /// Target is a count of completed countdown work sessions.
    Pomodoros,
}

impl Metric {
    pub fn label(self) -> &'static str {
        match self {
            Self::FocusMins => "Focus time",
            Self::Pomodoros => "Pomodoros",
        }
    }
    pub fn toggle(self) -> Self {
        match self {
            Self::FocusMins => Self::Pomodoros,
            Self::Pomodoros => Self::FocusMins,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
pub enum Scope {
    All,
    Space(String),
    Project(String),
}

impl Scope {
    pub fn label(&self) -> String {
        match self {
            Self::All => "All work".to_string(),
            Self::Space(s) => format!("Space: {}", s),
            Self::Project(p) => format!("Project: {}", p),
        }
    }

    fn matches(&self, space: Option<&str>, project: Option<&str>) -> bool {
        let eq = |a: Option<&str>, b: &str| a.is_some_and(|a| a.eq_ignore_ascii_case(b));
        match self {
            Self::All => true,
            Self::Space(s) => eq(space, s),
            Self::Project(p) => eq(project, p),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub id: String,
    pub period: Period,
    pub metric: Metric,
    pub target: u32,
    pub scope: Scope,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

impl Goal {
    pub fn new(period: Period, metric: Metric, target: u32, scope: Scope) -> Self {
        Self {
            id: new_goal_id(),
            period,
            metric,
            target: target.max(1),
            scope,
            enabled: true,
        }
    }

    /// e.g. "4h focus daily · Space: Work"
    pub fn describe(&self) -> String {
        format!(
            "{} {} · {}",
            format_target(self.metric, self.target),
            self.period.label().to_ascii_lowercase(),
            self.scope.label()
        )
    }
}

pub fn new_goal_id() -> String {
    format!("g{}", &uuid::Uuid::new_v4().simple().to_string()[..6])
}

/// Finds a goal by exact id or unique id prefix.
pub fn find_goal_index(goals: &[Goal], id: &str) -> Result<usize, String> {
    let id = id.trim();
    if let Some(i) = goals.iter().position(|g| g.id == id) {
        return Ok(i);
    }
    let matches: Vec<usize> = goals
        .iter()
        .enumerate()
        .filter(|(_, g)| !id.is_empty() && g.id.starts_with(id))
        .map(|(i, _)| i)
        .collect();
    match matches.as_slice() {
        [i] => Ok(*i),
        [] => Err(format!("Goal not found: {}", id)),
        _ => Err(format!("Goal id '{}' is ambiguous", id)),
    }
}

// --- Target parsing & formatting ---

/// Parses a focus duration: `90`, `90m`, `4h`, `2h30m`, `1.5h`. Returns minutes.
pub fn parse_duration_mins(s: &str) -> Option<u32> {
    let t = s.trim().to_ascii_lowercase().replace(' ', "");
    if t.is_empty() {
        return None;
    }
    if let Ok(m) = t.parse::<u32>() {
        return (m > 0).then_some(m);
    }
    let mins = if let Some((h, rest)) = t.split_once('h') {
        let hours: f64 = h.parse().ok()?;
        let extra = match rest.strip_suffix('m').unwrap_or(rest) {
            "" => 0.0,
            m => m.parse::<f64>().ok()?,
        };
        hours * 60.0 + extra
    } else {
        t.strip_suffix('m')?.parse::<f64>().ok()?
    };
    let mins = mins.round();
    (1.0..=60.0 * 24.0 * 7.0)
        .contains(&mins)
        .then_some(mins as u32)
}

/// Parses a target for `metric`: a duration for focus time, a count for pomodoros.
pub fn parse_target(metric: Metric, s: &str) -> Result<u32, String> {
    match metric {
        Metric::FocusMins => parse_duration_mins(s)
            .ok_or_else(|| format!("Invalid duration '{}'. Use e.g. 90m, 4h, 2h30m.", s.trim())),
        Metric::Pomodoros => match s.trim().parse::<u32>() {
            Ok(n) if (1..=500).contains(&n) => Ok(n),
            _ => Err(format!("Invalid pomodoro count '{}'. Use 1–500.", s.trim())),
        },
    }
}

pub fn format_mins(mins: u32) -> String {
    match (mins / 60, mins % 60) {
        (0, m) => format!("{}m", m),
        (h, 0) => format!("{}h", h),
        (h, m) => format!("{}h {}m", h, m),
    }
}

/// Editable text form of a target (e.g. "2h30m", "8").
pub fn target_input(metric: Metric, target: u32) -> String {
    match metric {
        Metric::FocusMins => format_mins(target).replace(' ', ""),
        Metric::Pomodoros => target.to_string(),
    }
}

pub fn format_target(metric: Metric, value: u32) -> String {
    match metric {
        Metric::FocusMins => format!("{} focus", format_mins(value)),
        Metric::Pomodoros => format!("{} pomodoro{}", value, if value == 1 { "" } else { "s" }),
    }
}

// --- Periods ---

/// Week start as a config index: 0 = Monday … 6 = Sunday.
pub fn weekday_from_index(idx: u8) -> Weekday {
    match idx % 7 {
        0 => Weekday::Mon,
        1 => Weekday::Tue,
        2 => Weekday::Wed,
        3 => Weekday::Thu,
        4 => Weekday::Fri,
        5 => Weekday::Sat,
        _ => Weekday::Sun,
    }
}

pub fn weekday_name(idx: u8) -> &'static str {
    match weekday_from_index(idx) {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

/// First day of the period containing `today`.
pub fn period_start(period: Period, today: NaiveDate, week_start: u8) -> NaiveDate {
    match period {
        Period::Daily => today,
        Period::Weekly => {
            let start = weekday_from_index(week_start).num_days_from_monday() as i64;
            let cur = today.weekday().num_days_from_monday() as i64;
            today - Duration::days((cur - start).rem_euclid(7))
        }
    }
}

/// Stable key identifying one period instance (its first day), used to fire
/// `goal_reached` at most once per goal per period.
pub fn period_key(period: Period, today: NaiveDate, week_start: u8) -> String {
    period_start(period, today, week_start)
        .format("%Y-%m-%d")
        .to_string()
}

pub fn period_label(period: Period) -> &'static str {
    match period {
        Period::Daily => "Today",
        Period::Weekly => "This week",
    }
}

// --- Progress ---

/// The running session's contribution, from the TUI timer (or live IPC).
#[derive(Debug, Clone, Default)]
pub struct LiveWork {
    pub elapsed_secs: u32,
    pub space: Option<String>,
    pub project: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalProgress {
    pub goal: Goal,
    pub period_label: String,
    pub period_key: String,
    /// Minutes (focus goals) or completed pomodoros.
    pub progress: u32,
    pub target: u32,
    pub pct: u8,
    pub reached: bool,
    /// Per-day progress from the first day of the period (7 entries for weekly).
    pub by_day: Vec<u32>,
}

impl GoalProgress {
    /// e.g. "2h 30m / 4h" or "5 / 8".
    pub fn fraction(&self) -> String {
        match self.goal.metric {
            Metric::FocusMins => format!(
                "{} / {}",
                format_mins(self.progress),
                format_mins(self.target)
            ),
            Metric::Pomodoros => format!("{} / {}", self.progress, self.target),
        }
    }
}

fn counts_toward(s: &SessionRecord) -> bool {
    s.phase == PomodoroPhase::Work
        && matches!(s.status, SessionStatus::Completed | SessionStatus::Partial)
}

fn local_date(rfc3339: &str) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(rfc3339)
        .ok()
        .map(|d| d.with_timezone(&Local).date_naive())
}

/// Computes progress for one goal from work sessions (any order), as of `today`.
pub fn compute_progress(
    goal: &Goal,
    sessions: &[SessionRecord],
    live: Option<&LiveWork>,
    today: NaiveDate,
    week_start: u8,
) -> GoalProgress {
    let start = period_start(goal.period, today, week_start);
    let days = match goal.period {
        Period::Daily => 1,
        Period::Weekly => 7,
    };
    let mut by_day_secs = vec![0u64; days];
    let mut by_day_count = vec![0u32; days];

    for s in sessions.iter().filter(|s| counts_toward(s)) {
        if !goal
            .scope
            .matches(s.space.as_deref(), s.project_name.as_deref())
        {
            continue;
        }
        let Some(d) = local_date(&s.started_at) else {
            continue;
        };
        let offset = (d - start).num_days();
        if !(0..days as i64).contains(&offset) || d > today {
            continue;
        }
        let i = offset as usize;
        by_day_secs[i] += u64::from(s.actual_secs);
        // Track-mode sessions have no planned length and aren't pomodoros.
        if s.status == SessionStatus::Completed && s.planned_mins > 0 {
            by_day_count[i] += 1;
        }
    }
    if let Some(l) = live {
        if goal.scope.matches(l.space.as_deref(), l.project.as_deref()) {
            let i = (today - start).num_days().clamp(0, days as i64 - 1) as usize;
            by_day_secs[i] += u64::from(l.elapsed_secs);
        }
    }

    let by_day: Vec<u32> = match goal.metric {
        Metric::FocusMins => by_day_secs.iter().map(|s| (s / 60) as u32).collect(),
        Metric::Pomodoros => by_day_count,
    };
    let progress = match goal.metric {
        // Sum seconds before converting so partial minutes across sessions add up.
        Metric::FocusMins => (by_day_secs.iter().sum::<u64>() / 60) as u32,
        Metric::Pomodoros => by_day.iter().sum(),
    };
    let target = goal.target.max(1);
    GoalProgress {
        goal: goal.clone(),
        period_label: period_label(goal.period).to_string(),
        period_key: period_key(goal.period, today, week_start),
        progress,
        target,
        pct: ((u64::from(progress) * 100) / u64::from(target)).min(100) as u8,
        reached: progress >= target,
        by_day,
    }
}

/// Work sessions since the start of the widest period any goal needs.
fn sessions_for_goals(
    db: &Database,
    goals: &[Goal],
    today: NaiveDate,
    week_start: u8,
) -> Vec<SessionRecord> {
    let earliest = goals
        .iter()
        .map(|g| period_start(g.period, today, week_start))
        .min()
        .unwrap_or(today);
    db.list_sessions(&SessionFilter {
        from_date: Some(earliest.format("%Y-%m-%d").to_string()),
        work_only: true,
        ..Default::default()
    })
    .unwrap_or_default()
}

/// Progress for every enabled goal, in their configured order.
pub fn progress_all(db: &Database, live: Option<&LiveWork>) -> Vec<GoalProgress> {
    let goals: Vec<Goal> = db.load_goals().into_iter().filter(|g| g.enabled).collect();
    if goals.is_empty() {
        return Vec::new();
    }
    let week_start = db.load_config().week_start;
    let today = Local::now().date_naive();
    let sessions = sessions_for_goals(db, &goals, today, week_start);
    goals
        .iter()
        .map(|g| compute_progress(g, &sessions, live, today, week_start))
        .collect()
}

/// The goal shown on the Time tab: first enabled daily goal, else first weekly.
pub fn primary(progress: &[GoalProgress]) -> Option<&GoalProgress> {
    progress
        .iter()
        .find(|p| p.goal.period == Period::Daily)
        .or_else(|| progress.first())
}

/// Records `goal_reached` for every goal that has reached its target this
/// period and hasn't been recorded yet. Returns the newly reached goals.
pub fn record_newly_reached(db: &Database, progress: &[GoalProgress]) -> Vec<GoalProgress> {
    let mut newly = Vec::new();
    for p in progress.iter().filter(|p| p.reached) {
        if db
            .goal_reached_recorded(&p.goal.id, &p.period_key)
            .unwrap_or(true)
        {
            continue;
        }
        let meta = serde_json::json!({
            "goal_id": p.goal.id,
            "period": p.goal.period,
            "period_key": p.period_key,
            "metric": p.goal.metric,
            "target": p.target,
            "progress": p.progress,
            "scope": p.goal.scope,
            "description": p.goal.describe(),
        });
        if db
            .record_event(None, GOAL_REACHED_EVENT, None, Some(meta))
            .is_ok()
        {
            newly.push(p.clone());
        }
    }
    newly
}

/// Convenience for one-shot callers (CLI, MCP): compute progress and record
/// any newly reached goals.
pub fn check_and_record(db: &Database, live: Option<&LiveWork>) -> Vec<GoalProgress> {
    let progress = progress_all(db, live);
    record_newly_reached(db, &progress)
}

/// Live work from a running TUI's IPC status (for one-shot CLI/MCP callers).
pub fn live_work_from_status(live: &crate::ipc::LiveStatus) -> Option<LiveWork> {
    let running = matches!(live.status.as_str(), "running" | "paused");
    (running && live.phase == PomodoroPhase::Work && live.active_session_id.is_some()).then(|| {
        LiveWork {
            elapsed_secs: live.elapsed_secs,
            space: live.space.clone(),
            project: live.project.clone(),
        }
    })
}

/// Live work from a running TUI that is using the same database file.
pub fn live_work_via_ipc(db: &Database) -> Option<LiveWork> {
    let resp = crate::ipc::send_request(&crate::ipc::IpcRequest::Status).ok()?;
    let live = resp.live.as_ref()?;
    let same_db =
        |a: &std::path::Path, b: &std::path::Path| match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => a == b,
        };
    let tui_db = live.db_path.as_deref().map(std::path::Path::new)?;
    if !same_db(tui_db, db.path()) {
        return None;
    }
    live_work_from_status(live)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::SessionId;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn session(
        date: &str,
        mins: u32,
        status: SessionStatus,
        planned: u32,
        space: Option<&str>,
        project: Option<&str>,
    ) -> SessionRecord {
        // Noon local time on `date`, so timezone shifts can't move it across days.
        let local = d(date)
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_local_timezone(Local)
            .unwrap();
        SessionRecord {
            id: SessionId::new(),
            project_id: None,
            project_name: project.map(str::to_string),
            space: space.map(str::to_string),
            activity_id: None,
            activity_name: None,
            phase: PomodoroPhase::Work,
            status,
            planned_mins: planned,
            actual_secs: mins * 60,
            started_at: local.to_rfc3339(),
            ended_at: None,
            notes: String::new(),
            source: "tui".into(),
            tz_offset_mins: None,
            batch_id: None,
            batch_index: None,
            batch_total: None,
            pause_count: 0,
            paused_secs: 0,
            adjusted_secs: 0,
            context_switches: 0,
        }
    }

    #[test]
    fn test_parse_duration() {
        assert_eq!(parse_duration_mins("90"), Some(90));
        assert_eq!(parse_duration_mins("90m"), Some(90));
        assert_eq!(parse_duration_mins("4h"), Some(240));
        assert_eq!(parse_duration_mins("2h30m"), Some(150));
        assert_eq!(parse_duration_mins("2h 30"), Some(150));
        assert_eq!(parse_duration_mins("1.5h"), Some(90));
        assert_eq!(parse_duration_mins("0"), None);
        assert_eq!(parse_duration_mins("abc"), None);
        assert_eq!(parse_duration_mins("h"), None);
        assert_eq!(target_input(Metric::FocusMins, 150), "2h30m");
        assert_eq!(parse_target(Metric::Pomodoros, "8"), Ok(8));
        assert!(parse_target(Metric::Pomodoros, "0").is_err());
    }

    #[test]
    fn test_week_start() {
        // 2026-12-25 is a Friday.
        let fri = d("2026-12-25");
        assert_eq!(period_start(Period::Weekly, fri, 0), d("2026-12-21")); // Monday
        assert_eq!(period_start(Period::Weekly, fri, 6), d("2026-12-20")); // Sunday
        assert_eq!(period_start(Period::Weekly, fri, 4), d("2026-12-25")); // Friday itself
        assert_eq!(period_start(Period::Daily, fri, 0), fri);
        assert_eq!(period_key(Period::Weekly, d("2026-12-27"), 0), "2026-12-21");
    }

    #[test]
    fn test_focus_progress_rules() {
        let today = d("2026-12-25");
        let goal = Goal::new(Period::Daily, Metric::FocusMins, 120, Scope::All);
        let sessions = vec![
            session("2026-12-25", 25, SessionStatus::Completed, 25, None, None),
            session("2026-12-25", 10, SessionStatus::Partial, 25, None, None), // stopped early: counts
            session("2026-12-25", 25, SessionStatus::Skipped, 25, None, None), // skipped: no
            session("2026-12-24", 60, SessionStatus::Completed, 25, None, None), // yesterday: no
        ];
        let p = compute_progress(&goal, &sessions, None, today, 0);
        assert_eq!(p.progress, 35);
        assert!(!p.reached);
        assert_eq!(p.pct, 29);

        let live = LiveWork {
            elapsed_secs: 90 * 60,
            ..Default::default()
        };
        let p = compute_progress(&goal, &sessions, Some(&live), today, 0);
        assert_eq!(p.progress, 125);
        assert!(p.reached);
        assert_eq!(p.pct, 100);
        assert_eq!(p.fraction(), "2h 5m / 2h");
    }

    #[test]
    fn test_pomodoros_exclude_track_and_partial() {
        let today = d("2026-12-25");
        let goal = Goal::new(Period::Daily, Metric::Pomodoros, 4, Scope::All);
        let sessions = vec![
            session("2026-12-25", 25, SessionStatus::Completed, 25, None, None),
            session("2026-12-25", 25, SessionStatus::Completed, 25, None, None),
            session("2026-12-25", 90, SessionStatus::Completed, 0, None, None), // track mode
            session("2026-12-25", 10, SessionStatus::Partial, 25, None, None),
        ];
        let live = LiveWork {
            elapsed_secs: 3600,
            ..Default::default()
        };
        let p = compute_progress(&goal, &sessions, Some(&live), today, 0);
        assert_eq!(p.progress, 2);
    }

    #[test]
    fn test_scopes_and_weekly_by_day() {
        let today = d("2026-12-25"); // Friday; week from Monday 21st
        let sessions = vec![
            session(
                "2026-12-21",
                60,
                SessionStatus::Completed,
                25,
                Some("Work"),
                Some("api"),
            ),
            session(
                "2026-12-23",
                30,
                SessionStatus::Completed,
                25,
                Some("work"),
                Some("web"),
            ),
            session(
                "2026-12-23",
                45,
                SessionStatus::Completed,
                25,
                Some("Home"),
                Some("garden"),
            ),
            session(
                "2026-12-20",
                99,
                SessionStatus::Completed,
                25,
                Some("Work"),
                Some("api"),
            ), // last week
        ];
        let space = Goal::new(
            Period::Weekly,
            Metric::FocusMins,
            600,
            Scope::Space("WORK".into()),
        );
        let p = compute_progress(&space, &sessions, None, today, 0);
        assert_eq!(p.progress, 90);
        assert_eq!(p.by_day, vec![60, 0, 30, 0, 0, 0, 0]);

        let proj = Goal::new(
            Period::Weekly,
            Metric::FocusMins,
            600,
            Scope::Project("api".into()),
        );
        assert_eq!(
            compute_progress(&proj, &sessions, None, today, 0).progress,
            60
        );

        // Live work in another project doesn't count toward the api goal.
        let live = LiveWork {
            elapsed_secs: 600,
            space: Some("Home".into()),
            project: Some("garden".into()),
        };
        assert_eq!(
            compute_progress(&proj, &sessions, Some(&live), today, 0).progress,
            60
        );

        // Sunday week start: Sun 20th is in this week too.
        assert_eq!(
            compute_progress(&proj, &sessions, None, today, 6).progress,
            159
        );
    }

    #[test]
    fn test_goal_reached_recorded_once_per_period() {
        let db = Database::open_in_memory().unwrap();
        let goal = Goal::new(Period::Daily, Metric::FocusMins, 20, Scope::All);
        db.save_goals(std::slice::from_ref(&goal)).unwrap();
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

        let first = check_and_record(&db, None);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].goal.id, goal.id);
        assert!(check_and_record(&db, None).is_empty());

        let events = db
            .list_events(&crate::db::EventFilter {
                event_type: Some(GOAL_REACHED_EVENT.into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].metadata.as_ref().unwrap()["goal_id"], goal.id);
    }

    #[test]
    fn test_find_goal_by_prefix() {
        let mut a = Goal::new(Period::Daily, Metric::FocusMins, 60, Scope::All);
        a.id = "gabc12".into();
        let mut b = a.clone();
        b.id = "gabd34".into();
        let goals = vec![a, b];
        assert_eq!(find_goal_index(&goals, "gabc12"), Ok(0));
        assert_eq!(find_goal_index(&goals, "gabd"), Ok(1));
        assert!(find_goal_index(&goals, "gab").is_err());
        assert!(find_goal_index(&goals, "zzz").is_err());
    }
}
