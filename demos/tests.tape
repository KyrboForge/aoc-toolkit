Output docs/assets/demos/tests.gif
Source demos/settings.tape

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && clear || exec cat`
Enter
Sleep 500ms
Show

Type "aoc tui"
Enter
# The calendar appears only once the project loaded; keys sent earlier are dropped.
Wait+Screen /unregistered/
Sleep 1s
# Puzzles screen, then 2024 day 1 (the lists clamp, so this works in any year).
Tab
Left@20ms 20
Right@20ms 9
Up@20ms 25
Sleep 1s
# Run day 1 part 1, then test it.
Enter
Type "r"
Wait+Screen /Ran OK/
Sleep 3s
Screenshot docs/assets/screenshots/run.png
Type "t"
Wait+Screen /passed/
Sleep 1s
Type "T"
Screenshot docs/assets/screenshots/tests.png
Sleep 3s
Escape
# Day 2 part 2 panics on purpose.
Escape
Down
Enter
Down
Type "r"
Wait+Screen /knots/
Screenshot docs/assets/screenshots/panic.png
Sleep 3s
Type "q"
