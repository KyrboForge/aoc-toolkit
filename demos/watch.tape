Output docs/assets/demos/watch.gif
Source demos/settings.tape

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && clear || exec cat`
Enter
# Off camera: one detached "editor" saves the fixed day 2 solver a few seconds
# after launch (the invented panic is replaced), then restores the
# original so the sandbox ends as it began. Only demo fixture text is involved.
Type `cp src/2024/day2.rs ../day2.orig && (sleep 8 && sed 's/panic!("demo: kite knots are not handled yet")/"knots".to_owned()/' ../day2.orig >src/2024/day2.rs && sleep 20 && cp ../day2.orig src/2024/day2.rs) >/dev/null 2>&1 &`
Enter
Type "clear"
Enter
Type "aoc"
Enter
# The calendar appears only once the project loaded; keys sent earlier are dropped.
Wait+Screen /unregistered/
Tab
Left@20ms 20
Right@20ms 9
Up@20ms 25
Down
Sleep 500ms
Show

# Day 2 part 2 panics on purpose; watch it, then "save" the fix.
Type "W"
Wait+Screen /Failed|panic/
Sleep 3s
Wait+Screen /Ran OK|Finished/
Sleep 4s
