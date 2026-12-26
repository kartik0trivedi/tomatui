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

<!-- TODO: notification, the goal_reached event, hook example. -->

## From the command line

```bash
tomatui goals                                      # list goals with live progress
tomatui goals add daily 4h
tomatui goals add weekly 20 --pomodoros --space Work
tomatui goals disable <ID>  |  enable <ID>  |  remove <ID>
```
