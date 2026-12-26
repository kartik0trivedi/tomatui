# Screenshots for the tomatui book. Run via docs/demo/make-screenshots.sh,
# which seeds the demo database and sets DEMO_DB / TOMATUI_SOCK first.
#
# Each Escape is followed by a pause: ESC plus a quick next key reads as Alt+key.
# Every tab is captured before a timer starts, so History has no
# in-progress row; the running-timer shots come last.

Set Shell "bash"
Set FontSize 16
Set Width 1280
Set Height 800
Set Padding 24
Set Theme "Catppuccin Mocha"
Set TypingSpeed 0

Hide
Type "clear && tomatui --db $DEMO_DB start backend-api -a 'Auth endpoints' --no-autostart"
Enter
# Status messages (e.g. "Goal reached") stay up ~8s; let them clear.
Sleep 9s
Show

# Time tab, ready to start
Screenshot docs/src/images/time-idle.png

# Plan editor
Type "t"
Sleep 600ms
Screenshot docs/src/images/plan-editor.png
Escape
Sleep 500ms

# Space / project / activity picker
Type "p"
Sleep 600ms
Screenshot docs/src/images/context-picker.png
Escape
Sleep 500ms

# Projects
Type "2"
Sleep 800ms
Screenshot docs/src/images/projects.png

# History
Type "3"
Sleep 800ms
Screenshot docs/src/images/history.png

# Stats overview, then Insights
Type "4"
Sleep 800ms
Screenshot docs/src/images/stats.png
Type "r"
Sleep 800ms
Screenshot docs/src/images/stats-month.png
Type "R"
Sleep 500ms
Type "i"
Sleep 800ms
Screenshot docs/src/images/insights.png
Type "i"

# Goals and the goal editor
Type "5"
Sleep 800ms
Screenshot docs/src/images/goals.png
Type "a"
Sleep 800ms
Screenshot docs/src/images/goal-editor.png
Escape
Sleep 500ms

# Settings
Type ","
Sleep 800ms
Screenshot docs/src/images/settings.png
Escape
Sleep 500ms

# Help
Type "?"
Sleep 800ms
Screenshot docs/src/images/help.png
Escape
Sleep 500ms

# Countdown running
Type "1"
Sleep 400ms
Space
Sleep 3s
Screenshot docs/src/images/time-running.png
Escape
# Let the "Stopped" status message (~8s) clear before the Track shots
Sleep 9s

# Track mode, idle then running
Type "m"
Sleep 600ms
Screenshot docs/src/images/track-idle.png
Space
Sleep 4s
Screenshot docs/src/images/track-running.png
Escape
Sleep 500ms
