# Using tomatui with AI

AI assistants can work with tomatui in two ways:

- **MCP server** (recommended): `tomatui mcp` gives assistants like Claude a set of tools for your timer and data. They call the tools directly, with no shell commands involved.
- **The CLI with `--json`**: any agent that can run commands can use tomatui. `tomatui guide --json` describes every command and the data model in one call.

Everything stays on your computer. The MCP server talks to the assistant app over stdio (standard input and output) and reads the same local database as the TUI.

## Connect the MCP server

**Claude Code**

```bash
claude mcp add tomatui -- tomatui mcp
```

**Claude Desktop, Cursor and other MCP clients**: add this to the client's MCP config file:

```json
{
  "mcpServers": {
    "tomatui": { "command": "tomatui", "args": ["mcp"] }
  }
}
```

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
