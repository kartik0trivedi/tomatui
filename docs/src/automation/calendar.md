# Calendar feed

tomatui can show your focus sessions in Apple Calendar, Outlook or Thunderbird. It publishes them as a calendar feed that **only your own computer can read**: it listens on `127.0.0.1`, so nothing goes over the network.

## Turn it on

Either:

- open Settings (`,`) and turn on **Local Calendar Feed** (press `e` on that row to change the port from 17420), or
- run the feed on its own, without the TUI:

  ```bash
  tomatui calendar serve              # Ctrl+C to stop
  tomatui calendar serve --port 18000
  ```

When it's on in Settings, the feed runs while the TUI is open.

## Subscribe

```bash
tomatui calendar url
```

This prints the feed addresses:

- All sessions: `http://127.0.0.1:17420/tomatui.ics`
- One Space: `http://127.0.0.1:17420/space/<Space>.ics`

Then add it to your calendar app:

| App | How |
| :--- | :--- |
| Apple Calendar | **File → New Calendar Subscription…**, paste the address, and set **Auto-refresh** |
| Outlook | **Add calendar → Subscribe from web** |
| Thunderbird | **New Calendar → On the Network**, paste the address |

The calendar only updates while the feed is running. When it's off, your calendar app keeps the sessions it already has.

## Export a file instead

To share sessions or import them once:

```bash
tomatui export --format ics > focus.ics
tomatui export --format ics --space Client --from 2026-12-01 --to 2026-12-31 > client-december.ics
```
