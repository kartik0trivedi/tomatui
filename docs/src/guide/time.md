# The Time tab

The Time tab is where you start, run and stop sessions. Press `1` (or `T`) to get here from anywhere.

![The Time tab, ready to start](../images/time-idle.png)

Before you start, the tab shows three rows. Move between them with `↑` `↓`, and press `Enter` on one to change it:

| Row | What it is | Shortcut |
| :--- | :--- | :--- |
| **Focus** | The Space, project and activity this session counts toward. All optional. | `p` |
| **Plan** | How long to focus, how long to break, and how many rounds. In Track mode this row is **Note**. | `t` (`n` in Track mode) |
| **Start** | Starts the session. | `Space` |

If you've set a [goal](goals.md), your main goal's progress shows just above **Start**.

## Timer and Track modes

The pill above the clock shows which mode you're in. Press `m` to switch.

| | Timer | Track |
| :--- | :--- | :--- |
| Clock | Counts **down** from your plan | Counts **up** from `00:00` |
| Ends | When the plan finishes, or when you stop | When you press `Esc` |
| Breaks | Yes, between rounds | No |
| Good for | Pomodoros, timeboxing | Meetings, open-ended work, "how long did that take?" |

Clocks switch from `MM:SS` to `H:MM:SS` once a session passes an hour.

### Choosing a plan (Timer mode)

Press `t` to open **Set Plan**.

![The Set Plan dialog](../images/plan-editor.png)

Pick a preset with one key:

| Key | Plan |
| :--- | :--- |
| `a` | 25 minutes, 1 round |
| `b` | 25 minutes × 2, with a 5-minute break |
| `c` | 50 minutes × 2, with a 10-minute break |

Or type three numbers: **Focus** (1–120 minutes), **Break** (1–60 minutes) and **Batches** (how many focus rounds, 1–24). Move between them with `Tab` or `←` `→`, then press `Enter`. If you leave Break or Batches blank, they default to 5 minutes and 1 round.

When a plan has more rounds than your **Long Break Interval** (every 4 sessions by default), every 4th break is a long break (15 minutes by default) instead. You can change both in [Settings](settings.md).

### Choosing what you're working on

Press `p` to open the picker.

![Picking a Space, project and activity](../images/context-picker.png)

Each field filters as you type. `↑` `↓` choose from the suggestions, `→` fills in the highlighted one, `Tab` moves to the next field, and `Enter` saves. A project or activity that doesn't exist yet is created when you save.

Everything is optional. You can start with nothing selected and assign the session later from [History](history.md). Projects you pick on the [Projects](projects.md) tab with `Enter` land here too.

## During a session

![A focus session in progress](../images/time-running.png)

The top line shows the phase (**Focusing**, **Short break** or **Long break**), the round (**Session 1 of 2**), and the time the phase ends. The bar under the clock fills as time passes.

| Key | What it does |
| :--- | :--- |
| `Space` | Pause or resume |
| `+` / `-` | Add or remove 5 minutes from the current phase |
| `s` | Skip to the next phase (Timer mode only) |
| `p` | Change the Space, project or activity. The whole session moves to the new choice, and tomatui records the switch. |
| `n` | Add or edit a note for this session |
| `Esc` | Stop (Timer) or save (Track) |

### When a phase ends

- tomatui plays a short chime and shows a desktop notification. You can turn either off in Settings.
- After a focus round, the break **starts on its own** (Settings → **Auto-start Breaks**).
- After a break, the next focus round **waits for you** to press `Space` (Settings → **Auto-start Work**).
- After the last round, the timer goes back to the start screen, ready for the next plan.

### What gets saved

Every session is saved to History as you go. How it's marked depends on how it ended:

| How it ended | Saved as | Counts toward Stats and Goals? |
| :--- | :--- | :--- |
| Ran to the end | **completed** | Yes |
| Stopped with `Esc` after at least a minute | **partial** | Yes, the time you actually spent |
| Stopped within the first minute | **skipped** | No |
| Skipped with `s` | **skipped** | No |
| Track mode, saved with `Esc` after at least a minute | **completed** | Yes |

If tomatui quits unexpectedly, for example because the terminal closed, it tidies up the unfinished session the next time it opens, keeping the time you'd spent.

## Track mode

Press `m` on the start screen to switch to Track mode. The **Plan** row becomes **Note**, since there's nothing to plan.

![Track mode, ready to start](../images/track-idle.png)

Track mode has no plan and no breaks. Press `Space` and it counts up until you press `Esc`, which saves the session.

![Track mode, counting up](../images/track-running.png)

You can still pause, switch project and add a note. From the command line:

```bash
tomatui track                      # start tracking now
tomatui track backend-api --activity "Code review"
```

## Starting from the command line

You can skip the start screen entirely:

```bash
tomatui backend-api --25 --2                       # 2 × 25 minutes on backend-api
tomatui start thesis -a "Chapter 3" -d 50 -b 10    # 50 minutes, 10-minute break
tomatui start --no-autostart                       # open the start screen with a plan ready
tomatui start backend-api -n 4 --exit-on-done      # 4 rounds, then close tomatui
```

## Window title and progress bar

In terminals that support it (Ghostty, iTerm2, WezTerm, Windows Terminal), tomatui puts the countdown in the window or tab title and shows a progress bar in the tab or taskbar. This lets you see the timer while working in another window.

For a timer that stays in view, run tomatui in a small terminal window set to float on top. With **Transparent Background** on in Settings, tomatui uses your terminal's background, including any transparency. For example, in Ghostty (`~/.config/ghostty/config`):

```ini
background-opacity = 0.85
background-blur = true
```

Then choose **Window → Float on Top**.
