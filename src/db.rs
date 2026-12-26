use crate::config::Config;
use crate::ids::{ActivityId, ProjectId, SessionId};
use crate::timer::PomodoroPhase;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Utc};
use directories::ProjectDirs;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    InProgress,
    Completed,
    Partial,
    Skipped,
}

impl SessionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Partial => "partial",
            Self::Skipped => "skipped",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "in_progress" => Self::InProgress,
            "partial" => Self::Partial,
            "skipped" => Self::Skipped,
            _ => Self::Completed,
        }
    }

    pub fn parse_user(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "completed" | "done" => Some(Self::Completed),
            "partial" => Some(Self::Partial),
            "skipped" | "skip" => Some(Self::Skipped),
            "in_progress" | "running" => Some(Self::InProgress),
            _ => None,
        }
    }

    pub fn next_editable(&self) -> Self {
        match self {
            Self::Completed => Self::Partial,
            Self::Partial => Self::Skipped,
            Self::Skipped | Self::InProgress => Self::Completed,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub space: Option<String>,
    pub color: Option<String>,
    pub archived: bool,
    pub created_at: String,
    pub total_focus_mins: u32,
    pub session_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity {
    pub id: ActivityId,
    pub project_id: ProjectId,
    pub project_name: String,
    pub name: String,
    pub estimated_pomodoros: u32,
    pub completed: bool,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub pomodoros_spent: u32,
    pub total_focus_mins: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: SessionId,
    pub project_id: Option<ProjectId>,
    pub project_name: Option<String>,
    pub space: Option<String>,
    pub activity_id: Option<ActivityId>,
    pub activity_name: Option<String>,
    pub phase: PomodoroPhase,
    pub status: SessionStatus,
    pub planned_mins: u32,
    pub actual_secs: u32,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub notes: String,
    pub source: String,
    pub tz_offset_mins: Option<i32>,
    pub batch_id: Option<String>,
    pub batch_index: Option<u32>,
    pub batch_total: Option<u32>,
    pub pause_count: u32,
    pub paused_secs: u32,
    pub adjusted_secs: i32,
    pub context_switches: u32,
}

#[derive(Debug, Clone)]
pub struct SessionStartMeta {
    pub source: String,
    pub batch_id: Option<String>,
    pub batch_index: Option<u32>,
    pub batch_total: Option<u32>,
}

impl Default for SessionStartMeta {
    fn default() -> Self {
        Self {
            source: "tui".to_string(),
            batch_id: None,
            batch_index: None,
            batch_total: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SessionFinishMeta {
    pub pause_count: u32,
    pub paused_secs: u32,
    pub adjusted_secs: i32,
    pub context_switches: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventRecord {
    pub id: i64,
    pub session_id: Option<SessionId>,
    pub event_type: String,
    pub delta_secs: Option<i64>,
    pub tz_offset_mins: Option<i32>,
    pub metadata: Option<serde_json::Value>,
    pub occurred_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct EventFilter {
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub event_type: Option<String>,
    pub session_prefix: Option<String>,
    pub limit: Option<usize>,
}

pub fn local_tz_offset_mins() -> i32 {
    Local::now().offset().local_minus_utc() / 60
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalEnv {
    pub terminal: String,
    pub term_program: Option<String>,
    pub bundle_id: Option<String>,
    pub multiplexer: Option<String>,
    pub ssh: bool,
}

/// Detects the host terminal / IDE from standard inherited environment variables
/// (zero permissions, zero external deps, ~1 µs).
pub fn detect_terminal_env() -> TerminalEnv {
    let env_opt = |k: &str| {
        std::env::var(k)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    resolve_terminal_env(
        env_opt("__CFBundleIdentifier"),
        env_opt("TERM_PROGRAM"),
        env_opt("KITTY_WINDOW_ID").is_some(),
        env_opt("ALACRITTY_WINDOW_ID").is_some() || env_opt("ALACRITTY_LOG").is_some(),
        env_opt("WT_SESSION").is_some(),
        env_opt("TMUX").is_some(),
        env_opt("ZELLIJ").is_some(),
        env_opt("SSH_CONNECTION").is_some() || env_opt("SSH_TTY").is_some(),
    )
}

#[allow(clippy::too_many_arguments)]
fn resolve_terminal_env(
    bundle_id: Option<String>,
    term_program: Option<String>,
    has_kitty: bool,
    has_alacritty: bool,
    has_wt: bool,
    has_tmux: bool,
    has_zellij: bool,
    ssh: bool,
) -> TerminalEnv {
    let from_bundle = bundle_id.as_deref().and_then(|b| {
        let lower = b.to_ascii_lowercase();
        if lower.contains("ghostty") {
            Some("Ghostty")
        } else if lower == "com.apple.terminal" {
            Some("Apple Terminal")
        } else if lower.contains("iterm2") {
            Some("iTerm2")
        } else if lower.contains("wezterm") {
            Some("WezTerm")
        } else if lower.contains("kitty") {
            Some("Kitty")
        } else if lower.contains("alacritty") {
            Some("Alacritty")
        } else if lower.contains("vscodium") {
            Some("VSCodium")
        } else if lower.contains("antigravity") {
            Some("Antigravity")
        } else if lower.contains("cursor") || lower.contains("todesktop") {
            Some("Cursor")
        } else if lower.contains("com.microsoft.vscode") {
            Some("VS Code")
        } else if lower.contains("warp") {
            Some("Warp")
        } else if lower.contains("zed") {
            Some("Zed")
        } else {
            None
        }
    });

    let terminal = if let Some(name) = from_bundle {
        name.to_string()
    } else if let Some(ref tp) = term_program {
        match tp.to_ascii_lowercase().as_str() {
            "ghostty" => "Ghostty".to_string(),
            "apple_terminal" => "Apple Terminal".to_string(),
            "iterm.app" => "iTerm2".to_string(),
            "wezterm" => "WezTerm".to_string(),
            "warpterminal" => "Warp".to_string(),
            "vscode" => "VS Code".to_string(),
            _ => tp.clone(),
        }
    } else if has_kitty {
        "Kitty".to_string()
    } else if has_alacritty {
        "Alacritty".to_string()
    } else if has_wt {
        "Windows Terminal".to_string()
    } else {
        "unknown".to_string()
    };

    let multiplexer = if has_tmux {
        Some("tmux".to_string())
    } else if has_zellij {
        Some("zellij".to_string())
    } else {
        None
    };

    TerminalEnv {
        terminal,
        term_program,
        bundle_id,
        multiplexer,
        ssh,
    }
}

impl SessionRecord {
    pub fn short_id(&self) -> &str {
        self.id.short()
    }

    pub fn actual_mins(&self) -> u32 {
        (self.actual_secs + 30) / 60
    }

    pub fn is_track(&self) -> bool {
        self.source.starts_with("track")
            || (self.phase == PomodoroPhase::Work && self.planned_mins == 0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SessionFilter {
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub space: Option<String>,
    pub project: Option<String>,
    pub unassigned_only: bool,
    pub work_only: bool,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatsRange {
    Today,
    Week,
    Month,
    Year,
    All,
}

impl StatsRange {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Week => "7 Days",
            Self::Month => "30 Days",
            Self::Year => "Year",
            Self::All => "All Time",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            Self::Today => Self::Week,
            Self::Week => Self::Month,
            Self::Month => Self::Year,
            Self::Year => Self::All,
            Self::All => Self::Today,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            Self::Today => Self::All,
            Self::Week => Self::Today,
            Self::Month => Self::Week,
            Self::Year => Self::Month,
            Self::All => Self::Year,
        }
    }

    /// Every range, in the order `next` cycles through them.
    pub const ALL: [StatsRange; 5] = [Self::Today, Self::Week, Self::Month, Self::Year, Self::All];

    /// First local day included in the range (`None` = all time).
    pub fn start_date(&self, today: NaiveDate) -> Option<NaiveDate> {
        match self {
            Self::Today => Some(today),
            Self::Week => Some(today - Duration::days(6)),
            Self::Month => Some(today - Duration::days(29)),
            Self::Year => Some(today - Duration::days(364)),
            Self::All => None,
        }
    }

    pub fn parse_user(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "today" | "1d" => Some(Self::Today),
            "week" | "7d" => Some(Self::Week),
            "month" | "30d" => Some(Self::Month),
            "year" | "365d" => Some(Self::Year),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectBreakdown {
    pub project: String,
    pub space: Option<String>,
    pub sessions: u32,
    pub focus_mins: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityBreakdown {
    pub project: String,
    pub activity: String,
    pub sessions: u32,
    pub focus_mins: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayBucket {
    pub date: String,
    pub label: String,
    pub sessions: u32,
    pub focus_mins: u32,
}

/// How the range chart groups time: one bar per hour, day, week or month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartBucket {
    Hour,
    #[default]
    Day,
    Week,
    Month,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatsReport {
    pub range: StatsRange,
    pub space_filter: Option<String>,
    pub today_sessions: u32,
    pub today_focus_mins: u32,
    pub range_sessions: u32,
    pub range_focus_mins: u32,
    pub current_streak_days: u32,
    pub best_streak_days: u32,
    pub unassigned_sessions: u32,
    pub last_7_days: Vec<DayBucket>,
    /// Focus time across the selected range, bucketed by `chart_bucket`.
    #[serde(default)]
    pub chart: Vec<DayBucket>,
    #[serde(default)]
    pub chart_bucket: ChartBucket,
    pub by_project: Vec<ProjectBreakdown>,
    pub by_activity: Vec<ActivityBreakdown>,
}

/// Activity entry in a bulk import payload: either `"Lit review"` or `{"name": "Lit review", "est": 4}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ImportActivityEntry {
    Name(String),
    Detailed {
        name: String,
        #[serde(default = "default_import_est")]
        est: u32,
    },
}

fn default_import_est() -> u32 {
    1
}

impl ImportActivityEntry {
    pub fn name_and_est(&self) -> (&str, u32) {
        match self {
            Self::Name(n) => (n.as_str(), 1),
            Self::Detailed { name, est } => (name.as_str(), (*est).max(1)),
        }
    }
}

/// Project entry in a bulk import payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportProjectEntry {
    #[serde(alias = "project")]
    pub name: String,
    #[serde(default)]
    pub space: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub activities: Vec<ImportActivityEntry>,
}

/// Bulk import JSON document: either `{ "spaces": [...], "projects": [...] }` or `[ { ... }, ... ]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ImportPayload {
    Bundle {
        #[serde(default)]
        spaces: Vec<String>,
        #[serde(default)]
        projects: Vec<ImportProjectEntry>,
    },
    Projects(Vec<ImportProjectEntry>),
}

impl ImportPayload {
    pub fn into_parts(self) -> (Vec<String>, Vec<ImportProjectEntry>) {
        match self {
            Self::Bundle { spaces, projects } => (spaces, projects),
            Self::Projects(projects) => (Vec::new(), projects),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportSummary {
    pub dry_run: bool,
    pub spaces_processed: usize,
    pub projects_processed: usize,
    pub activities_processed: usize,
    pub spaces: Vec<String>,
    pub projects: Vec<String>,
}

pub struct Database {
    conn: Connection,
    path: PathBuf,
}

impl Database {
    pub fn pointer_file_path() -> Option<PathBuf> {
        ProjectDirs::from("com", "tomatui", "tomatui").map(|d| d.config_dir().join("db_path.txt"))
    }

    pub fn platform_default_path() -> PathBuf {
        if let Some(proj_dirs) = ProjectDirs::from("com", "tomatui", "tomatui") {
            return proj_dirs.data_dir().join("tomatui.db");
        }
        if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
            return PathBuf::from(home).join(".local/share/tomatui/tomatui.db");
        }
        PathBuf::from("./tomatui.db")
    }

    pub fn read_custom_db_path() -> Option<PathBuf> {
        let ptr = Self::pointer_file_path()?;
        let raw = std::fs::read_to_string(ptr).ok()?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(Self::expand_tilde(trimmed))
        }
    }

    pub fn save_custom_db_path(path: Option<&Path>) -> std::io::Result<()> {
        let Some(ptr) = Self::pointer_file_path() else {
            return Ok(());
        };
        if let Some(p) = path {
            if let Some(parent) = ptr.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(ptr, p.to_string_lossy().as_bytes())
        } else if ptr.exists() {
            std::fs::remove_file(ptr)
        } else {
            Ok(())
        }
    }

    pub fn expand_tilde(input: &str) -> PathBuf {
        let trimmed = input.trim();
        if trimmed == "~" {
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home);
            }
        } else if let Some(rest) = trimmed.strip_prefix("~/") {
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home).join(rest);
            }
        }
        PathBuf::from(trimmed)
    }

    pub fn display_short_path(path: &Path) -> String {
        let full = path.to_string_lossy().to_string();
        if let Some(home) = std::env::var_os("HOME") {
            let home_s = home.to_string_lossy();
            if !home_s.is_empty() && full.starts_with(home_s.as_ref()) {
                return format!("~{}", &full[home_s.len()..]);
            }
        }
        full
    }

    pub fn default_path() -> PathBuf {
        if let Ok(env_path) = std::env::var("TOMATUI_DB") {
            if !env_path.trim().is_empty() {
                return Self::expand_tilde(&env_path);
            }
        }
        if let Some(custom) = Self::read_custom_db_path() {
            return custom;
        }
        Self::platform_default_path()
    }

    /// Switches to a new SQLite database path (or resets to platform default if blank).
    /// Flushes WAL and copies existing data when the destination file does not yet exist.
    pub fn relocate(&self, target_input: &str) -> Result<Self, String> {
        let trimmed = target_input.trim();
        let (target, save_ptr) = if trimmed.is_empty() {
            (Self::platform_default_path(), false)
        } else {
            let mut p = Self::expand_tilde(trimmed);
            if p.is_dir() || trimmed.ends_with('/') {
                p = p.join("tomatui.db");
            }
            (p, true)
        };

        if target == self.path {
            return Self::open(&target).map_err(|e| e.to_string());
        }

        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }

        // Flush WAL into the main DB file before copying so no recent rows are left behind
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");

        if !target.exists() && self.path.exists() && self.path != Path::new(":memory:") {
            std::fs::copy(&self.path, &target).map_err(|e| format!("Failed to copy DB: {}", e))?;
        }

        let new_db = Self::open(&target).map_err(|e| format!("Failed to open DB: {}", e))?;
        if save_ptr {
            Self::save_custom_db_path(Some(&target)).map_err(|e| e.to_string())?;
        } else {
            Self::save_custom_db_path(None).map_err(|e| e.to_string())?;
        }
        Ok(new_db)
    }

    pub fn open_default() -> rusqlite::Result<Self> {
        Self::open(Self::default_path())
    }

    pub fn open<P: AsRef<Path>>(path: P) -> rusqlite::Result<Self> {
        let path_buf = path.as_ref().to_path_buf();
        if let Some(parent) = path_buf.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let conn = Connection::open(&path_buf)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        let db = Self {
            conn,
            path: path_buf,
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn,
            path: PathBuf::from(":memory:"),
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes a consistent snapshot of the live database to `dst` using SQLite's
    /// online backup API (safe while the TUI or other CLI calls are writing).
    pub fn backup_to(&self, dst: &Path) -> rusqlite::Result<()> {
        self.conn.backup(
            rusqlite::MAIN_DB,
            dst,
            None::<fn(rusqlite::backup::Progress)>,
        )
    }

    /// Replaces the database contents with the snapshot at `src`, then re-runs
    /// migrations so older backups are upgraded to the current schema.
    pub fn restore_from(&self, src: &Path) -> rusqlite::Result<()> {
        if self.path == Path::new(":memory:") {
            return Err(rusqlite::Error::InvalidPath(self.path.clone()));
        }
        let mut target = Connection::open(&self.path)?;
        target.execute_batch("PRAGMA busy_timeout = 5000;")?;
        target.restore(
            rusqlite::MAIN_DB,
            src,
            None::<fn(rusqlite::backup::Progress)>,
        )?;
        drop(target);
        self.migrate()?;
        Ok(())
    }

    fn migrate(&self) -> rusqlite::Result<()> {
        let version: i32 = self
            .conn
            .query_row("PRAGMA user_version;", [], |row| row.get(0))?;
        if version < 1 {
            self.conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS projects (
                    id          TEXT PRIMARY KEY,
                    name        TEXT NOT NULL UNIQUE COLLATE NOCASE,
                    color       TEXT,
                    archived    INTEGER NOT NULL DEFAULT 0,
                    created_at  TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS activities (
                    id                  TEXT PRIMARY KEY,
                    project_id          TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                    name                TEXT NOT NULL,
                    estimated_pomodoros INTEGER NOT NULL DEFAULT 1,
                    completed           INTEGER NOT NULL DEFAULT 0,
                    created_at          TEXT NOT NULL,
                    UNIQUE(project_id, name COLLATE NOCASE)
                );

                CREATE TABLE IF NOT EXISTS sessions (
                    id           TEXT PRIMARY KEY,
                    project_id   TEXT REFERENCES projects(id) ON DELETE SET NULL,
                    activity_id  TEXT REFERENCES activities(id) ON DELETE SET NULL,
                    phase        TEXT NOT NULL CHECK (phase IN ('work', 'short_break', 'long_break')),
                    status       TEXT NOT NULL CHECK (status IN ('in_progress', 'completed', 'partial', 'skipped')),
                    planned_mins INTEGER NOT NULL,
                    actual_secs  INTEGER NOT NULL DEFAULT 0,
                    started_at   TEXT NOT NULL,
                    ended_at     TEXT,
                    notes        TEXT NOT NULL DEFAULT ''
                );

                CREATE TABLE IF NOT EXISTS app_config (
                    key   TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_sessions_started_at ON sessions(started_at);
                CREATE INDEX IF NOT EXISTS idx_sessions_project    ON sessions(project_id);
                CREATE INDEX IF NOT EXISTS idx_sessions_activity   ON sessions(activity_id);

                PRAGMA user_version = 1;",
            )?;
        }
        if version < 2 {
            self.conn.execute_batch(
                "ALTER TABLE projects ADD COLUMN space TEXT;
                 CREATE INDEX IF NOT EXISTS idx_projects_space ON projects(space);
                 PRAGMA user_version = 2;",
            )?;
        }
        if version < 3 {
            self.conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS spaces (
                    name       TEXT PRIMARY KEY COLLATE NOCASE,
                    created_at TEXT NOT NULL
                );
                INSERT OR IGNORE INTO spaces (name, created_at)
                SELECT DISTINCT TRIM(space), MIN(created_at)
                FROM projects
                WHERE space IS NOT NULL AND TRIM(space) != ''
                GROUP BY TRIM(space) COLLATE NOCASE;
                PRAGMA user_version = 3;",
            )?;
        }
        if version < 4 {
            self.conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN source TEXT NOT NULL DEFAULT 'tui';
                 ALTER TABLE sessions ADD COLUMN tz_offset_mins INTEGER;
                 ALTER TABLE sessions ADD COLUMN batch_id TEXT;
                 ALTER TABLE sessions ADD COLUMN batch_index INTEGER;
                 ALTER TABLE sessions ADD COLUMN batch_total INTEGER;
                 ALTER TABLE sessions ADD COLUMN pause_count INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE sessions ADD COLUMN paused_secs INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE sessions ADD COLUMN adjusted_secs INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE sessions ADD COLUMN context_switches INTEGER NOT NULL DEFAULT 0;

                 ALTER TABLE activities ADD COLUMN completed_at TEXT;

                 CREATE TABLE IF NOT EXISTS session_events (
                     id             INTEGER PRIMARY KEY AUTOINCREMENT,
                     session_id     TEXT REFERENCES sessions(id) ON DELETE CASCADE,
                     event_type     TEXT NOT NULL,
                     delta_secs     INTEGER,
                     tz_offset_mins INTEGER,
                     metadata_json  TEXT,
                     occurred_at    TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_session_events_session  ON session_events(session_id);
                 CREATE INDEX IF NOT EXISTS idx_session_events_occurred ON session_events(occurred_at);
                 CREATE INDEX IF NOT EXISTS idx_session_events_type     ON session_events(event_type);

                 PRAGMA user_version = 4;",
            )?;
        }
        Ok(())
    }

    // --- Config ---

    pub fn load_config(&self) -> Config {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM app_config WHERE key = 'config'",
                [],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();

        if let Some(json) = raw {
            if let Ok(mut cfg) = serde_json::from_str::<Config>(&json) {
                cfg.sanitize();
                return cfg;
            }
        }
        Config::default()
    }

    pub fn save_config(&self, config: &Config) -> rusqlite::Result<()> {
        let mut clean = config.clone();
        clean.sanitize();
        let json = serde_json::to_string(&clean).unwrap_or_else(|_| "{}".to_string());
        self.conn.execute(
            "INSERT INTO app_config (key, value) VALUES ('config', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    fn load_config_key<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM app_config WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        raw.and_then(|json| serde_json::from_str(&json).ok())
    }

    fn save_config_key<T: Serialize>(&self, key: &str, value: &T) -> rusqlite::Result<()> {
        let json = serde_json::to_string(value).unwrap_or_else(|_| "null".to_string());
        self.conn.execute(
            "INSERT INTO app_config (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, json],
        )?;
        Ok(())
    }

    /// Lifecycle hooks, read fresh from the database on every call so hooks
    /// added from the CLI apply to an already-running TUI immediately.
    pub fn load_hooks(&self) -> Vec<crate::hooks::HookSpec> {
        self.load_config_key("hooks").unwrap_or_default()
    }

    pub fn save_hooks(&self, hooks: &[crate::hooks::HookSpec]) -> rusqlite::Result<()> {
        let clean: Vec<_> = hooks
            .iter()
            .filter(|h| !h.command.trim().is_empty())
            .cloned()
            .collect();
        self.save_config_key("hooks", &clean)
    }

    /// Goals, stored under their own key (edited from the Goals tab, CLI and MCP).
    pub fn load_goals(&self) -> Vec<crate::goals::Goal> {
        self.load_config_key("goals").unwrap_or_default()
    }

    pub fn save_goals(&self, goals: &[crate::goals::Goal]) -> rusqlite::Result<()> {
        self.save_config_key("goals", &goals)
    }

    /// Whether `goal_reached` was already recorded for this goal in this period.
    pub fn goal_reached_recorded(&self, goal_id: &str, period_key: &str) -> rusqlite::Result<bool> {
        self.conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM session_events
                WHERE event_type = ?1
                  AND json_extract(metadata_json, '$.goal_id') = ?2
                  AND json_extract(metadata_json, '$.period_key') = ?3)",
            params![crate::goals::GOAL_REACHED_EVENT, goal_id, period_key],
            |r| r.get(0),
        )
    }

    pub fn load_backup_settings(&self) -> crate::config::BackupSettings {
        let mut s: crate::config::BackupSettings =
            self.load_config_key("backup").unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn save_backup_settings(
        &self,
        settings: &crate::config::BackupSettings,
    ) -> rusqlite::Result<()> {
        let mut clean = *settings;
        clean.sanitize();
        self.save_config_key("backup", &clean)
    }

    pub fn save_last_context(
        &self,
        project_id: Option<&ProjectId>,
        activity_id: Option<&ActivityId>,
    ) -> rusqlite::Result<()> {
        let payload = serde_json::json!({
            "project_id": project_id,
            "activity_id": activity_id,
        });
        let json = payload.to_string();
        self.conn.execute(
            "INSERT INTO app_config (key, value) VALUES ('last_context', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    /// Restores the last used active project and open activity (ignoring archived projects
    /// or completed activities so startup stays clean).
    pub fn load_last_context(&self) -> (Option<Project>, Option<Activity>) {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM app_config WHERE key = 'last_context'",
                [],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let Some(json) = raw else {
            return (None, None);
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&json) else {
            return (None, None);
        };
        let proj = val
            .get("project_id")
            .and_then(|v| v.as_str())
            .and_then(|pid| self.find_project_by_name_or_id(pid).ok().flatten())
            .filter(|p| !p.archived);
        let act = match (&proj, val.get("activity_id").and_then(|v| v.as_str())) {
            (Some(p), Some(aid)) => self
                .get_activity_by_id(aid)
                .ok()
                .flatten()
                .filter(|a| a.project_id == p.id && !a.completed),
            _ => None,
        };
        (proj, act)
    }

    // --- Projects & Spaces ---

    pub fn get_or_create_project(
        &self,
        name: &str,
        color: Option<&str>,
    ) -> rusqlite::Result<Project> {
        self.get_or_create_project_in_space(name, None, color)
    }

    pub fn get_or_create_project_in_space(
        &self,
        name: &str,
        space: Option<&str>,
        color: Option<&str>,
    ) -> rusqlite::Result<Project> {
        let trimmed = name.trim();
        let clean_space = space
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        if let Some(existing) = self.find_project_by_name_or_id(trimmed)? {
            if clean_space.is_some() && existing.space != clean_space {
                self.set_project_space(existing.id.as_str(), clean_space.as_deref())?;
                if let Some(updated) = self.find_project_by_name_or_id(existing.id.as_str())? {
                    return Ok(updated);
                }
            }
            return Ok(existing);
        }
        let id = ProjectId::new();
        let now = Utc::now().to_rfc3339();
        if let Some(ref sp) = clean_space {
            let _ = self.add_space(sp);
        }
        self.conn.execute(
            "INSERT INTO projects (id, name, space, color, archived, created_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5)",
            params![id, trimmed, clean_space, color, now],
        )?;
        Ok(Project {
            id,
            name: trimmed.to_string(),
            space: clean_space,
            color: color.map(ToString::to_string),
            archived: false,
            created_at: now,
            total_focus_mins: 0,
            session_count: 0,
        })
    }

    pub fn add_space(&self, name: &str) -> rusqlite::Result<String> {
        let trimmed = name.trim();
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT OR IGNORE INTO spaces (name, created_at) VALUES (?1, ?2)",
            params![trimmed, now],
        )?;
        let stored: String = self
            .conn
            .query_row(
                "SELECT name FROM spaces WHERE name = ?1 COLLATE NOCASE",
                params![trimmed],
                |row| row.get(0),
            )
            .unwrap_or_else(|_| trimmed.to_string());
        Ok(stored)
    }

    pub fn delete_space(&self, name: &str) -> rusqlite::Result<bool> {
        let trimmed = name.trim();
        self.conn.execute(
            "UPDATE projects SET space = NULL WHERE space = ?1 COLLATE NOCASE",
            params![trimmed],
        )?;
        let count = self.conn.execute(
            "DELETE FROM spaces WHERE name = ?1 COLLATE NOCASE",
            params![trimmed],
        )?;
        Ok(count > 0)
    }

    pub fn rename_space(&self, old_name: &str, new_name: &str) -> rusqlite::Result<String> {
        let old_t = old_name.trim();
        let new_t = new_name.trim();
        if new_t.is_empty() {
            return Ok(old_t.to_string());
        }
        let now = Utc::now().to_rfc3339();
        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        let res = (|| -> rusqlite::Result<()> {
            if old_t.eq_ignore_ascii_case(new_t) {
                self.conn.execute(
                    "UPDATE spaces SET name = ?1 WHERE name = ?2 COLLATE NOCASE",
                    params![new_t, old_t],
                )?;
            } else {
                self.conn.execute(
                    "INSERT OR IGNORE INTO spaces (name, created_at) VALUES (?1, ?2)",
                    params![new_t, now],
                )?;
                self.conn.execute(
                    "DELETE FROM spaces WHERE name = ?1 COLLATE NOCASE",
                    params![old_t],
                )?;
            }
            self.conn.execute(
                "UPDATE projects SET space = ?1 WHERE space = ?2 COLLATE NOCASE",
                params![new_t, old_t],
            )?;
            Ok(())
        })();
        match res {
            Ok(()) => {
                self.conn.execute_batch("COMMIT;")?;
                Ok(new_t.to_string())
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(e)
            }
        }
    }

    pub fn update_project(
        &self,
        id: &ProjectId,
        new_name: &str,
        space: Option<&str>,
    ) -> rusqlite::Result<Option<Project>> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return self.find_project_by_name_or_id(id.as_str());
        }
        let clean_space = space.map(str::trim).filter(|s| !s.is_empty());
        if let Some(sp) = clean_space {
            let _ = self.add_space(sp);
        }
        self.conn.execute(
            "UPDATE projects SET name = ?1, space = ?2 WHERE id = ?3",
            params![trimmed, clean_space, id],
        )?;
        self.find_project_by_name_or_id(id.as_str())
    }

    pub fn set_project_space(&self, query: &str, space: Option<&str>) -> rusqlite::Result<bool> {
        let Some(proj) = self.find_project_by_name_or_id(query)? else {
            return Ok(false);
        };
        let clean_space = space.map(str::trim).filter(|s| !s.is_empty());
        if let Some(sp) = clean_space {
            let _ = self.add_space(sp);
        }
        self.conn.execute(
            "UPDATE projects SET space = ?1 WHERE id = ?2",
            params![clean_space, proj.id],
        )?;
        Ok(true)
    }

    pub fn list_spaces(&self) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT name FROM spaces
             WHERE TRIM(name) != ''
             ORDER BY name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect()
    }

    pub fn find_project_by_name_or_id(&self, query: &str) -> rusqlite::Result<Option<Project>> {
        let q = query.trim();
        let like_prefix = format!("{}%", q);
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, p.space, p.color, p.archived, p.created_at,
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status IN ('completed','partial') THEN s.actual_secs ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status IN ('completed','partial') THEN 1 ELSE 0 END), 0)
             FROM projects p
             LEFT JOIN sessions s ON s.project_id = p.id
             WHERE p.id = ?1 OR p.name = ?1 COLLATE NOCASE OR p.id LIKE ?2
             GROUP BY p.id
             LIMIT 1",
        )?;
        stmt.query_row(params![q, like_prefix], |row| {
            let secs: i64 = row.get(6)?;
            Ok(Project {
                id: row.get(0)?,
                name: row.get(1)?,
                space: row.get(2)?,
                color: row.get(3)?,
                archived: row.get::<_, i64>(4)? != 0,
                created_at: row.get(5)?,
                total_focus_mins: ((secs + 30) / 60) as u32,
                session_count: row.get::<_, i64>(7)? as u32,
            })
        })
        .optional()
    }

    pub fn list_projects(&self, include_archived: bool) -> rusqlite::Result<Vec<Project>> {
        let sql = if include_archived {
            "SELECT p.id, p.name, p.space, p.color, p.archived, p.created_at,
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status IN ('completed','partial') THEN s.actual_secs ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status IN ('completed','partial') THEN 1 ELSE 0 END), 0)
             FROM projects p
             LEFT JOIN sessions s ON s.project_id = p.id
             GROUP BY p.id
             ORDER BY p.archived ASC,
                      CASE WHEN p.space IS NULL OR TRIM(p.space) = '' THEN 1 ELSE 0 END ASC,
                      p.space COLLATE NOCASE ASC,
                      p.name COLLATE NOCASE ASC"
        } else {
            "SELECT p.id, p.name, p.space, p.color, p.archived, p.created_at,
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status IN ('completed','partial') THEN s.actual_secs ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status IN ('completed','partial') THEN 1 ELSE 0 END), 0)
             FROM projects p
             LEFT JOIN sessions s ON s.project_id = p.id
             WHERE p.archived = 0
             GROUP BY p.id
             ORDER BY CASE WHEN p.space IS NULL OR TRIM(p.space) = '' THEN 1 ELSE 0 END ASC,
                      p.space COLLATE NOCASE ASC,
                      p.name COLLATE NOCASE ASC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([], |row| {
            let secs: i64 = row.get(6)?;
            Ok(Project {
                id: row.get(0)?,
                name: row.get(1)?,
                space: row.get(2)?,
                color: row.get(3)?,
                archived: row.get::<_, i64>(4)? != 0,
                created_at: row.get(5)?,
                total_focus_mins: ((secs + 30) / 60) as u32,
                session_count: row.get::<_, i64>(7)? as u32,
            })
        })?;
        rows.collect()
    }

    pub fn set_project_archived(&self, query: &str, archived: bool) -> rusqlite::Result<bool> {
        let Some(proj) = self.find_project_by_name_or_id(query)? else {
            return Ok(false);
        };
        self.conn.execute(
            "UPDATE projects SET archived = ?1 WHERE id = ?2",
            params![if archived { 1 } else { 0 }, proj.id],
        )?;
        Ok(true)
    }

    // --- Activities ---

    pub fn get_or_create_activity(
        &self,
        project_id: &ProjectId,
        name: &str,
        estimated: u32,
    ) -> rusqlite::Result<Activity> {
        let trimmed = name.trim();
        let existing: Option<ActivityId> = self
            .conn
            .query_row(
                "SELECT id FROM activities WHERE project_id = ?1 AND name = ?2 COLLATE NOCASE",
                params![project_id, trimmed],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            if let Some(act) = self.get_activity_by_id(id.as_str())? {
                return Ok(act);
            }
        }
        let id = ActivityId::new();
        let now = Utc::now().to_rfc3339();
        let est = estimated.clamp(1, 50);
        self.conn.execute(
            "INSERT INTO activities (id, project_id, name, estimated_pomodoros, completed, created_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5)",
            params![id, project_id, trimmed, est, now],
        )?;
        Ok(self
            .get_activity_by_id(id.as_str())?
            .expect("inserted activity"))
    }

    pub fn get_activity_by_id(&self, id_or_prefix: &str) -> rusqlite::Result<Option<Activity>> {
        let like_prefix = format!("{}%", id_or_prefix.trim());
        let mut stmt = self.conn.prepare(
            "SELECT a.id, a.project_id, p.name, a.name, a.estimated_pomodoros, a.completed, a.created_at, a.completed_at,
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status='completed' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status IN ('completed','partial') THEN s.actual_secs ELSE 0 END), 0)
             FROM activities a
             JOIN projects p ON p.id = a.project_id
             LEFT JOIN sessions s ON s.activity_id = a.id
             WHERE a.id = ?1 OR a.id LIKE ?2
             GROUP BY a.id
             LIMIT 1",
        )?;
        stmt.query_row(params![id_or_prefix.trim(), like_prefix], |row| {
            let secs: i64 = row.get(9)?;
            Ok(Activity {
                id: row.get(0)?,
                project_id: row.get(1)?,
                project_name: row.get(2)?,
                name: row.get(3)?,
                estimated_pomodoros: row.get::<_, i64>(4)? as u32,
                completed: row.get::<_, i64>(5)? != 0,
                created_at: row.get(6)?,
                completed_at: row.get(7)?,
                pomodoros_spent: row.get::<_, i64>(8)? as u32,
                total_focus_mins: ((secs + 30) / 60) as u32,
            })
        })
        .optional()
    }

    pub fn list_activities(
        &self,
        project_id: Option<&ProjectId>,
        include_completed: bool,
    ) -> rusqlite::Result<Vec<Activity>> {
        let mut sql = String::from(
            "SELECT a.id, a.project_id, p.name, a.name, a.estimated_pomodoros, a.completed, a.created_at, a.completed_at,
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status='completed' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN s.phase='work' AND s.status IN ('completed','partial') THEN s.actual_secs ELSE 0 END), 0)
             FROM activities a
             JOIN projects p ON p.id = a.project_id
             LEFT JOIN sessions s ON s.activity_id = a.id
             WHERE 1=1",
        );
        if project_id.is_some() {
            sql.push_str(" AND a.project_id = ?1");
        }
        if !include_completed {
            sql.push_str(" AND a.completed = 0");
        }
        sql.push_str(" GROUP BY a.id ORDER BY a.completed ASC, a.created_at DESC");

        let mut stmt = self.conn.prepare(&sql)?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<Activity> {
            let secs: i64 = row.get(9)?;
            Ok(Activity {
                id: row.get(0)?,
                project_id: row.get(1)?,
                project_name: row.get(2)?,
                name: row.get(3)?,
                estimated_pomodoros: row.get::<_, i64>(4)? as u32,
                completed: row.get::<_, i64>(5)? != 0,
                created_at: row.get(6)?,
                completed_at: row.get(7)?,
                pomodoros_spent: row.get::<_, i64>(8)? as u32,
                total_focus_mins: ((secs + 30) / 60) as u32,
            })
        };

        if let Some(pid) = project_id {
            let rows = stmt.query_map(params![pid], map_row)?;
            rows.collect()
        } else {
            let rows = stmt.query_map([], map_row)?;
            rows.collect()
        }
    }

    /// Lightweight, join-free query for caching open (`completed = 0`) activity names
    /// in memory for zero-latency combobox filtering.
    pub fn list_open_activity_names(&self) -> rusqlite::Result<Vec<(ProjectId, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.project_id, a.name
             FROM activities a
             JOIN projects p ON p.id = a.project_id
             WHERE p.archived = 0 AND a.completed = 0
             ORDER BY a.created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| Ok((row.get::<_, ProjectId>(0)?, row.get(1)?)))?;
        rows.collect()
    }

    pub fn toggle_activity_completed(
        &self,
        id_or_prefix: &str,
    ) -> rusqlite::Result<Option<Activity>> {
        let Some(act) = self.get_activity_by_id(id_or_prefix)? else {
            return Ok(None);
        };
        let next_completed = !act.completed;
        let next_flag = if next_completed { 1 } else { 0 };
        let completed_at = if next_completed {
            Some(Utc::now().to_rfc3339())
        } else {
            None
        };
        self.conn.execute(
            "UPDATE activities SET completed = ?1, completed_at = ?2 WHERE id = ?3",
            params![next_flag, completed_at, act.id],
        )?;
        let _ = self.record_event(
            None,
            if next_completed {
                "activity_completed"
            } else {
                "activity_reopened"
            },
            None,
            Some(serde_json::json!({
                "activity_id": act.id,
                "project_id": act.project_id,
                "project": act.project_name,
                "name": act.name,
                "estimated_pomodoros": act.estimated_pomodoros,
                "pomodoros_spent": act.pomodoros_spent,
            })),
        );
        self.get_activity_by_id(act.id.as_str())
    }

    pub fn update_activity(
        &self,
        id: &ActivityId,
        new_name: &str,
        estimated: u32,
    ) -> rusqlite::Result<Option<Activity>> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return self.get_activity_by_id(id.as_str());
        }
        let est = estimated.clamp(1, 50);
        self.conn.execute(
            "UPDATE activities SET name = ?1, estimated_pomodoros = ?2 WHERE id = ?3",
            params![trimmed, est, id],
        )?;
        self.get_activity_by_id(id.as_str())
    }

    pub fn delete_activity(&self, id_or_prefix: &str) -> rusqlite::Result<bool> {
        let Some(act) = self.get_activity_by_id(id_or_prefix)? else {
            return Ok(false);
        };
        let count = self
            .conn
            .execute("DELETE FROM activities WHERE id = ?1", params![act.id])?;
        Ok(count > 0)
    }

    // --- Sessions ---

    pub fn start_session(
        &self,
        phase: PomodoroPhase,
        planned_mins: u32,
        project_id: Option<&ProjectId>,
        activity_id: Option<&ActivityId>,
        notes: &str,
    ) -> rusqlite::Result<SessionRecord> {
        self.start_session_with_meta(
            phase,
            planned_mins,
            project_id,
            activity_id,
            notes,
            &SessionStartMeta::default(),
        )
    }

    pub fn start_session_with_meta(
        &self,
        phase: PomodoroPhase,
        planned_mins: u32,
        project_id: Option<&ProjectId>,
        activity_id: Option<&ActivityId>,
        notes: &str,
        meta: &SessionStartMeta,
    ) -> rusqlite::Result<SessionRecord> {
        let id = SessionId::new();
        let now = Utc::now().to_rfc3339();
        let tz = local_tz_offset_mins();
        self.conn.execute(
            "INSERT INTO sessions (
                 id, project_id, activity_id, phase, status, planned_mins, actual_secs,
                 started_at, ended_at, notes, source, tz_offset_mins, batch_id, batch_index, batch_total
             )
             VALUES (?1, ?2, ?3, ?4, 'in_progress', ?5, 0, ?6, NULL, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                id,
                project_id,
                activity_id,
                phase.as_str(),
                planned_mins,
                now,
                notes,
                meta.source,
                tz,
                meta.batch_id,
                meta.batch_index,
                meta.batch_total,
            ],
        )?;
        let rec = self
            .get_session_by_id(id.as_str())?
            .expect("inserted session");
        let _ = self.record_event(
            Some(&rec.id),
            "session_started",
            None,
            Some(serde_json::json!({
                "phase": rec.phase.as_str(),
                "planned_mins": rec.planned_mins,
                "source": rec.source,
                "space": rec.space,
                "project": rec.project_name,
                "activity": rec.activity_name,
                "batch_id": rec.batch_id,
                "batch_index": rec.batch_index,
                "batch_total": rec.batch_total,
                "env": detect_terminal_env(),
            })),
        );
        Ok(rec)
    }

    pub fn finish_session(
        &self,
        session_id: &SessionId,
        status: SessionStatus,
        actual_secs: u32,
    ) -> rusqlite::Result<()> {
        self.finish_session_with_meta(
            session_id,
            status,
            actual_secs,
            &SessionFinishMeta::default(),
        )
    }

    pub fn finish_session_with_meta(
        &self,
        session_id: &SessionId,
        status: SessionStatus,
        actual_secs: u32,
        meta: &SessionFinishMeta,
    ) -> rusqlite::Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE sessions
             SET status = ?1, actual_secs = ?2, ended_at = ?3,
                 pause_count = ?4, paused_secs = ?5, adjusted_secs = ?6, context_switches = ?7
             WHERE id = ?8",
            params![
                status.as_str(),
                actual_secs,
                now,
                meta.pause_count,
                meta.paused_secs,
                meta.adjusted_secs,
                meta.context_switches,
                session_id,
            ],
        )?;
        let ev_type = match status {
            SessionStatus::Completed => "completed",
            SessionStatus::Skipped => "skipped",
            SessionStatus::Partial => "stopped",
            SessionStatus::InProgress => "updated",
        };
        let _ = self.record_event(
            Some(session_id),
            ev_type,
            Some(i64::from(actual_secs)),
            Some(serde_json::json!({
                "status": status.as_str(),
                "pause_count": meta.pause_count,
                "paused_secs": meta.paused_secs,
                "adjusted_secs": meta.adjusted_secs,
                "context_switches": meta.context_switches,
            })),
        );
        Ok(())
    }

    /// Logs a retroactive/manual completed (or partial) work session so missed focus blocks
    /// are reflected in History, Stats, streaks, and iCalendar feeds.
    pub fn log_manual_session(
        &self,
        duration_mins: u32,
        started_at: DateTime<Utc>,
        project_id: Option<&ProjectId>,
        activity_id: Option<&ActivityId>,
        status: SessionStatus,
        notes: &str,
    ) -> rusqlite::Result<SessionRecord> {
        let mins = duration_mins.clamp(1, 480);
        let actual_secs = mins.saturating_mul(60);
        let ended_at = started_at + Duration::minutes(i64::from(mins));
        let id = SessionId::new();
        let tz = local_tz_offset_mins();
        self.conn.execute(
            "INSERT INTO sessions (
                 id, project_id, activity_id, phase, status, planned_mins, actual_secs,
                 started_at, ended_at, notes, source, tz_offset_mins
             )
             VALUES (?1, ?2, ?3, 'work', ?4, ?5, ?6, ?7, ?8, ?9, 'manual_retro', ?10)",
            params![
                id,
                project_id,
                activity_id,
                status.as_str(),
                mins,
                actual_secs,
                started_at.to_rfc3339(),
                ended_at.to_rfc3339(),
                notes.trim(),
                tz,
            ],
        )?;
        let rec = self
            .get_session_by_id(id.as_str())?
            .expect("inserted manual session");
        let _ = self.record_event(
            Some(&rec.id),
            "manual_logged",
            Some(i64::from(actual_secs)),
            Some(serde_json::json!({
                "planned_mins": mins,
                "started_at": rec.started_at,
                "space": rec.space,
                "project": rec.project_name,
                "activity": rec.activity_name,
            })),
        );
        Ok(rec)
    }

    /// Recovers orphaned `in_progress` sessions left behind by an unclean exit or crash.
    /// Caps recovered duration at `planned_mins * 60`; marks >= 60s as `partial` and < 60s as `skipped`.
    pub fn recover_stale_sessions(&self) -> rusqlite::Result<usize> {
        let mut stmt = self.conn.prepare(
            "SELECT id, planned_mins, started_at FROM sessions WHERE status = 'in_progress'",
        )?;
        let stale: Vec<(SessionId, u32, String)> = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, SessionId>(0)?,
                    row.get::<_, i64>(1)? as u32,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        if stale.is_empty() {
            return Ok(0);
        }

        let now = Utc::now();
        let mut recovered = 0usize;
        for (id, planned_mins, started_at) in stale {
            // Open-ended Track sessions start with planned_mins = 0; cap recovery at 8h (480m).
            let max_secs = if planned_mins == 0 {
                480 * 60
            } else {
                i64::from(planned_mins).saturating_mul(60)
            };
            let (actual_secs, ended_at) = match DateTime::parse_from_rfc3339(&started_at) {
                Ok(start_dt) => {
                    let start_utc = start_dt.with_timezone(&Utc);
                    let elapsed = (now - start_utc).num_seconds().clamp(0, max_secs);
                    let end_dt = start_utc + Duration::seconds(elapsed);
                    (elapsed as u32, end_dt.to_rfc3339())
                }
                Err(_) => (0, now.to_rfc3339()),
            };
            let status = if actual_secs >= 60 {
                SessionStatus::Partial
            } else {
                SessionStatus::Skipped
            };
            self.conn.execute(
                "UPDATE sessions SET status = ?1, actual_secs = ?2, ended_at = ?3 WHERE id = ?4",
                params![status.as_str(), actual_secs, ended_at, id],
            )?;
            let _ = self.record_event(
                Some(&id),
                "crash_recovered",
                Some(i64::from(actual_secs)),
                Some(serde_json::json!({
                    "recovered_status": status.as_str(),
                    "planned_mins": planned_mins,
                })),
            );
            recovered += 1;
        }
        Ok(recovered)
    }

    pub fn get_session_by_id(&self, id_or_prefix: &str) -> rusqlite::Result<Option<SessionRecord>> {
        let trimmed = id_or_prefix.trim().trim_start_matches('#');
        let like_prefix = format!("{}%", trimmed);
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.project_id, p.name, p.space, s.activity_id, a.name, s.phase, s.status,
                    s.planned_mins, s.actual_secs, s.started_at, s.ended_at, s.notes,
                    s.source, s.tz_offset_mins, s.batch_id, s.batch_index, s.batch_total,
                    s.pause_count, s.paused_secs, s.adjusted_secs, s.context_switches
             FROM sessions s
             LEFT JOIN projects p ON p.id = s.project_id
             LEFT JOIN activities a ON a.id = s.activity_id
             WHERE s.id = ?1 OR s.id LIKE ?2
             LIMIT 1",
        )?;
        stmt.query_row(params![trimmed, like_prefix], Self::map_session_row)
            .optional()
    }

    fn map_session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SessionRecord> {
        Ok(SessionRecord {
            id: row.get(0)?,
            project_id: row.get(1)?,
            project_name: row.get(2)?,
            space: row.get(3)?,
            activity_id: row.get(4)?,
            activity_name: row.get(5)?,
            phase: PomodoroPhase::from_db(&row.get::<_, String>(6)?),
            status: SessionStatus::from_db(&row.get::<_, String>(7)?),
            planned_mins: row.get::<_, i64>(8)? as u32,
            actual_secs: row.get::<_, i64>(9)? as u32,
            started_at: row.get(10)?,
            ended_at: row.get(11)?,
            notes: row.get(12)?,
            source: row.get(13)?,
            tz_offset_mins: row.get(14)?,
            batch_id: row.get(15)?,
            batch_index: row.get::<_, Option<i64>>(16)?.map(|v| v as u32),
            batch_total: row.get::<_, Option<i64>>(17)?.map(|v| v as u32),
            pause_count: row.get::<_, i64>(18)? as u32,
            paused_secs: row.get::<_, i64>(19)? as u32,
            adjusted_secs: row.get::<_, i64>(20)? as i32,
            context_switches: row.get::<_, i64>(21)? as u32,
        })
    }

    pub fn edit_session(
        &self,
        id_or_prefix: &str,
        project_id: Option<Option<&ProjectId>>,
        activity_id: Option<Option<&ActivityId>>,
        status: Option<SessionStatus>,
        notes: Option<&str>,
    ) -> rusqlite::Result<Option<SessionRecord>> {
        let Some(existing) = self.get_session_by_id(id_or_prefix)? else {
            return Ok(None);
        };
        let new_proj = match project_id {
            Some(v) => v.cloned(),
            None => existing.project_id.clone(),
        };
        let new_act = match activity_id {
            Some(v) => v.cloned(),
            None => existing.activity_id.clone(),
        };
        let new_status = status.unwrap_or(existing.status);
        let new_notes = notes.unwrap_or(&existing.notes);

        self.conn.execute(
            "UPDATE sessions
             SET project_id = ?1, activity_id = ?2, status = ?3, notes = ?4
             WHERE id = ?5",
            params![
                new_proj,
                new_act,
                new_status.as_str(),
                new_notes,
                existing.id
            ],
        )?;
        self.get_session_by_id(existing.id.as_str())
    }

    pub fn delete_session(&self, id_or_prefix: &str) -> rusqlite::Result<bool> {
        let Some(existing) = self.get_session_by_id(id_or_prefix)? else {
            return Ok(false);
        };
        let count = self
            .conn
            .execute("DELETE FROM sessions WHERE id = ?1", params![existing.id])?;
        Ok(count > 0)
    }

    // --- Passive Telemetry Events ---

    /// Appends a single lightweight event row (~20µs in WAL mode, no background threads).
    pub fn record_event(
        &self,
        session_id: Option<&SessionId>,
        event_type: &str,
        delta_secs: Option<i64>,
        metadata: Option<serde_json::Value>,
    ) -> rusqlite::Result<()> {
        let now = Utc::now().to_rfc3339();
        let tz = local_tz_offset_mins();
        let meta_str = metadata.as_ref().map(|v| v.to_string());
        self.conn.execute(
            "INSERT INTO session_events (session_id, event_type, delta_secs, tz_offset_mins, metadata_json, occurred_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![session_id, event_type, delta_secs, tz, meta_str, now],
        )?;
        self.fire_hooks(session_id, event_type, delta_secs, metadata, now);
        Ok(())
    }

    fn fire_hooks(
        &self,
        session_id: Option<&SessionId>,
        event_type: &str,
        delta_secs: Option<i64>,
        metadata: Option<serde_json::Value>,
        occurred_at: String,
    ) {
        if !crate::hooks::hooks_allowed_in_process() {
            return;
        }
        let hooks = self.load_hooks();
        if !hooks.iter().any(|h| h.matches(event_type)) {
            return;
        }
        let session = session_id
            .and_then(|id| self.get_session_by_id(id.as_str()).ok().flatten())
            .and_then(|rec| serde_json::to_value(rec).ok());
        let payload = crate::hooks::HookPayload {
            event: event_type.to_string(),
            occurred_at,
            session_id: session_id.map(|id| id.as_str().to_string()),
            delta_secs,
            metadata,
            session,
        };
        crate::hooks::dispatch(
            &hooks,
            &payload,
            crate::hooks::log_path_for_db(&self.path).as_deref(),
        );
    }

    pub fn list_events(&self, filter: &EventFilter) -> rusqlite::Result<Vec<EventRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, event_type, delta_secs, tz_offset_mins, metadata_json, occurred_at
             FROM session_events
             ORDER BY occurred_at DESC, id DESC",
        )?;
        let all: Vec<EventRecord> = stmt
            .query_map([], |row| {
                let meta_raw: Option<String> = row.get(5)?;
                let metadata = meta_raw.and_then(|s| serde_json::from_str(&s).ok());
                Ok(EventRecord {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    event_type: row.get(2)?,
                    delta_secs: row.get(3)?,
                    tz_offset_mins: row.get(4)?,
                    metadata,
                    occurred_at: row.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let from_d = filter
            .from_date
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        let to_d = filter
            .to_date
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        let sess_prefix = filter
            .session_prefix
            .as_deref()
            .map(|s| s.trim().trim_start_matches('#').to_ascii_lowercase());

        let mut filtered: Vec<EventRecord> = all
            .into_iter()
            .filter(|ev| {
                if let Some(ref et) = filter.event_type {
                    if !ev.event_type.eq_ignore_ascii_case(et.trim()) {
                        return false;
                    }
                }
                if let Some(ref pref) = sess_prefix {
                    let matches = ev
                        .session_id
                        .as_ref()
                        .map(|sid| sid.as_str().to_ascii_lowercase().starts_with(pref))
                        .unwrap_or(false);
                    if !matches {
                        return false;
                    }
                }
                if from_d.is_some() || to_d.is_some() {
                    if let Ok(dt) = DateTime::parse_from_rfc3339(&ev.occurred_at) {
                        let local_d = dt.with_timezone(&Local).date_naive();
                        if let Some(fd) = from_d {
                            if local_d < fd {
                                return false;
                            }
                        }
                        if let Some(td) = to_d {
                            if local_d > td {
                                return false;
                            }
                        }
                    }
                }
                true
            })
            .collect();

        if let Some(limit) = filter.limit {
            filtered.truncate(limit);
        }
        Ok(filtered)
    }

    pub fn list_sessions(&self, filter: &SessionFilter) -> rusqlite::Result<Vec<SessionRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.project_id, p.name, p.space, s.activity_id, a.name, s.phase, s.status,
                    s.planned_mins, s.actual_secs, s.started_at, s.ended_at, s.notes,
                    s.source, s.tz_offset_mins, s.batch_id, s.batch_index, s.batch_total,
                    s.pause_count, s.paused_secs, s.adjusted_secs, s.context_switches
             FROM sessions s
             LEFT JOIN projects p ON p.id = s.project_id
             LEFT JOIN activities a ON a.id = s.activity_id
             ORDER BY s.started_at DESC",
        )?;
        let all: Vec<SessionRecord> = stmt
            .query_map([], Self::map_session_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let from_d = filter
            .from_date
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        let to_d = filter
            .to_date
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());

        let mut filtered: Vec<SessionRecord> = all
            .into_iter()
            .filter(|s| {
                if filter.work_only && s.phase != PomodoroPhase::Work {
                    return false;
                }
                if filter.unassigned_only && s.project_id.is_some() {
                    return false;
                }
                if let Some(ref space_q) = filter.space {
                    let matches = s
                        .space
                        .as_deref()
                        .map(|sp| sp.eq_ignore_ascii_case(space_q))
                        .unwrap_or(false);
                    if !matches {
                        return false;
                    }
                }
                if let Some(ref proj_q) = filter.project {
                    let matches = s
                        .project_name
                        .as_deref()
                        .map(|n| n.eq_ignore_ascii_case(proj_q))
                        .unwrap_or(false)
                        || s.project_id.as_ref().map(ProjectId::as_str) == Some(proj_q.as_str());
                    if !matches {
                        return false;
                    }
                }
                if from_d.is_some() || to_d.is_some() {
                    if let Ok(dt) = DateTime::parse_from_rfc3339(&s.started_at) {
                        let local_d = dt.with_timezone(&Local).date_naive();
                        if let Some(fd) = from_d {
                            if local_d < fd {
                                return false;
                            }
                        }
                        if let Some(td) = to_d {
                            if local_d > td {
                                return false;
                            }
                        }
                    }
                }
                true
            })
            .collect();

        if let Some(limit) = filter.limit {
            filtered.truncate(limit);
        }
        Ok(filtered)
    }

    // --- Analytics ---

    pub fn get_stats(
        &self,
        range: StatsRange,
        project_filter: Option<&str>,
        space_filter: Option<&str>,
    ) -> rusqlite::Result<StatsReport> {
        self.get_stats_with_week(range, project_filter, space_filter, 0)
    }

    /// Like [`get_stats`](Self::get_stats), with weekly chart bars starting on
    /// `week_start` (0 = Monday … 6 = Sunday).
    pub fn get_stats_with_week(
        &self,
        range: StatsRange,
        project_filter: Option<&str>,
        space_filter: Option<&str>,
        week_start: u8,
    ) -> rusqlite::Result<StatsReport> {
        let all_work = self.list_sessions(&SessionFilter {
            space: space_filter.map(ToString::to_string),
            project: project_filter.map(ToString::to_string),
            work_only: true,
            ..Default::default()
        })?;

        let today = Local::now().date_naive();
        let range_start: Option<NaiveDate> = range.start_date(today);

        let mut today_sessions = 0u32;
        let mut today_secs = 0u32;
        let mut range_sessions = 0u32;
        let mut range_secs = 0u32;
        let mut unassigned_sessions = 0u32;

        let mut distinct_dates: Vec<NaiveDate> = Vec::new();
        let mut day_map: BTreeMap<NaiveDate, (u32, u32)> = BTreeMap::new();
        for i in (0..7).rev() {
            day_map.insert(today - Duration::days(i), (0, 0));
        }
        let mut proj_map: BTreeMap<String, (Option<String>, u32, u32)> = BTreeMap::new();
        let mut act_map: BTreeMap<(String, String), (u32, u32)> = BTreeMap::new();
        let mut timed: Vec<(chrono::NaiveDateTime, u32)> = Vec::new();

        for s in &all_work {
            if !matches!(s.status, SessionStatus::Completed | SessionStatus::Partial) {
                continue;
            }
            if s.project_id.is_none() {
                unassigned_sessions += 1;
            }
            let Ok(dt) = DateTime::parse_from_rfc3339(&s.started_at) else {
                continue;
            };
            let local = dt.with_timezone(&Local).naive_local();
            let d = local.date();
            distinct_dates.push(d);
            timed.push((local, s.actual_secs));

            if d == today {
                today_sessions += 1;
                today_secs = today_secs.saturating_add(s.actual_secs);
            }
            if let Some(entry) = day_map.get_mut(&d) {
                entry.0 += 1;
                entry.1 = entry.1.saturating_add(s.actual_secs);
            }

            let in_range = range_start.map(|rs| d >= rs).unwrap_or(true);
            if in_range {
                range_sessions += 1;
                range_secs = range_secs.saturating_add(s.actual_secs);

                let pname = s
                    .project_name
                    .clone()
                    .unwrap_or_else(|| "Unassigned".to_string());
                let pe = proj_map
                    .entry(pname.clone())
                    .or_insert_with(|| (s.space.clone(), 0, 0));
                pe.1 += 1;
                pe.2 = pe.2.saturating_add(s.actual_secs);

                if let Some(aname) = &s.activity_name {
                    let ae = act_map.entry((pname, aname.clone())).or_insert((0, 0));
                    ae.0 += 1;
                    ae.1 = ae.1.saturating_add(s.actual_secs);
                }
            }
        }

        distinct_dates.sort();
        distinct_dates.dedup();
        let (current_streak_days, best_streak_days) = compute_streaks(&distinct_dates, today);

        let last_7_days: Vec<DayBucket> = day_map
            .into_iter()
            .map(|(d, (cnt, secs))| DayBucket {
                date: d.format("%Y-%m-%d").to_string(),
                label: d.format("%a %d").to_string(),
                sessions: cnt,
                focus_mins: (secs + 30) / 60,
            })
            .collect();
        let (chart_bucket, chart) =
            build_chart(&timed, range, Local::now().naive_local(), week_start);

        let mut by_project: Vec<ProjectBreakdown> = proj_map
            .into_iter()
            .map(|(project, (space, sessions, secs))| ProjectBreakdown {
                project,
                space,
                sessions,
                focus_mins: (secs + 30) / 60,
            })
            .collect();
        by_project.sort_by_key(|b| std::cmp::Reverse(b.focus_mins));

        let mut by_activity: Vec<ActivityBreakdown> = act_map
            .into_iter()
            .map(
                |((project, activity), (sessions, secs))| ActivityBreakdown {
                    project,
                    activity,
                    sessions,
                    focus_mins: (secs + 30) / 60,
                },
            )
            .collect();
        by_activity.sort_by_key(|b| std::cmp::Reverse(b.focus_mins));

        Ok(StatsReport {
            range,
            space_filter: space_filter.map(ToString::to_string),
            today_sessions,
            today_focus_mins: (today_secs + 30) / 60,
            range_sessions,
            range_focus_mins: (range_secs + 30) / 60,
            current_streak_days,
            best_streak_days,
            unassigned_sessions,
            last_7_days,
            chart,
            chart_bucket,
            by_project,
            by_activity,
        })
    }

    pub fn export_csv(&self, filter: &SessionFilter) -> rusqlite::Result<String> {
        let sessions = self.list_sessions(filter)?;
        let mut out = String::from(
            "id,started_at,ended_at,phase,status,planned_mins,actual_secs,space,project,activity,notes\n",
        );
        for s in sessions {
            let esc = |v: &str| {
                if v.contains(',') || v.contains('"') || v.contains('\n') {
                    format!("\"{}\"", v.replace('"', "\"\""))
                } else {
                    v.to_string()
                }
            };
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{}\n",
                esc(s.id.as_str()),
                esc(&s.started_at),
                esc(s.ended_at.as_deref().unwrap_or("")),
                s.phase.as_str(),
                s.status.as_str(),
                s.planned_mins,
                s.actual_secs,
                esc(s.space.as_deref().unwrap_or("")),
                esc(s.project_name.as_deref().unwrap_or("")),
                esc(s.activity_name.as_deref().unwrap_or("")),
                esc(&s.notes),
            ));
        }
        Ok(out)
    }

    pub fn export_ics(&self, filter: &SessionFilter, cal_name: &str) -> rusqlite::Result<String> {
        let mut work_filter = filter.clone();
        work_filter.work_only = true;
        let sessions = self.list_sessions(&work_filter)?;
        Ok(crate::ics::render_ics(&sessions, cal_name))
    }

    /// Idempotently imports spaces, projects, and activities in a single SQLite transaction.
    pub fn bulk_import(
        &self,
        payload: ImportPayload,
        dry_run: bool,
    ) -> rusqlite::Result<ImportSummary> {
        let (spaces, projects) = payload.into_parts();
        let mut seen_spaces: Vec<String> = Vec::new();
        let mut seen_projects: Vec<String> = Vec::new();
        let mut activities_processed = 0usize;

        let push_unique = |vec: &mut Vec<String>, val: &str| {
            let trimmed = val.trim();
            if !trimmed.is_empty() && !vec.iter().any(|x| x.eq_ignore_ascii_case(trimmed)) {
                vec.push(trimmed.to_string());
            }
        };

        if dry_run {
            for sp in &spaces {
                push_unique(&mut seen_spaces, sp);
            }
            for proj in &projects {
                if let Some(ref sp) = proj.space {
                    push_unique(&mut seen_spaces, sp);
                }
                let pname = proj.name.trim();
                if pname.is_empty() {
                    continue;
                }
                push_unique(&mut seen_projects, pname);
                for act in &proj.activities {
                    let (aname, _) = act.name_and_est();
                    if !aname.trim().is_empty() {
                        activities_processed += 1;
                    }
                }
            }
            return Ok(ImportSummary {
                dry_run: true,
                spaces_processed: seen_spaces.len(),
                projects_processed: seen_projects.len(),
                activities_processed,
                spaces: seen_spaces,
                projects: seen_projects,
            });
        }

        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        let res = (|| -> rusqlite::Result<()> {
            for sp in &spaces {
                let trimmed = sp.trim();
                if !trimmed.is_empty() {
                    let stored = self.add_space(trimmed)?;
                    push_unique(&mut seen_spaces, &stored);
                }
            }
            for proj in &projects {
                let pname = proj.name.trim();
                if pname.is_empty() {
                    continue;
                }
                let sp_opt = proj
                    .space
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if let Some(sp) = sp_opt {
                    let stored = self.add_space(sp)?;
                    push_unique(&mut seen_spaces, &stored);
                }
                let created_proj =
                    self.get_or_create_project_in_space(pname, sp_opt, proj.color.as_deref())?;
                push_unique(&mut seen_projects, &created_proj.name);
                for act in &proj.activities {
                    let (aname, est) = act.name_and_est();
                    if !aname.trim().is_empty() {
                        self.get_or_create_activity(&created_proj.id, aname, est)?;
                        activities_processed += 1;
                    }
                }
            }
            Ok(())
        })();

        match res {
            Ok(()) => {
                self.conn.execute_batch("COMMIT;")?;
                Ok(ImportSummary {
                    dry_run: false,
                    spaces_processed: seen_spaces.len(),
                    projects_processed: seen_projects.len(),
                    activities_processed,
                    spaces: seen_spaces,
                    projects: seen_projects,
                })
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(e)
            }
        }
    }
}

/// Parses a flexible user start-time spec for manual session logging:
/// - `""` or `"now"` -> ended just now (`Utc::now() - duration_mins`)
/// - `"HH:MM"` -> today at local `HH:MM`
/// - `"YYYY-MM-DD HH:MM"` -> local date & time
/// - RFC 3339 timestamp -> parsed directly
pub fn parse_manual_start_time(spec: &str, duration_mins: u32) -> Result<DateTime<Utc>, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("now") {
        let mins = i64::from(duration_mins.clamp(1, 480));
        return Ok(Utc::now() - Duration::minutes(mins));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(dt.with_timezone(&Utc));
    }
    if let Ok(naive_dt) = chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M") {
        if let Some(local_dt) = naive_dt.and_local_timezone(Local).earliest() {
            return Ok(local_dt.with_timezone(&Utc));
        }
    }
    if let Ok(naive_t) = chrono::NaiveTime::parse_from_str(trimmed, "%H:%M") {
        let today = Local::now().date_naive();
        let naive_dt = today.and_time(naive_t);
        if let Some(local_dt) = naive_dt.and_local_timezone(Local).earliest() {
            return Ok(local_dt.with_timezone(&Utc));
        }
    }
    Err(format!(
        "Invalid time '{}'. Use 'now', 'HH:MM', 'YYYY-MM-DD HH:MM', or RFC 3339.",
        trimmed
    ))
}

fn compute_streaks(dates: &[NaiveDate], today: NaiveDate) -> (u32, u32) {
    if dates.is_empty() {
        return (0, 0);
    }
    let mut best = 1u32;
    let mut run = 1u32;
    for i in 1..dates.len() {
        if dates[i] == dates[i - 1] + Duration::days(1) {
            run += 1;
            best = best.max(run);
        } else {
            run = 1;
        }
    }

    let yesterday = today - Duration::days(1);
    let last = (*dates.last().unwrap()).min(today);
    if last != today && last != yesterday {
        return (0, best);
    }

    let mut current = 0u32;
    let mut expected = last;
    for &d in dates.iter().rev() {
        if d > today {
            continue;
        }
        if d == expected {
            current += 1;
            expected -= Duration::days(1);
        } else if d < expected {
            break;
        }
    }
    (current, best)
}

/// Buckets focus time for the Stats chart so it covers the selected range:
/// hours for Today, days for 7 Days, weeks for 30 Days, months beyond that.
/// `sessions` are (local start time, seconds) for completed/partial work.
pub fn build_chart(
    sessions: &[(chrono::NaiveDateTime, u32)],
    range: StatsRange,
    now: chrono::NaiveDateTime,
    week_start: u8,
) -> (ChartBucket, Vec<DayBucket>) {
    use chrono::{NaiveTime, Timelike};
    let today = now.date();
    // (bucket start, label) pairs, oldest first.
    let (bucket, starts): (ChartBucket, Vec<(chrono::NaiveDateTime, String)>) = match range {
        StatsRange::Today => {
            let cur = now.hour();
            let first_active = sessions
                .iter()
                .filter(|(t, _)| t.date() == today)
                .map(|(t, _)| t.hour())
                .min()
                .unwrap_or(cur);
            let from = first_active.min(cur.saturating_sub(7));
            let v = (from..=cur)
                .map(|h| {
                    let t = today.and_time(NaiveTime::from_hms_opt(h, 0, 0).unwrap());
                    (t, format!("{:02}:00", h))
                })
                .collect();
            (ChartBucket::Hour, v)
        }
        StatsRange::Week => {
            let v = (0..7)
                .rev()
                .map(|i| {
                    let d = today - Duration::days(i);
                    (d.and_time(NaiveTime::MIN), d.format("%a %d").to_string())
                })
                .collect();
            (ChartBucket::Day, v)
        }
        StatsRange::Month => {
            let range_start = today - Duration::days(29);
            let mut w =
                crate::goals::period_start(crate::goals::Period::Weekly, range_start, week_start);
            let mut v = Vec::new();
            while w <= today {
                // The first week is clipped to the range, so label it by the
                // first day it actually counts.
                let shown = w.max(range_start);
                v.push((
                    shown.and_time(NaiveTime::MIN),
                    shown.format("%b %d").to_string(),
                ));
                w += Duration::days(7);
            }
            (ChartBucket::Week, v)
        }
        StatsRange::Year | StatsRange::All => {
            let this_month = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap();
            let first = if range == StatsRange::Year {
                shift_month(this_month, -11)
            } else {
                sessions
                    .iter()
                    .map(|(t, _)| t.date())
                    .min()
                    .map(|d| NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap())
                    .unwrap_or(this_month)
                    .min(this_month)
            };
            let mut v = Vec::new();
            let mut m = first;
            while m <= this_month {
                // January carries the year so a long chart stays readable.
                let label = if m.month() == 1 {
                    m.format("%Y").to_string()
                } else {
                    m.format("%b").to_string()
                };
                v.push((m.and_time(NaiveTime::MIN), label));
                m = shift_month(m, 1);
            }
            (ChartBucket::Month, v)
        }
    };

    let mut totals = vec![(0u32, 0u32); starts.len()];
    for (t, secs) in sessions {
        if *t > now {
            continue;
        }
        // The bucket is the last one starting at or before the session.
        let idx = starts.partition_point(|(s, _)| s <= t);
        if idx == 0 {
            continue;
        }
        let e = &mut totals[idx - 1];
        e.0 += 1;
        e.1 = e.1.saturating_add(*secs);
    }
    let buckets = starts
        .into_iter()
        .zip(totals)
        .map(|((start, label), (cnt, secs))| DayBucket {
            date: start.date().format("%Y-%m-%d").to_string(),
            label,
            sessions: cnt,
            focus_mins: (secs + 30) / 60,
        })
        .collect();
    (bucket, buckets)
}

fn shift_month(d: NaiveDate, months: i32) -> NaiveDate {
    let idx = d.year() * 12 + d.month0() as i32 + months;
    NaiveDate::from_ymd_opt(idx.div_euclid(12), idx.rem_euclid(12) as u32 + 1, 1).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> chrono::NaiveDateTime {
        chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn chart_follows_range() {
        // Saturday 2026-12-26, 15:30.
        let now = at("2026-12-26 15:30");
        let sessions = vec![
            (at("2026-12-26 09:10"), 25 * 60),
            (at("2026-12-26 09:40"), 25 * 60),
            (at("2026-12-26 14:00"), 50 * 60),
            (at("2026-12-21 10:00"), 30 * 60), // Monday
            (at("2026-12-01 10:00"), 60 * 60),
            (at("2026-02-10 10:00"), 90 * 60),
            (at("2025-11-03 10:00"), 45 * 60),
        ];

        let (b, today) = build_chart(&sessions, StatsRange::Today, now, 0);
        assert_eq!(b, ChartBucket::Hour);
        assert_eq!(today.first().unwrap().label, "08:00");
        assert_eq!(today.last().unwrap().label, "15:00");
        let nine = today.iter().find(|x| x.label == "09:00").unwrap();
        assert_eq!((nine.sessions, nine.focus_mins), (2, 50));

        let (b, week) = build_chart(&sessions, StatsRange::Week, now, 0);
        assert_eq!(b, ChartBucket::Day);
        assert_eq!(week.len(), 7);
        assert_eq!(week.iter().map(|x| x.focus_mins).sum::<u32>(), 130);

        // 30 days back from Dec 26 is Nov 27 (a Friday); weeks start Monday.
        let (b, month) = build_chart(&sessions, StatsRange::Month, now, 0);
        assert_eq!(b, ChartBucket::Week);
        let labels: Vec<_> = month.iter().map(|x| x.label.as_str()).collect();
        assert_eq!(labels, ["Nov 27", "Nov 30", "Dec 07", "Dec 14", "Dec 21"]);
        assert_eq!(month[1].focus_mins, 60);
        assert_eq!(month[4].focus_mins, 130);
        // Sunday weeks shift every boundary.
        let (_, sun) = build_chart(&sessions, StatsRange::Month, now, 6);
        assert_eq!(sun[1].label, "Nov 29");

        let (b, year) = build_chart(&sessions, StatsRange::Year, now, 0);
        assert_eq!(b, ChartBucket::Month);
        assert_eq!(year.len(), 12);
        assert_eq!(year[0].label, "2026");
        assert_eq!(year[1].focus_mins, 90);
        assert_eq!(year[11].label, "Dec");
        assert_eq!(year.iter().map(|x| x.focus_mins).sum::<u32>(), 280);

        let (_, all) = build_chart(&sessions, StatsRange::All, now, 0);
        assert_eq!(all.len(), 14);
        assert_eq!(all[0].label, "Nov");
        assert_eq!(all[0].focus_mins, 45);
        assert_eq!(all[2].label, "2026");
    }

    #[test]
    fn range_cycle_includes_year() {
        let mut r = StatsRange::Today;
        let mut seen = vec![r];
        for _ in 0..4 {
            r = r.next();
            seen.push(r);
        }
        assert_eq!(seen, StatsRange::ALL);
        assert_eq!(StatsRange::Today.prev(), StatsRange::All);
        for r in StatsRange::ALL {
            assert_eq!(r.next().prev(), r);
        }
    }

    #[test]
    fn test_project_activity_session_lifecycle_and_edit() {
        let db = Database::open_in_memory().unwrap();
        let proj = db.get_or_create_project("backend-api", None).unwrap();
        let act = db
            .get_or_create_activity(&proj.id, "API schema", 4)
            .unwrap();

        // Start unassigned session, finish it, then edit it post-hoc to assign project + activity
        let sess = db
            .start_session(PomodoroPhase::Work, 25, None, None, "")
            .unwrap();
        assert!(sess.project_id.is_none());
        db.finish_session(&sess.id, SessionStatus::Completed, 1500)
            .unwrap();

        let edited = db
            .edit_session(
                sess.short_id(),
                Some(Some(&proj.id)),
                Some(Some(&act.id)),
                None,
                Some("Auth endpoints"),
            )
            .unwrap()
            .unwrap();

        assert_eq!(edited.project_name.as_deref(), Some("backend-api"));
        assert_eq!(edited.activity_name.as_deref(), Some("API schema"));
        assert_eq!(edited.notes, "Auth endpoints");

        let stats = db.get_stats(StatsRange::Week, None, None).unwrap();
        assert_eq!(stats.today_sessions, 1);
        assert_eq!(stats.today_focus_mins, 25);
        assert_eq!(stats.unassigned_sessions, 0);
        assert_eq!(stats.by_project.len(), 1);
        assert_eq!(stats.by_project[0].project, "backend-api");
    }

    #[test]
    fn test_spaces_grouping_and_stats_filtering() {
        let db = Database::open_in_memory().unwrap();
        let p_work = db
            .get_or_create_project_in_space("backend-api", Some("Work"), None)
            .unwrap();
        let p_client = db
            .get_or_create_project_in_space("pipeline", Some("Client"), None)
            .unwrap();
        let _p_solo = db.get_or_create_project("personal-blog", None).unwrap();

        assert_eq!(db.list_spaces().unwrap(), vec!["Client", "Work"]);

        let s1 = db
            .start_session(PomodoroPhase::Work, 25, Some(&p_work.id), None, "")
            .unwrap();
        db.finish_session(&s1.id, SessionStatus::Completed, 1500)
            .unwrap();

        let s2 = db
            .start_session(PomodoroPhase::Work, 50, Some(&p_client.id), None, "")
            .unwrap();
        db.finish_session(&s2.id, SessionStatus::Completed, 3000)
            .unwrap();

        let all_stats = db.get_stats(StatsRange::Week, None, None).unwrap();
        assert_eq!(all_stats.range_sessions, 2);
        assert_eq!(all_stats.range_focus_mins, 75);

        let work_stats = db.get_stats(StatsRange::Week, None, Some("Work")).unwrap();
        assert_eq!(work_stats.range_sessions, 1);
        assert_eq!(work_stats.range_focus_mins, 25);
        assert_eq!(work_stats.by_project.len(), 1);
        assert_eq!(work_stats.by_project[0].project, "backend-api");
        assert_eq!(work_stats.by_project[0].space.as_deref(), Some("Work"));
    }

    #[test]
    fn test_bulk_import_bundle_and_array_idempotent() {
        let db = Database::open_in_memory().unwrap();
        let json = r#"{
            "spaces": ["School"],
            "projects": [
                {
                    "name": "backend-api",
                    "space": "Work",
                    "activities": ["API schema", { "name": "Auth", "est": 4 }]
                },
                {
                    "project": "data-pipeline",
                    "space": "Client",
                    "activities": [{ "name": "ETL script", "est": 3 }]
                }
            ]
        }"#;
        let payload: ImportPayload = serde_json::from_str(json).unwrap();

        // Dry run writes nothing
        let dry = db.bulk_import(payload.clone(), true).unwrap();
        assert!(dry.dry_run);
        assert_eq!(dry.spaces_processed, 3);
        assert_eq!(dry.projects_processed, 2);
        assert_eq!(dry.activities_processed, 3);
        assert!(db.list_spaces().unwrap().is_empty());

        // Real import writes atomically and is idempotent on re-run
        let real = db.bulk_import(payload.clone(), false).unwrap();
        assert!(!real.dry_run);
        assert_eq!(db.list_spaces().unwrap(), vec!["Client", "School", "Work"]);
        assert_eq!(db.list_projects(false).unwrap().len(), 2);
        assert_eq!(db.list_activities(None, true).unwrap().len(), 3);

        let rerun = db.bulk_import(payload, false).unwrap();
        assert_eq!(rerun.projects_processed, 2);
        assert_eq!(db.list_projects(false).unwrap().len(), 2);
        assert_eq!(db.list_activities(None, true).unwrap().len(), 3);
    }

    #[test]
    fn test_save_and_load_last_context_skips_completed_activity() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.load_last_context().0.is_none());

        let proj = db
            .get_or_create_project_in_space("backend-api", Some("Work"), None)
            .unwrap();
        let act = db
            .get_or_create_activity(&proj.id, "API schema", 2)
            .unwrap();

        db.save_last_context(Some(&proj.id), Some(&act.id)).unwrap();
        let (loaded_p, loaded_a) = db.load_last_context();
        assert_eq!(loaded_p.as_ref().map(|p| &p.id), Some(&proj.id));
        assert_eq!(loaded_a.as_ref().map(|a| &a.id), Some(&act.id));

        // Once the activity is marked completed, startup restores the project only
        db.toggle_activity_completed(act.id.as_str()).unwrap();
        let (loaded_p2, loaded_a2) = db.load_last_context();
        assert_eq!(loaded_p2.as_ref().map(|p| &p.id), Some(&proj.id));
        assert!(loaded_a2.is_none());

        // Once the project is archived, startup falls back to unassigned
        db.set_project_archived(proj.id.as_str(), true).unwrap();
        let (loaded_p3, loaded_a3) = db.load_last_context();
        assert!(loaded_p3.is_none());
        assert!(loaded_a3.is_none());
    }

    #[test]
    fn test_recover_stale_in_progress_sessions() {
        let db = Database::open_in_memory().unwrap();
        let now = Utc::now();

        // 1. Orphaned session from 2 hours ago (25m planned) -> partial, capped at 1500s
        let s_old = db
            .start_session(PomodoroPhase::Work, 25, None, None, "old crash")
            .unwrap();
        let two_hours_ago = (now - Duration::hours(2)).to_rfc3339();
        db.conn
            .execute(
                "UPDATE sessions SET started_at = ?1 WHERE id = ?2",
                params![two_hours_ago, s_old.id],
            )
            .unwrap();

        // 2. Orphaned session from 5 seconds ago -> skipped
        let s_recent = db
            .start_session(PomodoroPhase::Work, 25, None, None, "quick crash")
            .unwrap();
        let five_secs_ago = (now - Duration::seconds(5)).to_rfc3339();
        db.conn
            .execute(
                "UPDATE sessions SET started_at = ?1 WHERE id = ?2",
                params![five_secs_ago, s_recent.id],
            )
            .unwrap();

        let recovered = db.recover_stale_sessions().unwrap();
        assert_eq!(recovered, 2);

        let r_old = db.get_session_by_id(s_old.id.as_str()).unwrap().unwrap();
        assert_eq!(r_old.status, SessionStatus::Partial);
        assert_eq!(r_old.actual_secs, 1500);
        assert!(r_old.ended_at.is_some());

        let r_recent = db.get_session_by_id(s_recent.id.as_str()).unwrap().unwrap();
        assert_eq!(r_recent.status, SessionStatus::Skipped);
        assert!(r_recent.actual_secs < 60);

        // Idempotent: second call recovers 0
        assert_eq!(db.recover_stale_sessions().unwrap(), 0);

        // Open-ended Track session (planned_mins = 0) recovers elapsed time instead of capping at 0
        let track_start = SessionStartMeta {
            source: "track".to_string(),
            ..Default::default()
        };
        let s_track = db
            .start_session_with_meta(PomodoroPhase::Work, 0, None, None, "", &track_start)
            .unwrap();
        let one_hr_ago = (Utc::now() - Duration::minutes(60)).to_rfc3339();
        db.conn
            .execute(
                "UPDATE sessions SET started_at = ?1 WHERE id = ?2",
                params![one_hr_ago, s_track.id],
            )
            .unwrap();
        assert_eq!(db.recover_stale_sessions().unwrap(), 1);
        let r_track = db.get_session_by_id(s_track.id.as_str()).unwrap().unwrap();
        assert!(r_track.is_track());
        assert_eq!(r_track.status, SessionStatus::Partial);
        assert!(r_track.actual_secs >= 3590);
    }

    #[test]
    fn test_log_manual_session_and_parse_time() {
        let db = Database::open_in_memory().unwrap();
        let proj = db
            .get_or_create_project_in_space("backend-api", Some("Work"), None)
            .unwrap();
        assert!(parse_manual_start_time("now", 40).is_ok());
        // Start early today rather than "now - 40m", which is yesterday just
        // after midnight and would miss the Today stats below.
        let start = Local::now()
            .date_naive()
            .and_hms_opt(0, 1, 0)
            .unwrap()
            .and_local_timezone(Local)
            .earliest()
            .unwrap()
            .with_timezone(&Utc);
        let rec = db
            .log_manual_session(
                40,
                start,
                Some(&proj.id),
                None,
                SessionStatus::Completed,
                "Deep refactor",
            )
            .unwrap();
        assert_eq!(rec.actual_mins(), 40);
        assert_eq!(rec.status, SessionStatus::Completed);
        assert_eq!(rec.space.as_deref(), Some("Work"));
        assert_eq!(rec.notes, "Deep refactor");

        let stats = db.get_stats(StatsRange::Today, None, Some("Work")).unwrap();
        assert_eq!(stats.today_sessions, 1);
        assert_eq!(stats.today_focus_mins, 40);

        let ics = db.export_ics(&SessionFilter::default(), "tomatui").unwrap();
        assert!(ics.replace("\r\n ", "").contains("Deep refactor"));

        assert!(parse_manual_start_time("09:30", 25).is_ok());
        assert!(parse_manual_start_time("2026-11-30 14:15", 25).is_ok());
        assert!(parse_manual_start_time("not-a-time", 25).is_err());
    }

    #[test]
    fn test_passive_telemetry_events_and_completed_at() {
        let db = Database::open_in_memory().unwrap();
        let proj = db
            .get_or_create_project_in_space("backend-api", Some("Work"), None)
            .unwrap();
        let act = db.get_or_create_activity(&proj.id, "Auth", 2).unwrap();
        assert!(act.completed_at.is_none());

        let done = db
            .toggle_activity_completed(act.id.as_str())
            .unwrap()
            .unwrap();
        assert!(done.completed);
        assert!(done.completed_at.is_some());

        let reopened = db
            .toggle_activity_completed(act.id.as_str())
            .unwrap()
            .unwrap();
        assert!(!reopened.completed);
        assert!(reopened.completed_at.is_none());

        let start_meta = SessionStartMeta {
            source: "cli_quick".to_string(),
            batch_id: Some("batch-1".to_string()),
            batch_index: Some(1),
            batch_total: Some(2),
        };
        let sess = db
            .start_session_with_meta(
                PomodoroPhase::Work,
                25,
                Some(&proj.id),
                Some(&act.id),
                "",
                &start_meta,
            )
            .unwrap();
        assert_eq!(sess.source, "cli_quick");
        assert!(sess.tz_offset_mins.is_some());
        assert_eq!(sess.batch_id.as_deref(), Some("batch-1"));
        assert_eq!(sess.batch_index, Some(1));
        assert_eq!(sess.batch_total, Some(2));

        let fin_meta = SessionFinishMeta {
            pause_count: 2,
            paused_secs: 95,
            adjusted_secs: 300,
            context_switches: 1,
        };
        db.finish_session_with_meta(&sess.id, SessionStatus::Completed, 1800, &fin_meta)
            .unwrap();

        let loaded = db.get_session_by_id(sess.id.as_str()).unwrap().unwrap();
        assert_eq!(loaded.pause_count, 2);
        assert_eq!(loaded.paused_secs, 95);
        assert_eq!(loaded.adjusted_secs, 300);
        assert_eq!(loaded.context_switches, 1);

        let all_events = db.list_events(&EventFilter::default()).unwrap();
        let types: Vec<&str> = all_events.iter().map(|e| e.event_type.as_str()).collect();
        assert!(types.contains(&"activity_completed"));
        assert!(types.contains(&"activity_reopened"));
        assert!(types.contains(&"session_started"));
        assert!(types.contains(&"completed"));

        let sess_events = db
            .list_events(&EventFilter {
                session_prefix: Some(sess.short_id().to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(sess_events.len(), 2);
    }

    #[test]
    fn test_resolve_terminal_env_distinguishes_terminals_and_ides() {
        let ghostty = resolve_terminal_env(
            Some("com.mitchellh.ghostty".to_string()),
            Some("ghostty".to_string()),
            false,
            false,
            false,
            false,
            false,
            false,
        );
        assert_eq!(ghostty.terminal, "Ghostty");
        assert_eq!(ghostty.multiplexer, None);
        assert!(!ghostty.ssh);

        let codium = resolve_terminal_env(
            Some("com.vscodium".to_string()),
            Some("vscode".to_string()),
            false,
            false,
            false,
            true,
            false,
            false,
        );
        assert_eq!(codium.terminal, "VSCodium");
        assert_eq!(codium.multiplexer.as_deref(), Some("tmux"));

        let agy = resolve_terminal_env(
            Some("com.google.antigravity".to_string()),
            Some("vscode".to_string()),
            false,
            false,
            false,
            false,
            false,
            false,
        );
        assert_eq!(agy.terminal, "Antigravity");

        let apple_term = resolve_terminal_env(
            None,
            Some("Apple_Terminal".to_string()),
            false,
            false,
            false,
            false,
            true,
            true,
        );
        assert_eq!(apple_term.terminal, "Apple Terminal");
        assert_eq!(apple_term.multiplexer.as_deref(), Some("zellij"));
        assert!(apple_term.ssh);
    }

    #[test]
    fn test_hooks_and_backup_settings_survive_tui_config_saves() {
        let dir = std::env::temp_dir().join(format!("tomatui_cfgkeys_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        // Two handles: the running TUI and a CLI invocation.
        let tui = Database::open(&path).unwrap();
        let tui_config = tui.load_config();
        let cli = Database::open(&path).unwrap();

        cli.save_hooks(&[crate::hooks::HookSpec {
            event: "completed".into(),
            command: "true".into(),
            enabled: true,
        }])
        .unwrap();
        cli.save_backup_settings(&crate::config::BackupSettings {
            enabled: false,
            keep: 3,
        })
        .unwrap();

        // The TUI saves its (older) in-memory config, e.g. after a Settings change.
        tui.save_config(&tui_config).unwrap();

        // The running TUI sees the CLI's changes without restarting, and nothing was clobbered.
        assert_eq!(tui.load_hooks().len(), 1);
        let b = tui.load_backup_settings();
        assert!(!b.enabled);
        assert_eq!(b.keep, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
