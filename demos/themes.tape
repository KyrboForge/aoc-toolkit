Output docs/assets/demos/themes.gif
Source demos/settings.tape

Hide
Type `. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && clear || exec cat`
Enter
Sleep 500ms
Show

# Themes are chosen at launch with AOC_THEME, so the TUI restarts for each.
Hide
Type "AOC_THEME=catppuccin aoc tui"
Enter
# The calendar appears only once the project loaded; keys sent earlier are dropped.
Wait+Screen /unregistered/
Sleep 700ms
Tab
Left@20ms 20
Right@20ms 9
Up@20ms 25
Sleep 1s
Show
Sleep 2500ms
Screenshot docs/assets/screenshots/theme-catppuccin.png
Hide
Type "q"
Sleep 500ms
Hide
Type "AOC_THEME=terminal aoc tui"
Enter
# The calendar appears only once the project loaded; keys sent earlier are dropped.
Wait+Screen /unregistered/
Sleep 700ms
Tab
Left@20ms 20
Right@20ms 9
Up@20ms 25
Sleep 1s
Show
Sleep 2500ms
Screenshot docs/assets/screenshots/theme-terminal.png
Hide
Type "q"
Sleep 500ms
Hide
Type "AOC_THEME=mono aoc tui"
Enter
# The calendar appears only once the project loaded; keys sent earlier are dropped.
Wait+Screen /unregistered/
Sleep 700ms
Tab
Left@20ms 20
Right@20ms 9
Up@20ms 25
Sleep 1s
Show
Sleep 2500ms
Screenshot docs/assets/screenshots/theme-mono.png
Hide
Type "q"
Sleep 500ms
Show
