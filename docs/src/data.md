# Where your data lives

Everything tomatui knows is in one SQLite database on your computer. There are no accounts and no servers, and nothing is sent anywhere.

| System | Location |
| :--- | :--- |
| macOS | `~/Library/Application Support/com.tomatui.tomatui/tomatui.db` |
| Linux | `~/.local/share/tomatui/tomatui.db` |
| Windows | `%APPDATA%\tomatui\tomatui\data\tomatui.db` |

`tomatui db-path` prints the one in use. Next to it you'll find:

- `backups/`: daily snapshots. See [Backups](automation/backups.md).
- `hooks.log`: output from your [hooks](automation/hooks.md).

## What's stored

Spaces, projects, activities, sessions, the timeline of what happened in each session (pauses, extensions, switches), and your settings, goals and hooks. Since settings live in the database, a different database comes with its own settings.

## Using a different database

| How | Lasts |
| :--- | :--- |
| Settings → **Data Location** | Until you change it. tomatui copies your data to the new path. |
| `TOMATUI_DB=/path/to/file.db` | While the variable is set |
| `--db /path/to/file.db` | One command |

This is useful for keeping work and personal time apart, or trying things out on a copy.

## Privacy

- tomatui never connects to the internet on its own and sends zero telemetry. The only outbound request is when you explicitly check or install an update (`, Settings` → **Updates** or `tomatui update`), which sends a bare `HEAD` request with a static `User-Agent: tomatui` and verifies downloads against `SHA256SUMS`.
- The [calendar feed](automation/calendar.md) and live control only listen on your own computer: `127.0.0.1` for the calendar, and a local socket for live control that only your user account can open (a named pipe on Windows). Neither is reachable from other computers.
- The [MCP server](automation/mcp.md) only talks to the AI app that started it. What that app sends to its AI service is up to the app.

## Exporting

```bash
tomatui export --format json > tomatui.json
tomatui export --format csv > tomatui.csv
```
