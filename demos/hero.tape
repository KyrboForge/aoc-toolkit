Output docs/assets/demos/hero.gif
Source demos/settings.tape
# The dashboard and the answer cards need 19 rows.
Set Height 500

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && clear || exec cat`
Enter
Sleep 500ms
# Bare `aoc` opens the TUI in project mode. Off camera, pick edition 2024 and
# day 1 on Puzzles (the lists clamp) and return to the dashboard, which follows it.
Type "aoc"
Enter
# The calendar appears only once the project loaded; keys sent earlier are dropped.
Wait+Screen /unregistered/
Tab
Left@20ms 20
Right@20ms 9
Up@20ms 25
Tab
Sleep 800ms
Show

Sleep 2s
# Walk the calendar and come back to day 1, then open it.
Right@500ms 2
Left@500ms 2
Sleep 800ms
Enter
Sleep 2s
# Run both parts: the answers appear in place in the workspace.
Type "r"
Wait+Screen /violet/
Sleep 2500ms
Screenshot docs/assets/screenshots/hero.png
Sleep 2500ms
