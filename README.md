<p align="center">
  <img src="assets/logo-light.svg" alt="tomatui — Pomodoro timer for your terminal and agents" width="760" />
</p>

<p align="center">
  <a href="https://github.com/kartik0trivedi/tomatui/actions/workflows/ci.yml"><img src="https://github.com/kartik0trivedi/tomatui/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT" /></a>
  <a href="SECURITY.md"><img src="https://img.shields.io/badge/unsafe%20code-0%25%20(forbid)-brightgreen.svg" alt="Zero unsafe code" /></a>
  <a href="SECURITY.md"><img src="https://img.shields.io/badge/telemetry-0%25%20(100%25%20offline)-blueviolet.svg" alt="100% Offline" /></a>
  <a href="https://kartiktrivedi.in/tomatui/"><img src="https://img.shields.io/badge/docs-user%20guide-orange.svg" alt="User guide" /></a>
</p>

A clean, offline-first Pomodoro timer and time tracker for your terminal, with a CLI that scripts and AI agents can use. Written in Rust; your data stays in one SQLite file on your computer.

<p align="center">
  <img src="docs/src/images/time-running.png" alt="A focus session running in tomatui" width="760" />
</p>

**New here? Read the [user guide](https://kartiktrivedi.in/tomatui/)**: installing on each OS, a tour of every tab, and automation.

## Features

- **Minimalist TUI**: Bold geometric half-block numerals (automatically switching `MM:SS` → `H:MM:SS` at 60+ minutes), smooth 8× sub-cell progress bar, mouse + keyboard navigation (`1–5` or `T/P/H/S/G` for tabs, `,` for Settings, `Esc` to return), and 18 built-in 24-bit RGB themes.
- **Timer & Track Modes**: Switch in one keystroke (`m` or clicking `[ Timer │ Track ]`) between structured Pomodoro countdown plans (`25m × 1`, `25m × 2`, `50m × 2`, or custom `t` plans with live ±5m `+`/`-`) and open-ended count-up **Track** mode (`tomatui track`).
- **Spaces → Projects → Activities → Editable Sessions**: Organize work with optional high-level Spaces (clients, teams, orgs), Projects, and Activities; live type-to-filter comboboxes and select-on-focus inputs in modals; filter History & Stats by Space (`←→`); start immediately (even unassigned), edit any live or historical session later, or log missed/retroactive sessions (`a` in History).
- **Quick-Launch CLI, Live IPC & Agent Telemetry**: Launch countdown batches (`tomatui backend-api --25 --2`) or Track mode (`tomatui track backend-api`), inspect or steer a running TUI via local Unix socket (`tomatui status`, `tomatui live pause|resume|skip|stop|switch`), query rich local-only lifecycle telemetry (`tomatui events --json`), generate shell completions (`tomatui completions`), and let AI agents analyze sessions via `--json`.
- **Local Calendar Sync (iCalendar / ICS)**: Export `.ics` files (`tomatui export --format ics`) or enable the opt-in read-only `127.0.0.1` ICS subscription feed (`tomatui calendar serve` or `, Settings` → **Local Calendar Feed**) for Apple Calendar, Outlook, and Thunderbird — including per-Space feeds.
- **Goals & Insights**: Set daily or weekly goals (focus time or pomodoros; everything, one Space, or one project) on the **`5 Goals`** tab and watch live progress on the Time tab. Press `i` in Stats for **Insights**: focus quality, peak focus hours, and how your estimates compare to reality.
- **MCP Server, Hooks & Backups**: Plug `tomatui mcp` into Claude or any MCP client, run your own shell commands on lifecycle events (`tomatui hooks`), and keep daily SQLite snapshots with one-command restore (`tomatui backup`).
- **Zero-Asset Audio & Terminal Alerts**: Pure in-memory synthesized PCM16 chimes, native desktop notifications, plus **OSC 0** live window titles and **OSC 9;4** native terminal progress bars.

## Installation

### Option 1: Download a Prebuilt Binary (No Rust Needed)

Starting with v0.5.0, every [GitHub release](https://github.com/kartik0trivedi/tomatui/releases) includes ready-to-run binaries:

| Platform | File |
| :--- | :--- |
| Linux (x86_64) | `tomatui-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux (ARM64) | `tomatui-<version>-aarch64-unknown-linux-gnu.tar.gz` |
| macOS (Apple Silicon) | `tomatui-<version>-aarch64-apple-darwin.tar.gz` |
| macOS (Intel) | `tomatui-<version>-x86_64-apple-darwin.tar.gz` |
| Windows (x86_64) | `tomatui-<version>-x86_64-pc-windows-msvc.zip` |

```bash
# Example: Linux x86_64
tar -xzf tomatui-v0.5.1-x86_64-unknown-linux-gnu.tar.gz
mkdir -p ~/.local/bin && mv tomatui-v0.5.1-x86_64-unknown-linux-gnu/tomatui ~/.local/bin/
tomatui --version
```

- Each release also has a `SHA256SUMS` file for checking downloads (`sha256sum -c SHA256SUMS --ignore-missing`).
- **Linux**: the binary needs the ALSA runtime library. Most desktops already have it; if not, install `alsa-lib` (Fedora), `libasound2` (Debian/Ubuntu), or `alsa-lib` (Arch). You don't need the `-devel`/`-dev` headers.
- **macOS**: binaries aren't notarized yet. If macOS blocks the first launch, run `xattr -d com.apple.quarantine ~/.local/bin/tomatui`.

To build from source instead, follow the prerequisites and Options 2–3 below.

### Prerequisites
- **Rust & Cargo**: Install via [rustup](https://rustup.rs) (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`).
- **SQLite**: Bundled automatically inside the binary — no separate SQLite installation required.
- **OS Build Dependencies**:
  - **macOS**: None beyond Xcode Command Line Tools (`xcode-select --install`).
  - **Windows**: None beyond standard Rust toolchain.
  - **Linux**: A C compiler, `pkg-config`, and the ALSA audio development headers (required by the audio backend):
    - **Debian / Ubuntu**: `sudo apt install -y build-essential pkg-config libasound2-dev`
    - **Fedora / RHEL**: `sudo dnf install -y gcc pkgconf-pkg-config alsa-lib-devel`
    - **Arch**: `sudo pacman -S --needed base-devel alsa-lib pkgconf`

    If the build fails with `Package alsa was not found in the pkg-config search path`, the ALSA headers are missing — install the package above for your distro and re-run the install command.

### Option 2: Install Globally from GitHub

```bash
cargo install --git https://github.com/kartik0trivedi/tomatui
```

Cargo automatically downloads and compiles all Rust dependencies (including bundled SQLite) and installs the `tomatui` binary to `~/.cargo/bin/tomatui`.

### Option 3: Install from Local Clone

```bash
git clone https://github.com/kartik0trivedi/tomatui.git
cd tomatui
cargo install --path .
cargo clean # optional: reclaims temporary build cache (~500 MB) without affecting the installed binary
```

### Updating

Quit tomatui first. Your data is kept; a new version upgrades the database in place.

- **Prebuilt binary**: download the new release and replace the old `tomatui` file.
- **Cargo from GitHub**: `cargo install --git https://github.com/kartik0trivedi/tomatui --locked --force`
- **Local clone**: `git pull && cargo install --path . --locked --force`

### Hearing about new versions

tomatui never checks for updates itself (it makes no network requests), so pick one:

- **Watch the repository**: on [GitHub](https://github.com/kartik0trivedi/tomatui), click **Watch → Custom → Releases → Apply**. You'll get a GitHub notification (and an email, if you have those on) for each release, and nothing else.
- **Subscribe to the feed** in any feed reader, no GitHub account needed: `https://github.com/kartik0trivedi/tomatui/releases.atom`

Each release's notes say what changed; the full history is in [CHANGELOG.md](CHANGELOG.md).

### Ensure `~/.cargo/bin` is on your `PATH`

If `tomatui` is not found after installing, add Cargo's bin directory to your shell profile:

```bash
# Zsh (~/.zshrc) or Bash (~/.bashrc)
export PATH="$HOME/.cargo/bin:$PATH"
```

## Quick Start

Once installed, run `tomatui` from any terminal directory:

```bash
# Open the interactive TUI (Opening View)
tomatui

# Quick-launch 2 x 25m focus sessions on "backend-api" (5m default break)
tomatui backend-api --25 --2

# Specify an activity and custom break duration
tomatui backend-api --25 --2 --activity "API schema" --break 10

# Start an unassigned batch (assign project/activity later)
tomatui --50 --2

# Start open-ended count-up time tracking (Track mode)
tomatui track backend-api --space Work
```

## CLI & Agent Usage

AI agents can inspect the full command list and JSON schemas in one shot via `tomatui guide --json` (aliases: `agent-help`, `schema`). Every management, import, and analytics subcommand supports `--json`:

```bash
# Agent discovery (Markdown or structured JSON)
tomatui guide
tomatui guide --json

# Spaces, Projects & Activities
tomatui spaces add Work --json
tomatui projects list --json
tomatui projects add backend-api --space Work --json
tomatui activities add backend-api "API schema" --est 4 --json

# Bulk import spaces, projects & activities in one transaction (file or stdin)
cat <<'EOF' | tomatui import --json
{
  "spaces": ["School", "Work", "Client", "Personal"],
  "projects": [
    {
      "name": "backend-api",
      "space": "Work",
      "activities": ["API schema", { "name": "Auth endpoints", "est": 4 }]
    }
  ]
}
EOF

# Live Timer Control (talks to a running TUI over a local Unix socket, or a named pipe on Windows)
tomatui status --json
tomatui live pause
tomatui live resume
tomatui live skip
tomatui live switch --space Work --project backend-api --activity "Auth endpoints"

# Sessions (inspect, log retroactively, & edit post-hoc)
tomatui sessions list --space Work --json
tomatui sessions list --unassigned --json
tomatui sessions add --project backend-api --activity "API schema" --mins 25 --at "09:00" --json
tomatui sessions edit <ID_PREFIX> --project backend-api --activity "API schema" --notes "Done" --json

# Analytics, Telemetry Events, Calendar & Export
tomatui stats --range week --space Work --json
tomatui events --limit 50 --json
tomatui export --format csv --space Work
tomatui export --format ics --space Work > work-focus.ics
tomatui calendar url
tomatui calendar serve
tomatui db-path

# Shell Completions (zsh, bash, fish, elvish, powershell)
tomatui completions zsh > ~/.zfunc/_tomatui
```

## Goals & Insights

**Goals** (tab `5` / `G`): press `a` to add a goal, `e`/`Enter` to edit, `Space` to pause, and `d` twice to delete.
- A goal is **daily** or **weekly**, measured in **focus time** (`90m`, `4h`, `2h30m`) or **completed pomodoros**.
- It can count all work, one Space, or one project.
- Weeks start on Monday; change it in `, Settings` → **Week Starts On**.
- Progress includes the session that's running. Your main goal shows on the Time tab (the first daily goal, else the first weekly one).
- Focus time counts completed and stopped-early work sessions, like Stats. Pomodoros count completed countdown sessions only. Breaks never count.
- When a goal is first reached in a period, tomatui shows a notification and records a `goal_reached` event, so you can hook into it:

```bash
tomatui goals                                     # list goals with live progress
tomatui goals add daily 4h
tomatui goals add weekly 20 --pomodoros --space Work
tomatui goals disable <ID>  |  enable <ID>  |  remove <ID>
tomatui hooks add goal_reached 'notify-send "Goal reached!"'
```

**Insights** (Stats → `i`): follow the Stats range (`r`) and Space filter (`←→`).
- **Focus quality**: share of session time spent focused rather than paused, pauses per session, and how many countdowns you finish.
- **Peak hours**: when you focus most (best 2-hour window and weekday), using each session's own local time.
- **Estimates**: how long tasks really take compared with your estimates, overall and per project (completed tasks only).

Each insight waits for enough data (5–10 sessions, or 3 completed tasks) instead of showing a misleading number. Also available as `tomatui insights --range month --json`.

## MCP Server (Claude & Other AI Agents)

`tomatui mcp` runs a [Model Context Protocol](https://modelcontextprotocol.io) server on stdio. It exposes live timer control (`live_status`, `live_control`, `live_switch`), data queries (`list_projects`, `list_activities`, `list_sessions`, `get_stats`, `get_insights`, `get_goals`, `list_events`, `get_guide`), and changes (`log_session`, `add_project`, `add_activity`, `toggle_activity`, `set_goal`, `remove_goal`, `create_backup`) as tools. It never manages hooks or restores backups.

```bash
# Claude Code
claude mcp add tomatui -- tomatui mcp
```

For Claude Desktop or other clients, add to the client's MCP config:

```json
{ "mcpServers": { "tomatui": { "command": "tomatui", "args": ["mcp"] } } }
```

Live tools need a running TUI; data tools work any time.

## Hooks (Run Commands on Timer Events)

Hooks run your own shell commands when lifecycle events happen: `session_started`, `paused`, `resumed`, `completed`, `stopped`, `skipped`, `context_switched`, `goal_reached`, and more (`tomatui hooks events` lists them all, `*` matches every event).

```bash
tomatui hooks add completed 'notify-send "Break time: $TOMATUI_PROJECT"'   # Linux
tomatui hooks add session_started 'shortcuts run "Focus On"'              # macOS Focus mode
tomatui hooks add '*' 'cat >> ~/tomatui-events.jsonl'                     # log every event as JSON
tomatui hooks list
tomatui hooks test completed     # run matching hooks now and show their output
tomatui hooks disable 2
tomatui hooks remove 2
```

- Each hook receives the event as JSON on **stdin** and in these environment variables: `TOMATUI_EVENT`, `TOMATUI_OCCURRED_AT`, `TOMATUI_SESSION_ID`, `TOMATUI_SPACE`, `TOMATUI_PROJECT`, `TOMATUI_ACTIVITY`, `TOMATUI_PHASE`, `TOMATUI_DELTA_SECS`, and `TOMATUI_EVENT_JSON`.
- Hooks run in the background via `sh -c` (`cmd /C` on Windows) and never block the timer. They are killed after 30 seconds. Their output goes to `hooks.log` next to your database.
- Events caused by a hook's own `tomatui` commands don't trigger hooks again. Set `TOMATUI_NO_HOOKS=1` to turn hooks off for a process.

## Backups

```bash
tomatui backup create                 # timestamped snapshot in the backups folder
tomatui backup create --out ~/tomatui-backup.db
tomatui backup list
tomatui backup restore <FILE>         # saves a pre-restore snapshot first
tomatui backup auto --keep 14         # automatic daily snapshots (on by default, keeps 7)
tomatui backup auto --off
```

Snapshots use SQLite's online backup API, so they're safe to take while the TUI is running. They're stored in a `backups/` folder next to your database. Automatic snapshots are taken once a day when the TUI launches; only automatic ones are pruned. Restore checks that the file is an intact tomatui database and refuses while a TUI is running (quit it first, or pass `--force` and restart it). Settings and hooks are stored in the database, so a restore brings back the ones from the snapshot.

## Local Calendar Feed (Apple Calendar / Outlook / Thunderbird)

`tomatui` includes an **opt-in**, read-only `127.0.0.1` iCalendar (`.ics`) feed so your completed focus sessions appear automatically in local calendar apps without leaving your machine:

1. Enable **Local Calendar Feed** in `, Settings` (press `e` on that row to change the port from `17420`), or run `tomatui calendar serve` as a foreground/background service.
2. Run `tomatui calendar url` to view your local subscription URLs:
   - All sessions: `http://127.0.0.1:17420/tomatui.ics`
   - Per-Space feed: `http://127.0.0.1:17420/space/<Space>.ics`
3. In **Apple Calendar**, go to **File → New Calendar Subscription…** and paste the URL (or use **Subscribe to Calendar** in Thunderbird / Outlook).

## Recommended Terminal Setup (Floating & Transparent)

For the best experience, run `tomatui` in a terminal emulator that supports **always-on-top / floating windows** and **background transparency** (such as [Ghostty](https://ghostty.org), [iTerm2](https://iterm2.com), [WezTerm](https://wezfurlong.org/wezterm/), [Kitty](https://sw.kovidgoyal.net/kitty/), or [Alacritty](https://alacritty.org)). This lets `tomatui` sit quietly in a corner of your screen as a lightweight floating Pomodoro widget while you work in other apps.

- `tomatui` inherits your terminal's transparency by default (**`, Settings` → Transparent Background: On**).
- Terminals supporting **OSC 0** and **OSC 9;4** (Ghostty, iTerm2, WezTerm, Windows Terminal) automatically display the live countdown in the window/tab title and a native progress bar.
- Example Ghostty config (`~/.config/ghostty/config`):
  ```ini
  background-opacity = 0.85
  background-blur = true
  ```
  *(Use Ghostty's Window → **Float on Top** option to keep your timer visible above other windows.)*

## Data Location

By default, data is stored in a single SQLite (WAL) database:
- **macOS**: `~/Library/Application Support/com.tomatui.tomatui/tomatui.db`
- **Linux**: `~/.local/share/tomatui/tomatui.db`
- **Windows**: `%APPDATA%\tomatui\tomatui\data\tomatui.db`

Backups go to a `backups/` folder and hook output to `hooks.log`, both next to the database.

You can view or relocate the database anytime from `, Settings` → **Data Location (SQLite)**, or override it via `--db <PATH>` / `TOMATUI_DB`.

## License

MIT
