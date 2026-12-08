# Terminal interface

Start the TUI with `aoc` in a toolkit project, or run `aoc tui --demo` for
offline sample data. Press `?` for keyboard shortcuts. Outside a project the
welcome screen offers initialization: `i`, then `y` to confirm, `h` to toggle
the optional privacy Git hooks (off by default), `n` / Esc to go back, `q` to
quit.

## Navigation and screens

The Dashboard and Puzzles screens are the two main views; `Tab` / `Shift+Tab`
switches between them. A project starts on the Dashboard and demo mode on
Puzzles. Results, diagnostics, the Console, the benchmark workspace and help
open on top and close with Esc. The command palette, Settings, Support Advent
of Code and the submission dialogs are overlays. Navigating never changes a
running execution's target or the watched puzzle.

The header shows the session state from local data (missing, configured,
recognized from the local cache or unavailable) and any active watch. A status
line reports the running task and notices. Drawing the screen uses only data in
memory. Opening the TUI loads the project registry through the local runner and
makes no Advent of Code request.

### Dashboard

The dashboard shows the year selected in Puzzles, which starts at the current
edition, and `s` syncs that year. It has totals (verified stars, days run, solvers,
unlocked days), a verified star bar, the season calendar and an activity panel
with the latest or selected puzzle and its last run and test. When there is
room it also lists warnings, registered and unregistered counts, unfinished
puzzles, input cache status and up to five recent executions from this session.

Verified stars read `?` while no part is known (for example without a cached
snapshot) and `N+` when only some parts are known.

Arrows select a calendar day and Enter opens it in Puzzles. Run, create, fetch,
open, test results, benchmark and submit actions are in the footer and command
palette. `t` jumps to the latest puzzle.

### Puzzles and result cards

Left / Right changes the year and Up / Down the day. Enter opens the day's
parts, where Enter runs the selected part. A narrow terminal shows one of the
two panels at a time.

The parts panel shows one card per part: execution status
(for example Running, Ran OK, Panicked, Run failed or Cancelled), the measured
duration, the verified star (earned, not earned or unknown) and the answer as
the solver returned it. Cards sit side by side when wide, stack when there is
height, and otherwise show the selected part only. `1` / `2` copy a part's
answer and `c` copies the selected or only available one. `d` reopens the
result or diagnostics. Earlier results from this session stay visible after a
compile failure, panic or cancellation. The run result is a scrolling view of
the same answers and diagnostics. "Ran OK" and "Tests passed" describe
local execution only; stars come from Advent of Code.

## Command palette

`Ctrl+K` or `:` opens a list of the current screen's actions. Type to filter,
Up / Down or Tab / Shift+Tab to select, Enter to run, and Esc or `Ctrl+K` to
close. An unavailable action stays listed with the reason. A palette entry does
exactly what its key does. The palette does not open over help, the create
confirmation or a benchmark field being edited.

## Keyboard shortcuts

| Where | Keys | Action |
| --- | --- | --- |
| Anywhere | `q` / `Ctrl+C` | Quit (`q` is ordinary text in the palette and entry fields) |
| | `?` | Keyboard help |
| | `Ctrl+K` / `:` | Command palette |
| | `,` / `a` | Settings / Support Advent of Code |
| | `l` | Console (outside the benchmark workspace) |
| | `W` / `D` | Start or stop watch / open the watched result |
| | `x` | Cancel registry loading, a run, tests or a benchmark (not while an overlay is open) |
| Dashboard and Puzzles | `Tab` / `Shift+Tab` | Switch screen |
| | `r` | Run both parts (dashboard, day list) |
| | `n`, then `y` | Create and register a solver; any other key cancels |
| | `f` / `F` | Fetch input / force refresh it |
| | `o` | Open the puzzle in the browser |
| | `u` / `s` | Reload the project / sync verified stars |
| | `b` | Benchmark workspace |
| | `R` / `d` | Rerun the last run or test / open the result or diagnostics |
| | `S` / `H` | Submit answer / submission history |
| Dashboard | Arrows, Enter | Select a day, open it |
| | `t` | Go to the latest puzzle |
| Puzzles | Left / Right | Change year (day list) |
| | Up / Down | Select day or part |
| | Enter | Open day details / run the selected part |
| | Esc / Backspace | Back from parts to days |
| | `t` / `T` | Run native tests / show the last test result |
| | `c`, `1` / `2` | Copy an answer |
| Result or diagnostics | Up / Down, PgUp / PgDn | Scroll |
| | `R` | Rerun, retry or reload |
| | `b`, `S`, `H` | Benchmark, submit, history (run result) |
| | `c`, `1` / `2` | Copy an answer |
| | Esc / Backspace | Close |
| Console | | See [Live console](#live-console) |
| Help | Up / Down, PgUp / PgDn | Scroll |
| | Esc / Backspace / `?` | Close |
| Palette | | See [Command palette](#command-palette) |
| Settings | Up / Down, Tab / Shift+Tab | Select a setting |
| | Enter / Right / Space, Left | Next value, previous value |
| | Esc / Backspace / `,` | Close |
| Support | Up / Down, Tab / Shift+Tab | Select a link |
| | PgUp / PgDn | Scroll the text |
| | Enter | Open the link in the browser |
| | Esc / Backspace | Close |
| Submission history | `r` | Release a submission hold |
| Benchmark | `s`, `h`, `c`, `t`, ... | See the [workspace shortcuts](benchmark-history.md#workspace-keyboard-shortcuts) |

Demo mode and a running task make some actions unavailable; the palette says
which and why.

## Mouse

Mouse support is on by default and uses the left button and the wheel.

- Clicking the inactive Dashboard or Puzzles header tab switches to it.
- Clicking a calendar day, day row or part selects it. It does not run it.
- Clicking a footer hint presses its key. `y`, `S` and `H` are never clickable.
  In submission dialogs only Esc and, outside text entry, `q` are; under the
  palette only its Esc hint is.
- Clicking an available palette entry runs it, except `y`, `S` and `H`.
  Clicking a setting changes it.
- The wheel acts as Up / Down. It does nothing during the create confirmation,
  benchmark field editing or answer entry.
- The second click of a quick double-click is ignored.

While the TUI captures the mouse, the terminal's own text selection needs its
bypass modifier (often Shift, or Option in some macOS terminals; check your
terminal). Alternatively turn `mouse` off in Settings. Capture is released on
exit.

## Settings

Press `,` to change the theme, icons, reduced motion and mouse support. Changes
apply immediately and are saved for your user in
`<config dir>/aoc-toolkit/tui.toml`, not in the project:

| Platform | Config directory |
| --- | --- |
| Linux | `$XDG_CONFIG_HOME`, or `~/.config` |
| macOS | `~/Library/Application Support` |
| Windows | `%APPDATA%` (Roaming) |

```toml
theme = "auto"          # auto, terminal, mono, catppuccin
icons = "auto"          # auto, unicode, ascii
reduced_motion = false
mouse = true
```

A missing file means defaults. An unreadable or invalid file also means
defaults, with a notice; the next change replaces it. Demo mode never writes
the file.

The environment, read when the TUI starts, wins over the saved value, which
wins over automatic detection. Settings marks an overridden row with
"(environment wins)".

| Variable | Effect |
| --- | --- |
| `AOC_THEME` | `catppuccin` (dark RGB palette), `terminal` (named ANSI colors on the terminal's background) or `mono` (text emphasis only). Other values are ignored. |
| `NO_COLOR` | Non-empty selects `mono`, unless `AOC_THEME` has a supported value. |
| `AOC_ICONS` | `unicode` or `ascii`. Other values are ignored. |
| `AOC_REDUCED_MOTION` | Non-empty overrides the saved value: `0` or `false` keeps motion, anything else reduces it. |
| `COLORTERM`, `WT_SESSION` | Automatic theme: `COLORTERM=truecolor` or `24bit`, or any `WT_SESSION`, selects `catppuccin`; otherwise `terminal`. |
| `TERM` | Automatic icons: `dumb` and `linux` select ASCII, otherwise Unicode. |

Mouse support has no environment override.

The only animation is the busy spinner. Reduced motion replaces it with a
static marker. An idle TUI does not redraw on a timer.

## Submission

Live answer submission is disabled in this build. `S` on an unlocked puzzle or
a run result opens a dialog that says so and shows the official puzzle URL;
Enter opens it in your browser so you can submit there. Nothing is sent.

`H` shows the local submission history and cooldown for the account of the
configured session for the year on screen, and `r` there releases a local hold on an attempt with an
uncertain outcome after you enter the answer and type `yes`. Neither sends a
request. A confirmation is accepted only while the terminal is large enough to
show the account, puzzle and whole answer. After a failed or cancelled rerun,
`S` does not prefill the earlier answer. Neither `S` nor `H` is available in demo mode. See the
[submission guide](submission.md) for the policy and confirmation rules.

## Support Advent of Code

Press `a` for a short note about Advent of Code, made by Eric Wastl, and three
official links: <https://adventofcode.com>,
<https://adventofcode.com/support> and the selected year's
`/sponsors` page. The URLs carry no tracking parameters. A browser opens only
when you press Enter on a link or click the `Enter Open` hint, and never in
demo mode. Support goes to Advent
of Code, not to this toolkit.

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
available in demo mode or from the benchmark screen.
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
| Esc / Backspace | Return to the previous screen |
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
emoji. If symbols or borders misalign, set `AOC_ICONS=ascii` or choose ASCII
icons in Settings. In ASCII mode,
UI symbols and borders use ASCII approximations. Answers, diagnostics and
other data are shown as written. Terminal emulators with
incomplete input, cursor positioning, or alternate screen support may still
be unsuitable even with ASCII and monochrome enabled.

## Visual verification

A manual check using synthetic data. `aoc tui --demo` needs no project and no
session and is enough for layout, themes, help, palette, settings, support,
benchmark and mouse checks. It cannot run solvers or save settings.

For result cards, the spinner and saved settings, use the
[demo sandbox](../demos/README.md) on macOS or Linux. It isolates `HOME`, uses
a synthetic session and blocks the network through proxy settings:

```sh
cargo build --locked --offline
demo_dir=$(demos/setup.sh "$PWD/target/debug/aoc")
env -i PATH="$PATH" TERM="${TERM:-xterm-256color}" LANG="${LANG:-C}" \
  AOC_DEMO_DIR="$demo_dir" bash --noprofile --norc
# inside that shell
. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo"
stty -g; aoc; stty -g
# when finished
exit
rm -rf -- "$demo_dir"
```

The sample solvers are in 2024: press `Tab` for Puzzles, then Left until 2024.
Day 1 succeeds, day 2 part 2 panics, day 3 is registered but not run and day 4
has no solver. Do not press `s`, `f` or `F`.

1. Sizes: resize to about 28x10, 80x24 and 140x40, and below 28x10 for the
   resize message. Visit Dashboard, Puzzles, a result, Console, help, palette,
   Settings, Support and benchmark. Nothing should overlap, and the selection
   and exit hints should stay visible.
2. Themes: repeat a few screens with `AOC_THEME=catppuccin`, `terminal` and
   `mono`, and once with `NO_COLOR=1`.
3. ASCII: with `AOC_ICONS=ascii`, borders and symbols should be ASCII and
   aligned.
4. Reduced motion: run day 1 with and without `AOC_REDUCED_MOTION=1`; only the
   former should show a static busy marker.
5. Mouse: click tabs, a day, footer hints, a palette entry and a setting; use
   the wheel. Select text with the terminal's modifier, then turn `mouse` off
   and check normal selection.
6. Restore: quit with `q`, with `Ctrl+C` and during a run. The prompt, echo and
   cursor should return, moving the pointer should print nothing, and the two
   `stty -g` lines should match.

## Still open for issue #57

- Live submission stays disabled; see [before live submission](submission.md#before-live-submission).
- No toasts, transitions or new-star celebration; the spinner is the only motion.
- Result cards show one duration per part, with no separate parse time.
- The Benchmark header tab and Support links are not clickable, and the wheel
  only acts as Up / Down.
- The session state is a header label; there is no session screen.
- No screenshots or recordings of this interface.
- Terminal restoration has no recorded manual verification on macOS, Linux or
  Windows, and the maintainer has not yet approved the UX.
