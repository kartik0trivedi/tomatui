//! `tomatui mcp` — a Model Context Protocol server over stdio.
//!
//! Speaks newline-delimited JSON-RPC 2.0 on stdin/stdout (the MCP stdio
//! transport) with no SDK dependency. Exposes tomatui's local data (projects,
//! activities, sessions, stats, events) and live control of a running TUI (via
//! the same local IPC as `tomatui live ...`) as MCP tools.
//!
//! Nothing here can manage hooks or restore backups: those stay CLI-only.

use crate::backup::{self, BackupKind};
use crate::db::{
    parse_manual_start_time, Database, EventFilter, SessionFilter, SessionStatus, StatsRange,
};
use crate::ipc::{self, IpcRequest};
use serde_json::{json, Map, Value};
use std::io::{BufRead, Write};

/// Newest first; the first entry is offered when the client asks for something else.
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] =
    &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "tomatui is an offline Pomodoro timer and time tracker. \
Use live_status / live_control / live_switch to inspect or steer the running TUI (they fail if no TUI is open). \
Use list_* and get_stats to read history, and log_session / add_project / add_activity / toggle_activity to change data. \
Call get_guide for the full data model.";

// JSON-RPC error codes
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// Runs the server until stdin closes.
pub fn serve(db: &Database) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve_io(db, stdin.lock(), stdout.lock())
}

pub fn serve_io<R: BufRead, W: Write>(
    db: &Database,
    reader: R,
    mut writer: W,
) -> std::io::Result<()> {
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(resp) = handle_message(db, &line) {
            let mut out = serde_json::to_string(&resp).unwrap_or_default();
            out.push('\n');
            writer.write_all(out.as_bytes())?;
            writer.flush()?;
        }
    }
    Ok(())
}

fn rpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message.into() } })
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Handles one JSON-RPC message. Returns `None` for notifications.
pub fn handle_message(db: &Database, raw: &str) -> Option<Value> {
    let msg: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            return Some(rpc_error(
                Value::Null,
                PARSE_ERROR,
                format!("Parse error: {}", e),
            ))
        }
    };
    let Some(obj) = msg.as_object() else {
        return Some(rpc_error(
            Value::Null,
            INVALID_REQUEST,
            "Expected a JSON-RPC object",
        ));
    };
    let method = obj.get("method").and_then(Value::as_str);
    let id = obj.get("id").cloned();

    let (Some(method), Some(id)) = (method, id) else {
        // Notifications (no id) and stray responses get no reply.
        return None;
    };
    let params = obj.get("params").cloned().unwrap_or(Value::Null);

    Some(match method {
        "initialize" => {
            let requested = params.get("protocolVersion").and_then(Value::as_str);
            let version = requested
                .filter(|v| SUPPORTED_PROTOCOL_VERSIONS.contains(v))
                .unwrap_or(SUPPORTED_PROTOCOL_VERSIONS[0]);
            rpc_result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": {
                        "name": "tomatui",
                        "title": "tomatui",
                        "version": env!("CARGO_PKG_VERSION")
                    },
                    "instructions": INSTRUCTIONS
                }),
            )
        }
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(rpc_error(
                    id,
                    INVALID_PARAMS,
                    "tools/call requires a tool name",
                ));
            };
            if !tool_definitions()
                .iter()
                .any(|t| t["name"].as_str() == Some(name))
            {
                return Some(rpc_error(
                    id,
                    INVALID_PARAMS,
                    format!("Unknown tool: {}", name),
                ));
            }
            let empty = Map::new();
            let args = params
                .get("arguments")
                .and_then(Value::as_object)
                .unwrap_or(&empty);
            let (text, is_error) = match call_tool(db, name, args) {
                Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), false),
                Err(e) => (e, true),
            };
            rpc_result(
                id,
                json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }),
            )
        }
        _ => rpc_error(
            id,
            METHOD_NOT_FOUND,
            format!("Method not found: {}", method),
        ),
    })
}

// --- Tool definitions ---

fn tool(
    name: &str,
    title: &str,
    description: &str,
    props: Value,
    required: &[&str],
    read_only: bool,
) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": props,
            "required": required,
            "additionalProperties": false
        },
        "annotations": {
            "readOnlyHint": read_only,
            "destructiveHint": false,
            "openWorldHint": false
        }
    })
}

fn s(desc: &str) -> Value {
    json!({ "type": "string", "description": desc })
}

pub fn tool_definitions() -> Vec<Value> {
    let date = "Date, YYYY-MM-DD (local)";
    vec![
        tool(
            "live_status",
            "Live timer status",
            "Current state of the running tomatui TUI: mode, phase, remaining time, project/activity. Errors if no TUI is running.",
            json!({}),
            &[],
            true,
        ),
        tool(
            "live_control",
            "Control live timer",
            "Pause, resume, toggle, skip the current phase, or stop the running tomatui timer.",
            json!({ "action": { "type": "string", "enum": ["pause", "resume", "toggle", "skip", "stop"] } }),
            &["action"],
            false,
        ),
        tool(
            "live_switch",
            "Switch live context",
            "Reassign the running session to a different space / project / activity (created if new).",
            json!({ "space": s("Space name"), "project": s("Project name"), "activity": s("Activity name") }),
            &[],
            false,
        ),
        tool(
            "list_projects",
            "List projects",
            "Projects with space, session count and total focus minutes.",
            json!({ "archived": { "type": "boolean", "description": "Include archived projects" } }),
            &[],
            true,
        ),
        tool(
            "list_activities",
            "List activities",
            "Activities (tasks) with estimates, pomodoros spent and completion state.",
            json!({
                "project": s("Filter by project name or id"),
                "include_completed": { "type": "boolean", "description": "Include completed activities" }
            }),
            &[],
            true,
        ),
        tool(
            "list_sessions",
            "List sessions",
            "Recorded sessions, newest first.",
            json!({
                "from": s(date), "to": s(date), "space": s("Space name"), "project": s("Project name"),
                "unassigned": { "type": "boolean", "description": "Only sessions without a project" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Default 50" }
            }),
            &[],
            true,
        ),
        tool(
            "get_stats",
            "Focus statistics",
            "Focus totals, streaks and per-project breakdowns for a range.",
            json!({
                "range": { "type": "string", "enum": ["today", "week", "month", "year", "all"], "description": "Default week" },
                "space": s("Space name"), "project": s("Project name")
            }),
            &[],
            true,
        ),
        tool(
            "list_events",
            "List lifecycle events",
            "Local telemetry events (session_started, paused, completed, context_switched, ...), newest first.",
            json!({
                "from": s(date), "to": s(date), "type": s("Event type"), "session": s("Session id or prefix"),
                "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Default 100" }
            }),
            &[],
            true,
        ),
        tool(
            "get_guide",
            "Data model guide",
            "tomatui's data model, commands and conventions for agents.",
            json!({}),
            &[],
            true,
        ),
        tool(
            "log_session",
            "Log a session",
            "Record a completed focus session after the fact (project and activity are created if new).",
            json!({
                "mins": { "type": "integer", "minimum": 1, "maximum": 480 },
                "project": s("Project name"), "space": s("Space name"),
                "activity": s("Activity name (requires project)"),
                "at": s("Start: 'now' (ended just now), 'HH:MM', 'YYYY-MM-DD HH:MM', or RFC 3339. Default now"),
                "notes": s("Notes")
            }),
            &["mins"],
            false,
        ),
        tool(
            "add_project",
            "Add a project",
            "Create a project (returns the existing one if the name is taken).",
            json!({ "name": s("Project name"), "space": s("Space name"), "color": s("Hex color, e.g. #ff6347") }),
            &["name"],
            false,
        ),
        tool(
            "add_activity",
            "Add an activity",
            "Create an activity under a project (the project is created if new).",
            json!({
                "project": s("Project name"), "name": s("Activity name"),
                "estimate": { "type": "integer", "minimum": 1, "description": "Estimated pomodoros, default 1" }
            }),
            &["project", "name"],
            false,
        ),
        tool(
            "toggle_activity",
            "Toggle activity done",
            "Mark an activity done, or active again if already done.",
            json!({ "id": s("Activity id or unique prefix") }),
            &["id"],
            false,
        ),
        tool(
            "get_goals",
            "Goals and progress",
            "Daily/weekly goals with live progress (includes the running TUI session). Answers 'am I on track today?'.",
            json!({}),
            &[],
            true,
        ),
        tool(
            "set_goal",
            "Add or update a goal",
            "Create a goal, or update the goal with `id`. Target is focus time (90m, 4h, 2h30m) or, with metric=pomodoros, a count.",
            json!({
                "id": s("Existing goal id to update (omit to create)"),
                "period": { "type": "string", "enum": ["daily", "weekly"] },
                "metric": { "type": "string", "enum": ["focus_mins", "pomodoros"], "description": "Default focus_mins" },
                "target": s("e.g. '4h', '90m', or '8' for pomodoros"),
                "space": s("Only count this Space"),
                "project": s("Only count this project"),
                "enabled": { "type": "boolean" }
            }),
            &["period", "target"],
            false,
        ),
        tool(
            "remove_goal",
            "Remove a goal",
            "Delete a goal by id or unique id prefix.",
            json!({ "id": s("Goal id or prefix") }),
            &["id"],
            false,
        ),
        tool(
            "get_insights",
            "Focus insights",
            "Focus quality (paused vs focused, completion rate), peak focus hours, and estimate accuracy for a range. Each insight reports have/need when data is insufficient.",
            json!({
                "range": { "type": "string", "enum": ["today", "week", "month", "year", "all"], "description": "Default week" },
                "space": s("Space name"), "project": s("Project name")
            }),
            &[],
            true,
        ),
        tool(
            "create_backup",
            "Back up database",
            "Write a timestamped SQLite snapshot into the backups folder next to the database.",
            json!({}),
            &[],
            false,
        ),
    ]
}

// --- Tool execution ---

fn str_arg(args: &Map<String, Value>, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn bool_arg(args: &Map<String, Value>, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn uint_arg(args: &Map<String, Value>, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("'{}' must be a non-negative integer", key)),
    }
}

fn req_str(args: &Map<String, Value>, key: &str) -> Result<String, String> {
    str_arg(args, key).ok_or_else(|| format!("'{}' is required", key))
}

fn live(req: IpcRequest) -> Result<Value, String> {
    let resp = ipc::send_request(&req)?;
    let v = serde_json::to_value(&resp).map_err(|e| e.to_string())?;
    if resp.ok {
        Ok(v)
    } else {
        Err(resp
            .message
            .unwrap_or_else(|| "Request rejected by the running TUI".to_string()))
    }
}

fn db_err(e: rusqlite::Error) -> String {
    e.to_string()
}

pub fn call_tool(db: &Database, name: &str, args: &Map<String, Value>) -> Result<Value, String> {
    match name {
        "live_status" => live(IpcRequest::Status),
        "live_control" => {
            let req = match req_str(args, "action")?.as_str() {
                "pause" => IpcRequest::Pause,
                "resume" => IpcRequest::Resume,
                "toggle" => IpcRequest::Toggle,
                "skip" => IpcRequest::Skip,
                "stop" => IpcRequest::Stop,
                other => return Err(format!("Unknown action '{}'", other)),
            };
            live(req)
        }
        "live_switch" => live(IpcRequest::Switch {
            space: str_arg(args, "space"),
            project: str_arg(args, "project"),
            activity: str_arg(args, "activity"),
        }),
        "list_projects" => {
            let projects = db
                .list_projects(bool_arg(args, "archived"))
                .map_err(db_err)?;
            Ok(json!({ "projects": projects }))
        }
        "list_activities" => {
            let proj_id = match str_arg(args, "project") {
                Some(p) => Some(
                    db.find_project_by_name_or_id(&p)
                        .map_err(db_err)?
                        .ok_or_else(|| format!("Project not found: {}", p))?
                        .id,
                ),
                None => None,
            };
            let acts = db
                .list_activities(proj_id.as_ref(), bool_arg(args, "include_completed"))
                .map_err(db_err)?;
            Ok(json!({ "activities": acts }))
        }
        "list_sessions" => {
            let limit = uint_arg(args, "limit")?.unwrap_or(50).clamp(1, 1000) as usize;
            let sessions = db
                .list_sessions(&SessionFilter {
                    from_date: str_arg(args, "from"),
                    to_date: str_arg(args, "to"),
                    space: str_arg(args, "space"),
                    project: str_arg(args, "project"),
                    unassigned_only: bool_arg(args, "unassigned"),
                    work_only: false,
                    limit: Some(limit),
                })
                .map_err(db_err)?;
            Ok(json!({ "sessions": sessions }))
        }
        "get_stats" => {
            let range = str_arg(args, "range").unwrap_or_else(|| "week".to_string());
            let r = StatsRange::parse_user(&range).ok_or_else(|| {
                format!("Invalid range '{}'. Use today|week|month|year|all.", range)
            })?;
            let report = db
                .get_stats(
                    r,
                    str_arg(args, "project").as_deref(),
                    str_arg(args, "space").as_deref(),
                )
                .map_err(db_err)?;
            serde_json::to_value(report).map_err(|e| e.to_string())
        }
        "list_events" => {
            let limit = uint_arg(args, "limit")?.unwrap_or(100).clamp(1, 1000) as usize;
            let events = db
                .list_events(&EventFilter {
                    from_date: str_arg(args, "from"),
                    to_date: str_arg(args, "to"),
                    event_type: str_arg(args, "type"),
                    session_prefix: str_arg(args, "session"),
                    limit: Some(limit),
                })
                .map_err(db_err)?;
            Ok(json!({ "events": events }))
        }
        "get_guide" => Ok(crate::cli::agent_guide_json(db)),
        "log_session" => {
            let mins = uint_arg(args, "mins")?.ok_or("'mins' is required")?;
            let mins = u32::try_from(mins).map_err(|_| "'mins' is too large".to_string())?;
            if !(1..=480).contains(&mins) {
                return Err("'mins' must be between 1 and 480".to_string());
            }
            let at = str_arg(args, "at").unwrap_or_else(|| "now".to_string());
            let started_at = parse_manual_start_time(&at, mins)?;
            let space = str_arg(args, "space");
            let proj = match str_arg(args, "project") {
                Some(p) => Some(
                    db.get_or_create_project_in_space(&p, space.as_deref(), None)
                        .map_err(db_err)?,
                ),
                None => None,
            };
            let act = match (&proj, str_arg(args, "activity")) {
                (Some(p), Some(a)) => {
                    Some(db.get_or_create_activity(&p.id, &a, 1).map_err(db_err)?)
                }
                (None, Some(_)) => {
                    return Err("'project' is required when logging an activity".to_string())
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
                    &str_arg(args, "notes").unwrap_or_default(),
                )
                .map_err(db_err)?;
            let reached =
                crate::goals::check_and_record(db, crate::goals::live_work_via_ipc(db).as_ref());
            Ok(json!({ "session": rec, "goals_reached": reached }))
        }
        "get_goals" => {
            let live = crate::goals::live_work_via_ipc(db);
            let progress = crate::goals::progress_all(db, live.as_ref());
            crate::goals::record_newly_reached(db, &progress);
            let week_start = db.load_config().week_start;
            Ok(json!({ "week_start": crate::goals::weekday_name(week_start), "goals": progress }))
        }
        "set_goal" => {
            use crate::goals::{Goal, Metric, Period, Scope};
            let period = Period::parse(&req_str(args, "period")?)
                .ok_or("'period' must be daily or weekly")?;
            let metric = match str_arg(args, "metric").as_deref() {
                None | Some("focus_mins") => Metric::FocusMins,
                Some("pomodoros") => Metric::Pomodoros,
                Some(other) => return Err(format!("Unknown metric '{}'", other)),
            };
            let target = crate::goals::parse_target(metric, &req_str(args, "target")?)?;
            let scope = match (str_arg(args, "space"), str_arg(args, "project")) {
                (Some(_), Some(_)) => {
                    return Err("Give either 'space' or 'project', not both".to_string())
                }
                (Some(sp), None) => Scope::Space(sp),
                (None, Some(p)) => Scope::Project(p),
                (None, None) => Scope::All,
            };
            let mut list = db.load_goals();
            let goal = match str_arg(args, "id") {
                Some(id) => {
                    let idx = crate::goals::find_goal_index(&list, &id)?;
                    let g = &mut list[idx];
                    g.period = period;
                    g.metric = metric;
                    g.target = target;
                    g.scope = scope;
                    if let Some(e) = args.get("enabled").and_then(Value::as_bool) {
                        g.enabled = e;
                    }
                    g.clone()
                }
                None => {
                    let mut g = Goal::new(period, metric, target, scope);
                    if let Some(e) = args.get("enabled").and_then(Value::as_bool) {
                        g.enabled = e;
                    }
                    list.push(g.clone());
                    g
                }
            };
            db.save_goals(&list).map_err(db_err)?;
            Ok(json!({ "goal": goal, "description": goal.describe() }))
        }
        "remove_goal" => {
            let mut list = db.load_goals();
            let idx = crate::goals::find_goal_index(&list, &req_str(args, "id")?)?;
            let removed = list.remove(idx);
            db.save_goals(&list).map_err(db_err)?;
            Ok(json!({ "removed": removed }))
        }
        "get_insights" => {
            let range = str_arg(args, "range").unwrap_or_else(|| "week".to_string());
            let r = StatsRange::parse_user(&range).ok_or_else(|| {
                format!("Invalid range '{}'. Use today|week|month|year|all.", range)
            })?;
            let report = crate::insights::build(
                db,
                r,
                str_arg(args, "space").as_deref(),
                str_arg(args, "project").as_deref(),
            )
            .map_err(db_err)?;
            serde_json::to_value(report).map_err(|e| e.to_string())
        }
        "add_project" => {
            let proj = db
                .get_or_create_project_in_space(
                    &req_str(args, "name")?,
                    str_arg(args, "space").as_deref(),
                    str_arg(args, "color").as_deref(),
                )
                .map_err(db_err)?;
            serde_json::to_value(proj).map_err(|e| e.to_string())
        }
        "add_activity" => {
            let est = uint_arg(args, "estimate")?.unwrap_or(1).clamp(1, 100) as u32;
            let proj = db
                .get_or_create_project(&req_str(args, "project")?, None)
                .map_err(db_err)?;
            let act = db
                .get_or_create_activity(&proj.id, &req_str(args, "name")?, est)
                .map_err(db_err)?;
            serde_json::to_value(act).map_err(|e| e.to_string())
        }
        "toggle_activity" => {
            let id = req_str(args, "id")?;
            let updated = db
                .toggle_activity_completed(&id)
                .map_err(db_err)?
                .ok_or_else(|| format!("Activity not found: {}", id))?;
            serde_json::to_value(updated).map_err(|e| e.to_string())
        }
        "create_backup" => {
            let info = backup::create(db, None, BackupKind::Manual)?;
            serde_json::to_value(info).map_err(|e| e.to_string())
        }
        other => Err(format!("Unknown tool: {}", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(db: &Database, msg: Value) -> Value {
        handle_message(db, &msg.to_string()).expect("expected a response")
    }

    #[test]
    fn test_initialize_negotiates_version() {
        let db = Database::open_in_memory().unwrap();
        let r = call(
            &db,
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}),
        );
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(r["result"]["serverInfo"]["name"], "tomatui");
        assert!(r["result"]["capabilities"]["tools"].is_object());

        let r = call(
            &db,
            json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}),
        );
        assert_eq!(
            r["result"]["protocolVersion"],
            SUPPORTED_PROTOCOL_VERSIONS[0]
        );
    }

    #[test]
    fn test_notifications_and_errors() {
        let db = Database::open_in_memory().unwrap();
        assert!(handle_message(
            &db,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
        )
        .is_none());
        assert_eq!(
            handle_message(&db, "{nope").unwrap()["error"]["code"],
            PARSE_ERROR
        );
        let r = call(
            &db,
            json!({"jsonrpc":"2.0","id":"x","method":"resources/list"}),
        );
        assert_eq!(r["error"]["code"], METHOD_NOT_FOUND);
        assert_eq!(r["id"], "x");
        let r = call(
            &db,
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"rm_rf"}}),
        );
        assert_eq!(r["error"]["code"], INVALID_PARAMS);
        let r = call(&db, json!({"jsonrpc":"2.0","id":4,"method":"ping"}));
        assert!(r["result"].is_object());
    }

    #[test]
    fn test_tools_list_schemas_are_objects() {
        let db = Database::open_in_memory().unwrap();
        let r = call(&db, json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}));
        let tools = r["result"]["tools"].as_array().unwrap();
        assert!(tools.len() >= 10);
        for t in tools {
            assert_eq!(t["inputSchema"]["type"], "object", "{}", t["name"]);
            assert!(t["description"].as_str().is_some_and(|d| !d.is_empty()));
        }
    }

    #[test]
    fn test_data_tools_round_trip() {
        let db = Database::open_in_memory().unwrap();
        let tool = |name: &str, args: Value| {
            call(
                &db,
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),
            )
        };
        let r = tool(
            "add_activity",
            json!({"project":"backend-api","name":"schema","estimate":3}),
        );
        assert_eq!(r["result"]["isError"], false);

        let r = tool(
            "log_session",
            json!({"mins":25,"project":"backend-api","activity":"schema","notes":"via mcp"}),
        );
        assert_eq!(r["result"]["isError"], false, "{}", r);

        let r = tool("list_sessions", json!({"project":"backend-api"}));
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed["sessions"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["sessions"][0]["notes"], "via mcp");

        let r = tool("log_session", json!({"mins":0}));
        assert_eq!(r["result"]["isError"], true);
        let r = tool("log_session", json!({"mins":10,"activity":"orphan"}));
        assert_eq!(r["result"]["isError"], true);
        let r = tool("get_stats", json!({"range":"decade"}));
        assert_eq!(r["result"]["isError"], true);
        let r = tool("get_stats", json!({"range":"all"}));
        assert_eq!(r["result"]["isError"], false);
    }

    #[test]
    fn test_goal_tools() {
        let db = Database::open_in_memory().unwrap();
        let tool = |name: &str, args: Value| {
            let r = call(
                &db,
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),
            );
            let text = r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_string();
            (r["result"]["isError"].as_bool().unwrap(), text)
        };
        let (err, text) = tool("set_goal", json!({"period":"daily","target":"30m"}));
        assert!(!err, "{}", text);
        let id = serde_json::from_str::<Value>(&text).unwrap()["goal"]["id"]
            .as_str()
            .unwrap()
            .to_string();

        let (err, text) = tool("log_session", json!({"mins":25}));
        assert!(!err);
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap()["goals_reached"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
        let (_, text) = tool("log_session", json!({"mins":10}));
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap()["goals_reached"][0]["goal"]["id"],
            id
        );

        let (_, text) = tool("get_goals", json!({}));
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["goals"][0]["progress"], 35);
        assert_eq!(v["goals"][0]["reached"], true);

        assert!(tool("set_goal", json!({"period":"daily","target":"8","metric":"pomodoros","space":"A","project":"B"})).0);
        assert!(tool("set_goal", json!({"period":"monthly","target":"1h"})).0);
        assert!(!tool("remove_goal", json!({"id": id})).0);
        assert!(tool("remove_goal", json!({"id": id})).0);
        assert!(!tool("get_insights", json!({"range":"month"})).0);
    }

    #[test]
    fn test_serve_io_line_protocol() {
        let db = Database::open_in_memory().unwrap();
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n",
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            "\n",
        );
        let mut out = Vec::new();
        serve_io(&db, input.as_bytes(), &mut out).unwrap();
        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["id"], 1);
        assert_eq!(lines[1]["id"], 2);
    }
}
