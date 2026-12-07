# Terminal interface

Start the TUI with `aoc` in a toolkit project or run `aoc tui --demo` for
offline sample data. Open keyboard shortcuts with `?`. The dashboard shows
the current Advent of Code edition. In demo mode it follows the year selected
in the puzzle picker.

## Themes and icons

| Environment setting | Supported values |
| --- | --- |
| `AOC_THEME` | `catppuccin` uses a Catppuccin Mocha-inspired dark RGB palette. `terminal` uses named ANSI colors and the terminal's background. `mono` uses text emphasis without colors. |
| `AOC_ICONS` | `unicode` uses Unicode symbols and a tree emoji in the header when space allows. `ascii` uses ASCII for the rendered frame. |

A supported `AOC_THEME` value takes precedence. Otherwise a non-empty
`NO_COLOR` selects `mono`. Then `COLORTERM=truecolor`, `COLORTERM=24bit`, or
the presence of `WT_SESSION` selects `catppuccin`. Other environments select
`terminal`. A supported `AOC_ICONS` value takes precedence over the `TERM`
fallback, which selects ASCII for `dumb` and `linux` and Unicode elsewhere.
Unknown values use automatic detection. Both options are read when the TUI
starts.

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
emoji. If symbols or borders misalign, set `AOC_ICONS=ascii`. In ASCII mode
the rendered frame replaces Unicode characters with ASCII approximations.
Copying an answer still uses the original text. Terminal emulators with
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
