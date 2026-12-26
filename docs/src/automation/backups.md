# Backups

tomatui takes a snapshot of your database once a day when it opens, and keeps the last 7.

```bash
tomatui backup create            # take a snapshot now
tomatui backup list
tomatui backup restore <FILE>    # saves a snapshot of the current data first
tomatui backup auto --keep 14    # keep more daily snapshots
tomatui backup auto --off
```

<!-- TODO: where snapshots live; restoring while the TUI runs; moving to a new computer. -->
