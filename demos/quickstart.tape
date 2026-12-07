Output docs/assets/demos/quickstart.gif
Source demos/settings.tape

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/." && clear || exec cat`
Enter
Sleep 500ms
Show

Type "mkdir quickstart && cd quickstart"
Enter
Type "aoc init --name quickstart"
Enter
Wait+Screen /Initialized project/
Sleep 2s
# Off camera: pin dependency versions so cargo resolves offline.
Hide
Type `cp "$AOC_DEMO_DIR/toolkit/Cargo.lock" . && clear`
Enter
Show
Type "aoc new --year 2024 --day 1"
Enter
Wait+Screen /Created solver/
Sleep 2s
# Off camera: the human writes the solution (here, the invented demo solver).
Hide
Type `cp "$AOC_DEMO_DIR/aoc-demo/src/2024/day1.rs" src/2024/day1.rs && clear`
Enter
Show
Type "aoc run --year 2024 --day 1"
Enter
Wait+Screen /violet/
Sleep 4s
Screenshot docs/assets/screenshots/quickstart.png
