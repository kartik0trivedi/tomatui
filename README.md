<p align="center">
  <img src="assets/logo-light.svg" alt="tomatui — Pomodoro timer for your terminal and agents" width="760" />
</p>

<p align="center">
  <a href="https://github.com/kartik0trivedi/tomatui/actions/workflows/ci.yml"><img src="https://github.com/kartik0trivedi/tomatui/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT" /></a>
  <a href="SECURITY.md"><img src="https://img.shields.io/badge/unsafe%20code-0%25%20(forbid)-brightgreen.svg" alt="Zero unsafe code" /></a>
  <a href="SECURITY.md"><img src="https://img.shields.io/badge/telemetry-0%25%20(100%25%20offline)-blueviolet.svg" alt="100% Offline" /></a>
</p>

A clean, offline-first Pomodoro TUI & agent-friendly CLI written in Rust, backed by SQLite (WAL mode).

## Features

- **Minimalist TUI**: Bold geometric half-block numerals (automatically switching `MM:SS` → `H:MM:SS` at 60+ minutes), smooth 8× sub-cell progress bar, mouse + keyboard navigation (`1–4` or `T/P/H/S` for tabs, `,` for Settings, `Esc` to return), and 18 built-in 24-bit RGB themes.
- **Timer & Track Modes**: Switch in one keystroke (`m` or clicking `[ Timer │ Track ]`) between structured Pomodoro countdown plans (`25m × 1`, `25m × 2`, `50m × 2`, or custom `t` plans with live ±5m `+`/`-`) and open-ended count-up **Track** mode (`tomatui track`).
- **Spaces → Projects → Activities → Editable Sessions**: Organize work with optional high-level Spaces (clients, teams, orgs), Projects, and Activities; live type-to-filter comboboxes and select-on-focus inputs in modals; filter History & Stats by Space (`←→`); start immediately (even unassigned), edit any live or historical session later, or log missed/retroactive sessions (`a` in History).
- **Quick-Launch CLI, Live IPC & Agent Telemetry**: Launch countdown batches (`tomatui backend-api --25 --2`) or Track mode (`tomatui track backend-api`), inspect or steer a running TUI via local Unix socket (`tomatui status`, `tomatui live pause|resume|skip|stop|switch`), query rich local-only lifecycle telemetry (`tomatui events --json`), generate shell completions (`tomatui completions`), and let AI agents analyze sessions via `--json`.
- **Local Calendar Sync (iCalendar / ICS)**: Export `.ics` files (`tomatui export --format ics`) or enable the opt-in read-only `127.0.0.1` ICS subscription feed (`tomatui calendar serve` or `, Settings` → **Local Calendar Feed**) for Apple Calendar, Outlook, and Thunderbird — including per-Space feeds.
- **Zero-Asset Audio & Terminal Alerts**: Pure in-memory synthesized PCM16 chimes, native desktop notifications, plus **OSC 0** live window titles and **OSC 9;4** native terminal progress bars.

## Installation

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

### Option 1: Install Globally from GitHub (Recommended)

```bash
cargo install --git https://github.com/kartik0trivedi/tomatui
```

Cargo automatically downloads and compiles all Rust dependencies (including bundled SQLite) and installs the `tomatui` binary to `~/.cargo/bin/tomatui`.

### Option 2: Install from Local Clone

```bash
git clone https://github.com/kartik0trivedi/tomatui.git
cd tomatui
cargo install --path .
cargo clean # optional: reclaims temporary build cache (~500 MB) without affecting the installed binary
```

To update an existing installation after pulling changes:

```bash
cargo install --path . --force
```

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

# Live Timer Control (talks to a running TUI over local Unix socket)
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

You can view or relocate the database anytime from `, Settings` → **Data Location (SQLite)**, or override it via `--db <PATH>` / `TOMATUI_DB`.

## License

MIT
