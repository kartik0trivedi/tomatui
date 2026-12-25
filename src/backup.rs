//! SQLite snapshots: manual backups, daily automatic backups, and restore.
//!
//! Snapshots are written with SQLite's online backup API, so they are
//! consistent even while the TUI is running. They live in a `backups/` folder
//! next to the database:
//!
//! - `tomatui-YYYYMMDD-HHMMSS.db`       — manual (`tomatui backup create`), never pruned
//! - `tomatui-auto-YYYYMMDD-HHMMSS.db`  — automatic (daily on TUI launch), pruned to the configured keep count
//! - `tomatui-pre-restore-…db`          — safety snapshot taken before every restore, never pruned

use crate::db::Database;
use chrono::{Local, NaiveDateTime};
use serde::Serialize;
use std::path::{Path, PathBuf};

const PREFIX: &str = "tomatui-";
const AUTO_TAG: &str = "auto-";
const PRE_RESTORE_TAG: &str = "pre-restore-";
const STAMP_FMT: &str = "%Y%m%d-%H%M%S";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupKind {
    Manual,
    Auto,
    PreRestore,
}

impl BackupKind {
    fn tag(self) -> &'static str {
        match self {
            Self::Manual => "",
            Self::Auto => AUTO_TAG,
            Self::PreRestore => PRE_RESTORE_TAG,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Auto => "auto",
            Self::PreRestore => "pre-restore",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupInfo {
    pub path: PathBuf,
    pub kind: BackupKind,
    /// Local time the snapshot was taken (`YYYY-MM-DD HH:MM:SS`).
    pub created_at: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RestoreReport {
    pub restored_from: PathBuf,
    /// Snapshot of the database as it was just before the restore.
    pub safety_backup: PathBuf,
}

/// `backups/` next to the database file.
pub fn backups_dir(db: &Database) -> Result<PathBuf, String> {
    let path = db.path();
    if path == Path::new(":memory:") {
        return Err("In-memory databases cannot be backed up".to_string());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(parent.join("backups"))
}

fn parse_name(path: &Path) -> Option<(BackupKind, NaiveDateTime)> {
    let name = path.file_name()?.to_str()?;
    let rest = name.strip_prefix(PREFIX)?.strip_suffix(".db")?;
    let (kind, stamp) = if let Some(s) = rest.strip_prefix(AUTO_TAG) {
        (BackupKind::Auto, s)
    } else if let Some(s) = rest.strip_prefix(PRE_RESTORE_TAG) {
        (BackupKind::PreRestore, s)
    } else {
        (BackupKind::Manual, rest)
    };
    // Allow a `-N` collision suffix after the timestamp.
    let stamp = stamp.get(..15)?;
    let ts = NaiveDateTime::parse_from_str(stamp, STAMP_FMT).ok()?;
    Some((kind, ts))
}

fn unique_path(dir: &Path, kind: BackupKind) -> PathBuf {
    let stamp = Local::now().format(STAMP_FMT).to_string();
    let base = format!("{}{}{}", PREFIX, kind.tag(), stamp);
    let mut candidate = dir.join(format!("{}.db", base));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{}-{}.db", base, n));
        n += 1;
    }
    candidate
}

fn info_for(path: PathBuf, kind: BackupKind, ts: NaiveDateTime) -> BackupInfo {
    let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    BackupInfo {
        path,
        kind,
        created_at: ts.format("%Y-%m-%d %H:%M:%S").to_string(),
        size_bytes,
    }
}

/// Takes a snapshot. With `out`, writes exactly there (which must not exist);
/// otherwise writes a timestamped file into `backups/`.
pub fn create(db: &Database, out: Option<&Path>, kind: BackupKind) -> Result<BackupInfo, String> {
    let dst = match out {
        Some(p) => {
            if p.exists() {
                return Err(format!(
                    "Refusing to overwrite existing file: {}",
                    p.display()
                ));
            }
            if let Some(parent) = p.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create {}: {}", parent.display(), e))?;
            }
            p.to_path_buf()
        }
        None => {
            let dir = backups_dir(db)?;
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Failed to create {}: {}", dir.display(), e))?;
            unique_path(&dir, kind)
        }
    };
    db.backup_to(&dst)
        .map_err(|e| format!("Backup to {} failed: {}", dst.display(), e))?;
    let ts = Local::now().naive_local();
    Ok(info_for(dst, kind, ts))
}

/// All recognised snapshots in `backups/`, newest first.
pub fn list(db: &Database) -> Result<Vec<BackupInfo>, String> {
    let dir = backups_dir(db)?;
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Failed to read {}: {}", dir.display(), e)),
    };
    let mut out: Vec<(NaiveDateTime, BackupInfo)> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter_map(|p| {
            let (kind, ts) = parse_name(&p)?;
            Some((ts, info_for(p, kind, ts)))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.path.cmp(&a.1.path)));
    Ok(out.into_iter().map(|(_, i)| i).collect())
}

/// Deletes automatic snapshots beyond the newest `keep`. Returns removed paths.
pub fn prune_auto(db: &Database, keep: usize) -> Result<Vec<PathBuf>, String> {
    let mut removed = Vec::new();
    for info in list(db)?
        .into_iter()
        .filter(|i| i.kind == BackupKind::Auto)
        .skip(keep)
    {
        if std::fs::remove_file(&info.path).is_ok() {
            removed.push(info.path);
        }
    }
    Ok(removed)
}

/// Takes today's automatic snapshot if enabled and none exists yet, then prunes.
/// Returns the new snapshot, if one was taken.
pub fn auto_backup_if_due(db: &Database) -> Result<Option<BackupInfo>, String> {
    let settings = db.load_backup_settings();
    if !settings.enabled || db.path() == Path::new(":memory:") {
        return Ok(None);
    }
    let today = Local::now().date_naive();
    let have_today = list(db)?.iter().any(|i| {
        i.kind == BackupKind::Auto && parse_name(&i.path).is_some_and(|(_, ts)| ts.date() == today)
    });
    if have_today {
        return Ok(None);
    }
    let info = create(db, None, BackupKind::Auto)?;
    prune_auto(db, settings.keep as usize)?;
    Ok(Some(info))
}

/// Checks that `src` is an intact tomatui database before it replaces anything.
pub fn validate_snapshot(src: &Path) -> Result<(), String> {
    use rusqlite::{Connection, OpenFlags};
    if !src.is_file() {
        return Err(format!("Backup file not found: {}", src.display()));
    }
    let conn = Connection::open_with_flags(src, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Not a readable SQLite file: {}", e))?;
    let integrity: String = conn
        .query_row("PRAGMA integrity_check;", [], |r| r.get(0))
        .map_err(|e| format!("Not a valid SQLite database: {}", e))?;
    if integrity != "ok" {
        return Err(format!("Backup failed integrity check: {}", integrity));
    }
    let has_sessions: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sessions')",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !has_sessions {
        return Err("File is a SQLite database but not a tomatui database".to_string());
    }
    Ok(())
}

/// Validates `src`, snapshots the current database, then restores `src` over it.
pub fn restore(db: &Database, src: &Path) -> Result<RestoreReport, String> {
    validate_snapshot(src)?;
    let src = src
        .canonicalize()
        .map_err(|e| format!("Failed to resolve {}: {}", src.display(), e))?;
    if db.path().canonicalize().ok().as_deref() == Some(src.as_path()) {
        return Err("Cannot restore a database onto itself".to_string());
    }
    let safety = create(db, None, BackupKind::PreRestore)?;
    db.restore_from(&src).map_err(|e| {
        format!(
            "Restore failed (current data kept; safety backup at {}): {}",
            safety.path.display(),
            e
        )
    })?;
    Ok(RestoreReport {
        restored_from: src,
        safety_backup: safety.path,
    })
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[0])
    } else {
        format!("{:.1} {}", v, UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> (PathBuf, Database) {
        let dir = std::env::temp_dir().join(format!("tomatui_backup_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::open(dir.join("tomatui.db")).unwrap();
        (dir, db)
    }

    #[test]
    fn test_parse_names() {
        let p = |s: &str| parse_name(Path::new(s)).map(|(k, _)| k);
        assert_eq!(p("tomatui-20261225-101500.db"), Some(BackupKind::Manual));
        assert_eq!(p("tomatui-auto-20261225-101500.db"), Some(BackupKind::Auto));
        assert_eq!(
            p("tomatui-pre-restore-20261225-101500-2.db"),
            Some(BackupKind::PreRestore)
        );
        assert_eq!(p("tomatui.db"), None);
        assert_eq!(p("notes.txt"), None);
    }

    #[test]
    fn test_create_list_restore_round_trip() {
        let (dir, db) = temp_db();
        db.add_space("Before").unwrap();
        let snap = create(&db, None, BackupKind::Manual).unwrap();
        assert!(snap.path.starts_with(dir.join("backups")));
        validate_snapshot(&snap.path).unwrap();

        db.add_space("After").unwrap();
        assert!(db.list_spaces().unwrap().contains(&"After".to_string()));

        let report = restore(&db, &snap.path).unwrap();
        let spaces = db.list_spaces().unwrap();
        assert!(spaces.contains(&"Before".to_string()));
        assert!(!spaces.contains(&"After".to_string()));
        validate_snapshot(&report.safety_backup).unwrap();

        let kinds: Vec<BackupKind> = list(&db).unwrap().iter().map(|i| i.kind).collect();
        assert!(kinds.contains(&BackupKind::Manual));
        assert!(kinds.contains(&BackupKind::PreRestore));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_restore_rejects_non_tomatui_files() {
        let (dir, db) = temp_db();
        let junk = dir.join("junk.db");
        std::fs::write(&junk, b"definitely not sqlite").unwrap();
        assert!(restore(&db, &junk).is_err());
        assert!(restore(&db, &dir.join("missing.db")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_auto_backup_once_per_day_and_prune() {
        let (dir, db) = temp_db();
        assert!(auto_backup_if_due(&db).unwrap().is_some());
        assert!(auto_backup_if_due(&db).unwrap().is_none());

        let backups = dir.join("backups");
        for day in 1..=5 {
            let name = format!("tomatui-auto-202601{:02}-090000.db", day);
            std::fs::copy(&list(&db).unwrap()[0].path, backups.join(name)).unwrap();
        }
        let removed = prune_auto(&db, 3).unwrap();
        assert_eq!(removed.len(), 3);
        assert_eq!(
            list(&db)
                .unwrap()
                .iter()
                .filter(|i| i.kind == BackupKind::Auto)
                .count(),
            3
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_create_refuses_overwrite() {
        let (dir, db) = temp_db();
        let out = dir.join("explicit.db");
        create(&db, Some(&out), BackupKind::Manual).unwrap();
        assert!(create(&db, Some(&out), BackupKind::Manual).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
