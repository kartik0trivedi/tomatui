# History

Press `3` (or `H`) to see every session you've recorded, newest first.

![The History tab](../images/history.png)

Each row is one focus session: when it started, how long it ran, its status, and its Space, project, activity and note. Breaks aren't saved.

| Status | Meaning |
| :--- | :--- |
| **completed** | Ran to the end (or a Track session you saved) |
| **partial** | Stopped early, after at least a minute. The time counts. |
| **skipped** | Skipped, or stopped within the first minute. Doesn't count. |
| **in_progress** | Running right now |

## Keys

| Key | Action |
| :--- | :--- |
| `↑` `↓` | Move through sessions |
| `←` `→` | Filter by Space |
| `u` | Show only sessions without a project |
| `e` / `Enter` | Edit the selected session |
| `a` | Log a session you forgot to track |
| `d` `d` | Delete the selected session |

## Editing a session

Press `e` to change a session's Space, project, activity, status or note. This is how you tidy up sessions you started without choosing a project: press `u` to list them, then assign each one.

Edits show up everywhere straight away: in Stats, Goals, Insights and the calendar feed.

## Logging a missed session

Forgot to start the timer? Press `a` and fill in the project, how many minutes, when you started (`now`, `14:30`, or `2026-12-24 09:00`), and an optional note.

From the command line:

```bash
tomatui sessions add --mins 50 --project backend-api --at 14:00
tomatui sessions add --mins 25 --project thesis --at "2026-12-24 09:30" --notes "library"
```

## From the command line

```bash
tomatui sessions list --project thesis
tomatui sessions list --unassigned
tomatui sessions edit <ID> --project thesis --activity "Chapter 3"
tomatui sessions edit <ID> --status partial
tomatui export --format csv > sessions.csv        # also json or ics
tomatui export --from 2026-12-01 --to 2026-12-31 --space Client
```

Session IDs can be shortened to their first few characters, as long as they're unique.
