use crate::config::Config;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PomodoroPhase {
    Work,
    ShortBreak,
    LongBreak,
}

impl PomodoroPhase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::ShortBreak => "short_break",
            Self::LongBreak => "long_break",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "short_break" => Self::ShortBreak,
            "long_break" => Self::LongBreak,
            _ => Self::Work,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Work => "Focusing",
            Self::ShortBreak => "Short Break",
            Self::LongBreak => "Long Break",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerStatus {
    Idle,
    Running,
    Paused,
}

impl TimerStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Paused => "paused",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TimerMode {
    #[default]
    Countdown,
    Track,
}

impl TimerMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Countdown => "timer",
            Self::Track => "track",
        }
    }

    pub fn is_track(&self) -> bool {
        matches!(self, Self::Track)
    }

    pub fn toggle(&self) -> Self {
        match self {
            Self::Countdown => Self::Track,
            Self::Track => Self::Countdown,
        }
    }
}

/// Data-carrying timer state machine: illegal states (like a running timer without a
/// monotonic deadline, or a paused timer without remaining duration) are unrepresentable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerState {
    Idle,
    Running {
        deadline: Instant,
        total: Duration,
    },
    Paused {
        remaining: Duration,
        total: Duration,
    },
    RunningTrack {
        started_at: Instant,
        prior_elapsed: Duration,
    },
    PausedTrack {
        elapsed: Duration,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionPlan {
    pub work_mins: u32,
    pub break_mins: u32,
    pub batches: u32,
}

impl SessionPlan {
    pub fn new(work_mins: u32, break_mins: u32, batches: u32) -> Self {
        Self {
            work_mins: work_mins.clamp(1, 120),
            break_mins: break_mins.clamp(1, 60),
            batches: batches.clamp(1, 24),
        }
    }

    pub fn label(&self) -> String {
        if self.batches > 1 {
            format!(
                "{}m × {}  ·  {}m break",
                self.work_mins, self.batches, self.break_mins
            )
        } else {
            format!("{}m × 1", self.work_mins)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerEvent {
    PhaseCompleted {
        finished_phase: PomodoroPhase,
        next_phase: PomodoroPhase,
        actual_secs: u32,
        batch_finished: bool,
    },
}

#[derive(Debug, Clone)]
pub struct PomodoroTimer {
    pub mode: TimerMode,
    pub phase: PomodoroPhase,
    pub state: TimerState,
    pub plan: SessionPlan,
    pub current_batch: u32,
}

impl PomodoroTimer {
    pub fn new(config: &Config) -> Self {
        let plan = SessionPlan::new(config.work_duration_mins, config.short_break_mins, 1);
        Self::with_plan(plan)
    }

    pub fn with_plan(plan: SessionPlan) -> Self {
        Self {
            mode: TimerMode::Countdown,
            phase: PomodoroPhase::Work,
            state: TimerState::Idle,
            plan,
            current_batch: 1,
        }
    }

    pub fn is_track(&self) -> bool {
        self.mode.is_track()
    }

    pub fn set_mode(&mut self, mode: TimerMode) {
        if matches!(self.state, TimerState::Idle) {
            self.mode = mode;
            self.phase = PomodoroPhase::Work;
            self.current_batch = 1;
        }
    }

    pub fn toggle_mode(&mut self) {
        self.set_mode(self.mode.toggle());
    }

    pub fn status(&self) -> TimerStatus {
        match self.state {
            TimerState::Idle => TimerStatus::Idle,
            TimerState::Running { .. } | TimerState::RunningTrack { .. } => TimerStatus::Running,
            TimerState::Paused { .. } | TimerState::PausedTrack { .. } => TimerStatus::Paused,
        }
    }

    pub fn total_duration(&self) -> Duration {
        match self.state {
            TimerState::Idle => {
                if self.mode.is_track() {
                    Duration::ZERO
                } else {
                    Duration::from_secs(u64::from(self.plan.work_mins) * 60)
                }
            }
            TimerState::Running { total, .. } | TimerState::Paused { total, .. } => total,
            TimerState::RunningTrack { .. } | TimerState::PausedTrack { .. } => Duration::ZERO,
        }
    }

    pub fn total_duration_secs(&self) -> u32 {
        self.total_duration().as_secs() as u32
    }

    pub fn time_remaining_at(&self, now: Instant) -> Duration {
        match self.state {
            TimerState::Idle => self.total_duration(),
            TimerState::Running { deadline, .. } => deadline.saturating_duration_since(now),
            TimerState::Paused { remaining, .. } => remaining,
            TimerState::RunningTrack { .. } | TimerState::PausedTrack { .. } => Duration::ZERO,
        }
    }

    pub fn time_remaining(&self) -> Duration {
        self.time_remaining_at(Instant::now())
    }

    pub fn time_remaining_secs(&self) -> u32 {
        let rem = self.time_remaining();
        let secs = rem.as_secs();
        let ceil = if rem.subsec_nanos() > 0 {
            secs.saturating_add(1)
        } else {
            secs
        };
        ceil.min(u64::from(self.total_duration_secs())) as u32
    }

    pub fn elapsed_at(&self, now: Instant) -> Duration {
        match self.state {
            TimerState::Idle => Duration::ZERO,
            TimerState::Running { .. } | TimerState::Paused { .. } => {
                let total = self.total_duration();
                let rem = self.time_remaining_at(now);
                total.saturating_sub(rem)
            }
            TimerState::RunningTrack {
                started_at,
                prior_elapsed,
            } => prior_elapsed + now.saturating_duration_since(started_at),
            TimerState::PausedTrack { elapsed } => elapsed,
        }
    }

    pub fn elapsed_secs(&self) -> u32 {
        self.elapsed_at(Instant::now()).as_secs() as u32
    }

    /// Seconds to display on the main clock: elapsed in Track mode, remaining in Timer mode.
    pub fn display_secs(&self) -> u32 {
        if self.mode.is_track() {
            self.elapsed_secs()
        } else {
            self.time_remaining_secs()
        }
    }

    /// Formats the active clock as `MM:SS` under 60 minutes, or `H:MM:SS` at 60+ minutes.
    pub fn format_clock_text(&self) -> String {
        let secs = self.display_secs();
        if secs >= 3600 {
            format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
        } else {
            format!("{:02}:{:02}", secs / 60, secs % 60)
        }
    }

    pub fn set_plan(&mut self, plan: SessionPlan) {
        self.plan = plan;
        if matches!(self.state, TimerState::Idle) {
            self.phase = PomodoroPhase::Work;
            self.current_batch = 1;
        }
    }

    pub fn start(&mut self) {
        self.start_at(Instant::now());
    }

    pub fn start_at(&mut self, now: Instant) {
        match self.state {
            TimerState::Idle => {
                self.phase = PomodoroPhase::Work;
                self.current_batch = 1;
                if self.mode.is_track() {
                    self.state = TimerState::RunningTrack {
                        started_at: now,
                        prior_elapsed: Duration::ZERO,
                    };
                } else {
                    let total = Duration::from_secs(u64::from(self.plan.work_mins) * 60);
                    self.state = TimerState::Running {
                        deadline: now + total,
                        total,
                    };
                }
            }
            TimerState::Paused { remaining, total } => {
                self.state = TimerState::Running {
                    deadline: now + remaining,
                    total,
                };
            }
            TimerState::PausedTrack { elapsed } => {
                self.state = TimerState::RunningTrack {
                    started_at: now,
                    prior_elapsed: elapsed,
                };
            }
            TimerState::Running { .. } | TimerState::RunningTrack { .. } => {}
        }
    }

    pub fn pause(&mut self) {
        self.pause_at(Instant::now());
    }

    pub fn pause_at(&mut self, now: Instant) {
        match self.state {
            TimerState::Running { deadline, total } => {
                let remaining = deadline.saturating_duration_since(now);
                self.state = TimerState::Paused { remaining, total };
            }
            TimerState::RunningTrack {
                started_at,
                prior_elapsed,
            } => {
                let elapsed = prior_elapsed + now.saturating_duration_since(started_at);
                self.state = TimerState::PausedTrack { elapsed };
            }
            _ => {}
        }
    }

    pub fn resume(&mut self) {
        self.resume_at(Instant::now());
    }

    pub fn resume_at(&mut self, now: Instant) {
        match self.state {
            TimerState::Paused { remaining, total } => {
                self.state = TimerState::Running {
                    deadline: now + remaining,
                    total,
                };
            }
            TimerState::PausedTrack { elapsed } => {
                self.state = TimerState::RunningTrack {
                    started_at: now,
                    prior_elapsed: elapsed,
                };
            }
            _ => {}
        }
    }

    pub fn toggle_pause(&mut self) {
        self.toggle_pause_at(Instant::now());
    }

    pub fn toggle_pause_at(&mut self, now: Instant) {
        match self.state {
            TimerState::Running { .. } | TimerState::RunningTrack { .. } => self.pause_at(now),
            TimerState::Paused { .. } | TimerState::PausedTrack { .. } => self.resume_at(now),
            TimerState::Idle => self.start_at(now),
        }
    }

    pub fn stop_to_idle(&mut self) -> u32 {
        let spent = self.elapsed_secs();
        self.state = TimerState::Idle;
        self.phase = PomodoroPhase::Work;
        self.current_batch = 1;
        spent
    }

    /// Extends (`delta_secs > 0`) or trims (`delta_secs < 0`) the active phase without stopping.
    /// Keeps at least 60s remaining when trimming and caps total duration at 180 minutes.
    pub fn adjust_remaining(&mut self, delta_secs: i64) -> bool {
        self.adjust_remaining_at(Instant::now(), delta_secs)
    }

    pub fn adjust_remaining_at(&mut self, now: Instant, delta_secs: i64) -> bool {
        const MAX_TOTAL: Duration = Duration::from_secs(180 * 60);
        const MIN_REMAINING: Duration = Duration::from_secs(60);

        match self.state {
            TimerState::Idle | TimerState::RunningTrack { .. } | TimerState::PausedTrack { .. } => {
                false
            }
            TimerState::Running { deadline, total } => {
                let rem = deadline.saturating_duration_since(now);
                if delta_secs >= 0 {
                    let add = Duration::from_secs(delta_secs as u64);
                    let headroom = MAX_TOTAL.saturating_sub(total);
                    let actual_add = add.min(headroom);
                    if actual_add.is_zero() {
                        return false;
                    }
                    self.state = TimerState::Running {
                        deadline: now + rem + actual_add,
                        total: total + actual_add,
                    };
                    true
                } else {
                    let sub = Duration::from_secs(delta_secs.unsigned_abs());
                    let new_rem = rem.saturating_sub(sub).max(MIN_REMAINING).min(rem);
                    let actual_sub = rem.saturating_sub(new_rem);
                    if actual_sub.is_zero() {
                        return false;
                    }
                    self.state = TimerState::Running {
                        deadline: now + new_rem,
                        total: total.saturating_sub(actual_sub).max(new_rem),
                    };
                    true
                }
            }
            TimerState::Paused { remaining, total } => {
                if delta_secs >= 0 {
                    let add = Duration::from_secs(delta_secs as u64);
                    let headroom = MAX_TOTAL.saturating_sub(total);
                    let actual_add = add.min(headroom);
                    if actual_add.is_zero() {
                        return false;
                    }
                    self.state = TimerState::Paused {
                        remaining: remaining + actual_add,
                        total: total + actual_add,
                    };
                    true
                } else {
                    let sub = Duration::from_secs(delta_secs.unsigned_abs());
                    let new_rem = remaining
                        .saturating_sub(sub)
                        .max(MIN_REMAINING)
                        .min(remaining);
                    let actual_sub = remaining.saturating_sub(new_rem);
                    if actual_sub.is_zero() {
                        return false;
                    }
                    self.state = TimerState::Paused {
                        remaining: new_rem,
                        total: total.saturating_sub(actual_sub).max(new_rem),
                    };
                    true
                }
            }
        }
    }

    /// Smooth fractional progress in `[0.0, 1.0]` driven by monotonic `Instant`
    /// so the 8× sub-cell progress bar glides fluidly between seconds.
    pub fn progress_ratio_at(&self, now: Instant) -> f64 {
        let total = self.total_duration().as_secs_f64();
        if total <= 0.0 {
            return 0.0;
        }
        (self.elapsed_at(now).as_secs_f64() / total).clamp(0.0, 1.0)
    }

    pub fn progress_ratio(&self) -> f64 {
        self.progress_ratio_at(Instant::now())
    }

    pub fn formatted_time(&self) -> (u32, u32) {
        let rem = self.time_remaining_secs();
        (rem / 60, rem % 60)
    }

    pub fn tick(&mut self, config: &Config) -> Option<TimerEvent> {
        self.tick_at(Instant::now(), config)
    }

    pub fn tick_at(&mut self, now: Instant, config: &Config) -> Option<TimerEvent> {
        let TimerState::Running { deadline, total } = self.state else {
            return None;
        };

        if now < deadline {
            return None;
        }

        let finished_phase = self.phase;
        let actual_secs = total.as_secs() as u32;
        let (next_phase, batch_finished) = self.advance_after_completion_at(now, config);
        Some(TimerEvent::PhaseCompleted {
            finished_phase,
            next_phase,
            actual_secs,
            batch_finished,
        })
    }

    fn advance_after_completion_at(
        &mut self,
        now: Instant,
        config: &Config,
    ) -> (PomodoroPhase, bool) {
        match self.phase {
            PomodoroPhase::Work => {
                if self.current_batch >= self.plan.batches {
                    self.state = TimerState::Idle;
                    self.phase = PomodoroPhase::Work;
                    self.current_batch = 1;
                    (PomodoroPhase::Work, true)
                } else {
                    let next = if self
                        .current_batch
                        .is_multiple_of(config.long_break_interval)
                        && self.plan.batches > config.long_break_interval
                    {
                        PomodoroPhase::LongBreak
                    } else {
                        PomodoroPhase::ShortBreak
                    };
                    let break_mins = match next {
                        PomodoroPhase::LongBreak => config.long_break_mins,
                        _ => self.plan.break_mins,
                    };
                    let total = Duration::from_secs(u64::from(break_mins) * 60);
                    self.phase = next;
                    self.state = if config.auto_start_breaks {
                        TimerState::Running {
                            deadline: now + total,
                            total,
                        }
                    } else {
                        TimerState::Paused {
                            remaining: total,
                            total,
                        }
                    };
                    (next, false)
                }
            }
            PomodoroPhase::ShortBreak | PomodoroPhase::LongBreak => {
                self.current_batch = (self.current_batch + 1).min(self.plan.batches);
                self.phase = PomodoroPhase::Work;
                let total = Duration::from_secs(u64::from(self.plan.work_mins) * 60);
                self.state = if config.auto_start_work {
                    TimerState::Running {
                        deadline: now + total,
                        total,
                    }
                } else {
                    TimerState::Paused {
                        remaining: total,
                        total,
                    }
                };
                (PomodoroPhase::Work, false)
            }
        }
    }

    pub fn skip(&mut self, config: &Config) -> (PomodoroPhase, u32, bool) {
        let now = Instant::now();
        let skipped_phase = self.phase;
        let spent = self.elapsed_at(now).as_secs() as u32;
        let (_, batch_finished) = self.advance_after_completion_at(now, config);
        (skipped_phase, spent, batch_finished)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_two_batch_plan_transitions() {
        let cfg = Config {
            auto_start_breaks: true,
            auto_start_work: true,
            ..Default::default()
        };
        let mut timer = PomodoroTimer::with_plan(SessionPlan::new(25, 5, 2));
        let t0 = Instant::now();
        timer.start_at(t0);
        assert_eq!(timer.status(), TimerStatus::Running);
        assert_eq!(timer.current_batch, 1);

        // Mid-session: no completion yet
        assert!(timer.tick_at(t0 + Duration::from_secs(600), &cfg).is_none());

        // Complete Work #1 at t0 + 1500s
        let t1 = t0 + Duration::from_secs(1500);
        let ev = timer.tick_at(t1, &cfg).unwrap();
        assert_eq!(
            ev,
            TimerEvent::PhaseCompleted {
                finished_phase: PomodoroPhase::Work,
                next_phase: PomodoroPhase::ShortBreak,
                actual_secs: 1500,
                batch_finished: false,
            }
        );
        assert_eq!(timer.phase, PomodoroPhase::ShortBreak);
        assert_eq!(timer.time_remaining_at(t1), Duration::from_secs(300));

        // Finish Break at t1 + 300s
        let t2 = t1 + Duration::from_secs(300);
        let ev2 = timer.tick_at(t2, &cfg).unwrap();
        assert_eq!(
            ev2,
            TimerEvent::PhaseCompleted {
                finished_phase: PomodoroPhase::ShortBreak,
                next_phase: PomodoroPhase::Work,
                actual_secs: 300,
                batch_finished: false,
            }
        );
        assert_eq!(timer.phase, PomodoroPhase::Work);
        assert_eq!(timer.current_batch, 2);

        // Finish Work #2 -> Batch finished -> Idle
        let t3 = t2 + Duration::from_secs(1500);
        let ev3 = timer.tick_at(t3, &cfg).unwrap();
        assert_eq!(
            ev3,
            TimerEvent::PhaseCompleted {
                finished_phase: PomodoroPhase::Work,
                next_phase: PomodoroPhase::Work,
                actual_secs: 1500,
                batch_finished: true,
            }
        );
        assert_eq!(timer.status(), TimerStatus::Idle);
    }

    #[test]
    fn test_monotonic_fractional_progress_and_pause_resume() {
        let mut timer = PomodoroTimer::with_plan(SessionPlan::new(1, 5, 1));
        let t0 = Instant::now();
        timer.start_at(t0);

        // At 15.5 seconds of a 60s session, fractional progress is > 0.25 and < 0.26
        let t_mid = t0 + Duration::from_millis(15_500);
        let ratio = timer.progress_ratio_at(t_mid);
        assert!(ratio > 0.258 && ratio < 0.259, "ratio was {}", ratio);

        // Pause freezes exact remaining duration regardless of wall time passing
        timer.pause_at(t_mid);
        assert_eq!(timer.status(), TimerStatus::Paused);
        let rem_when_paused = timer.time_remaining_at(t_mid + Duration::from_secs(999));
        assert_eq!(rem_when_paused, Duration::from_millis(44_500));

        // Resume preserves exact remaining time
        let t_resume = t_mid + Duration::from_secs(120);
        timer.resume_at(t_resume);
        assert_eq!(timer.status(), TimerStatus::Running);
        assert_eq!(
            timer.time_remaining_at(t_resume + Duration::from_millis(4_500)),
            Duration::from_secs(40)
        );
    }

    #[test]
    fn test_adjust_remaining_extend_and_trim() {
        let mut timer = PomodoroTimer::with_plan(SessionPlan::new(25, 5, 1));
        let t0 = Instant::now();
        assert!(!timer.adjust_remaining_at(t0, 300)); // Idle -> no-op

        timer.start_at(t0);
        // Extend by +5m -> 30m total
        assert!(timer.adjust_remaining_at(t0, 300));
        assert_eq!(timer.time_remaining_at(t0), Duration::from_secs(30 * 60));
        assert_eq!(timer.total_duration(), Duration::from_secs(30 * 60));

        // Trim by -5m -> back to 25m
        assert!(timer.adjust_remaining_at(t0, -300));
        assert_eq!(timer.time_remaining_at(t0), Duration::from_secs(25 * 60));

        // Trimming near end clamps cleanly to 60s minimum
        let t_near_end = t0 + Duration::from_secs(23 * 60);
        assert!(timer.adjust_remaining_at(t_near_end, -300));
        assert_eq!(timer.time_remaining_at(t_near_end), Duration::from_secs(60));
    }

    #[test]
    fn test_auto_start_work_false_pauses_after_break() {
        let cfg = Config {
            auto_start_breaks: true,
            auto_start_work: false,
            ..Default::default()
        };
        let mut timer = PomodoroTimer::with_plan(SessionPlan::new(25, 5, 2));
        let t0 = Instant::now();
        timer.start_at(t0);

        // Complete Work #1 -> enters ShortBreak running
        let t1 = t0 + Duration::from_secs(1500);
        timer.tick_at(t1, &cfg).unwrap();
        assert_eq!(timer.phase, PomodoroPhase::ShortBreak);
        assert_eq!(timer.status(), TimerStatus::Running);

        // Complete ShortBreak -> enters Work #2 PAUSED (respecting auto_start_work: false)
        let t2 = t1 + Duration::from_secs(300);
        timer.tick_at(t2, &cfg).unwrap();
        assert_eq!(timer.phase, PomodoroPhase::Work);
        assert_eq!(timer.current_batch, 2);
        assert_eq!(timer.status(), TimerStatus::Paused);
        assert_eq!(timer.time_remaining_at(t2), Duration::from_secs(1500));
    }

    #[test]
    fn test_track_mode_start_pause_resume_and_hms() {
        let cfg = Config::default();
        let mut timer = PomodoroTimer::with_plan(SessionPlan::new(25, 5, 1));
        timer.set_mode(TimerMode::Track);
        assert!(timer.is_track());
        assert_eq!(timer.format_clock_text(), "00:00");

        let t0 = Instant::now();
        timer.start_at(t0);
        assert_eq!(timer.status(), TimerStatus::Running);
        assert!(timer
            .tick_at(t0 + Duration::from_secs(4000), &cfg)
            .is_none());
        assert!(!timer.adjust_remaining_at(t0, 300));

        // Pause after 75s
        let t1 = t0 + Duration::from_secs(75);
        timer.pause_at(t1);
        assert_eq!(timer.status(), TimerStatus::Paused);
        assert_eq!(
            timer.elapsed_at(t1 + Duration::from_secs(500)),
            Duration::from_secs(75)
        );

        // Resume and run another 3540s -> 3615s total = 1:00:15
        let t2 = t1 + Duration::from_secs(500);
        timer.resume_at(t2);
        let t3 = t2 + Duration::from_secs(3540);
        assert_eq!(timer.elapsed_at(t3), Duration::from_secs(3615));
    }
}
