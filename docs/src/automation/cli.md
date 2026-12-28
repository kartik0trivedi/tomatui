# Command line

Everything you can do in the TUI, you can also do from your shell. That's handy for scripts, shell aliases, status bars and AI agents.

```bash
tomatui --help             # list commands
tomatui <command> --help   # options for one command
tomatui guide              # every command on one page
tomatui guide --json       # the same, for scripts and AI agents
```

Add `--json` to any management, query or stats command for structured output. Errors go to stderr, with a non-zero exit code.

## Start a session

```bash
tomatui                                        # open the TUI
tomatui backend-api --25 --2                   # 2 × 25 minutes on backend-api
tomatui start thesis -a "Chapter 3" -d 50 -b 10
tomatui start --no-autostart                   # open with the plan ready, don't start
tomatui track backend-api                      # count up
```

## Control a running timer

These talk to the tomatui window that's already open:

```bash
tomatui status                     # what's running, time left, goal progress
tomatui status --json
tomatui live pause | resume | toggle | skip | stop
tomatui live switch --project thesis --activity "Chapter 3"
```

They work through a local socket that only your user account can open (a named pipe on Windows), never a network port. `tomatui status --json` works well in a status bar such as tmux, SketchyBar or Waybar.

## Spaces, projects and activities

```bash
tomatui spaces list | add <NAME> | delete <NAME>
tomatui projects list | add <NAME> [--space S] [--color "#HEX"]
tomatui activities list [--project P] [--all]
tomatui activities add <PROJECT> <NAME> [--est N]
tomatui activities done <ID>
cat plan.json | tomatui import [--dry-run]
```

See [Projects & activities](../guide/projects.md#importing-in-bulk) for the import format.

## Sessions, stats and export

```bash
tomatui sessions list [--space S] [--project P] [--unassigned]
tomatui sessions add --mins 50 --project P --at 14:00 [--notes "…"]
tomatui sessions edit <ID> [--project P] [--activity A] [--status partial] [--notes "…"]
tomatui stats [--range today|week|month|year|all] [--space S] [--project P]
tomatui insights [--range month]
tomatui goals [list | add | remove | enable | disable]
tomatui events [--from YYYY-MM-DD] [--type paused] [--limit 50]
tomatui export --format json|csv|ics [--from …] [--to …] [--space S]
```

`tomatui events` lists the timeline tomatui keeps of what happened in each session (started, paused, extended, switched, completed…). It's stored on your computer only.

## Everything else

| Command | See |
| :--- | :--- |
| `tomatui hooks …` | [Hooks](hooks.md) |
| `tomatui mcp` | [Using tomatui with AI](mcp.md) |
| `tomatui backup …` | [Backups](backups.md) |
| `tomatui calendar …` | [Calendar feed](calendar.md) |
| `tomatui update [--check]` | [Updating](../install/updating.md) |
| `tomatui db-path` | [Where your data lives](../data.md) |

## Shell completions

```bash
# zsh
tomatui completions zsh > ~/.zfunc/_tomatui      # then add ~/.zfunc to fpath
# bash
tomatui completions bash > ~/.local/share/bash-completion/completions/tomatui
# fish
tomatui completions fish > ~/.config/fish/completions/tomatui.fish
```

PowerShell and Elvish are supported too.
