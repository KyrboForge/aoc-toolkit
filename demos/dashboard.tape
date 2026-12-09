Output docs/assets/demos/dashboard.gif
Source demos/settings.tape

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && clear || exec cat`
Enter
Sleep 500ms
Show

# Built-in sample data: the project dashboard only shows the current edition.
Type "aoc tui --demo"
Enter
Wait+Screen /DEMO/
Sleep 3s
Tab
Sleep 5s
Screenshot docs/assets/screenshots/dashboard.png
Type "?"
Sleep 3s
Escape
Sleep 1s
Type "q"
