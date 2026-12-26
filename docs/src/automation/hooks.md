# Hooks

Hooks run your own shell commands when something happens in tomatui, such as a session starting, finishing or reaching a goal.

```bash
tomatui hooks add completed 'notify-send "Break time: $TOMATUI_PROJECT"'   # Linux
tomatui hooks add session_started 'shortcuts run "Focus On"'              # macOS Focus mode
tomatui hooks add goal_reached 'say "Goal reached"'
tomatui hooks list
tomatui hooks test completed
```

## Events

<!-- TODO: table of events from `tomatui hooks events`. -->

## What a hook receives

<!-- TODO: JSON on stdin; TOMATUI_* environment variables; 30-second limit; hooks.log; TOMATUI_NO_HOOKS. -->

## Recipes

<!-- TODO: Slack status, macOS Focus, log to a file, a Home Assistant light. -->
