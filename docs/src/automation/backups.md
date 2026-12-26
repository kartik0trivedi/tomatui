# Backups

tomatui takes a snapshot of your database once a day, when the TUI opens, and keeps the last 7. You don't have to do anything.

```bash
tomatui backup create                        # take a snapshot now
tomatui backup create --out ~/tomatui.db     # …to a file of your choice
tomatui backup list                          # snapshots, newest first
tomatui backup restore <FILE>                # go back to a snapshot
tomatui backup auto --keep 14                # keep 14 daily snapshots
tomatui backup auto --off                    # turn daily snapshots off
```

You can also change the daily snapshots in Settings (**Daily Backups** and **Backups to Keep**).

## Where snapshots live

In a `backups/` folder next to your database (`tomatui db-path` shows where that is). Each file is a normal SQLite database named by date and time, such as `tomatui-auto-20261225-091500.db`.

Only automatic snapshots are cleaned up. Snapshots you take with `backup create` stay until you delete them.

## Restoring

```bash
tomatui backup list
tomatui backup restore ~/Library/Application\ Support/com.tomatui.tomatui/backups/tomatui-auto-20261224-090000.db
```

- tomatui checks that the file is a working tomatui database first.
- It saves a snapshot of your current data (`tomatui-pre-restore-…`) before restoring, so you can undo it.
- **Quit the TUI first.** Restore refuses while it's running. You can force it with `--force`, but then restart the TUI afterwards.
- Settings, goals and hooks are stored in the database, so a restore brings back the ones from the snapshot too.

## Moving to a new computer

1. On the old computer: `tomatui backup create --out ~/tomatui.db`
2. Copy `tomatui.db` to the new computer.
3. On the new computer: install tomatui, then `tomatui backup restore ~/tomatui.db`

Snapshots are taken with SQLite's backup feature, so they're safe even while a session is running.
