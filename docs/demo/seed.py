#!/usr/bin/env python3
"""Build a demo tomatui database with realistic, made-up data for screenshots.

Usage: python3 docs/demo/seed.py <DB_PATH> [--bin tomatui]

Everything goes through the public CLI except a few telemetry columns
(pauses) that have no CLI, which are set directly with sqlite3. The data is
deterministic (fixed random seed) and relative to "now", so Stats, Goals and
Insights always look full no matter when the screenshots are regenerated.
"""

import argparse
import datetime as dt
import json
import os
import random
import sqlite3
import subprocess
import sys

PLAN = {
    "spaces": ["Work", "Client", "School"],
    "projects": [
        {
            "name": "backend-api",
            "space": "Work",
            "activities": [
                {"name": "API schema", "est": 3},
                {"name": "Auth endpoints", "est": 4},
                {"name": "Rate limiting", "est": 2},
                {"name": "Load tests", "est": 3},
            ],
        },
        {
            "name": "mobile-app",
            "space": "Client",
            "activities": [
                {"name": "Onboarding flow", "est": 5},
                {"name": "Push notifications", "est": 2},
                {"name": "App Store build", "est": 1},
            ],
        },
        {
            "name": "thesis",
            "space": "School",
            "activities": [
                {"name": "Literature review", "est": 6},
                {"name": "Chapter 3 draft", "est": 8},
            ],
        },
        {
            "name": "admin",
            "activities": [{"name": "Inbox zero", "est": 1}, {"name": "Invoices", "est": 1}],
        },
    ],
}

# (project, activity, weight) — where sessions go.
WORK = [
    ("backend-api", "API schema", 3),
    ("backend-api", "Auth endpoints", 5),
    ("backend-api", "Rate limiting", 3),
    ("backend-api", "Load tests", 2),
    ("mobile-app", "Onboarding flow", 4),
    ("mobile-app", "Push notifications", 2),
    ("mobile-app", "App Store build", 1),
    ("thesis", "Literature review", 4),
    ("thesis", "Chapter 3 draft", 3),
    ("admin", "Inbox zero", 1),
    ("admin", "Invoices", 1),
]

# Activities finished by the end of the demo period (for the Estimates insight).
DONE = [
    ("backend-api", "API schema"),
    ("backend-api", "Rate limiting"),
    ("mobile-app", "Push notifications"),
    ("mobile-app", "App Store build"),
    ("admin", "Invoices"),
]

NOTES = ["", "", "", "", "deep work", "pairing", "review feedback", "first pass"]


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("db")
    ap.add_argument("--bin", default="tomatui")
    args = ap.parse_args()

    for suffix in ("", "-wal", "-shm"):
        try:
            os.remove(args.db + suffix)
        except FileNotFoundError:
            pass

    env = dict(os.environ, TOMATUI_NO_HOOKS="1")

    def run(*cli, stdin=None):
        out = subprocess.run(
            [args.bin, "--db", args.db, *cli, "--json"],
            input=stdin,
            capture_output=True,
            text=True,
            env=env,
        )
        if out.returncode != 0:
            sys.exit(f"tomatui {' '.join(cli)} failed:\n{out.stderr}")
        return json.loads(out.stdout) if out.stdout.strip() else None

    run("import", stdin=json.dumps(PLAN))

    rng = random.Random(7)
    now = dt.datetime.now().replace(second=0, microsecond=0)
    today = now.date()
    weights = [w for *_, w in WORK]

    def add(start: dt.datetime, mins: int, project: str, activity: str) -> None:
        run(
            "sessions", "add",
            "--mins", str(mins),
            "--project", project,
            "--activity", activity,
            "--at", start.strftime("%Y-%m-%d %H:%M"),
            "--notes", rng.choice(NOTES),
        )

    # Past 60 days (so 30 Days, Year and All Time charts have shape): busy
    # mornings, a quieter afternoon, light weekends.
    for back in range(60, 0, -1):
        day = today - dt.timedelta(days=back)
        weekend = day.weekday() >= 5
        count = rng.randint(0, 2) if weekend else rng.randint(4, 8)
        t = dt.datetime.combine(day, dt.time(9, rng.choice([0, 10, 20])))
        for i in range(count):
            if i == 4:  # lunch
                t = dt.datetime.combine(day, dt.time(14, rng.choice([0, 15])))
            project, activity, _ = rng.choices(WORK, weights)[0]
            mins = rng.choice([25, 25, 25, 50])
            add(t, mins, project, activity)
            t += dt.timedelta(minutes=mins + rng.choice([5, 5, 10, 15]))

    # Today: a few sessions that finished before "now".
    t = now - dt.timedelta(minutes=30)
    for _ in range(4):
        project, activity, _ = rng.choices(WORK, weights)[0]
        t -= dt.timedelta(minutes=25)
        if t.date() != today:
            break
        add(t, 25, project, activity)
        t -= dt.timedelta(minutes=5)

    # Mark finished activities done.
    activities = run("activities", "list", "--all")
    activities = activities.get("activities", activities) if isinstance(activities, dict) else activities
    for a in activities:
        if (a.get("project") or a.get("project_name"), a["name"]) in DONE:
            run("activities", "done", a["id"])

    # Goals.
    run("goals", "add", "daily", "3h")
    run("goals", "add", "weekly", "20", "--pomodoros", "--space", "Work")
    run("goals", "add", "weekly", "6h", "--project", "thesis")

    # Telemetry the CLI can't set: some pauses, and a few sessions stopped early.
    con = sqlite3.connect(args.db)
    rows = con.execute("SELECT id, actual_secs FROM sessions WHERE phase = 'work'").fetchall()
    for sid, secs in rows:
        r = rng.random()
        if r < 0.10:
            con.execute(
                "UPDATE sessions SET status = 'partial', actual_secs = ? WHERE id = ?",
                (int(secs * rng.uniform(0.4, 0.8)), sid),
            )
        if rng.random() < 0.45:
            pauses = rng.randint(1, 2)
            con.execute(
                "UPDATE sessions SET pause_count = ?, paused_secs = ? WHERE id = ?",
                (pauses, pauses * rng.randint(30, 180), sid),
            )
    con.commit()
    con.close()

    print(f"demo database ready: {args.db} ({len(rows)} work sessions)")


if __name__ == "__main__":
    main()
