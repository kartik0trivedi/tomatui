<h1 align="center">
  <img src="assets/logo-light.svg" alt="tomatui: Pomodoro timer and time tracker for the terminal" width="760" />
</h1>

<p align="center">
  <a href="https://github.com/kartik0trivedi/tomatui/actions/workflows/ci.yml"><img src="https://github.com/kartik0trivedi/tomatui/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT" /></a>
  <a href="SECURITY.md"><img src="https://img.shields.io/badge/unsafe%20code-0%25%20(forbid)-brightgreen.svg" alt="Zero unsafe code" /></a>
  <a href="SECURITY.md"><img src="https://img.shields.io/badge/telemetry-0%25%20(offline--first)-blueviolet.svg" alt="Zero telemetry, offline-first" /></a>
  <a href="https://kartiktrivedi.in/tomatui/"><img src="https://img.shields.io/badge/docs-user%20guide-orange.svg" alt="User guide" /></a>
</p>

**tomatui** is a Pomodoro timer and time tracker for the terminal: a keyboard-and-mouse TUI plus a command-line interface (CLI) that scripts and AI agents can use. Run focus sessions, track projects, see stats and goals, and connect Claude, Codex, Gemini or any other MCP client through the built-in MCP server. It's written in Rust, works offline on macOS, Linux and Windows, and keeps your data in one SQLite file on your computer.

<p align="center">
  <img src="docs/src/images/time-running.png" alt="tomatui Pomodoro timer counting down a 25-minute focus session in the terminal" width="760" />
</p>

**New here? Read the [user guide](https://kartiktrivedi.in/tomatui/)**: installing on each OS, a tour of every tab, and automation.

## Features of the Pomodoro timer and time tracker

- **Timer and Track modes**: Pomodoro countdowns with breaks, or an open-ended stopwatch for meetings and work you can't timebox. Switch with `m`.
- **Spaces, projects and activities**: organize work by client, team or course, with time estimates. Assign a session before, during or after it runs.
- **History, Stats and Insights**: edit or log sessions after the fact, see where your time went over any range, and learn when you focus best and how good your estimates are.
- **Goals**: daily or weekly targets in focus time or pomodoros, with progress on the Time tab.
- **Keyboard and mouse**, 18 color themes, a big readable clock, chimes and desktop notifications, and a countdown in your terminal's title bar.
- **Scriptable**: every command has `--json` output, you can control a running timer from another terminal, and hooks run your own commands when a session starts, ends or reaches a goal.
- **Works with AI**: a built-in MCP server lets Claude, Codex, Gemini, Cursor and other assistants read your stats, log sessions and control the timer.
- **Yours, on your computer**: no account and no telemetry. Daily backups, CSV/JSON export, and an optional local calendar feed.

## Install on macOS, Linux and Windows

### Download a prebuilt binary

Every [GitHub release](https://github.com/kartik0trivedi/tomatui/releases) since v0.5.0 includes ready-to-run binaries:

| Platform | File |
| :--- | :--- |
| macOS (Apple Silicon) | `tomatui-<version>-aarch64-apple-darwin.tar.gz` |
| macOS (Intel) | `tomatui-<version>-x86_64-apple-darwin.tar.gz` |
| Linux (x86_64) | `tomatui-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux (ARM64) | `tomatui-<version>-aarch64-unknown-linux-gnu.tar.gz` |
| Windows (x86_64) | `tomatui-<version>-x86_64-pc-windows-msvc.zip` |

```bash
# Example: Linux x86_64
tar -xzf tomatui-v0.5.1-x86_64-unknown-linux-gnu.tar.gz
mkdir -p ~/.local/bin && mv tomatui-v0.5.1-x86_64-unknown-linux-gnu/tomatui ~/.local/bin/
tomatui --version
```

Step-by-step instructions for [macOS](https://kartiktrivedi.in/tomatui/install/macos.html), [Linux](https://kartiktrivedi.in/tomatui/install/linux.html) and [Windows](https://kartiktrivedi.in/tomatui/install/windows.html) are in the guide, including checksums, the macOS first-launch prompt, and the one audio library Linux needs.

### Build from source

With [Rust](https://rustup.rs) installed (on Linux you also need `pkg-config` and the ALSA headers; see the [Linux page](https://kartiktrivedi.in/tomatui/install/linux.html)):

```bash
cargo install --git https://github.com/kartik0trivedi/tomatui --locked
```

SQLite is built in, so there's nothing else to install. The binary goes to `~/.cargo/bin`, which needs to be on your `PATH`.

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

## Quick start

```bash
tomatui                                  # open the app
tomatui backend-api --25 --2             # 2 × 25-minute sessions on "backend-api"
tomatui start thesis -a "Chapter 3" -d 50 -b 10
tomatui track backend-api                # count up instead of down
```

Inside the app, `1`–`5` switch tabs, `,` opens Settings and `?` lists every key. The [quick start](https://kartiktrivedi.in/tomatui/quick-start.html) walks through your first session.

## Use with scripts and AI agents (MCP)

```bash
tomatui status --json                    # what's running right now
tomatui live pause                       # control a running timer
tomatui sessions list --space Work --json
tomatui stats --range week --json
tomatui hooks add completed 'notify-send "Break time"'
tomatui guide --json                     # every command and JSON schema, for agents
```

`tomatui mcp` is a standard local (stdio) MCP server, so it works with any MCP client:

```bash
claude mcp add tomatui -- tomatui mcp                 # Claude Code
```

```toml
# Codex: ~/.codex/config.toml
[mcp_servers.tomatui]
command = "tomatui"
args = ["mcp"]
```

Gemini CLI, Claude Desktop, Cursor and most other clients take the same JSON: `{ "mcpServers": { "tomatui": { "command": "tomatui", "args": ["mcp"] } } }`. Setup for each is in [Using tomatui with AI](https://kartiktrivedi.in/tomatui/automation/mcp.html).

See the guide for the [command line](https://kartiktrivedi.in/tomatui/automation/cli.html), [hooks](https://kartiktrivedi.in/tomatui/automation/hooks.html) and [using tomatui with AI](https://kartiktrivedi.in/tomatui/automation/mcp.html).

## Documentation

| Topic | Guide page |
| :--- | :--- |
| Running sessions, Timer and Track modes | [The Time tab](https://kartiktrivedi.in/tomatui/guide/time.html) |
| Spaces, projects, activities and estimates | [Projects](https://kartiktrivedi.in/tomatui/guide/projects.html) |
| Editing and logging sessions | [History](https://kartiktrivedi.in/tomatui/guide/history.html) |
| Charts and Insights | [Stats & Insights](https://kartiktrivedi.in/tomatui/guide/stats.html) |
| Daily and weekly targets | [Goals](https://kartiktrivedi.in/tomatui/guide/goals.html) |
| Themes, sounds, auto-start and more | [Settings](https://kartiktrivedi.in/tomatui/guide/settings.html) |
| Every shortcut | [Keyboard shortcuts](https://kartiktrivedi.in/tomatui/guide/keys.html) |
| Snapshots and moving computers | [Backups](https://kartiktrivedi.in/tomatui/automation/backups.html) |
| Sessions in Apple Calendar, Outlook or Thunderbird | [Calendar feed](https://kartiktrivedi.in/tomatui/automation/calendar.html) |
| Where your data lives, and privacy | [Your data](https://kartiktrivedi.in/tomatui/data.html) |
| Something not working | [Troubleshooting](https://kartiktrivedi.in/tomatui/troubleshooting.html) |

## Contributing

Bug reports and ideas are welcome in [issues](https://github.com/kartik0trivedi/tomatui/issues). For security problems, see [SECURITY.md](SECURITY.md). The guide lives in [`docs/`](docs/) and its screenshots are regenerated with `docs/demo/make-screenshots.sh`.

## License

MIT
