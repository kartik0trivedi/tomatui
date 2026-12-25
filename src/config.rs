use crate::theme::ThemeChoice;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub work_duration_mins: u32,
    pub short_break_mins: u32,
    pub long_break_mins: u32,
    pub long_break_interval: u32,
    pub auto_start_breaks: bool,
    pub auto_start_work: bool,
    pub sound_enabled: bool,
    pub desktop_notifications: bool,
    pub transparent_background: bool,
    pub theme: ThemeChoice,
    pub calendar_feed_enabled: bool,
    pub calendar_feed_port: u16,
    /// First day of the week for weekly goals: 0 = Monday … 6 = Sunday.
    pub week_start: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            work_duration_mins: 25,
            short_break_mins: 5,
            long_break_mins: 15,
            long_break_interval: 4,
            auto_start_breaks: true,
            auto_start_work: false,
            sound_enabled: true,
            desktop_notifications: true,
            transparent_background: true,
            theme: ThemeChoice::default(),
            calendar_feed_enabled: false,
            calendar_feed_port: crate::ics_server::DEFAULT_CALENDAR_PORT,
            week_start: 0,
        }
    }
}

impl Config {
    pub fn sanitize(&mut self) {
        self.work_duration_mins = self.work_duration_mins.clamp(1, 120);
        self.short_break_mins = self.short_break_mins.clamp(1, 60);
        self.long_break_mins = self.long_break_mins.clamp(1, 90);
        self.long_break_interval = self.long_break_interval.clamp(1, 24);
        self.week_start %= 7;
        if self.calendar_feed_port < 1024 {
            self.calendar_feed_port = crate::ics_server::DEFAULT_CALENDAR_PORT;
        }
    }
}

/// Automatic backup settings. Stored under their own `app_config` key (not in
/// `Config`) so the CLI and the TUI's Settings screen can each change them
/// without one overwriting the other's edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupSettings {
    /// Take a daily SQLite snapshot when the TUI launches.
    pub enabled: bool,
    /// Number of automatic snapshots to keep (manual backups are never pruned).
    pub keep: u32,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            keep: 7,
        }
    }
}

impl BackupSettings {
    pub const MAX_KEEP: u32 = 365;

    pub fn sanitize(&mut self) {
        self.keep = self.keep.clamp(1, Self::MAX_KEEP);
    }
}
