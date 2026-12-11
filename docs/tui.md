# Terminal interface

Start the TUI with `aoc` in a toolkit project. Use `aoc tui` to request it
explicitly, or `aoc tui --demo` to explore offline sample data without a
project. Bare `aoc` opens the TUI when both stdin and stdout are terminals
and the build includes the TUI. Otherwise it prints help and exits
successfully. Explicit help and version commands print their output directly. Press `?` for keyboard shortcuts. Outside a project the
welcome screen offers initialization: `i`, then `y` to confirm, `h` to toggle
the optional privacy Git hooks (off by default), `n` / Esc to go back, `q` to
quit. The welcome flow uses the default Rust scaffold and infers the package
name. See [Rust project setup](rust-projects.md#create-a-project-and-add-a-day)
for custom initialization. Invalid existing project configuration produces an
error.

## Navigation and screens

The Dashboard and Puzzles screens are the two main views; `Tab` / `Shift+Tab`
switches between them. A project starts on the Dashboard and demo mode on
Puzzles. Results, diagnostics, the Console, the benchmark workspace and help
open on top and close with Esc. The command palette, Settings, Support Advent
of Code and the submission dialogs are overlays. Navigating never changes a
running execution's target or the watched puzzle.

The header shows the current screen and session state from local data. The
dashboard shows missing or unavailable sessions alongside its warnings.
The status line reports active tasks and notices that the screen does not
already show. Opening the TUI loads the
project registry through the local runner. Drawing a screen uses only data
in memory.

### Dashboard

The selected day appears first, with one suggested action. For example,
`n` reviews solver creation, `f` fetches missing input when a session is
configured, and `r` runs both parts when the solver and cached input are
available. A day without an available project action can still be opened
in Puzzles. The suggestion never submits an answer.

Below the day, one line summarizes verified stars, and another counts
unfinished and unregistered puzzles. Stars come from the cached Advent of Code
snapshot. A partial snapshot reads "At least N/T stars verified" and a missing
one "Stars unknown"; both name `s` to sync. Outcomes such as **Ran OK**
describe local execution. The calendar shows both kinds of progress, and recent
executions and any active watch appear when there is something to show.

Use the arrows or click a calendar tile to select a day. Enter opens it in
Puzzles. `t` jumps to the latest puzzle and `s` syncs the year on screen.
Use `PgUp` / `PgDn` to scroll warnings without moving the selection.

The footer keeps the suggested action, `? Help` and `: Actions` visible at
50 columns. Wider layouts add navigation hints. The palette and Help list
more shortcuts, and the Benchmark tab and `,` Settings control stay in
the header. Open Support Advent of Code with `a` or from the palette.

### Puzzles and result cards

Left / Right changes the year and Up / Down the day. Enter opens the day's
parts, where Enter runs the selected part. Wide terminals list the days in a
rail beside the parts; narrower ones show a horizontal day strip above them.

A title line names the day, its input cache and its solver. Each part has a
`PART 1` / `PART 2` card with the verified star (earned, no star or unknown) at
the top right, then the answer as the solver returned it, the measured duration
and, when tests ran, "Tests passed" or "Tests failed". Cards sit side by side
when wide, stack when there is height, and otherwise show the selected part
only. An answer shows at most three rows; `+N rows` marks the rest, and `d`
opens the full text. `1` / `2` copy a part's answer and `c` copies the selected
or only available one.

A successful run or rerun updates the cards in place. A panicked, failed or
cancelled one opens the result view with its diagnostics. Below the cards,
`LAST RUN` reports the latest attempt with `l` for logs. After a failure it also
offers `R` to retry and `d` for details. The row of actions runs, tests, watches, benchmarks, opens the
puzzle or submits, as available.

A failed, cancelled, panicked or compile-failed attempt leaves the last
successful answer and time for each affected part visible, marked `STALE` and
named by the run it came from ("From run #3"). A stale answer is never current:
it is not prefilled for submission and the card shows "No prefill". If only one
part fails in a both-parts run, the other part shows its fresh result. In the
result view `R` reruns, and `R` and `l` use the displayed attempt's target. The
result view lists each part's outcome and answer first, then diagnostics. "Ran
OK" and "Tests passed" describe local execution. Verified stars come from Advent
of Code. The data model records one duration per part; no separate parse or
setup timing is shown.

Registry loading and solver runs use the configured local Cargo runner on a
background worker. Cancellation stops the active Cargo process tree during
planning or execution. An input request already in flight can take until it
times out. An older runner may need an [upgrade](installation.md#upgrading-an-existing-project)
to send answers in an [execution report](structured-execution.md). Those
answers stay in the temporary report and the TUI session. The TUI saves
[progress](progress.md) through the same store as CLI runs, including an
opted-in README refresh. On Linux without a clipboard manager, paste copied
answers while the TUI remains open.

## Command palette

`Ctrl+K` or `:` opens the current screen's actions. Type to filter. Opening the
palette or changing the query selects the first available match. Available
actions are listed first, in their usual order; unavailable actions stay listed below them with their reasons and do nothing when selected. Use Up, Down, Tab or Shift+Tab to select,
Enter to run, and Esc or `Ctrl+K` to close. Each action uses its usual shortcut.
The palette stays closed over help, create confirmation, and while editing a
benchmark field.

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
| | `f` / `F` | Fetch the selected day's input / force refresh it (one day, never bulk; request limits apply) |
| | `o` | Open the puzzle in the browser |
| | `u` / `s` | Reload the project / sync verified stars |
| | `b` | Benchmark workspace |
| | `R` / `d` | Rerun the last run or test / open the result or diagnostics |
| | `S` / `H` | Submit answer / submission history |
| Dashboard | Arrows, Enter | Select a day, open it |
| | PgUp / PgDn | Scroll warnings |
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
| Submission notice or outcome | Up / Down, PgUp / PgDn | Scroll |
| Submission history | `r` | Release a submission hold |
| Benchmark | `s`, `h`, `c`, `t`, ... | See the [workspace shortcuts](benchmark-history.md#workspace-keyboard-shortcuts) |

Demo mode and a running task make some actions unavailable; the palette says
which and why.

## Benchmark results

After a benchmark, the Run tab shows the median parse and execution times and
sample count for each measured part. The comparison line summarizes execution
against the automatic per-part baseline. When no verdict is available, the
line identifies the missing baseline or shows the comparability caveat.

Press `d` or click **Details** for min, mean and max timings, exact deltas,
all comparability caveats, recording status, run settings and diagnostics.
Press `d` again to return to the overview. Open **History** (`h`), **Compare**
(`c`) or **Trend** (`t`) for saved runs, baseline selection and timing trends.
`Tab` cycles the part or trend series and `Shift+Tab` cycles it in reverse.
See [benchmark workspace shortcuts](benchmark-history.md#workspace-keyboard-shortcuts).

## Mouse

Mouse support is on by default and uses the left button and the wheel.

- The main header opens Dashboard, Puzzles or Benchmark. In Benchmark, click
  Run, History, Compare or Trend to switch tabs.
- Click a calendar day, day row, part, benchmark field, benchmark history row
  or submission history row to select it. Press Enter to open the selected
  benchmark history row in Compare.
- Click a footer hint or available palette entry to invoke its key. `y`, `S`
  and `H` are never clickable. In a submission dialog, the footer supports Esc
  and, outside text entry, `q`. Under the palette only its Esc hint is
  clickable. Clicking a setting changes it.
- Click a Support link to open it.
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
| `AOC_THEME` | `catppuccin` (the dark RGB "AoC Winter" palette), `terminal` (named ANSI colors on the terminal's background) or `mono` (text emphasis only). Other values are ignored. |
| `NO_COLOR` | Non-empty selects `mono`, unless `AOC_THEME` has a supported value. |
| `AOC_ICONS` | `unicode` or `ascii`. Other values are ignored. |
| `AOC_REDUCED_MOTION` | Non-empty overrides the saved value: `0` or `false` keeps motion, anything else reduces it. |
| `COLORTERM`, `WT_SESSION` | Automatic theme: `COLORTERM=truecolor` or `24bit`, or any `WT_SESSION`, selects `catppuccin`; otherwise `terminal`. |
| `TERM` | Automatic icons: `dumb` and `linux` select ASCII, otherwise Unicode. |

Mouse support has no environment override.

The only animation is the busy spinner. Reduced motion replaces it with a
static marker. An idle TUI does not redraw on a timer.

## Submission

Release builds from `main`, planned as 0.1.0-rc.2, can submit after you confirm;
releases up to 0.1.0-rc.1 and debug builds cannot (see
[which builds can submit](submission.md#which-builds-can-submit)). The
four-digit confirmation and review invalidation described here are absent from
0.1.0-beta.1. `S` on an unlocked puzzle or a run result opens the review. In a
build that cannot submit, it opens a dialog that says so and shows the official
puzzle URL; Enter opens it in your browser so you can submit there. Use Up / Down or
`PgUp` / `PgDn` to read wrapped text on small screens.

`H` shows the local submission history and cooldown for the account of the
configured session for the year on screen, and `r` there releases a local hold on an attempt with an
uncertain outcome after you enter the answer and the four-digit code shown in
the review. History and reconciliation make no Advent of Code requests. The terminal
must fit the account, puzzle, whole answer and code before it can accept
confirmation. Prefill requires a fresh answer with its input account from an
eligible attempt. Press `m` to replace the prefilled answer with masked manual
entry. A new run of that part, including a watch rerun, or a target selection
change discards the prefilled review. The TUI clears queued input before drawing
a review and rejects paste events reported by the terminal. With no bracketed
paste, the terminal delivers pasted text as ordinary keystrokes, including the
code if it is pasted after the review appears. For an uncertain, failed or
blocked submission, press Enter or click **Open puzzle page** to check the
original target in a browser.
History reads the shared request cooldown from disk.
`S` and `H` require project mode. See the [submission guide](submission.md) for the policy and
confirmation rules.

An offline worker test on Unix verifies that a confirmed mock response reloads
the verified star and updates the project's configured README progress block.

## Support Advent of Code

Press `a` for a short note about Advent of Code, made by Eric Wastl, and three
official links: <https://adventofcode.com>,
<https://adventofcode.com/support> and the selected year's
`/sponsors` page. The URLs carry no tracking parameters. In project mode,
press Enter on a link, click the link or click the `Enter Open` hint to open
it in a browser. Support goes to Advent of Code.

## Watch mode

Press `W` to watch a target and rerun it when project files change. The target
is the selected day and part in the puzzle picker, the run or test shown in a
result view, or the last run on the dashboard. Navigating elsewhere does not
change it. The header shows the target, its state and the last outcome; its
tone follows that outcome, so a failed or cancelled watched run is red or yellow
rather than green.

| Key | Action |
| --- | --- |
| `W` | Start watching, or stop watching |
| `D` | Open the watched result or its diagnostics |
| `x` | Cancel the running execution and keep watching |

A file change cancels a stale watched execution and starts a fresh one. It never
cancels an action you started yourself; the watched execution waits for it to
finish. Only starting a watch may download a missing input. Watch mode is not
available in demo mode or from the benchmark screen. See [watch mode](watch.md)
for ignored paths and platform limits.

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
verified star slots in part order. Wide cells add a word after the marker. The
puzzle picker lists each day's solver status and star slots.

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
| Unknown for that day or edition | · | `.` |

A successful local run marks the day as run. Only the cached Advent of Code
snapshot supplies verified stars, so a local run can have two unknown star
slots. Press `s` from the dashboard or puzzle picker in a project to request a
refresh.

## Terminal compatibility

The TUI needs interactive input and output and at least 28 columns by 10
rows. At short sizes the dashboard prioritizes the selected puzzle, verified
progress and the last run. Use the puzzle picker to see each day's markers when the grid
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
5. Click tabs, a day, benchmark rows, footer hints, a palette entry and a
   setting. Use the wheel. Select text with the terminal's modifier, then turn `mouse` off
   and check normal selection.
6. Restore: quit with `q`, with `Ctrl+C` and during a run. The prompt, echo and
   cursor should return, moving the pointer should print nothing, and the two
   `stty -g` lines should match.

The [review screenshots](assets/review/) were captured on macOS at 50x20,
100x30, 120x38 and 160x45 from the real binary in a pseudoterminal, using the demo
sandbox and synthetic data. A terminal emulation library drew them, so fonts,
colors and glyph widths can differ in your terminal.

## Known limitations

- A real submission response has been checked on macOS ARM64 at most; see [maintainer live validation](live-validation.md).
- No toasts, transitions or new-star celebration; the spinner is the only motion.
- Result cards show one duration per part, with no separate parse time.
- The session state is a header label; there is no session screen.
- No recordings of this interface.
- Terminal restoration was checked only in a macOS pseudoterminal, not in a
  terminal emulator, on Linux or on Windows. The maintainer has not yet
  approved the UX.
