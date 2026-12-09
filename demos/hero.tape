Output docs/assets/demos/hero.gif
Source demos/settings.tape

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && clear || exec cat`
Enter
Sleep 500ms
# Bare `aoc` opens the TUI in project mode. Off camera, pick edition 2024 on
# Puzzles (the lists clamp) and return to the dashboard, which follows it.
Type "aoc"
Enter
Wait+Screen /Dashboard/
Tab
Left@20ms 20
Right@20ms 9
Tab
Sleep 800ms
Show

Sleep 2s
# Walk the calendar to day 1, then open it.
Right@150ms 3
Left@150ms 3
Sleep 500ms
Left@150ms 20
Sleep 800ms
Enter
Sleep 1s
# Run day 1: the result screen lists both parts.
Type "r"
Wait+Screen /Ran OK/
Sleep 2500ms
Screenshot docs/assets/screenshots/hero.png
Sleep 1500ms
