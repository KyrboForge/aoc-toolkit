Output docs/assets/demos/submit.gif
Source demos/settings.tape

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && clear || exec cat`
Enter
Sleep 500ms
Type "aoc"
Enter
# The calendar appears only once the project loaded; keys sent earlier are dropped.
Wait+Screen /unregistered/
# Puzzles screen, then 2024 day 1 (the lists clamp, so this works in any year).
Tab
Left@20ms 20
Right@20ms 9
Up@20ms 25
Show

Sleep 1s
Enter
Sleep 800ms
Type "r"
Wait+Screen /Ran OK/
Sleep 2s
# The recording build has no live submission (see record.sh): S shows the browser fallback.
# Never press Enter here: it opens the puzzle page in the real system browser.
Type "S"
Wait+Screen /Submit in your browser/
Sleep 4s
Screenshot docs/assets/screenshots/submit.png
