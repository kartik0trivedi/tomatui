# Where your data lives

Everything is in one SQLite database on your computer:

| System | Location |
| :--- | :--- |
| macOS | `~/Library/Application Support/com.tomatui.tomatui/tomatui.db` |
| Linux | `~/.local/share/tomatui/tomatui.db` |
| Windows | `%APPDATA%\tomatui\tomatui\data\tomatui.db` |

`tomatui db-path` prints the one in use. Backups go in a `backups/` folder next to it, and hook output in `hooks.log`.

To use a different database, pass `--db <PATH>` or set `TOMATUI_DB`.

<!-- TODO: privacy: nothing leaves your machine; the calendar feed only listens on 127.0.0.1. -->
