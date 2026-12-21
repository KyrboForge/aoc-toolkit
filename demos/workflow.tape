Output docs/assets/demos/workflow.gif
Source demos/settings.tape
# Wider than the shared default so the button row does not wrap while watching.
Set Width 1100

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && clear || exec cat`
Enter
# Off camera: a detached "editor" fixes day 2 in the sandbox copy. Every run replaces
# the progress snapshot, so it waits for the manual run and then the watch run to be
# recorded (giving up after 2 minutes) before it saves the fix.
Type `(p=.aoc-toolkit/progress/rust.json; seen=0; old=$(ls -i $p); for i in {1..600}; do sleep 0.2; new=$(ls -i $p); [ "$new" = "$old" ] || { old=$new; seen=$((seen+1)); }; [ $seen -lt 2 ] || break; done; sleep 3; sed 's/panic!("demo: kite knots are not handled yet")/"knots".to_owned()/' src/2024/day2.rs >../day2.fixed && cp ../day2.fixed src/2024/day2.rs) >/dev/null 2>&1 &`
Enter
Type "clear"
Enter
Type "aoc"
Enter
# The calendar appears only once the project loaded; keys sent earlier are dropped.
Wait+Screen /unregistered/
# Puzzles screen, then 2024 day 2.
Tab
Left@20ms 20
Right@20ms 9
Up@20ms 25
Down
Sleep 800ms
Show

Sleep 1500ms
# Day 2 part 2 panics on purpose.
Type "r"
Wait+Screen /Runner diagnostics/
Sleep 3s
Escape
Sleep 1500ms
# Watch the day; the fix is saved while it watches.
Type "W"
Wait+Screen /Watching/
Wait+Screen /Ran OK/
Sleep 3500ms
# The recording build has no live submission (see record.sh): S shows the browser fallback.
# Never press Enter here: it opens the puzzle page in the real system browser.
Type "S"
Wait+Screen /Submit in your browser/
Sleep 4500ms
