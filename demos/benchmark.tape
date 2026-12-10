Output docs/assets/demos/benchmark.gif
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

# Benchmark workspace: review the options, then run.
Type "b"
Wait+Screen /Iterations/
Sleep 1500ms
# Do not record this run: the history stays the three fixed fixture records.
Down@300ms 3
Space
Sleep 1500ms
Type "s"
Wait+Screen /Benchmark finished|Summary: [0-9]+\/[0-9]+ completed/
Sleep 2500ms
# History: three fixed records, then a comparison of the selected pair.
Type "h"
Wait+Screen /0000000c|12-04/
Sleep 2s
Enter
Wait+Screen /faster|slower|verdict/
Sleep 5s
