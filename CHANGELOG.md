# Changelog

All notable changes to `tomatui` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.3] - 2027-01-01

### Fixed
- **No chimes after plugging in headphones**: if the output device went away while tomatui was running, every later chime was silent until a restart. Each chime now opens the current default output, and tries again if the device changes while it plays.
- **Linux chimes follow the desktop's output**: chimes play through `pw-play` or `paplay` when installed, and fall back to ALSA.

## [0.5.2] - 2026-12-28

### Added
- **Zero-telemetry manual updates in Settings & CLI**:
  - New **Updates** row in `, Settings`: press `Enter`/`Space` or click to check for a newer release, then press `Enter` or click again to download, verify `SHA256SUMS`, and atomically replace the binary in place.
  - New `tomatui update [--check] [--json]` CLI subcommand (and updated `tomatui guide` / `tomatui guide --json`).
  - Minimal-bandwidth `HEAD` redirect check against GitHub Releases (~300 bytes, static `User-Agent: tomatui`, zero background checks, zero version/OS/user telemetry, zero new crate dependencies).

## [0.5.1] - 2026-12-26

### Added
- **User guide**: an mdBook in `docs/` (install per OS, a tour of each tab, automation), published to GitHub Pages by a new Docs workflow.
- **Reproducible screenshots**: `docs/demo/make-screenshots.sh` seeds a demo database with made-up data and captures every tab with [VHS](https://github.com/charmbracelet/vhs), without touching your real data or a running TUI.
- **Stats Range bar**: the range now has its own clickable bar under the Space filter, and `R` steps back through ranges.
- `tomatui stats --json` includes `chart` and `chart_bucket` (`hour`, `day`, `week` or `month`) alongside `last_7_days`.

### Changed
- **The Stats chart follows the range**: by hour for Today, by day for 7 Days, by week for 30 Days (starting on your week-start day), and by month for Year and All Time. It used to always show the last 7 days. Bars are labelled `45m` / `3h05` instead of raw minutes.

### Security
- The live-control socket on macOS and Linux is now owner-only (`0600`), so other users on the same machine can't pause, stop or relabel your sessions.

### Fixed
- Pressing `r` on Stats skipped the **Year** range; it now cycles Today → 7 Days → 30 Days → Year → All Time.
- Tests that logged a session "40 minutes ago" failed when run just after midnight.
- Goal cards on the Goals tab no longer run into each other; daily goals note that they reset at midnight.
- **macOS live control could fail intermittently** (`tomatui status`, `live pause`, MCP live tools): accepted IPC connections inherited the listener's non-blocking mode, so a request that hadn't arrived yet was dropped with a broken pipe. Connections are now read in blocking mode with a timeout.

## [0.5.0] - 2026-12-25

### Added
- **MCP Server (`tomatui mcp`)**: A built-in [Model Context Protocol](https://modelcontextprotocol.io) server on stdio (JSON-RPC 2.0, no SDK dependency) so Claude and other MCP clients can use tomatui natively:
  - Live control tools: `live_status`, `live_control` (`pause` / `resume` / `toggle` / `skip` / `stop`), `live_switch`.
  - Data tools: `list_projects`, `list_activities`, `list_sessions`, `get_stats`, `list_events`, `get_guide`.
  - Change tools: `log_session`, `add_project`, `add_activity`, `toggle_activity`, `create_backup`.
- **Lifecycle Hooks (`tomatui hooks`)**: Run your own shell commands on any lifecycle event (`session_started`, `paused`, `completed`, `context_switched`, ... or `*`):
  - `hooks list | events | add <EVENT> <COMMAND> | remove | enable | disable | test <EVENT>`.
  - Each hook gets the event as JSON on stdin plus `TOMATUI_EVENT`, `TOMATUI_SESSION_ID`, `TOMATUI_SPACE`, `TOMATUI_PROJECT`, `TOMATUI_ACTIVITY`, `TOMATUI_PHASE`, `TOMATUI_DELTA_SECS`, `TOMATUI_OCCURRED_AT` and `TOMATUI_EVENT_JSON`.
  - Hooks run in the background (never blocking the timer), are killed after 30s, and log output to `hooks.log` next to the database. Events caused by a hook's own `tomatui` commands don't re-trigger hooks, and `TOMATUI_NO_HOOKS=1` turns them off.
- **Backups (`tomatui backup`)**: Consistent SQLite snapshots using the online backup API (safe while the TUI is running):
  - `backup create [--out <PATH>]`, `backup list`, `backup restore <FILE> [--force]`, `backup auto [--on|--off] [--keep <N>]`.
  - Automatic daily snapshot on TUI launch (on by default, keeps the newest 7).
  - Restore checks integrity and that the file is a tomatui database, refuses while a TUI is running unless `--force`, takes a `pre-restore` safety snapshot first, and migrates older snapshots to the current schema.
- **Windows Live Control**: `tomatui status` and `tomatui live ...` now work on Windows over a per-user named pipe (`\\.\pipe\tomatui-<user>.sock`). They previously only worked on macOS and Linux.

- **Goals (new `5 Goals` tab)**: Daily or weekly goals for focus time (`4h`) or completed pomodoros, counting everything, one Space, or one project:
  - Add, edit, pause and delete goals in the TUI (`a`, `e`/`Enter`, `Space`, `d`×2), or with `tomatui goals list|add|remove|enable|disable`.
  - Live progress, including the running session, on the Time tab (main goal), the Stats overview (goals strip), and the Goals tab (with a per-day row for weekly goals).
  - New **Week Starts On** setting (Monday by default).
  - New `goal_reached` lifecycle event, recorded once per goal per period, with a desktop notification. Hooks can match it.
  - `tomatui status --json` includes goal progress, and MCP adds `get_goals`, `set_goal` and `remove_goal`; `log_session` reports goals it completes.
- **Insights (Stats → `i`)**: A new `[ Overview │ Insights ]` view in Stats that follows its range and Space filter:
  - **Focus quality**: focused vs. paused time, pauses per session, countdown completion rate.
  - **Peak hours**: focus by local start hour (using each session's own UTC offset), best 2-hour window and weekday.
  - **Estimates**: median actual ÷ estimated pomodoros for completed tasks, overall and per project.
  - Each insight waits for a minimum amount of data and says how much it has. Also `tomatui insights --json` and the MCP `get_insights` tool.
- **Prebuilt Binaries**: Every release now ships ready-to-run binaries for Linux (x86_64, ARM64), macOS (Apple Silicon, Intel) and Windows (x86_64), plus a `SHA256SUMS` file. They're built by a new `release.yml` workflow when a version tag is pushed.
- **Settings Rows**: **Daily Backups** (on/off), **Backups to Keep**, and a **Lifecycle Hooks** summary. CLI changes show up live while Settings is open.

### Changed
- CI now also builds and tests on Windows.
- Hooks and backup settings are stored under their own config keys. Hooks are read fresh for each event, so hooks added from the CLI apply to an already-running TUI right away, and changing a TUI setting can no longer overwrite them.

## [0.4.1] - 2026-12-25

### Added
- **Fedora / RHEL Install Instructions**: README now lists `sudo dnf install -y gcc pkgconf-pkg-config alsa-lib-devel` alongside Debian/Ubuntu and Arch.

### Changed
- **Linux Prerequisites**: Each distro's command now installs the full build toolchain (C compiler, `pkg-config`, ALSA headers), with a troubleshooting note for the `Package alsa was not found in the pkg-config search path` build error.

## [0.4.0] - 2026-12-03

### Added
- **Track Mode (Open-Ended Count-Up Time Tracking)**:
  - Renamed Tab 1 to **`1 Time`** (`T`) and added a clickable **`[ Timer │ Track ] (m)`** mode pill on the Opening View to switch between Pomodoro countdown and open-ended count-up tracking in one keystroke.
  - Automatic **`H:MM:SS`** bold geometric numerals once tracked sessions reach 60+ minutes (`MM:SS` under 60m).
  - Dedicated active Track UI (`● Tracking · Count up`, `Started at HH:MM`, `Note (n)` on Opening View, `Esc · Save`), color-coded **`track`** badge in History, and full inclusion in Stats, streaks, exports, and the local ICS calendar feed.
  - CLI quick-launch via `tomatui track [PROJECT] [--space <S>] [--activity <A>] [--no-autostart]`.
  - Terminal **OSC 0** (`⏱`) title and **OSC 9;4** indeterminate pulsing progress bar (state `3`), IPC `LiveStatus.mode` + `elapsed_secs`, and crash-recovery support (`planned_mins == 0` capped at 8h).
- **Passive Local Telemetry (`v4` SQLite Schema)**:
  - Zero-overhead, discrete-event local analytics stored in SQLite (no per-tick writes, no background threads, 100% offline):
    - New `sessions` columns: `source`, `tz_offset_mins`, `batch_id`, `batch_index`, `batch_total`, `pause_count`, `paused_secs`, `adjusted_secs`, and `context_switches`.
    - New `activities.completed_at` timestamp for task lead-time analysis.
    - New append-only `session_events` table recording `app_opened`, `app_closed`, `session_started`, `paused`, `resumed`, `extended`, `trimmed`, `context_switched`, `note_updated`, `completed`, `stopped`, `skipped`, `crash_recovered`, `manual_logged`, `activity_completed`, and `activity_reopened`.
    - Automatic host terminal / IDE detection (`Ghostty`, `Apple Terminal`, `iTerm2`, `WezTerm`, `Kitty`, `Alacritty`, `VSCodium`, `VS Code`, `Antigravity`, `Cursor`, `tmux`/`zellij`, `ssh`) from inherited environment variables (zero OS permissions).
  - New `tomatui events [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--type <EVENT>] [--session <ID>] [--limit <N>] [--json]` CLI subcommand and updated `tomatui guide`.
- **Settings Version Indicator**: Displays `Settings · tomatui v<version>` in the Settings header.

### Changed
- **Select-on-Focus & `Ctrl+U` Clear in Modals**:
  - Tabbing into value/combobox fields (`PlanEditor`, `ContextPicker`, `LogSession`, `ItemEditor` Est/Space, `CalendarPortEditor`) selects existing text with a solid primary highlight so typing replaces it immediately, `Backspace` clears it, and `←`/`→` deselects to append.
  - Added `Ctrl+U` to clear the active input in every text modal.

### Fixed
- **Stats Daily Bar Chart on Narrow Viewports**: Dynamically sizes the visible window from the tail of `last_7_days` (updating the heading to `Last N Days (minutes)`) so the newest days are always visible even in compact floating terminals.

## [0.3.0] - 2026-11-30

### Added
- **Live CLI Control & Terminal Integration**:
  - Local Unix domain socket IPC for querying and controlling a running TUI from another terminal, script, or AI agent: `tomatui status` and `tomatui live status|pause|resume|toggle|skip|stop|switch` (all supporting `--json`).
  - Native terminal integration via **OSC 0** (live countdown in window/tab title) and **OSC 9;4** (native terminal progress bar in Ghostty, iTerm2, WezTerm, and Windows Terminal).
  - Shell completion script generation via `tomatui completions <bash|zsh|fish|elvish|powershell>`.
- **Local iCalendar (ICS) Feed & Export**:
  - Opt-in read-only `127.0.0.1` HTTP iCalendar feed server (`tomatui calendar serve`, `tomatui calendar url`, or `, Settings` → **Local Calendar Feed** toggle + `e` port editor) for subscribing in Apple Calendar, Outlook, or Thunderbird, including per-Space feeds.
  - One-shot RFC 5545 `.ics` export via `tomatui export --format ics` (with `--space`, `--from`, and `--to` filters).
- **Live Timer Ergonomics & Session Resilience**:
  - Extend or trim an active focus/break timer by ±5 minutes on the fly using `+`/`-`.
  - Log missed or retroactive focus sessions from History (`a`) or CLI (`tomatui sessions add --mins 25 --at "HH:MM"`).
  - Remember and automatically restore the last used Space / Project / Activity on startup.
  - Automatic startup crash recovery for stale `in_progress` sessions left behind by unexpected exits.
- **TUI Snapshot & Regression Test Suite**: Added `tests/tui_snapshots.rs` covering core views, modals, and audit regressions.

### Changed
- **Live Type-to-Filter Modal Comboboxes**: Instant substring filtering with cached open-activity lookups and conditional suggestion dropdowns across `ContextPicker`, `EditSession`, and `LogSession`.
- **Core Architecture & Build**: Monotonic `Instant`-based `TimerState`, strongly-typed ID newtypes (`src/ids.rs`), and size/LTO optimizations in `[profile.release]`.
- Renamed `Default Focus Duration` → `Focus Duration` in `, Settings` for clarity.

### Fixed
- Honored `auto_start_work` setting after breaks on multi-batch plans (pausing cleanly before Work #2+ when disabled, and creating the DB session row on resume via keyboard, mouse click, or IPC).
- Synced `Short Break` duration changes in `, Settings` to idle plans and the `PlanEditor` default.
- Restarted the running local ICS feed server automatically when relocating the SQLite database path in `, Settings`.
- Cleared stale active Space / Project / Activity references when deleting or archiving the active item in the Projects tab.
- Widened the `LogSession` modal so the `Start:` timestamp format hint never clips at `80×24`.
- Brought Markdown `tomatui guide` into full parity with `tomatui guide --json`.

## [0.2.1] - 2026-11-26

### Fixed
- **Modal text clipping** across `ContextPicker` (`p`), `Help` (`?`), `Set Plan` (`t`), and `Data Location` modals so all hint lines and controls fit cleanly with right-side breathing room.
- **Stats `By Project` bar width** now adapts dynamically to the pane width so bars and minute totals do not clip on narrower terminals.

## [0.2.0] - 2026-11-26

### Added
- **Spaces (`Space → Project → Activity`)** as an optional, fluid grouping layer above Projects (e.g. `School`, `Work`, `Client`, `Personal`):
  - Backwards-compatible SQLite schema migrations (`v2` and `v3`) adding `projects.space` and a `spaces` table so empty spaces persist cleanly.
  - **3-Column Projects Tab (`Spaces │ Projects │ Activities`)**: add (`a`), rename/edit (`e`), filter, and remove (`d`) spaces alongside projects and activities.
  - **Context Picker (`p`) & Timer**: assign or change Space, Project, and Activity together, with `Space · Project / Activity` shown on the Timer screen.
  - **History & Stats Space Filtering**: dedicated `Space` column in History, clickable `Space: [All] ...` pill bars in both History and Stats controlled via `←`/`→` (`h`/`l`), and `space` column in CSV exports.
- **Bulk Import & Agent Discovery CLI**:
  - `tomatui import [FILE|-] [--dry-run] [--json]` to idempotently bulk-create spaces, projects, and activities in a single SQLite transaction.
  - `tomatui guide [--json]` (aliases: `agent-help`, `schema`) providing a complete machine-readable or Markdown command and schema manifest for AI agents.
  - `tomatui spaces list|add|delete` and `--space` flags across `start`, `projects add`, `sessions list`, `stats`, and `export`.

### Changed
- **Unified Interaction Model**:
  - Universal `e` (Edit) across all three Projects panes (Spaces, Projects, Activities), History, and Settings (`Data Location`).
  - Double-press `d` confirmation guard before deleting/archiving spaces, projects, activities, or sessions.
  - Scrollable lists (`ListState`) across Projects, History, and Settings, plus expanded mouse click support for Space pills and list rows.
  - Standardized modal shortcuts (`Tab`/`Shift+Tab` to move fields, `↑↓`/`←→` to cycle values) and updated the `?` Help modal.
- Upgraded dependencies (`ratatui`, `crossterm`, `rusqlite`, `directories`).

## [0.1.0] - 2026-11-25

### Added
- **Minimalist Pomodoro TUI** built with Ratatui & Crossterm:
  - Opening View with bold geometric half-block numerals, quick Project/Plan selection, and one-keystroke Start (`Enter`/`Space`).
  - Manual 3-number Plan entry (`t`) supporting focus minutes, break minutes (default `5`), and batches (default `1`), plus quick presets.
  - Smooth 8× sub-cell Unicode progress bar with phase-tinted track.
  - 18 built-in 24-bit RGB color themes and **Transparent Background** mode (on by default for Ghostty, Kitty, WezTerm, Alacritty, and iTerm2).
  - Full keyboard (`1–4`, `T/P/H/S`, `Tab`, `,`, `Esc`) and mouse click navigation.
- **Projects → Activities → Editable Sessions** backed by bundled SQLite (WAL mode):
  - Start sessions immediately (including unassigned) and edit live or historical sessions (`e`/`Enter` in History) to assign/change project, activity, status, or notes.
  - Color-coded `Type` column (`work` / `rest` / `long`) in History and tail-scrolling text inputs in all modals.
  - View or relocate the SQLite database directly from `, Settings` → **Data Location**.
- **CLI & Agent-Friendly JSON Interface**:
  - Shorthand quick-launch (`tomatui PROJECT --25 --2`) and explicit `start` subcommand.
  - Structured `--json` subcommands: `projects`, `activities`, `sessions list|edit|delete`, `stats`, `export` (JSON/CSV), and `db-path`.
- **Zero-Asset Audio & Alerts**:
  - Pure in-memory 44.1 kHz PCM16 WAV chime synthesis on a dedicated worker thread + native desktop notifications.
