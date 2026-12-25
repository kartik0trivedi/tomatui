//! Insights: focus quality, peak hours, and estimate accuracy.
//!
//! Computed from existing session telemetry and activities. Each insight has a
//! minimum-data threshold; below it, the insight reports how much data it has
//! and needs instead of showing a misleading number.

use crate::db::{Activity, Database, SessionFilter, SessionRecord, SessionStatus, StatsRange};
use crate::timer::PomodoroPhase;
use chrono::{DateTime, Datelike, FixedOffset, Local, NaiveDate, Timelike};
use serde::Serialize;
use std::collections::BTreeMap;

pub const MIN_SESSIONS_QUALITY: u32 = 5;
pub const MIN_SESSIONS_PEAK: u32 = 10;
pub const MIN_TASKS_ESTIMATES: u32 = 3;

/// An insight plus how much data backs it. `data` is `None` below the threshold.
#[derive(Debug, Clone, Serialize)]
pub struct Insight<T> {
    pub have: u32,
    pub need: u32,
    pub data: Option<T>,
}

impl<T> Insight<T> {
    fn gated(have: u32, need: u32, make: impl FnOnce() -> T) -> Self {
        Self {
            have,
            need,
            data: (have >= need).then(make),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FocusQuality {
    /// Active time ÷ (active + paused), 0–100.
    pub focus_ratio_pct: u8,
    pub active_secs: u64,
    pub paused_secs: u64,
    pub pauses_per_session: f64,
    /// Completed ÷ (completed + stopped early) for countdown sessions, 0–100.
    pub completion_rate_pct: u8,
    pub completed: u32,
    pub stopped_early: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PeakHours {
    /// Focus minutes by local start hour (0–23).
    pub by_hour: Vec<u32>,
    /// Start hour of the best 2-hour window.
    pub best_window_start: u8,
    /// Share of all focus in that window, 0–100.
    pub best_window_pct: u8,
    /// Focus minutes by weekday, Monday first.
    pub by_weekday: Vec<u32>,
    pub best_weekday: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectEstimate {
    pub project: String,
    /// Median pomodoros spent ÷ estimated.
    pub ratio: f64,
    pub tasks: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Estimates {
    /// Median actual ÷ estimate across all completed tasks.
    pub overall_ratio: f64,
    /// Up to four projects with the most completed tasks.
    pub by_project: Vec<ProjectEstimate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InsightsReport {
    pub range: StatsRange,
    pub space_filter: Option<String>,
    pub project_filter: Option<String>,
    pub focus_quality: Insight<FocusQuality>,
    pub peak_hours: Insight<PeakHours>,
    pub estimates: Insight<Estimates>,
}

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// Local start time, using the session's own recorded UTC offset when present
/// (so sessions logged while travelling keep their local hour).
fn local_start(s: &SessionRecord) -> Option<DateTime<FixedOffset>> {
    let dt = DateTime::parse_from_rfc3339(&s.started_at).ok()?;
    match s.tz_offset_mins.and_then(|m| FixedOffset::east_opt(m * 60)) {
        Some(off) => Some(dt.with_timezone(&off)),
        None => Some(dt.with_timezone(&Local).fixed_offset()),
    }
}

fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn pct(part: u64, whole: u64) -> u8 {
    (part * 100 + whole / 2)
        .checked_div(whole)
        .map_or(0, |v| v.min(100) as u8)
}

pub fn focus_quality(sessions: &[&SessionRecord]) -> Insight<FocusQuality> {
    Insight::gated(sessions.len() as u32, MIN_SESSIONS_QUALITY, || {
        let active: u64 = sessions.iter().map(|s| u64::from(s.actual_secs)).sum();
        let paused: u64 = sessions.iter().map(|s| u64::from(s.paused_secs)).sum();
        let pauses: u64 = sessions.iter().map(|s| u64::from(s.pause_count)).sum();
        // Track-mode sessions have no planned end, so they can't be "stopped early".
        let countdown = sessions.iter().filter(|s| s.planned_mins > 0);
        let (completed, stopped) = countdown.fold((0u32, 0u32), |(c, p), s| match s.status {
            SessionStatus::Completed => (c + 1, p),
            _ => (c, p + 1),
        });
        FocusQuality {
            focus_ratio_pct: pct(active, active + paused),
            active_secs: active,
            paused_secs: paused,
            pauses_per_session: round1(pauses as f64 / sessions.len() as f64),
            completion_rate_pct: pct(u64::from(completed), u64::from(completed + stopped)),
            completed,
            stopped_early: stopped,
        }
    })
}

pub fn peak_hours(sessions: &[&SessionRecord]) -> Insight<PeakHours> {
    Insight::gated(sessions.len() as u32, MIN_SESSIONS_PEAK, || {
        let mut by_hour = vec![0u32; 24];
        let mut by_weekday = vec![0u32; 7];
        for s in sessions {
            if let Some(t) = local_start(s) {
                let mins = s.actual_secs / 60;
                by_hour[t.hour() as usize] += mins;
                by_weekday[t.weekday().num_days_from_monday() as usize] += mins;
            }
        }
        let total: u64 = by_hour.iter().map(|&m| u64::from(m)).sum();
        let (best_start, best_sum) = (0..24)
            .map(|h| (h, u64::from(by_hour[h]) + u64::from(by_hour[(h + 1) % 24])))
            .fold((0, 0), |best, cur| if cur.1 > best.1 { cur } else { best });
        let best_day = (0..7).fold(0, |b, d| if by_weekday[d] > by_weekday[b] { d } else { b });
        PeakHours {
            by_hour,
            best_window_start: best_start as u8,
            best_window_pct: pct(best_sum, total),
            by_weekday,
            best_weekday: WEEKDAYS[best_day].to_string(),
        }
    })
}

pub fn estimates(tasks: &[&Activity]) -> Insight<Estimates> {
    Insight::gated(tasks.len() as u32, MIN_TASKS_ESTIMATES, || {
        let ratio =
            |a: &Activity| f64::from(a.pomodoros_spent) / f64::from(a.estimated_pomodoros.max(1));
        let mut all: Vec<f64> = tasks.iter().map(|a| ratio(a)).collect();
        let mut per: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        for a in tasks {
            per.entry(a.project_name.clone())
                .or_default()
                .push(ratio(a));
        }
        let mut by_project: Vec<ProjectEstimate> = per
            .into_iter()
            .map(|(project, mut v)| ProjectEstimate {
                project,
                tasks: v.len() as u32,
                ratio: round1(median(&mut v)),
            })
            .collect();
        by_project.sort_by(|a, b| {
            b.tasks
                .cmp(&a.tasks)
                .then_with(|| a.project.cmp(&b.project))
        });
        by_project.truncate(4);
        Estimates {
            overall_ratio: round1(median(&mut all)),
            by_project,
        }
    })
}

fn in_range(date: Option<NaiveDate>, start: Option<NaiveDate>) -> bool {
    match (start, date) {
        (None, _) => true,
        (Some(s), Some(d)) => d >= s,
        (Some(_), None) => false,
    }
}

/// Builds the report for a Stats range and optional Space / project filter.
pub fn build(
    db: &Database,
    range: StatsRange,
    space: Option<&str>,
    project: Option<&str>,
) -> rusqlite::Result<InsightsReport> {
    let today = Local::now().date_naive();
    let start = range.start_date(today);
    let sessions = db.list_sessions(&SessionFilter {
        from_date: start.map(|d| d.format("%Y-%m-%d").to_string()),
        space: space.map(str::to_string),
        project: project.map(str::to_string),
        work_only: true,
        ..Default::default()
    })?;
    let counted: Vec<&SessionRecord> = sessions
        .iter()
        .filter(|s| {
            s.phase == PomodoroPhase::Work
                && matches!(s.status, SessionStatus::Completed | SessionStatus::Partial)
        })
        .collect();

    // Estimates: completed activities with time logged, completed within the range.
    let space_of: BTreeMap<String, Option<String>> = db
        .list_projects(true)?
        .into_iter()
        .map(|p| (p.name.to_lowercase(), p.space))
        .collect();
    let activities = db.list_activities(None, true)?;
    let tasks: Vec<&Activity> = activities
        .iter()
        .filter(|a| a.completed && a.estimated_pomodoros > 0 && a.pomodoros_spent > 0)
        .filter(|a| project.is_none_or(|p| a.project_name.eq_ignore_ascii_case(p)))
        .filter(|a| {
            space.is_none_or(|sp| {
                space_of
                    .get(&a.project_name.to_lowercase())
                    .and_then(|s| s.as_deref())
                    .is_some_and(|s| s.eq_ignore_ascii_case(sp))
            })
        })
        .filter(|a| {
            let done = a
                .completed_at
                .as_deref()
                .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                .map(|d| d.with_timezone(&Local).date_naive());
            in_range(done, start)
        })
        .collect();

    Ok(InsightsReport {
        range,
        space_filter: space.map(str::to_string),
        project_filter: project.map(str::to_string),
        focus_quality: focus_quality(&counted),
        peak_hours: peak_hours(&counted),
        estimates: estimates(&tasks),
    })
}

/// "9–11am", "11am–1pm", "11pm–1am".
pub fn hour_window_label(start: u8) -> String {
    fn h(x: u8) -> (u8, &'static str) {
        let x = x % 24;
        let suffix = if x < 12 { "am" } else { "pm" };
        let h12 = match x % 12 {
            0 => 12,
            n => n,
        };
        (h12, suffix)
    }
    let (a, sa) = h(start);
    let (b, sb) = h(start + 2);
    if sa == sb {
        format!("{}–{}{}", a, b, sb)
    } else {
        format!("{}{}–{}{}", a, sa, b, sb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ActivityId, ProjectId, SessionId};

    #[allow(clippy::too_many_arguments)]
    fn sess(
        hour_utc: u32,
        day: u32,
        mins: u32,
        status: SessionStatus,
        planned: u32,
        paused: u32,
        pauses: u32,
        tz: Option<i32>,
    ) -> SessionRecord {
        SessionRecord {
            id: SessionId::new(),
            project_id: None,
            project_name: None,
            space: None,
            activity_id: None,
            activity_name: None,
            phase: PomodoroPhase::Work,
            status,
            planned_mins: planned,
            actual_secs: mins * 60,
            started_at: format!("2026-12-{:02}T{:02}:00:00+00:00", day, hour_utc),
            ended_at: None,
            notes: String::new(),
            source: "tui".into(),
            tz_offset_mins: tz,
            batch_id: None,
            batch_index: None,
            batch_total: None,
            pause_count: pauses,
            paused_secs: paused,
            adjusted_secs: 0,
            context_switches: 0,
        }
    }

    fn act(project: &str, est: u32, spent: u32) -> Activity {
        Activity {
            id: ActivityId::new(),
            project_id: ProjectId::new(),
            project_name: project.into(),
            name: "t".into(),
            estimated_pomodoros: est,
            completed: true,
            created_at: String::new(),
            completed_at: None,
            pomodoros_spent: spent,
            total_focus_mins: spent * 25,
        }
    }

    #[test]
    fn test_focus_quality_threshold_and_math() {
        let few: Vec<SessionRecord> = (0..4)
            .map(|_| sess(9, 1, 25, SessionStatus::Completed, 25, 0, 0, Some(0)))
            .collect();
        let refs: Vec<&SessionRecord> = few.iter().collect();
        let q = focus_quality(&refs);
        assert!(q.data.is_none());
        assert_eq!((q.have, q.need), (4, MIN_SESSIONS_QUALITY));

        let rows = [
            sess(9, 1, 25, SessionStatus::Completed, 25, 300, 1, Some(0)),
            sess(9, 2, 25, SessionStatus::Completed, 25, 0, 0, Some(0)),
            sess(9, 3, 25, SessionStatus::Completed, 25, 0, 0, Some(0)),
            sess(9, 4, 10, SessionStatus::Partial, 25, 300, 2, Some(0)),
            sess(9, 5, 60, SessionStatus::Completed, 0, 0, 0, Some(0)), // track: excluded from completion rate
        ];
        let refs: Vec<&SessionRecord> = rows.iter().collect();
        let q = focus_quality(&refs).data.unwrap();
        assert_eq!(q.active_secs, 145 * 60);
        assert_eq!(q.paused_secs, 600);
        assert_eq!(q.focus_ratio_pct, 94); // 8700 / 9300
        assert_eq!(q.pauses_per_session, 0.6);
        assert_eq!((q.completed, q.stopped_early), (3, 1));
        assert_eq!(q.completion_rate_pct, 75);
    }

    #[test]
    fn test_peak_hours_uses_session_offset() {
        // 07:00 UTC at +02:00 is 9am local. Ten sessions, mostly 9–10am local.
        let mut rows: Vec<SessionRecord> = (1..=8)
            .map(|d| sess(7, d, 30, SessionStatus::Completed, 25, 0, 0, Some(120)))
            .collect();
        rows.push(sess(
            8,
            9,
            30,
            SessionStatus::Completed,
            25,
            0,
            0,
            Some(120),
        )); // 10am local
        rows.push(sess(
            20,
            10,
            30,
            SessionStatus::Completed,
            25,
            0,
            0,
            Some(120),
        )); // 10pm local
        let refs: Vec<&SessionRecord> = rows.iter().collect();
        let p = peak_hours(&refs).data.unwrap();
        assert_eq!(p.by_hour[9], 240);
        assert_eq!(p.by_hour[10], 30);
        assert_eq!(p.best_window_start, 9);
        assert_eq!(p.best_window_pct, 90);
        assert_eq!(hour_window_label(p.best_window_start), "9–11am");
        assert_eq!(hour_window_label(11), "11am–1pm");
        assert_eq!(hour_window_label(23), "11pm–1am");
        assert_eq!(p.by_weekday.iter().sum::<u32>(), 300);
    }

    #[test]
    fn test_estimates_medians() {
        let tasks = [
            act("api", 2, 4),    // 2.0
            act("api", 2, 3),    // 1.5
            act("api", 4, 6),    // 1.5
            act("thesis", 4, 4), // 1.0
            act("thesis", 2, 1), // 0.5
        ];
        let refs: Vec<&Activity> = tasks.iter().collect();
        let e = estimates(&refs).data.unwrap();
        assert_eq!(e.overall_ratio, 1.5);
        assert_eq!(e.by_project[0].project, "api");
        assert_eq!(e.by_project[0].tasks, 3);
        assert_eq!(e.by_project[0].ratio, 1.5);
        assert_eq!(e.by_project[1].ratio, 0.8); // median(1.0, 0.5) = 0.75 → 0.8
        assert!(estimates(&refs[..2]).data.is_none());
    }

    #[test]
    fn test_build_on_empty_db_reports_thresholds() {
        let db = Database::open_in_memory().unwrap();
        let r = build(&db, StatsRange::Week, None, None).unwrap();
        assert!(r.focus_quality.data.is_none());
        assert_eq!(r.peak_hours.need, MIN_SESSIONS_PEAK);
        assert_eq!(r.estimates.have, 0);
    }
}
