# Hooks

Hooks run your own shell commands when something happens in tomatui. Examples: turn on Do Not Disturb when a session starts, post to Slack when it ends, or log every event to a file.

```bash
tomatui hooks add session_started 'shortcuts run "Focus On"'                  # macOS Focus
tomatui hooks add completed 'notify-send "Break time: $TOMATUI_PROJECT"'     # Linux
tomatui hooks add goal_reached 'say "Goal reached"'
tomatui hooks add '*' 'cat >> ~/tomatui-events.jsonl'                        # every event
```

## Managing hooks

```bash
tomatui hooks list               # numbered list
tomatui hooks test completed     # run the matching hooks now and show their output
tomatui hooks disable 2
tomatui hooks enable 2
tomatui hooks remove 2
tomatui hooks events             # every event name
```

Settings shows how many hooks you have, but you add and change them from the command line.

## Events

| Event | When |
| :--- | :--- |
| `app_opened`, `app_closed` | The TUI opens or closes |
| `session_started` | A focus round starts (breaks aren't saved as sessions) |
| `paused`, `resumed` | You pause or resume |
| `extended`, `trimmed` | You add or remove time with `+` / `-` |
| `context_switched` | You change the project or activity mid-session |
| `note_updated` | You edit the session note |
| `completed` | A focus round runs to the end, or you save a Track session |
| `stopped` | You stop a session after at least a minute (saved as partial) |
| `skipped` | You skip a focus round, or stop it within the first minute |
| `crash_recovered` | tomatui tidied up a session left open by an unexpected quit |
| `manual_logged` | You log a missed session |
| `activity_completed`, `activity_reopened` | You mark an activity done or not done |
| `goal_reached` | A goal is reached for the first time in its day or week |
| `*` | Every event |

## What a hook receives

Each hook gets the event in two forms:

- **As JSON on standard input**, with the event name, time, session ID, any change in seconds, extra details, and the full session (project, activity, Space, durations).
- **As environment variables**:

| Variable | Example |
| :--- | :--- |
| `TOMATUI_EVENT` | `completed` |
| `TOMATUI_OCCURRED_AT` | `2026-12-25T10:25:00Z` |
| `TOMATUI_SESSION_ID` | `a4f91c20-…` |
| `TOMATUI_SPACE`, `TOMATUI_PROJECT`, `TOMATUI_ACTIVITY` | `Work`, `backend-api`, `Auth endpoints` |
| `TOMATUI_PHASE` | `work` |
| `TOMATUI_DELTA_SECS` | `300` (for `extended`) |
| `TOMATUI_EVENT_JSON` | The same JSON as standard input |

## How hooks run

- Commands run through `sh -c` (`cmd /C` on Windows), in the background, so a slow hook never holds up the timer.
- A hook that runs longer than 30 seconds is stopped.
- Output and errors go to `hooks.log`, next to your database. Check it if a hook doesn't seem to work.
- If a hook runs `tomatui` commands itself, the events they cause don't trigger hooks again, so hooks can't loop.
- To turn hooks off for one command, set `TOMATUI_NO_HOOKS=1`.

## Recipes

**Slack status while you focus** (needs a Slack token in `SLACK_TOKEN`):

```bash
tomatui hooks add session_started 'curl -s -X POST https://slack.com/api/users.profile.set \
  -H "Authorization: Bearer $SLACK_TOKEN" -H "Content-Type: application/json" \
  -d "{\"profile\":{\"status_text\":\"Focusing on $TOMATUI_PROJECT\",\"status_emoji\":\":tomato:\"}}"'
```

**macOS Focus mode on and off** (create two Shortcuts named "Focus On" and "Focus Off" first):

```bash
tomatui hooks add session_started 'shortcuts run "Focus On"'
tomatui hooks add completed 'shortcuts run "Focus Off"'
tomatui hooks add stopped 'shortcuts run "Focus Off"'
```

**Keep a plain-text log**:

```bash
tomatui hooks add completed 'echo "$(date +%F) $TOMATUI_PROJECT $TOMATUI_ACTIVITY" >> ~/focus-log.txt'
```
