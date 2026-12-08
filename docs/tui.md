# Terminal interface

Start the TUI with `aoc` in a toolkit project or run `aoc tui --demo` for
offline sample data. Open keyboard shortcuts with `?`. The dashboard shows
the current Advent of Code edition. In demo mode it follows the year selected
in the puzzle picker.

## Themes and icons

| Environment setting | Supported values |
| --- | --- |
| `AOC_THEME` | `catppuccin` uses a Catppuccin Mocha-inspired dark RGB palette. `terminal` uses named ANSI colors and the terminal's background. `mono` uses text emphasis without colors. |
| `AOC_ICONS` | `unicode` uses Unicode symbols and a tree emoji in the header when space allows. `ascii` uses ASCII UI symbols and borders. |

A supported `AOC_THEME` value takes precedence. Otherwise a non-empty
`NO_COLOR` selects `mono`. Then `COLORTERM=truecolor`, `COLORTERM=24bit`, or
the presence of `WT_SESSION` selects `catppuccin`. Other environments select
`terminal`. A supported `AOC_ICONS` value takes precedence over the `TERM`
fallback, which selects ASCII for `dumb` and `linux` and Unicode elsewhere.
Unknown values use automatic detection. Both options are read when the TUI
starts.

## Watch mode

Press `W` to watch a target and rerun it when project files change. The target
is the selected day and part in the puzzle picker, the run or test shown in a
result view, or the last run on the dashboard. Navigating elsewhere does not
change it. The header shows the target, its state and the last outcome.

| Key | Action |
| --- | --- |
| `W` | Start watching, or stop watching |
| `D` | Open the watched result or its diagnostics |
| `x` | Cancel the running execution and keep watching |

A file change cancels a stale watched execution and starts a fresh one. It never
cancels an action you started yourself; the watched execution waits for it to
finish. Only starting a watch may download a missing input. Watch mode is not
available in demo mode or from the benchmark screen. The
Restart `aoc` to apply changes to settings in `aoc.toml`. Watch mode
compares files larger than 64 MiB by size and modification time.

[README](../README.md#watch-mode) lists ignored paths and platform limits.

## Live console

Press `l` on the dashboard, puzzle picker, result, or diagnostics screen to
open the Console during or after a run or test. It opens the displayed result's
attempt or an empty console naming its target if no output is retained.
From screens without a result target, it opens the latest attempt. The demo
shows the empty state. The header shows the target, attempt number, status,
elapsed time, and whether the view is following new output. Each row is
labelled `out` (stdout) or `err` (stderr).

| Key | Action |
| --- | --- |
| ↑ / ↓, PgUp / PgDn | Scroll by row or page and pause following |
| Home | Go to the earliest retained output and pause following |
| End / f | Follow the latest output |
| R | Rerun the displayed target when idle |
| x | Cancel the active execution |
| W | Watch the displayed target or stop the current watch |
| Esc | Return to the previous screen |
| ? | Show keyboard shortcuts |
| q / Ctrl+C | Quit the TUI |

Manual reruns and watched executions start fresh attempts. A cancelled watch
attempt stays visible until its replacement starts. The TUI keeps the
latest attempt for up to eight targets, identified by operation, year, day, and
part selection. Each attempt retains up to 2,000 lines and 256 KiB of text.
Long output lines are split at about 4 KiB before display wrapping. An omission
marker reports when older lines have been dropped. Console output stays in
memory for the TUI session and is never persisted by the Console.

Rust stdout is line-buffered. Output from `print!` may wait for a newline or
an explicit flush. Stdout and stderr are read separately, so their relative
order is approximate. TUI tests run with `--nocapture`, and parallel tests may
interleave their output. Live test counts come from libtest summaries. Output
that mimics a complete summary followed by a blank line and a harness header
can skew the counts, as can custom Cargo targets with `harness = false`.
CLI `aoc test` keeps its existing behavior. Benchmarks do not stream output to
the Console.

If a helper keeps stdout or stderr open after a solver or test exits, the
toolkit gives the pipes a short grace period to drain before terminating the
process group or job and closing its read ends. Descendants that leave the
Unix process group can survive this cleanup.

## Calendar legend

Each calendar cell shows the day number, one local status marker, and two
verified star slots in part order. The puzzle picker uses the same markers at
the end of each day row.

| Local status | Unicode | ASCII |
| --- | --- | --- |
| Locked | ■ | `#` |
| Open, no solver | ○ | `o` |
| Solver registered, no recorded run | ◆ | `+` |
| Recorded run succeeded | ✓ | `v` |
| A recorded part panicked | × | `x` |

| Verified star slot | Unicode | ASCII |
| --- | --- | --- |
| Earned | ★ | `*` |
| Missing in cached snapshot | ☆ | `-` |
| Unknown for that day or edition | ? | `?` |

A successful local run counts toward days run. Only the cached Advent of Code
snapshot supplies verified stars, so a local run can have two unknown star
slots. Press `s` from the dashboard or puzzle picker in a project to request a
refresh.

## Terminal compatibility

The TUI needs interactive input and output and at least 28 columns by 10
rows. At short sizes the dashboard prioritizes totals, the latest puzzle and
the last run. Use the puzzle picker to see each day's markers when the grid
cannot fit.

RGB colors require a truecolor-capable terminal. Unicode mode relies on the
terminal and font agreeing on symbol widths, including a two-column tree
emoji. If symbols or borders misalign, set `AOC_ICONS=ascii`. In ASCII mode,
UI symbols and borders use ASCII approximations. Answers, diagnostics and
other data are shown as written. Terminal emulators with
incomplete input, cursor positioning, or alternate screen support may still
be unsuitable even with ASCII and monochrome enabled.

## Remaining work for issue #57

- [ ] Apply the design system to benchmark screens and the remaining workflows.
- [ ] Give results separate part cards.
- [ ] Make the calendar interactive and add mouse support.
- [ ] Add a command palette.
- [ ] Add toasts, spinners, and motion with reduced-motion controls.
- [ ] Persist theme preferences.
- [ ] Capture real screenshots with synthetic data.
- [ ] Verify manually on Windows and Linux.
