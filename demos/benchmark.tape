Output docs/assets/demos/benchmark.gif
Source demos/settings.tape

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && clear || exec cat`
Enter
Sleep 500ms
Show

# Fixed history records from demos/fixtures; nothing is measured here.
Type "aoc tui"
Enter
Wait+Screen /Dashboard/
# Puzzles screen, then 2024 day 1 (the lists clamp, so this works in any year).
Tab
Left@20ms 20
Right@20ms 9
Up@20ms 25
Type "b"
Sleep 1s
Type "h"
Wait+Screen /0000000c|12-04/
Sleep 3s
Type "c"
Wait+Screen /faster/
Sleep 4s
Screenshot docs/assets/screenshots/compare.png
Type "t"
Sleep 3s
Type "q"
