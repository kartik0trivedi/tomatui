# Projects & activities

Press `2` (or `P`) to open the Projects tab.

![The Projects tab](../images/projects.png)

tomatui organizes work in three levels. All of them are optional:

| Level | What it is | Examples |
| :--- | :--- | :--- |
| **Space** | A big bucket | A client, your job, school, personal |
| **Project** | Something you work on | `backend-api`, `thesis`, `admin` |
| **Activity** | A task inside a project, with an optional estimate | "Auth endpoints", 4 pomodoros |

A project can belong to one Space or to none. Spaces let you filter History and Stats (`←` `→` on those tabs), and you can set goals for one Space.

## The three panes

The tab has three panes: **Spaces**, **Projects** and **Activities**. Use `←` `→` to move between them and `↑` `↓` to move within one. Choosing a Space narrows the projects shown, and choosing a project shows its activities.

The numbers show total focus time per project, and for each activity, `pomodoros done / estimate (time spent)`.

| Key | Spaces pane | Projects pane | Activities pane |
| :--- | :--- | :--- | :--- |
| `a` | Add a Space | Add a project | Add an activity |
| `e` | Rename | Edit name or Space | Edit name or estimate |
| `Enter` | Go to Projects | Use this project on the Time tab | Use this activity on the Time tab |
| `Space` | | | Mark done / not done |
| `d` `d` | Remove (its projects are kept) | Archive (its history is kept) | Delete |

`Enter` on a project or activity takes you back to the Time tab with it selected, ready to start.

## Estimates

When you add an activity, you can say how many pomodoros you think it will take. Each completed focus session on that activity counts as one. Once you've marked a few activities done, the [Estimates insight](stats.md#insights) shows how your guesses compare with reality.

## From the command line

```bash
tomatui spaces add Client
tomatui projects add mobile-app --space Client --color "#E8432E"
tomatui activities add mobile-app "Onboarding flow" --est 5
tomatui activities list --project mobile-app
tomatui activities done <ID>          # the first few characters of the ID are enough
```

## Importing in bulk

To set up many projects at once, pipe JSON to `tomatui import`. It's safe to run more than once: anything that already exists is left alone.

```bash
cat <<'JSON' | tomatui import
{
  "spaces": ["Work", "Client"],
  "projects": [
    {
      "name": "backend-api",
      "space": "Work",
      "activities": ["API schema", { "name": "Auth endpoints", "est": 4 }]
    },
    { "name": "mobile-app", "space": "Client" }
  ]
}
JSON
```

Add `--dry-run` to check the file without changing anything.
