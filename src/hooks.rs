//! User-configured lifecycle hooks.
//!
//! A hook is a shell command that runs whenever a matching lifecycle event is
//! recorded (`session_started`, `completed`, `paused`, ...). Hooks run detached
//! in the background so they never block the timer: stdin receives the event as
//! JSON, a set of `TOMATUI_*` environment variables carries the same data, and
//! stdout/stderr are appended to `hooks.log` next to the database.
//!
//! Hooks are stored in the local config and can only be managed from the CLI
//! (`tomatui hooks ...`), never over live IPC or MCP.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Every lifecycle event type that tomatui records (and that hooks can match).
pub const EVENT_TYPES: &[&str] = &[
    "app_opened",
    "app_closed",
    "session_started",
    "paused",
    "resumed",
    "extended",
    "trimmed",
    "context_switched",
    "note_updated",
    "completed",
    "stopped",
    "skipped",
    "crash_recovered",
    "manual_logged",
    "activity_completed",
    "activity_reopened",
    "goal_reached",
];

/// Wildcard event selector matching every event.
pub const ANY_EVENT: &str = "*";

/// Hooks are killed if they are still running after this long.
pub const HOOK_TIMEOUT: Duration = Duration::from_secs(30);

/// Set in every hook's environment. Events recorded by a process that has it
/// (e.g. a hook that runs `tomatui sessions add`) do not fire hooks again,
/// which prevents accidental hook → event → hook loops.
pub const HOOK_ENV_MARKER: &str = "TOMATUI_HOOK";

/// Set to `1` to disable all hooks for a process.
pub const DISABLE_ENV: &str = "TOMATUI_NO_HOOKS";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookSpec {
    /// Event type to match, or `*` for every event.
    pub event: String,
    /// Shell command (`sh -c` on Unix, `cmd /C` on Windows).
    pub command: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

impl HookSpec {
    pub fn matches(&self, event_type: &str) -> bool {
        self.enabled && (self.event == ANY_EVENT || self.event == event_type)
    }
}

/// Validates an event selector given by the user.
pub fn validate_event(event: &str) -> Result<String, String> {
    let e = event.trim();
    if e == ANY_EVENT || EVENT_TYPES.contains(&e) {
        Ok(e.to_string())
    } else {
        Err(format!(
            "Unknown event '{}'. Use '*' or one of: {}",
            e,
            EVENT_TYPES.join(", ")
        ))
    }
}

/// Whether hooks may fire in this process at all.
pub fn hooks_allowed_in_process() -> bool {
    let set = |k: &str| std::env::var(k).is_ok_and(|v| !v.trim().is_empty() && v.trim() != "0");
    !set(DISABLE_ENV) && !set(HOOK_ENV_MARKER)
}

/// The JSON document passed to a hook on stdin (and as `TOMATUI_EVENT_JSON`).
#[derive(Debug, Clone, Serialize)]
pub struct HookPayload {
    pub event: String,
    pub occurred_at: String,
    pub session_id: Option<String>,
    pub delta_secs: Option<i64>,
    pub metadata: Option<serde_json::Value>,
    /// The full session row (project, activity, space, durations...) when the
    /// event belongs to a session.
    pub session: Option<serde_json::Value>,
}

impl HookPayload {
    fn env_pairs(&self) -> Vec<(&'static str, String)> {
        let field = |k: &str| {
            self.session
                .as_ref()
                .and_then(|s| s.get(k))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string()
        };
        vec![
            ("TOMATUI_EVENT", self.event.clone()),
            ("TOMATUI_OCCURRED_AT", self.occurred_at.clone()),
            (
                "TOMATUI_SESSION_ID",
                self.session_id.clone().unwrap_or_default(),
            ),
            (
                "TOMATUI_DELTA_SECS",
                self.delta_secs.map(|d| d.to_string()).unwrap_or_default(),
            ),
            ("TOMATUI_SPACE", field("space")),
            ("TOMATUI_PROJECT", field("project_name")),
            ("TOMATUI_ACTIVITY", field("activity_name")),
            ("TOMATUI_PHASE", field("phase")),
            (
                "TOMATUI_EVENT_JSON",
                serde_json::to_string(self).unwrap_or_default(),
            ),
        ]
    }
}

fn shell_command(command: &str) -> Command {
    #[cfg(windows)]
    {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(command);
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("sh");
        c.arg("-c").arg(command);
        c
    }
}

/// `hooks.log` lives next to the database (none for in-memory databases).
pub fn log_path_for_db(db_path: &Path) -> Option<PathBuf> {
    if db_path == Path::new(":memory:") {
        return None;
    }
    let dir = db_path.parent().filter(|p| !p.as_os_str().is_empty())?;
    Some(dir.join("hooks.log"))
}

fn spawn_hook(
    hook: &HookSpec,
    payload: &HookPayload,
    stdout: Stdio,
    stderr: Stdio,
) -> std::io::Result<Child> {
    let mut cmd = shell_command(&hook.command);
    cmd.stdin(Stdio::piped())
        .stdout(stdout)
        .stderr(stderr)
        .env(HOOK_ENV_MARKER, "1");
    for (k, v) in payload.env_pairs() {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let mut json = serde_json::to_string(payload).unwrap_or_default();
        json.push('\n');
        // Small payload; fits in the pipe buffer even if the hook never reads it.
        let _ = stdin.write_all(json.as_bytes());
    }
    Ok(child)
}

fn wait_with_timeout(child: &mut Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn open_log(log_path: Option<&Path>) -> Option<std::fs::File> {
    let path = log_path?;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()
}

fn log_line(log_path: Option<&Path>, line: &str) {
    if let Some(mut f) = open_log(log_path) {
        let _ = writeln!(f, "{}", line);
    }
}

/// Fires every matching hook in the background. Never blocks and never fails:
/// spawn errors, non-zero exits and timeouts are written to `hooks.log`.
pub fn dispatch(hooks: &[HookSpec], payload: &HookPayload, log_path: Option<&Path>) {
    for hook in hooks.iter().filter(|h| h.matches(&payload.event)) {
        let (out, err) = match open_log(log_path).and_then(|f| Some((f.try_clone().ok()?, f))) {
            Some((a, b)) => (Stdio::from(a), Stdio::from(b)),
            None => (Stdio::null(), Stdio::null()),
        };
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        log_line(
            log_path,
            &format!("[{}] {} → {}", stamp, payload.event, hook.command),
        );
        match spawn_hook(hook, payload, out, err) {
            Ok(mut child) => {
                let log = log_path.map(Path::to_path_buf);
                let command = hook.command.clone();
                // Reap the child (and enforce the timeout) off the UI thread.
                std::thread::spawn(move || match wait_with_timeout(&mut child, HOOK_TIMEOUT) {
                    Some(status) if status.success() => {}
                    Some(status) => log_line(
                        log.as_deref(),
                        &format!("  ! `{}` exited with {}", command, status),
                    ),
                    None => log_line(
                        log.as_deref(),
                        &format!(
                            "  ! `{}` killed after {}s timeout",
                            command,
                            HOOK_TIMEOUT.as_secs()
                        ),
                    ),
                });
            }
            Err(e) => log_line(log_path, &format!("  ! failed to start: {}", e)),
        }
    }
}

/// Result of running a hook synchronously via `tomatui hooks test`.
#[derive(Debug, Clone, Serialize)]
pub struct HookTestResult {
    pub command: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs every matching hook in the foreground and captures its output.
pub fn run_test(hooks: &[HookSpec], payload: &HookPayload) -> Vec<HookTestResult> {
    let mut results = Vec::new();
    for hook in hooks.iter().filter(|h| h.matches(&payload.event)) {
        let result = match spawn_hook(hook, payload, Stdio::piped(), Stdio::piped()) {
            Ok(mut child) => {
                // Drain pipes on threads so a chatty hook can't deadlock on a full pipe.
                let mut so = child.stdout.take();
                let mut se = child.stderr.take();
                let t_out = std::thread::spawn(move || read_all(so.as_mut()));
                let t_err = std::thread::spawn(move || read_all(se.as_mut()));
                let status = wait_with_timeout(&mut child, HOOK_TIMEOUT);
                HookTestResult {
                    command: hook.command.clone(),
                    exit_code: status.and_then(|s| s.code()),
                    timed_out: status.is_none(),
                    stdout: t_out.join().unwrap_or_default(),
                    stderr: t_err.join().unwrap_or_default(),
                }
            }
            Err(e) => HookTestResult {
                command: hook.command.clone(),
                exit_code: None,
                timed_out: false,
                stdout: String::new(),
                stderr: format!("failed to start: {}", e),
            },
        };
        results.push(result);
    }
    results
}

fn read_all<R: std::io::Read>(r: Option<&mut R>) -> String {
    let mut s = String::new();
    if let Some(r) = r {
        let _ = r.read_to_string(&mut s);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(event: &str) -> HookPayload {
        HookPayload {
            event: event.to_string(),
            occurred_at: "2026-12-25T10:00:00Z".to_string(),
            session_id: Some("abc123".to_string()),
            delta_secs: Some(60),
            metadata: None,
            session: Some(serde_json::json!({
                "project_name": "backend-api",
                "activity_name": "schema",
                "space": "Work",
                "phase": "Work"
            })),
        }
    }

    #[test]
    fn test_matching_and_validation() {
        let h = HookSpec {
            event: "completed".into(),
            command: "true".into(),
            enabled: true,
        };
        assert!(h.matches("completed"));
        assert!(!h.matches("paused"));
        let any = HookSpec {
            event: "*".into(),
            ..h.clone()
        };
        assert!(any.matches("paused"));
        let off = HookSpec {
            enabled: false,
            ..any
        };
        assert!(!off.matches("paused"));
        assert!(validate_event("completed").is_ok());
        assert!(validate_event("*").is_ok());
        assert!(validate_event("finished").is_err());
    }

    #[test]
    fn test_env_pairs_carry_session_context() {
        let env = payload("completed").env_pairs();
        let get = |k: &str| env.iter().find(|(n, _)| *n == k).unwrap().1.clone();
        assert_eq!(get("TOMATUI_EVENT"), "completed");
        assert_eq!(get("TOMATUI_PROJECT"), "backend-api");
        assert_eq!(get("TOMATUI_SPACE"), "Work");
        assert_eq!(get("TOMATUI_DELTA_SECS"), "60");
        assert!(get("TOMATUI_EVENT_JSON").contains("\"backend-api\""));
    }

    #[cfg(unix)]
    #[test]
    fn test_run_test_captures_env_and_stdin() {
        let hooks = vec![HookSpec {
            event: "*".into(),
            command: "echo \"$TOMATUI_EVENT:$TOMATUI_PROJECT:$TOMATUI_HOOK\"; cat; exit 3".into(),
            enabled: true,
        }];
        let res = run_test(&hooks, &payload("paused"));
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].exit_code, Some(3));
        assert!(res[0].stdout.starts_with("paused:backend-api:1\n"));
        assert!(res[0].stdout.contains("\"event\":\"paused\""));
    }

    #[cfg(unix)]
    #[test]
    fn test_dispatch_writes_log() {
        let dir = std::env::temp_dir().join(format!("tomatui_hooks_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("hooks.log");
        let hooks = vec![HookSpec {
            event: "completed".into(),
            command: "echo ran-$TOMATUI_EVENT".into(),
            enabled: true,
        }];
        dispatch(&hooks, &payload("completed"), Some(&log));
        dispatch(&hooks, &payload("paused"), Some(&log)); // no match
        let mut text = String::new();
        for _ in 0..100 {
            text = std::fs::read_to_string(&log).unwrap_or_default();
            if text.contains("ran-completed") {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(text.contains("completed → echo ran-$TOMATUI_EVENT"));
        assert!(text.contains("ran-completed"));
        assert!(!text.contains("paused"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
