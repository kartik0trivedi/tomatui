use crate::db::{
    parse_manual_start_time, Database, EventFilter, ImportPayload, SessionFilter, SessionStatus,
    StatsRange,
};
use crate::ics_server;
use crate::ipc::{self, IpcRequest};
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use std::io::Read;
use std::path::PathBuf;

#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    pub space: Option<String>,
    pub project: Option<String>,
    pub activity: Option<String>,
    pub work_mins: Option<u32>,
    pub break_mins: Option<u32>,
    pub batches: Option<u32>,
    pub autostart: bool,
    pub exit_on_done: bool,
    pub track: bool,
}

#[derive(Debug, Parser)]
#[command(
    name = "tomatui",
    version,
    about = "Clean Pomodoro TUI & agent-friendly CLI backed by SQLite.\nQuick launch: tomatui PROJECT_NAME --25 --2\nAI agents:    tomatui guide --json"
)]
pub struct Cli {
    /// Output structured JSON (ideal for AI agents and scripts)
    #[arg(long, global = true)]
    pub json: bool,

    /// Custom SQLite database path
    #[arg(long, global = true)]
    pub db: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Start a Pomodoro session or batch in the TUI
    Start {
        /// Optional project name (auto-created if new)
        project: Option<String>,
        /// Optional space / group for the project (e.g. School, Work, Client, Personal)
        #[arg(long)]
        space: Option<String>,
        /// Focus duration in minutes
        #[arg(short = 'd', long = "duration")]
        duration: Option<u32>,
        /// Number of Pomodoro batches
        #[arg(short = 'n', long = "batches")]
        batches: Option<u32>,
        /// Break duration in minutes (default: 5)
        #[arg(short = 'b', long = "break")]
        break_mins: Option<u32>,
        /// Activity within the project
        #[arg(short = 'a', long = "activity")]
        activity: Option<String>,
        /// Open in standby mode instead of starting immediately
        #[arg(long)]
        no_autostart: bool,
        /// Exit TUI automatically when all batches finish
        #[arg(long)]
        exit_on_done: bool,
    },
    /// Start an open-ended count-up time tracking session in the TUI
    Track {
        /// Optional project name (auto-created if new)
        project: Option<String>,
        /// Optional space / group for the project
        #[arg(long)]
        space: Option<String>,
        /// Activity within the project
        #[arg(short = 'a', long = "activity")]
        activity: Option<String>,
        /// Open in standby mode instead of starting immediately
        #[arg(long)]
        no_autostart: bool,
    },
    /// Manage spaces (high-level groups above projects: teams, clients, orgs)
    Spaces {
        #[command(subcommand)]
        action: SpaceCmd,
    },
    /// Manage projects
    Projects {
        #[command(subcommand)]
        action: ProjectCmd,
    },
    /// Manage activities within projects
    Activities {
        #[command(subcommand)]
        action: ActivityCmd,
    },
    /// Bulk-import spaces, projects, and activities from JSON (file or stdin)
    Import {
        /// Path to JSON file (omit or pass '-' to read from stdin)
        file: Option<PathBuf>,
        /// Validate and preview counts without writing to SQLite
        #[arg(long)]
        dry_run: bool,
    },
    /// Print a complete command & schema guide for AI agents and scripts
    #[command(visible_aliases = ["agent-help", "schema"])]
    Guide,
    /// Query and edit recorded sessions
    Sessions {
        #[command(subcommand)]
        action: SessionCmd,
    },
    /// Query passive local telemetry events (app open/close, pauses, resumes, extensions, switches)
    Events {
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        /// Filter by event type (e.g. app_opened, paused, resumed, extended, context_switched)
        #[arg(long = "type")]
        event_type: Option<String>,
        /// Filter by session ID or prefix
        #[arg(long)]
        session: Option<String>,
        /// Maximum events to return (default: 100)
        #[arg(long)]
        limit: Option<usize>,
    },
    /// View focus statistics and breakdowns
    Stats {
        /// Range: today, week, month, year, all
        #[arg(long, default_value = "week")]
        range: String,
        /// Filter by space name
        #[arg(long)]
        space: Option<String>,
        /// Filter by project name
        #[arg(long)]
        project: Option<String>,
    },
    /// Export session history as JSON, CSV, or iCalendar (ICS)
    Export {
        /// Output format: json, csv, or ics
        #[arg(long, default_value = "json")]
        format: String,
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        space: Option<String>,
        #[arg(long)]
        project: Option<String>,
    },
    /// Serve or inspect local offline iCalendar (ICS) feeds on 127.0.0.1
    Calendar {
        #[command(subcommand)]
        action: CalendarCmd,
    },
    /// Inspect or control a live running tomatui TUI instance over local IPC
    Live {
        #[command(subcommand)]
        action: LiveCmd,
    },
    /// Shorthand for `tomatui live status` — inspect the live running timer
    Status,
    /// Generate shell completion scripts (bash, zsh, fish, elvish, powershell)
    Completions {
        /// Target shell
        shell: Shell,
    },
    /// Print the active SQLite database path
    DbPath,
    /// Run shell commands on lifecycle events (session_started, completed, paused, ...)
    Hooks {
        #[command(subcommand)]
        action: HookCmd,
    },
    /// Create, list, or restore SQLite snapshots of your data
    Backup {
        #[command(subcommand)]
        action: BackupCmd,
    },
    /// Run a Model Context Protocol (MCP) server on stdio for AI agents
    Mcp,
    /// Daily / weekly focus goals and live progress
    Goals {
        #[command(subcommand)]
        action: Option<GoalCmd>,
    },
    /// Focus quality, peak hours, and estimate accuracy
    Insights {
        /// Range: today, week, month, year, all
        #[arg(long, default_value = "week")]
        range: String,
        #[arg(long)]
        space: Option<String>,
        #[arg(long)]
        project: Option<String>,
    },
    /// Manually check for or install a newer release from GitHub (zero telemetry)
    Update {
        /// Only check whether a newer release exists without installing
        #[arg(long)]
        check: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum GoalCmd {
    /// List goals with live progress (default)
    List,
    /// Add a goal, e.g. `tomatui goals add daily 4h` or `goals add weekly 20 --pomodoros --space Work`
    Add {
        /// daily or weekly
        period: String,
        /// Focus time (90m, 4h, 2h30m) or, with --pomodoros, a count
        target: String,
        /// Count completed pomodoros instead of focus time
        #[arg(long)]
        pomodoros: bool,
        /// Only count sessions in this Space
        #[arg(long, conflicts_with = "project")]
        space: Option<String>,
        /// Only count sessions in this project
        #[arg(long)]
        project: Option<String>,
    },
    /// Remove a goal by id (or unique id prefix)
    Remove { id: String },
    /// Resume a paused goal
    Enable { id: String },
    /// Pause a goal without removing it
    Disable { id: String },
}

#[derive(Debug, Subcommand)]
pub enum HookCmd {
    /// List configured hooks
    List,
    /// List the event types a hook can match
    Events,
    /// Add a hook, e.g. `tomatui hooks add completed 'notify-send "Break time"'`
    Add {
        /// Event type to match, or '*' for every event
        event: String,
        /// Shell command (sh -c on Unix, cmd /C on Windows)
        command: String,
    },
    /// Remove a hook by its number in `tomatui hooks list`
    Remove { number: usize },
    /// Enable a disabled hook
    Enable { number: usize },
    /// Disable a hook without removing it
    Disable { number: usize },
    /// Run matching hooks now with a sample payload and show their output
    Test {
        /// Event type to simulate
        event: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum BackupCmd {
    /// Take a snapshot now (default: timestamped file in the backups folder)
    Create {
        /// Write the snapshot to this exact path instead
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// List snapshots in the backups folder, newest first
    List,
    /// Replace the current database with a snapshot (a safety snapshot is taken first)
    Restore {
        /// Snapshot file to restore
        file: PathBuf,
        /// Restore even if a tomatui TUI is running (it should be restarted afterwards)
        #[arg(long)]
        force: bool,
    },
    /// Show or change daily automatic snapshots taken when the TUI launches
    Auto {
        /// Turn automatic snapshots on
        #[arg(long, conflicts_with = "off")]
        on: bool,
        /// Turn automatic snapshots off
        #[arg(long)]
        off: bool,
        /// How many automatic snapshots to keep (1–365)
        #[arg(long)]
        keep: Option<u32>,
    },
}

#[derive(Debug, Subcommand)]
pub enum CalendarCmd {
    /// Run a read-only local 127.0.0.1 HTTP iCalendar server for Apple Calendar, Outlook & Thunderbird
    Serve {
        /// Localhost port to bind (default: from Settings or 17420)
        #[arg(long)]
        port: Option<u16>,
    },
    /// Print local subscription URLs (all sessions + per-Space feeds)
    Url {
        /// Localhost port (default: from Settings or 17420)
        #[arg(long)]
        port: Option<u16>,
    },
}

#[derive(Debug, Subcommand)]
pub enum LiveCmd {
    /// Query live countdown status
    Status,
    /// Pause the live timer
    Pause,
    /// Resume (or start) the live timer
    Resume,
    /// Toggle pause/resume on the live timer
    Toggle,
    /// Skip the current phase on the live timer
    Skip,
    /// Stop the current session and return to idle
    Stop,
    /// Switch active Space / Project / Activity on the live timer
    Switch {
        #[arg(long)]
        space: Option<String>,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        activity: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum SpaceCmd {
    List,
    Add { name: String },
    Delete { name: String },
}

#[derive(Debug, Subcommand)]
pub enum ProjectCmd {
    List {
        #[arg(long)]
        archived: bool,
    },
    Add {
        name: String,
        #[arg(long)]
        space: Option<String>,
        #[arg(long)]
        color: Option<String>,
    },
    Archive {
        project: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum ActivityCmd {
    List {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
    },
    Add {
        project: String,
        name: String,
        #[arg(long, default_value_t = 1)]
        est: u32,
    },
    Done {
        id: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum SessionCmd {
    /// Log a retroactive / missed focus session
    Add {
        /// Duration in minutes (1–480)
        #[arg(short = 'd', long = "mins", default_value_t = 25)]
        mins: u32,
        /// Optional space name
        #[arg(long)]
        space: Option<String>,
        /// Optional project name (auto-created if new)
        #[arg(long)]
        project: Option<String>,
        /// Optional activity name (requires --project)
        #[arg(long)]
        activity: Option<String>,
        /// Start time: 'now' (ended just now), 'HH:MM', 'YYYY-MM-DD HH:MM', or RFC 3339
        #[arg(long, default_value = "now")]
        at: String,
        /// Optional notes
        #[arg(long, default_value = "")]
        notes: String,
    },
    List {
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        space: Option<String>,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        unassigned: bool,
        #[arg(long)]
        limit: Option<usize>,
    },
    Edit {
        /// Session ID or unique prefix (e.g. a4f91c20)
        id: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        activity: Option<String>,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        notes: Option<String>,
        /// Clear project & activity assignment
        #[arg(long)]
        unassign: bool,
    },
    Delete {
        id: String,
    },
}

const KNOWN_SUBCOMMANDS: &[&str] = &[
    "start",
    "track",
    "spaces",
    "projects",
    "activities",
    "sessions",
    "events",
    "stats",
    "import",
    "export",
    "calendar",
    "live",
    "status",
    "completions",
    "guide",
    "agent-help",
    "schema",
    "db-path",
    "hooks",
    "backup",
    "mcp",
    "goals",
    "insights",
    "update",
    "help",
];

/// Rewrites ergonomic shorthand like `tomatui PROJECT --25 --2` into
/// `tomatui start PROJECT --duration 25 --batches 2` before clap parses it.
pub fn normalize_shorthand_args<I, S>(args: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let raw: Vec<String> = args.into_iter().map(Into::into).collect();
    if raw.len() <= 1 {
        return raw;
    }

    // Check if any token after argv[0] is a known subcommand or --help/-h/--version/-V
    let mut idx = 1;
    let mut saw_subcommand = false;
    let mut saw_shorthand_trigger = false;

    while idx < raw.len() {
        let tok = &raw[idx];
        if matches!(tok.as_str(), "-h" | "--help" | "-V" | "--version") {
            return raw;
        }
        if tok == "--db" {
            idx += 2;
            continue;
        }
        if tok == "--json" {
            idx += 1;
            continue;
        }
        if KNOWN_SUBCOMMANDS.contains(&tok.as_str()) {
            saw_subcommand = true;
            break;
        }
        // Any positional project name or numeric flag like --25 triggers shorthand start
        if !tok.starts_with('-') || parse_numeric_flag(tok).is_some() {
            saw_shorthand_trigger = true;
        }
        idx += 1;
    }

    if saw_subcommand || !saw_shorthand_trigger {
        return raw;
    }

    let mut out = Vec::with_capacity(raw.len() + 4);
    out.push(raw[0].clone());

    let mut global_flags = Vec::new();
    let mut start_args = Vec::new();
    let mut numeric_count = 0usize;

    let mut i = 1;
    while i < raw.len() {
        let tok = &raw[i];
        if tok == "--db" && i + 1 < raw.len() {
            global_flags.push(tok.clone());
            global_flags.push(raw[i + 1].clone());
            i += 2;
            continue;
        }
        if tok == "--json" {
            global_flags.push(tok.clone());
            i += 1;
            continue;
        }
        if let Some(num) = parse_numeric_flag(tok) {
            numeric_count += 1;
            if numeric_count == 1 {
                start_args.push("--duration".to_string());
                start_args.push(num.to_string());
            } else if numeric_count == 2 {
                start_args.push("--batches".to_string());
                start_args.push(num.to_string());
            } else if numeric_count == 3 {
                start_args.push("--break".to_string());
                start_args.push(num.to_string());
            }
            i += 1;
            continue;
        }
        start_args.push(tok.clone());
        i += 1;
    }

    out.extend(global_flags);
    out.push("start".to_string());
    out.extend(start_args);
    out
}

fn parse_numeric_flag(tok: &str) -> Option<u32> {
    let rest = tok.strip_prefix("--")?;
    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    rest.parse::<u32>().ok()
}

pub enum CliDispatch {
    LaunchTui(LaunchOptions),
    Handled,
}

pub fn execute_cli(cli: Cli, db: &Database) -> Result<CliDispatch, String> {
    let json = cli.json;
    match cli.command {
        None => Ok(CliDispatch::LaunchTui(LaunchOptions::default())),
        Some(Command::Start {
            project,
            space,
            duration,
            batches,
            break_mins,
            activity,
            no_autostart,
            exit_on_done,
        }) => Ok(CliDispatch::LaunchTui(LaunchOptions {
            space,
            project,
            activity,
            work_mins: duration,
            break_mins,
            batches,
            autostart: !no_autostart,
            exit_on_done,
            track: false,
        })),
        Some(Command::Track {
            project,
            space,
            activity,
            no_autostart,
        }) => Ok(CliDispatch::LaunchTui(LaunchOptions {
            space,
            project,
            activity,
            work_mins: None,
            break_mins: None,
            batches: None,
            autostart: !no_autostart,
            exit_on_done: false,
            track: true,
        })),
        Some(Command::DbPath) => {
            let p = db.path().display().to_string();
            if json {
                println!("{}", serde_json::json!({ "db_path": p }));
            } else {
                println!("{}", p);
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Update { check }) => {
            let info = crate::updater::check_for_update()?;
            if check || !info.update_available {
                if json {
                    println!("{}", serde_json::to_string_pretty(&info).unwrap());
                } else if info.update_available {
                    println!(
                        "tomatui v{} is available (you have v{})",
                        info.latest, info.current
                    );
                    println!("Release notes: {}", info.url);
                    println!("Update with  : {}", info.install_hint);
                } else {
                    println!("You're on the latest version (v{}).", info.current);
                }
                return Ok(CliDispatch::Handled);
            }

            if !json {
                eprintln!(
                    "Downloading and verifying tomatui v{} (SHA-256)…",
                    info.latest
                );
            }
            let installed = crate::updater::install_update(&info.latest)?;
            if json {
                print_json(&serde_json::json!({
                    "updated": true,
                    "from": installed.from,
                    "to": installed.to,
                    "exe_path": installed.exe_path,
                    "url": info.url,
                }));
            } else {
                println!(
                    "Updated tomatui v{} → v{} ({})",
                    installed.from, installed.to, installed.exe_path
                );
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Completions { shell }) => {
            let mut cmd = Cli::command();
            clap_complete::generate(shell, &mut cmd, "tomatui", &mut std::io::stdout());
            Ok(CliDispatch::Handled)
        }
        Some(Command::Mcp) => {
            crate::mcp::serve(db).map_err(|e| format!("MCP server I/O error: {}", e))?;
            Ok(CliDispatch::Handled)
        }
        Some(Command::Hooks { action }) => {
            run_hooks_cmd(db, action, json)?;
            Ok(CliDispatch::Handled)
        }
        Some(Command::Backup { action }) => {
            run_backup_cmd(db, action, json)?;
            Ok(CliDispatch::Handled)
        }
        Some(Command::Goals { action }) => {
            run_goals_cmd(db, action.unwrap_or(GoalCmd::List), json)?;
            Ok(CliDispatch::Handled)
        }
        Some(Command::Insights {
            range,
            space,
            project,
        }) => {
            let r = StatsRange::parse_user(&range).ok_or_else(|| {
                format!("Invalid range '{}'. Use today|week|month|year|all.", range)
            })?;
            let report = crate::insights::build(db, r, space.as_deref(), project.as_deref())
                .map_err(|e| e.to_string())?;
            if json {
                print_json(&serde_json::to_value(&report).unwrap());
            } else {
                print_insights(&report);
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Status) => {
            let resp = ipc::send_request(&IpcRequest::Status)?;
            print_live_response(&resp, json);
            Ok(CliDispatch::Handled)
        }
        Some(Command::Live { action }) => {
            let req = match action {
                LiveCmd::Status => IpcRequest::Status,
                LiveCmd::Pause => IpcRequest::Pause,
                LiveCmd::Resume => IpcRequest::Resume,
                LiveCmd::Toggle => IpcRequest::Toggle,
                LiveCmd::Skip => IpcRequest::Skip,
                LiveCmd::Stop => IpcRequest::Stop,
                LiveCmd::Switch {
                    space,
                    project,
                    activity,
                } => IpcRequest::Switch {
                    space,
                    project,
                    activity,
                },
            };
            let resp = ipc::send_request(&req)?;
            print_live_response(&resp, json);
            Ok(CliDispatch::Handled)
        }
        Some(Command::Spaces { action }) => {
            match action {
                SpaceCmd::List => {
                    let spaces = db.list_spaces().map_err(|e| e.to_string())?;
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({ "spaces": spaces }))
                                .unwrap()
                        );
                    } else if spaces.is_empty() {
                        println!("No spaces yet. Create one with `tomatui spaces add <NAME>`.");
                    } else {
                        for sp in spaces {
                            println!("{}", sp);
                        }
                    }
                }
                SpaceCmd::Add { name } => {
                    let stored = db.add_space(&name).map_err(|e| e.to_string())?;
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({ "space": stored }))
                                .unwrap()
                        );
                    } else {
                        println!("Space ready: {}", stored);
                    }
                }
                SpaceCmd::Delete { name } => {
                    let deleted = db.delete_space(&name).map_err(|e| e.to_string())?;
                    if json {
                        println!(
                            "{}",
                            serde_json::json!({ "deleted": deleted, "space": name })
                        );
                    } else if deleted {
                        println!("Removed space: {} (projects kept ungrouped)", name);
                    } else {
                        return Err(format!("Space not found: {}", name));
                    }
                }
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Import { file, dry_run }) => {
            let raw = match file {
                Some(ref path) if path.as_os_str() != "-" => std::fs::read_to_string(path)
                    .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?,
                _ => {
                    let mut buf = String::new();
                    std::io::stdin()
                        .read_to_string(&mut buf)
                        .map_err(|e| format!("Failed to read stdin: {}", e))?;
                    buf
                }
            };
            let payload: ImportPayload =
                serde_json::from_str(&raw).map_err(|e| format!("Invalid import JSON: {}", e))?;
            let summary = db
                .bulk_import(payload, dry_run)
                .map_err(|e| e.to_string())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&summary).unwrap());
            } else {
                let prefix = if summary.dry_run { "[dry-run] " } else { "" };
                println!(
                    "{}Imported {} space(s), {} project(s), {} activity(ies).",
                    prefix,
                    summary.spaces_processed,
                    summary.projects_processed,
                    summary.activities_processed
                );
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Guide) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&agent_guide_json(db)).unwrap()
                );
            } else {
                print!("{}", agent_guide_markdown(db));
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Projects { action }) => {
            match action {
                ProjectCmd::List { archived } => {
                    let projects = db.list_projects(archived).map_err(|e| e.to_string())?;
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(
                                &serde_json::json!({ "projects": projects })
                            )
                            .unwrap()
                        );
                    } else if projects.is_empty() {
                        println!("No projects yet. Create one with `tomatui projects add <NAME>`.");
                    } else {
                        for p in projects {
                            let tag = if p.archived { " [archived]" } else { "" };
                            let sp = p.space.as_deref().unwrap_or("-");
                            println!(
                                "{:<14} {:<24} {:>4} sessions  {:>5}m{}",
                                sp, p.name, p.session_count, p.total_focus_mins, tag
                            );
                        }
                    }
                }
                ProjectCmd::Add { name, space, color } => {
                    let proj = db
                        .get_or_create_project_in_space(&name, space.as_deref(), color.as_deref())
                        .map_err(|e| e.to_string())?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&proj).unwrap());
                    } else if let Some(ref sp) = proj.space {
                        println!(
                            "Project ready: {} / {} ({})",
                            sp,
                            proj.name,
                            proj.id.short()
                        );
                    } else {
                        println!("Project ready: {} ({})", proj.name, proj.id.short());
                    }
                }
                ProjectCmd::Archive { project } => {
                    let ok = db
                        .set_project_archived(&project, true)
                        .map_err(|e| e.to_string())?;
                    if json {
                        println!(
                            "{}",
                            serde_json::json!({ "archived": ok, "project": project })
                        );
                    } else if ok {
                        println!("Archived project: {}", project);
                    } else {
                        return Err(format!("Project not found: {}", project));
                    }
                }
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Activities { action }) => {
            match action {
                ActivityCmd::List { project, all } => {
                    let proj_id = if let Some(ref p) = project {
                        Some(
                            db.find_project_by_name_or_id(p)
                                .map_err(|e| e.to_string())?
                                .ok_or_else(|| format!("Project not found: {}", p))?
                                .id,
                        )
                    } else {
                        None
                    };
                    let acts = db
                        .list_activities(proj_id.as_ref(), all)
                        .map_err(|e| e.to_string())?;
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(
                                &serde_json::json!({ "activities": acts })
                            )
                            .unwrap()
                        );
                    } else if acts.is_empty() {
                        println!("No activities found.");
                    } else {
                        for a in acts {
                            let mark = if a.completed { "[x]" } else { "[ ]" };
                            println!(
                                "{} {}  {:<18} {:<26} {}/{} ({}m)",
                                a.id.short(),
                                mark,
                                a.project_name,
                                a.name,
                                a.pomodoros_spent,
                                a.estimated_pomodoros,
                                a.total_focus_mins
                            );
                        }
                    }
                }
                ActivityCmd::Add { project, name, est } => {
                    let proj = db
                        .get_or_create_project(&project, None)
                        .map_err(|e| e.to_string())?;
                    let act = db
                        .get_or_create_activity(&proj.id, &name, est)
                        .map_err(|e| e.to_string())?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&act).unwrap());
                    } else {
                        println!(
                            "Activity ready: {} / {} ({})",
                            proj.name,
                            act.name,
                            act.id.short()
                        );
                    }
                }
                ActivityCmd::Done { id } => {
                    let updated = db
                        .toggle_activity_completed(&id)
                        .map_err(|e| e.to_string())?
                        .ok_or_else(|| format!("Activity not found: {}", id))?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&updated).unwrap());
                    } else {
                        println!(
                            "Activity {} marked {}",
                            updated.name,
                            if updated.completed { "done" } else { "active" }
                        );
                    }
                }
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Sessions { action }) => {
            match action {
                SessionCmd::Add {
                    mins,
                    space,
                    project,
                    activity,
                    at,
                    notes,
                } => {
                    let started_at = parse_manual_start_time(&at, mins)?;
                    let proj = match project.as_deref() {
                        Some(p) if !p.trim().is_empty() => Some(
                            db.get_or_create_project_in_space(p, space.as_deref(), None)
                                .map_err(|e| e.to_string())?,
                        ),
                        _ => None,
                    };
                    let act = match (&proj, activity.as_deref()) {
                        (Some(p), Some(a)) if !a.trim().is_empty() => Some(
                            db.get_or_create_activity(&p.id, a, 1)
                                .map_err(|e| e.to_string())?,
                        ),
                        (None, Some(a)) if !a.trim().is_empty() => {
                            return Err("Specify --project when logging an activity".to_string());
                        }
                        _ => None,
                    };
                    let rec = db
                        .log_manual_session(
                            mins,
                            started_at,
                            proj.as_ref().map(|p| &p.id),
                            act.as_ref().map(|a| &a.id),
                            SessionStatus::Completed,
                            &notes,
                        )
                        .map_err(|e| e.to_string())?;
                    let reached = crate::goals::check_and_record(db, None);
                    if json {
                        println!("{}", serde_json::to_string_pretty(&rec).unwrap());
                    } else {
                        for g in &reached {
                            println!("Goal reached: {} {}", g.period_label, g.goal.describe());
                        }
                        println!(
                            "Logged {}m session ({}) -> {} / {}",
                            rec.actual_mins(),
                            rec.short_id(),
                            rec.project_name.as_deref().unwrap_or("Unassigned"),
                            rec.activity_name.as_deref().unwrap_or("-")
                        );
                    }
                }
                SessionCmd::List {
                    from,
                    to,
                    space,
                    project,
                    unassigned,
                    limit,
                } => {
                    let sessions = db
                        .list_sessions(&SessionFilter {
                            from_date: from,
                            to_date: to,
                            space,
                            project,
                            unassigned_only: unassigned,
                            work_only: false,
                            limit,
                        })
                        .map_err(|e| e.to_string())?;
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(
                                &serde_json::json!({ "sessions": sessions })
                            )
                            .unwrap()
                        );
                    } else if sessions.is_empty() {
                        println!("No sessions recorded.");
                    } else {
                        for s in sessions {
                            println!(
                                "{}  {}  {:>3}m  {:<10}  {:<12}  {:<16}  {:<20}  {}",
                                s.short_id(),
                                &s.started_at[..s.started_at.len().min(16)],
                                s.actual_mins(),
                                s.status.as_str(),
                                s.space.as_deref().unwrap_or("-"),
                                s.project_name.as_deref().unwrap_or("Unassigned"),
                                s.activity_name.as_deref().unwrap_or("-"),
                                s.notes
                            );
                        }
                    }
                }
                SessionCmd::Edit {
                    id,
                    project,
                    activity,
                    status,
                    notes,
                    unassign,
                } => {
                    let proj_opt = if unassign {
                        Some(None)
                    } else if let Some(ref p_name) = project {
                        let p = db
                            .get_or_create_project(p_name, None)
                            .map_err(|e| e.to_string())?;
                        Some(Some(p.id))
                    } else {
                        None
                    };

                    let act_opt = if unassign {
                        Some(None)
                    } else if let Some(ref a_name) = activity {
                        let existing_sess = db
                            .get_session_by_id(&id)
                            .map_err(|e| e.to_string())?
                            .ok_or_else(|| format!("Session not found: {}", id))?;
                        let pid = proj_opt
                            .as_ref()
                            .and_then(|o| o.clone())
                            .or(existing_sess.project_id)
                            .ok_or_else(|| {
                                "Specify --project when assigning an activity to an unassigned session"
                                    .to_string()
                            })?;
                        let act = db
                            .get_or_create_activity(&pid, a_name, 1)
                            .map_err(|e| e.to_string())?;
                        Some(Some(act.id))
                    } else {
                        None
                    };

                    let status_opt = match status {
                        Some(ref s) => Some(
                            SessionStatus::parse_user(s)
                                .ok_or_else(|| format!("Invalid status: {}", s))?,
                        ),
                        None => None,
                    };

                    let updated = db
                        .edit_session(
                            &id,
                            proj_opt.as_ref().map(|o| o.as_ref()),
                            act_opt.as_ref().map(|o| o.as_ref()),
                            status_opt,
                            notes.as_deref(),
                        )
                        .map_err(|e| e.to_string())?
                        .ok_or_else(|| format!("Session not found: {}", id))?;

                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({
                                "updated": true,
                                "session": updated
                            }))
                            .unwrap()
                        );
                    } else {
                        println!(
                            "Updated session {} -> {} / {}",
                            updated.short_id(),
                            updated.project_name.as_deref().unwrap_or("Unassigned"),
                            updated.activity_name.as_deref().unwrap_or("-")
                        );
                    }
                }
                SessionCmd::Delete { id } => {
                    let deleted = db.delete_session(&id).map_err(|e| e.to_string())?;
                    if json {
                        println!("{}", serde_json::json!({ "deleted": deleted, "id": id }));
                    } else if deleted {
                        println!("Deleted session {}", id);
                    } else {
                        return Err(format!("Session not found: {}", id));
                    }
                }
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Events {
            from,
            to,
            event_type,
            session,
            limit,
        }) => {
            let filter = EventFilter {
                from_date: from,
                to_date: to,
                event_type,
                session_prefix: session,
                limit: Some(limit.unwrap_or(100)),
            };
            let events = db.list_events(&filter).map_err(|e| e.to_string())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&events).unwrap());
            } else if events.is_empty() {
                println!("No events found.");
            } else {
                for ev in &events {
                    let ts = chrono::DateTime::parse_from_rfc3339(&ev.occurred_at)
                        .map(|d| {
                            d.with_timezone(&chrono::Local)
                                .format("%Y-%m-%d %H:%M:%S")
                                .to_string()
                        })
                        .unwrap_or_else(|_| ev.occurred_at.clone());
                    let sid = ev
                        .session_id
                        .as_ref()
                        .map(|s| s.short())
                        .unwrap_or("--------");
                    let delta = ev
                        .delta_secs
                        .map(|d| format!(" delta={}s", d))
                        .unwrap_or_default();
                    println!("{}  {}  {:<18}{}", ts, sid, ev.event_type, delta);
                }
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Stats {
            range,
            space,
            project,
        }) => {
            let r = StatsRange::parse_user(&range).ok_or_else(|| {
                format!("Invalid range '{}'. Use today|week|month|year|all.", range)
            })?;
            let report = db
                .get_stats(r, project.as_deref(), space.as_deref())
                .map_err(|e| e.to_string())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
            } else {
                if let Some(ref sp) = report.space_filter {
                    println!("Range: {} | Space: {}", report.range.label(), sp);
                } else {
                    println!("Range: {}", report.range.label());
                }
                println!(
                    "Today: {} sessions ({}m) | Streak: {}d (best {}d)",
                    report.today_sessions,
                    report.today_focus_mins,
                    report.current_streak_days,
                    report.best_streak_days
                );
                println!(
                    "Period total: {} sessions ({}m) | Unassigned: {}",
                    report.range_sessions, report.range_focus_mins, report.unassigned_sessions
                );
                if !report.by_project.is_empty() {
                    println!("\nBy project:");
                    for p in &report.by_project {
                        let label = match p.space.as_deref() {
                            Some(sp) => format!("{} / {}", sp, p.project),
                            None => p.project.clone(),
                        };
                        println!(
                            "  {:<28} {:>3} sessions  {:>5}m",
                            label, p.sessions, p.focus_mins
                        );
                    }
                }
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Calendar { action }) => {
            let cfg = db.load_config();
            match action {
                CalendarCmd::Serve { port } => {
                    let p = port.unwrap_or(cfg.calendar_feed_port).max(1024);
                    eprintln!(
                        "Serving offline iCalendar feed on http://127.0.0.1:{}/tomatui.ics (Ctrl+C to stop)",
                        p
                    );
                    eprintln!("Per-space feeds: http://127.0.0.1:{}/space/<Space>.ics", p);
                    ics_server::serve_blocking(db.path(), p)?;
                }
                CalendarCmd::Url { port } => {
                    let p = port.unwrap_or(cfg.calendar_feed_port).max(1024);
                    let spaces = db.list_spaces().map_err(|e| e.to_string())?;
                    let all_url = format!("http://127.0.0.1:{}/tomatui.ics", p);
                    let space_urls: Vec<serde_json::Value> = spaces
                        .iter()
                        .map(|s| {
                            serde_json::json!({
                                "space": s,
                                "url": format!(
                                    "http://127.0.0.1:{}/space/{}.ics",
                                    p,
                                    ics_server::percent_encode(s)
                                )
                            })
                        })
                        .collect();
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({
                                "port": p,
                                "feed_enabled_in_tui": cfg.calendar_feed_enabled,
                                "all": all_url,
                                "spaces": space_urls,
                            }))
                            .unwrap()
                        );
                    } else {
                        println!("All sessions : {}", all_url);
                        for s in &spaces {
                            println!(
                                "Space {:<7}: http://127.0.0.1:{}/space/{}.ics",
                                s,
                                p,
                                ics_server::percent_encode(s)
                            );
                        }
                        println!(
                            "\nSubscribe in Apple Calendar, Classic Outlook, or Thunderbird while `tomatui` (with Local Calendar Feed: On) or `tomatui calendar serve` is running."
                        );
                    }
                }
            }
            Ok(CliDispatch::Handled)
        }
        Some(Command::Export {
            format,
            from,
            to,
            space,
            project,
        }) => {
            let cal_name = match space.as_deref() {
                Some(sp) if !sp.trim().is_empty() => format!("tomatui — {}", sp.trim()),
                _ => "tomatui".to_string(),
            };
            let filter = SessionFilter {
                from_date: from,
                to_date: to,
                space,
                project,
                unassigned_only: false,
                work_only: false,
                limit: None,
            };
            match format.to_ascii_lowercase().as_str() {
                "csv" => {
                    let csv = db.export_csv(&filter).map_err(|e| e.to_string())?;
                    print!("{}", csv);
                }
                "ics" | "ical" => {
                    let ics_out = db
                        .export_ics(&filter, &cal_name)
                        .map_err(|e| e.to_string())?;
                    print!("{}", ics_out);
                }
                _ => {
                    let sessions = db.list_sessions(&filter).map_err(|e| e.to_string())?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({ "sessions": sessions }))
                            .unwrap()
                    );
                }
            }
            Ok(CliDispatch::Handled)
        }
    }
}

fn print_json(v: &serde_json::Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap());
}

fn hook_index(hooks: &[crate::hooks::HookSpec], number: usize) -> Result<usize, String> {
    if number == 0 || number > hooks.len() {
        return Err(format!(
            "No hook #{} (see `tomatui hooks list`; {} configured)",
            number,
            hooks.len()
        ));
    }
    Ok(number - 1)
}

fn run_hooks_cmd(db: &Database, action: HookCmd, json: bool) -> Result<(), String> {
    use crate::hooks::{self, HookSpec};
    let mut list = db.load_hooks();
    let save = |list: &[HookSpec]| db.save_hooks(list).map_err(|e| e.to_string());
    match action {
        HookCmd::List => {
            if json {
                print_json(&serde_json::json!({ "hooks": list }));
            } else if list.is_empty() {
                println!(
                    "No hooks configured. Add one with `tomatui hooks add <EVENT> <COMMAND>`."
                );
            } else {
                for (i, h) in list.iter().enumerate() {
                    let state = if h.enabled { "" } else { "  [disabled]" };
                    println!("{:>2}. {:<18} {}{}", i + 1, h.event, h.command, state);
                }
                if let Some(log) = hooks::log_path_for_db(db.path()) {
                    println!("\nOutput is logged to {}", log.display());
                }
            }
        }
        HookCmd::Events => {
            if json {
                print_json(
                    &serde_json::json!({ "events": hooks::EVENT_TYPES, "wildcard": hooks::ANY_EVENT }),
                );
            } else {
                for e in hooks::EVENT_TYPES {
                    println!("{}", e);
                }
                println!("*  (every event)");
            }
        }
        HookCmd::Add { event, command } => {
            let event = hooks::validate_event(&event)?;
            if command.trim().is_empty() {
                return Err("Hook command cannot be empty".to_string());
            }
            let hook = HookSpec {
                event,
                command,
                enabled: true,
            };
            list.push(hook.clone());
            save(&list)?;
            if json {
                print_json(&serde_json::json!({ "added": hook, "number": list.len() }));
            } else {
                println!(
                    "Added hook #{}: {} → {}",
                    list.len(),
                    hook.event,
                    hook.command
                );
                println!(
                    "Try it with `tomatui hooks test {}`.",
                    if hook.event == "*" {
                        "completed"
                    } else {
                        &hook.event
                    }
                );
            }
        }
        HookCmd::Remove { number } => {
            let idx = hook_index(&list, number)?;
            let removed = list.remove(idx);
            save(&list)?;
            if json {
                print_json(&serde_json::json!({ "removed": removed }));
            } else {
                println!(
                    "Removed hook #{}: {} → {}",
                    number, removed.event, removed.command
                );
            }
        }
        HookCmd::Enable { number } | HookCmd::Disable { number } => {
            let enable = matches!(action, HookCmd::Enable { .. });
            let idx = hook_index(&list, number)?;
            list[idx].enabled = enable;
            save(&list)?;
            if json {
                print_json(&serde_json::json!({ "hook": list[idx], "number": number }));
            } else {
                println!(
                    "Hook #{} {}",
                    number,
                    if enable { "enabled" } else { "disabled" }
                );
            }
        }
        HookCmd::Test { event } => {
            let event = hooks::validate_event(&event)?;
            if event == hooks::ANY_EVENT {
                return Err(
                    "Pick a concrete event to simulate, e.g. `tomatui hooks test completed`"
                        .to_string(),
                );
            }
            // Use the most recent session as realistic context when there is one.
            let recent = db
                .list_sessions(&SessionFilter {
                    limit: Some(1),
                    ..Default::default()
                })
                .ok()
                .and_then(|mut v| v.pop());
            let payload = hooks::HookPayload {
                event: event.clone(),
                occurred_at: chrono::Utc::now().to_rfc3339(),
                session_id: recent.as_ref().map(|r| r.id.as_str().to_string()),
                delta_secs: None,
                metadata: Some(serde_json::json!({ "test": true })),
                session: recent.and_then(|r| serde_json::to_value(r).ok()),
            };
            let results = hooks::run_test(&list, &payload);
            if json {
                print_json(&serde_json::json!({ "event": event, "results": results }));
            } else if results.is_empty() {
                println!("No enabled hooks match '{}'.", event);
            } else {
                for r in &results {
                    let status = if r.timed_out {
                        "timed out".to_string()
                    } else {
                        r.exit_code
                            .map_or("killed".to_string(), |c| format!("exit {}", c))
                    };
                    println!("$ {}  ({})", r.command, status);
                    if !r.stdout.trim().is_empty() {
                        println!("{}", r.stdout.trim_end());
                    }
                    if !r.stderr.trim().is_empty() {
                        eprintln!("{}", r.stderr.trim_end());
                    }
                }
            }
        }
    }
    Ok(())
}

fn run_backup_cmd(db: &Database, action: BackupCmd, json: bool) -> Result<(), String> {
    use crate::backup::{self, BackupKind};
    match action {
        BackupCmd::Create { out } => {
            let info = backup::create(db, out.as_deref(), BackupKind::Manual)?;
            if json {
                print_json(&serde_json::to_value(&info).unwrap());
            } else {
                println!(
                    "Backup written: {} ({})",
                    info.path.display(),
                    backup::human_size(info.size_bytes)
                );
            }
        }
        BackupCmd::List => {
            let list = backup::list(db)?;
            if json {
                print_json(
                    &serde_json::json!({ "dir": backup::backups_dir(db)?, "backups": list }),
                );
            } else if list.is_empty() {
                println!("No backups in {}", backup::backups_dir(db)?.display());
            } else {
                for b in &list {
                    println!(
                        "{}  {:<11}  {:>8}  {}",
                        b.created_at,
                        b.kind.label(),
                        backup::human_size(b.size_bytes),
                        b.path.display()
                    );
                }
            }
        }
        BackupCmd::Restore { file, force } => {
            if !force && ipc::send_request(&IpcRequest::Status).is_ok_and(|r| r.ok) {
                return Err(
                    "A tomatui TUI is running. Quit it first, or pass --force and restart it afterwards."
                        .to_string(),
                );
            }
            let report = backup::restore(db, &file)?;
            if json {
                print_json(&serde_json::to_value(&report).unwrap());
            } else {
                println!("Restored from {}", report.restored_from.display());
                println!("Previous data saved to {}", report.safety_backup.display());
            }
        }
        BackupCmd::Auto { on, off, keep } => {
            let mut settings = db.load_backup_settings();
            if on || off || keep.is_some() {
                if on {
                    settings.enabled = true;
                }
                if off {
                    settings.enabled = false;
                }
                if let Some(k) = keep {
                    settings.keep = k;
                }
                db.save_backup_settings(&settings)
                    .map_err(|e| e.to_string())?;
                settings = db.load_backup_settings();
            }
            if json {
                print_json(&serde_json::json!({
                    "enabled": settings.enabled,
                    "keep": settings.keep,
                    "dir": backup::backups_dir(db)?,
                }));
            } else {
                println!(
                    "Automatic daily backups: {} (keeping {}) in {}",
                    if settings.enabled { "on" } else { "off" },
                    settings.keep,
                    backup::backups_dir(db)?.display()
                );
            }
        }
    }
    Ok(())
}

fn print_goal_progress(list: &[crate::goals::GoalProgress]) {
    for p in list {
        let mark = if p.reached {
            "✓".to_string()
        } else {
            format!("{}%", p.pct)
        };
        println!(
            "{:<8} {:<10} {}  {:<16} {:>4}  {}{}",
            p.goal.id,
            p.period_label,
            crate::ui::segment_bar(p.pct, 16),
            p.fraction(),
            mark,
            p.goal.describe(),
            if p.goal.enabled { "" } else { "  [paused]" }
        );
    }
}

fn run_goals_cmd(db: &Database, action: GoalCmd, json: bool) -> Result<(), String> {
    use crate::goals::{self, Goal, Metric, Period, Scope};
    let mut list = db.load_goals();
    let save = |list: &[Goal]| db.save_goals(list).map_err(|e| e.to_string());
    match action {
        GoalCmd::List => {
            // Include the running TUI session, like the TUI itself does.
            let live = goals::live_work_via_ipc(db);
            let week_start = db.load_config().week_start;
            let today = chrono::Local::now().date_naive();
            let sessions = db
                .list_sessions(&SessionFilter {
                    from_date: Some(
                        (today - chrono::Duration::days(7))
                            .format("%Y-%m-%d")
                            .to_string(),
                    ),
                    work_only: true,
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;
            let progress: Vec<_> = list
                .iter()
                .map(|g| goals::compute_progress(g, &sessions, live.as_ref(), today, week_start))
                .collect();
            goals::record_newly_reached(
                db,
                &progress
                    .iter()
                    .filter(|p| p.goal.enabled)
                    .cloned()
                    .collect::<Vec<_>>(),
            );
            if json {
                print_json(&serde_json::json!({
                    "week_start": goals::weekday_name(week_start),
                    "goals": progress,
                }));
            } else if progress.is_empty() {
                println!("No goals yet. Add one with `tomatui goals add daily 4h`, or press 5 in the TUI.");
            } else {
                print_goal_progress(&progress);
            }
        }
        GoalCmd::Add {
            period,
            target,
            pomodoros,
            space,
            project,
        } => {
            let period = Period::parse(&period)
                .ok_or_else(|| format!("Invalid period '{}'. Use daily or weekly.", period))?;
            let metric = if pomodoros {
                Metric::Pomodoros
            } else {
                Metric::FocusMins
            };
            let target = goals::parse_target(metric, &target)?;
            let scope = match (space, project) {
                (Some(s), _) if !s.trim().is_empty() => Scope::Space(s.trim().to_string()),
                (_, Some(p)) if !p.trim().is_empty() => Scope::Project(p.trim().to_string()),
                _ => Scope::All,
            };
            let goal = Goal::new(period, metric, target, scope);
            list.push(goal.clone());
            save(&list)?;
            if json {
                print_json(&serde_json::json!({ "added": goal }));
            } else {
                println!("Added goal {}: {}", goal.id, goal.describe());
            }
        }
        GoalCmd::Remove { id } => {
            let idx = goals::find_goal_index(&list, &id)?;
            let removed = list.remove(idx);
            save(&list)?;
            if json {
                print_json(&serde_json::json!({ "removed": removed }));
            } else {
                println!("Removed goal {}: {}", removed.id, removed.describe());
            }
        }
        GoalCmd::Enable { ref id } | GoalCmd::Disable { ref id } => {
            let enable = matches!(action, GoalCmd::Enable { .. });
            let idx = goals::find_goal_index(&list, id)?;
            list[idx].enabled = enable;
            save(&list)?;
            if json {
                print_json(&serde_json::json!({ "goal": list[idx] }));
            } else {
                println!(
                    "Goal {} {}",
                    list[idx].id,
                    if enable { "enabled" } else { "paused" }
                );
            }
        }
    }
    Ok(())
}

fn print_insights(r: &crate::insights::InsightsReport) {
    let scope = match (&r.space_filter, &r.project_filter) {
        (Some(s), _) => format!(" · Space: {}", s),
        (_, Some(p)) => format!(" · Project: {}", p),
        _ => String::new(),
    };
    println!("Insights — {}{}\n", r.range.label(), scope);
    let needs = |what: &str, have: u32, need: u32| {
        println!("  needs {}+ {} in this range (have {})", need, what, have)
    };
    println!("Focus quality");
    match &r.focus_quality.data {
        Some(q) => println!(
            "  {}% focused (not paused) · {} pauses/session · {}% of countdowns completed",
            q.focus_ratio_pct, q.pauses_per_session, q.completion_rate_pct
        ),
        None => needs("work sessions", r.focus_quality.have, r.focus_quality.need),
    }
    println!("Peak hours");
    match &r.peak_hours.data {
        Some(p) => println!(
            "  {} ({}% of your focus) · best day: {}",
            crate::insights::hour_window_label(p.best_window_start),
            p.best_window_pct,
            p.best_weekday
        ),
        None => needs("work sessions", r.peak_hours.have, r.peak_hours.need),
    }
    println!("Estimates");
    match &r.estimates.data {
        Some(e) => {
            println!(
                "  tasks take {:.1}× your estimate (median)",
                e.overall_ratio
            );
            for p in &e.by_project {
                println!("  {:<20} {:.1}×  ({} tasks)", p.project, p.ratio, p.tasks);
            }
        }
        None => needs(
            "completed tasks with estimates",
            r.estimates.have,
            r.estimates.need,
        ),
    }
}

fn print_live_response(resp: &ipc::IpcResponse, json: bool) {
    if json {
        println!("{}", serde_json::to_string_pretty(resp).unwrap());
        return;
    }
    if let Some(ref live) = resp.live {
        let mins = live.remaining_secs / 60;
        let secs = live.remaining_secs % 60;
        let ctx = match (&live.space, &live.project, &live.activity) {
            (Some(s), Some(p), Some(a)) => format!("{} · {} / {}", s, p, a),
            (Some(s), Some(p), None) => format!("{} · {}", s, p),
            (None, Some(p), Some(a)) => format!("{} / {}", p, a),
            (None, Some(p), None) => p.clone(),
            _ => "Unassigned".to_string(),
        };
        println!(
            "{} · {} ({}/{}) · {:02}:{:02} ({}%) · {}",
            live.status,
            live.phase.label(),
            live.current_batch,
            live.total_batches,
            mins,
            secs,
            live.progress_pct,
            ctx
        );
        print_goal_progress(&live.goals);
    } else if let Some(ref msg) = resp.message {
        println!("{}", msg);
    }
}

pub fn agent_guide_json(db: &Database) -> serde_json::Value {
    serde_json::json!({
        "name": "tomatui",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "Offline-first Pomodoro TUI & agent-friendly CLI backed by SQLite.",
        "db_path": db.path().display().to_string(),
        "hierarchy": ["Space (optional)", "Project", "Activity", "Session"],
        "global_flags": [
            { "flag": "--json", "description": "Emit structured JSON on all non-TUI commands" },
            { "flag": "--db <PATH>", "description": "Override SQLite database path (or set TOMATUI_DB)" }
        ],
        "commands": [
            {
                "command": "tomatui guide --json",
                "aliases": ["agent-help", "schema"],
                "description": "Print this machine-readable command & schema manifest (omit --json for Markdown)"
            },
            {
                "command": "tomatui spaces list|add|delete",
                "examples": [
                    "tomatui spaces list --json",
                    "tomatui spaces add Work --json",
                    "tomatui spaces delete Work --json"
                ]
            },
            {
                "command": "tomatui projects list|add|archive",
                "examples": [
                    "tomatui projects list --json",
                    "tomatui projects add backend-api --space Work --json",
                    "tomatui projects archive backend-api --json"
                ]
            },
            {
                "command": "tomatui activities list|add|done",
                "examples": [
                    "tomatui activities list --project backend-api --json",
                    "tomatui activities add backend-api \"API schema\" --est 4 --json",
                    "tomatui activities done <ID_PREFIX> --json"
                ]
            },
            {
                "command": "tomatui import [FILE|-] [--dry-run] [--json]",
                "description": "Idempotently bulk-create spaces, projects, and activities in one SQLite transaction.",
                "examples": [
                    "tomatui import seed.json --json",
                    "cat seed.json | tomatui import --dry-run --json"
                ],
                "accepted_json_shapes": {
                    "bundle": {
                        "spaces": ["School", "Work", "Client", "Personal"],
                        "projects": [
                            {
                                "name": "backend-api",
                                "space": "Work",
                                "color": "#89b4fa",
                                "activities": [
                                    "API schema",
                                    { "name": "Auth endpoints", "est": 4 }
                                ]
                            }
                        ]
                    },
                    "array_shorthand": [
                        {
                            "space": "Client",
                            "project": "website-redesign",
                            "activities": [{ "name": "Landing page", "est": 3 }]
                        }
                    ]
                }
            },
            {
                "command": "tomatui sessions add|list|edit|delete",
                "examples": [
                    "tomatui sessions add --mins 40 --space Work --project backend-api --activity \"API schema\" --at 09:30 --notes \"Deep work\" --json",
                    "tomatui sessions list --space Work --json",
                    "tomatui sessions list --unassigned --json",
                    "tomatui sessions edit <ID_PREFIX> --project backend-api --activity \"API schema\" --notes \"Done\" --json"
                ]
            },
            {
                "command": "tomatui events [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--type EVENT] [--session ID] [--limit N] --json",
                "description": "Query passive local telemetry events (app_opened, app_closed, session_started, paused, resumed, extended, trimmed, context_switched, note_updated, completed, stopped, skipped, crash_recovered, manual_logged, activity_completed)",
                "examples": [
                    "tomatui events --limit 50 --json",
                    "tomatui events --type app_opened --from 2026-11-01 --json",
                    "tomatui events --session <ID_PREFIX> --json"
                ]
            },
            {
                "command": "tomatui stats [--range today|week|month|year|all] [--space <SPACE>] [--project <PROJECT>] --json",
                "examples": [
                    "tomatui stats --range week --json",
                    "tomatui stats --range month --space Work --json"
                ]
            },
            {
                "command": "tomatui export [--format json|csv|ics] [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--space <SPACE>] [--project <PROJECT>]",
                "examples": [
                    "tomatui export --format csv --space Work",
                    "tomatui export --format ics --space Work > work.ics"
                ]
            },
            {
                "command": "tomatui calendar serve|url [--port 17420]",
                "description": "Serve read-only offline iCalendar (ICS) feeds on 127.0.0.1 for Apple Calendar, Classic Outlook, and Thunderbird",
                "examples": [
                    "tomatui calendar url --json",
                    "tomatui calendar serve --port 17420"
                ]
            },
            {
                "command": "tomatui start [PROJECT] [--space <SPACE>] [--activity <ACT>] [--duration <M>] [--batches <N>] [--break <M>]",
                "shorthand": "tomatui PROJECT --25 --2",
                "description": "Launch interactive TUI countdown timer"
            },
            {
                "command": "tomatui track [PROJECT] [--space <SPACE>] [--activity <ACT>] [--no-autostart]",
                "description": "Launch interactive TUI in open-ended count-up Track mode"
            },
            {
                "command": "tomatui live status|pause|resume|toggle|skip|stop|switch --json",
                "aliases": ["tomatui status --json"],
                "description": "Query or steer a live running tomatui TUI instance over local IPC (Unix domain socket, or a named pipe on Windows)"
            },
            {
                "command": "tomatui completions <bash|zsh|fish|elvish|powershell>",
                "description": "Generate shell tab-completion scripts"
            },
            {
                "command": "tomatui db-path --json",
                "description": "Print active SQLite database path"
            },
            {
                "command": "tomatui mcp",
                "description": "Run a Model Context Protocol (MCP) server on stdio exposing live control, data queries, session logging and backups as tools"
            },
            {
                "command": "tomatui hooks list|events|add <EVENT> <COMMAND>|remove <N>|enable <N>|disable <N>|test <EVENT> --json",
                "description": "Manage shell commands fired on lifecycle events; hooks receive the event as JSON on stdin and TOMATUI_* environment variables"
            },
            {
                "command": "tomatui goals [list] | goals add <daily|weekly> <TARGET> [--pomodoros] [--space <S>|--project <P>] | goals remove|enable|disable <ID> --json",
                "description": "Daily/weekly focus goals with live progress (TARGET: 90m, 4h, 2h30m, or a pomodoro count); recording a goal_reached event when hit"
            },
            {
                "command": "tomatui insights [--range today|week|month|year|all] [--space <S>] [--project <P>] --json",
                "description": "Focus quality, peak focus hours, and estimate accuracy, with have/need data thresholds"
            },
            {
                "command": "tomatui backup create [--out <PATH>]|list|restore <FILE> [--force]|auto [--on|--off] [--keep <N>] --json",
                "description": "Create, list and restore consistent SQLite snapshots; daily automatic snapshots on TUI launch"
            },
            {
                "command": "tomatui update [--check] [--json]",
                "description": "Manually check for a newer GitHub release (minimal HEAD redirect, zero telemetry) or install the SHA-256 verified binary"
            }
        ]
    })
}

pub fn agent_guide_markdown(db: &Database) -> String {
    format!(
        r#"# tomatui CLI & Agent Guide (v{version})

Data model: **Space** (optional: team, client, org) → **Project** → **Activity** → **Session**
Active SQLite DB: `{db_path}`
Tip: Pass `--json` to any management, import, stats, or query command for structured output.

## Spaces, Projects & Activities
- `tomatui spaces list --json`
- `tomatui spaces add <NAME> --json`
- `tomatui spaces delete <NAME> --json` (keeps projects ungrouped)
- `tomatui projects list --json`
- `tomatui projects add <NAME> [--space <SPACE>] [--color <HEX>] --json`
- `tomatui activities add <PROJECT> <NAME> [--est <N>] --json`
- `tomatui activities list [--project <PROJECT>] [--all] --json`
- `tomatui activities done <ID_PREFIX> --json`

## Bulk Import (Idempotent & Transactional)
Pipe JSON via stdin or pass a file path (`--dry-run` validates without writing):
```bash
cat <<'EOF' | tomatui import --json
{{
  "spaces": ["School", "Work", "Client", "Personal"],
  "projects": [
    {{
      "name": "backend-api",
      "space": "Work",
      "activities": ["API schema", {{ "name": "Auth endpoints", "est": 4 }}]
    }}
  ]
}}
EOF
```
*(Also accepts a top-level JSON array of project objects using `"name"` or `"project"`.)*

## Sessions, Events, Stats & Export
- `tomatui sessions add --mins <N> [--space <S>] [--project <P>] [--activity <A>] [--at now|HH:MM] [--notes <TEXT>] --json`
- `tomatui sessions list [--space <SPACE>] [--project <PROJECT>] [--unassigned] --json`
- `tomatui sessions edit <ID_PREFIX> [--project <P>] [--activity <A>] [--status completed|partial|skipped] [--notes <TEXT>] --json`
- `tomatui events [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--type <EVENT>] [--session <ID>] [--limit <N>] --json`
- `tomatui stats [--range today|week|month|year|all] [--space <SPACE>] [--project <PROJECT>] --json`
- `tomatui export --format json|csv|ics [--space <SPACE>] [--project <PROJECT>]`

## Offline Calendar, Live Control & Completions
- `tomatui track [PROJECT] [--space <SPACE>] [--activity <ACT>]` (launch open-ended count-up Track mode)
- `tomatui calendar url [--json]` (local `127.0.0.1` ICS subscription URLs)
- `tomatui calendar serve [--port 17420]` (standalone read-only ICS server)
- `tomatui status --json` / `tomatui live pause|resume|toggle|skip|stop|switch --json`
- `tomatui completions <bash|zsh|fish|elvish|powershell>`
- `tomatui guide --json` (machine-readable JSON version of this guide)

## MCP, Hooks & Backups
- `tomatui mcp` (Model Context Protocol server on stdio for AI agents)
- `tomatui hooks add <EVENT|*> <COMMAND>` / `hooks list|events|remove|enable|disable|test` (shell commands on lifecycle events)
- `tomatui backup create|list|restore <FILE>|auto --json` (SQLite snapshots)
- `tomatui goals [list|add <daily|weekly> <TARGET>|remove|enable|disable] --json` (goals with live progress)
- `tomatui insights [--range week] --json` (focus quality, peak hours, estimate accuracy)
- `tomatui update [--check] [--json]` (manual zero-telemetry update check & SHA-256 verified install)
"#,
        version = env!("CARGO_PKG_VERSION"),
        db_path = db.path().display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shorthand_project_duration_batches() {
        let args = normalize_shorthand_args(["tomatui", "backend-api", "--25", "--2"]);
        let cli = Cli::try_parse_from(args).unwrap();
        match cli.command {
            Some(Command::Start {
                project,
                duration,
                batches,
                break_mins,
                ..
            }) => {
                assert_eq!(project.as_deref(), Some("backend-api"));
                assert_eq!(duration, Some(25));
                assert_eq!(batches, Some(2));
                assert_eq!(break_mins, None);
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn test_shorthand_unassigned_duration_only() {
        let args = normalize_shorthand_args(["tomatui", "--50", "--3", "--break", "10"]);
        let cli = Cli::try_parse_from(args).unwrap();
        match cli.command {
            Some(Command::Start {
                project,
                duration,
                batches,
                break_mins,
                ..
            }) => {
                assert_eq!(project, None);
                assert_eq!(duration, Some(50));
                assert_eq!(batches, Some(3));
                assert_eq!(break_mins, Some(10));
            }
            other => panic!("unexpected command: {:?}", other),
        }
    }

    #[test]
    fn test_standard_subcommand_passes_through() {
        let args = normalize_shorthand_args(["tomatui", "stats", "--range", "week", "--json"]);
        let cli = Cli::try_parse_from(args).unwrap();
        assert!(cli.json);
        assert!(matches!(cli.command, Some(Command::Stats { .. })));
    }

    #[test]
    fn test_import_spaces_and_guide_subcommands_parse() {
        for argv in [
            vec!["tomatui", "spaces", "add", "Work", "--json"],
            vec!["tomatui", "import", "--dry-run", "--json"],
            vec!["tomatui", "guide", "--json"],
            vec!["tomatui", "agent-help"],
            vec!["tomatui", "schema", "--json"],
            vec!["tomatui", "status", "--json"],
            vec!["tomatui", "live", "pause", "--json"],
            vec!["tomatui", "completions", "zsh"],
            vec!["tomatui", "calendar", "url", "--json"],
            vec!["tomatui", "calendar", "serve", "--port", "17420"],
            vec!["tomatui", "export", "--format", "ics"],
            vec![
                "tomatui", "events", "--type", "paused", "--limit", "20", "--json",
            ],
            vec!["tomatui", "update", "--check", "--json"],
            vec!["tomatui", "update"],
            vec![
                "tomatui",
                "sessions",
                "add",
                "--mins",
                "40",
                "--project",
                "backend-api",
                "--json",
            ],
        ] {
            let norm = normalize_shorthand_args(argv);
            let cli = Cli::try_parse_from(norm).unwrap();
            assert!(!matches!(cli.command, Some(Command::Start { .. })));
        }
    }
}
