# Screenshots for the tomatui book. Run via docs/demo/make-screenshots.sh,
# which seeds the demo database and sets DEMO_DB / TOMATUI_SOCK first.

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
Sleep 1.5s
Show

# Time tab, ready to start
Screenshot docs/src/images/time-idle.png

# Start the timer and let it tick
Space
Sleep 3s
Screenshot docs/src/images/time-running.png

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

# Settings
Type ","
Sleep 800ms
Screenshot docs/src/images/settings.png
Escape

# Help
Type "?"
Sleep 800ms
Screenshot docs/src/images/help.png
Escape
