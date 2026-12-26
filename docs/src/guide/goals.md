# Goals

![The Goals tab](../images/goals.png)

A goal is **daily** or **weekly**, measured in **focus time** (`90m`, `4h`, `2h30m`) or **completed pomodoros**. It can count all your work, one Space, or one project.

## Adding and editing goals

Press `5` (or `G`) to open the Goals tab, then `a` to add a goal.

![Adding a goal](../images/goal-editor.png)

| Key | Action |
| :--- | :--- |
| `a` | Add a goal |
| `e` / `Enter` | Edit the selected goal |
| `Space` | Pause or resume it |
| `d` `d` | Delete it |

## What counts

- **Focus time** counts completed and stopped-early work sessions, the same as Stats.
- **Pomodoros** count completed countdown sessions only.
- Breaks never count.
- The session that's running counts as it ticks.

Weeks start on Monday. To change that, open Settings (`,`) and set **Week Starts On**.

## When you reach a goal

The bar turns green with a ✓, and tomatui shows a desktop notification. This happens once per goal in each day or week, so raising the target later doesn't notify you twice for the same period.

Reaching a goal also records a `goal_reached` event, which you can use to run your own command:

```bash
tomatui hooks add goal_reached 'say "Goal reached"'                          # macOS
tomatui hooks add goal_reached 'notify-send "Goal reached: $TOMATUI_EVENT"'   # Linux
```

See [Hooks](../automation/hooks.md) for more.

## Where progress shows up

- **Time tab**: your main goal, under the plan. That's the first daily goal, or the first weekly one if you have no daily goals.
- **Stats**: every active goal, in the Goals strip.
- **Goals tab**: every goal, including paused ones. Weekly goals show a dot for each day you worked.
- **`tomatui status`** and the MCP server's `get_goals` tool, so scripts and AI assistants can check progress too.

## From the command line

```bash
tomatui goals                                      # list goals with live progress
tomatui goals add daily 4h
tomatui goals add weekly 20 --pomodoros --space Work
tomatui goals disable <ID>  |  enable <ID>  |  remove <ID>
```
