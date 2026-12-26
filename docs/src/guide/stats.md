# Stats & Insights

## Overview

![The Stats overview](../images/stats.png)

Press `4` (or `S`) for Stats. Everything on this tab follows the two filter bars at the top:

- **Space**: show all work or one Space. Press `←` `→`, or click a Space.
- **Range**: Today, 7 Days, 30 Days, Year or All Time. Press `r` for the next range and `R` for the previous one, or click a range.

| Section | What it shows |
| :--- | :--- |
| **Today** | Focus time and sessions so far today |
| **Current Streak** | Days in a row with at least one focus session, up to today or yesterday |
| **Best Streak** | Your longest run of days ever |
| **Range** | Total focus time and sessions in the chosen range |
| **Goals** | Every active goal with its progress bar. See [Goals](goals.md). |
| **Chart** | Focus time across the range: by hour for Today, by day for 7 Days, by week for 30 Days, and by month for Year and All Time |
| **By Project** | Where the time went in this range |

![The same overview with the 30 Days range: one bar per week](../images/stats-month.png)

Weekly bars start on the day set in **Settings → Week Starts On**, so the first bar may cover only part of a week. On a narrow window, the chart keeps the most recent bars and its title says how many it shows.

Focus time includes completed sessions and sessions you stopped early. Breaks and skipped sessions never count.

## Insights

Press `i` to switch to Insights. They follow the same range and Space filter as the overview.

![Insights: focus quality, peak hours and estimates](../images/insights.png)

| Insight | What it tells you | Shows after |
| :--- | :--- | :--- |
| Focus quality | How much session time you spent focused rather than paused, pauses per session, and how many countdowns you finished | 5 work sessions |
| Peak hours | Your best 2-hour window and weekday, using each session's local time | 10 work sessions |
| Estimates | How long finished tasks really took compared with your estimate, overall and per project | 3 finished tasks with estimates |

Until there's enough data, a card says how many more sessions it needs instead of showing a misleading number. Use `↑` `↓` to scroll if the window is small.

### Reading the cards

- **Focus quality** compares the time you spent focused with the time the timer sat paused. If the number is low, or you pause a lot, try shorter rounds (`t` → `a`) or Track mode for work that keeps getting interrupted.
- **Peak hours** shows a bar for each hour of the day, plus the weekday when you focus most. Times use each session's own local time, so travelling doesn't skew it. Put your hardest work in your best window.
- **Estimates** divides the pomodoros a finished activity really took by your estimate. **2.0×** means things take twice as long as you expect. Use it to plan: if you think a task needs 3 pomodoros, budget 6.

### From the command line

```bash
tomatui stats --range week
tomatui stats --range month --space Client --json
tomatui insights --range month
tomatui insights --project thesis --json
```
