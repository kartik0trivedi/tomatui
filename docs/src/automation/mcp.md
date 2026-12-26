# Using tomatui with AI

AI assistants can work with tomatui in two ways:

- **MCP server** (recommended): `tomatui mcp` gives assistants such as Claude, Codex, Gemini and Cursor a set of tools for your timer and data. They call the tools directly, with no shell commands involved.
- **The CLI with `--json`**: any agent that can run commands can use tomatui. `tomatui guide --json` describes every command and the data model in one call.

Everything stays on your computer. The MCP server talks to the assistant app over stdio (standard input and output) and reads the same local database as the TUI.

## Connect the MCP server

`tomatui mcp` is a standard local MCP server: the assistant app starts it as a program and talks to it over stdio. Any app that supports local (stdio) MCP servers can use it. Pick yours:

**Claude Code**

```bash
claude mcp add tomatui -- tomatui mcp
```

**Codex** (OpenAI's coding agent, CLI and IDE extension): add to `~/.codex/config.toml`:

```toml
[mcp_servers.tomatui]
command = "tomatui"
args = ["mcp"]
```

**Gemini CLI**: add to `~/.gemini/settings.json`:

```json
{
  "mcpServers": {
    "tomatui": { "command": "tomatui", "args": ["mcp"] }
  }
}
```

**Claude Desktop** (`claude_desktop_config.json`), **Cursor** (`~/.cursor/mcp.json`), **Windsurf** and most other clients use the same `mcpServers` JSON as Gemini CLI.

**VS Code** (GitHub Copilot agent mode): add to `.vscode/mcp.json` in your project, or to your user MCP settings:

```json
{
  "servers": {
    "tomatui": { "type": "stdio", "command": "tomatui", "args": ["mcp"] }
  }
}
```

**ChatGPT** (web and desktop app) only connects to remote MCP servers over the internet, so it can't use tomatui's local server. Use Codex instead, or the CLI route below.

If the client can't find `tomatui`, use the full path from `command -v tomatui` (on Windows, `where tomatui`).

To use a different database, add `"--db", "/path/to/tomatui.db"` to `args`.

## What an assistant can do

| Group | Tools | Needs the TUI running? |
| :--- | :--- | :--- |
| Control the timer | `live_status`, `live_control` (pause, resume, toggle, skip, stop), `live_switch` (move the session to another project or activity) | Yes |
| Read your data | `list_projects`, `list_activities`, `list_sessions`, `get_stats`, `get_insights`, `get_goals`, `list_events`, `get_guide` | No |
| Change your data | `log_session`, `add_project`, `add_activity`, `toggle_activity`, `set_goal`, `remove_goal`, `create_backup` | No |

Some things are deliberately left out. An assistant **can't** add or run hooks, restore a backup, or delete sessions. Starting a timer also stays with you: open the TUI or run `tomatui start`. An assistant can then pause, skip, stop or switch the session that's running.

## Things to ask

- "How much did I focus this week, and on which projects?"
- "Am I on track for my goals today?"
- "When do I focus best? Use my insights for the last month."
- "Do my tasks usually take longer than I estimate?"
- "Pause my timer." / "Skip this break." / "Move this session to the thesis project."
- "I forgot to track 50 minutes on backend-api at 2pm. Log it."
- "Add activities for the mobile-app launch: QA pass (3 pomodoros), store listing (1), release notes (1)."
- "Set a goal of 20 pomodoros a week for the Work space."
- "Back up my tomatui data."

## Using the CLI instead

Agents that run shell commands can do the same through the CLI. Point them at the guide first:

```bash
tomatui guide --json                    # commands, flags and data model
tomatui stats --range week --json
tomatui goals --json
tomatui status --json                   # the running timer, if any
tomatui sessions add --mins 50 --project backend-api --at 14:00 --json
```

Every management, query and stats command accepts `--json`, so scripts don't have to parse text. Errors go to stderr as plain text with a non-zero exit code.

## Combining with hooks

Hooks let tomatui notify an agent workflow when something happens, such as a session finishing or a goal being reached. See [Hooks](hooks.md).
