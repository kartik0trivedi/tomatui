# Quick start

This walks you through your first session in about two minutes. It assumes tomatui is [installed](install/README.md).

## 1. Open tomatui

```bash
tomatui
```

You land on the **Time** tab, ready to start a 25-minute session.

![The Time tab before a session starts](images/time-idle.png)

## 2. Say what you're working on (optional)

Press `p` and type a project name, such as `writing`. If it doesn't exist yet, tomatui creates it. Press `Enter` to save.

You can skip this step and assign the session later from History.

## 3. Pick a plan (optional)

Press `t`, then `b` for two 25-minute rounds with a 5-minute break between them. Or keep the default single 25-minute round.

## 4. Start

Press `Space`. The clock counts down, and the bar under it fills.

- `Space` pauses and resumes.
- `+` and `-` add or remove 5 minutes.
- `Esc` stops early. Time you spent still counts if it was at least a minute.

When the round ends, you'll hear a chime and the break starts on its own. After the break, press `Space` to begin the next round.

## 5. See what you did

- Press `3` for **History**: every session, with its project, length and status.
- Press `4` for **Stats**: today's total, your streak, and a chart of the last week.

## Next steps

- Prefer to count up instead of down? Press `m` for [Track mode](guide/time.md#track-mode).
- Set a daily target on the [Goals](guide/goals.md) tab.
- Organize work into [Spaces, projects and activities](guide/projects.md).
- Start sessions straight from your shell:

  ```bash
  tomatui writing --25 --2      # 2 × 25 minutes on "writing"
  tomatui track                 # count up instead
  ```

- Press `?` at any time to see every shortcut.
