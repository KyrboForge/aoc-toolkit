# TUI usability audit: before and after

KyrboForge/aoc-toolkit#89, `v0.1.0-beta.1` from the detached `origin/main` checkout. Captured on macOS with synthetic data at 50×20, 100×30, 120×38 and 200×50. [Before captures](before/)

**P** expands to `Tab ← ← ↑×8` (11 inputs), from the project Dashboard on edition 2026, Day 09, to 2024 Day 01. Counts include each arrow press and click. Waits and synthetic file edits count as zero. Each row starts at app launch.

| Flow | Baseline keys | Count | Friction | After |
| --- | --- | ---: | --- | --- |
| First launch and init | In an empty directory, `i y`. Exercised `i h h y` with optional hooks toggled back off. | 2 (4 exercised) | Full-screen welcome gives way to a modal with a path, overwrite warning and optional Git hooks. After initialization, the user finds `n` in a status notice. |  2 (unchanged). Not modified by this PR; the welcome and init screens were re-captured to confirm no regression. |
| Calendar and puzzle selection | `← Enter` opens 2026 Day 08. `P` selects the fixture in 2024. | 2 or 11 | Arrows change day or row on Dashboard, then year or day on Puzzles. The compact calendar shows 12 of 25 unlocked days and omits the arrow hints. The compact picker shows one day row. |  2 / 11 (unchanged). The Dashboard now leads with the selected day, a `r Run day NN` primary action (or `n`, `f`, `o`, `Enter` when those fit better) and the verified-star line. The contextual footer lists `Arrows Day`. |
| Create solver | `P ↓ ↓ ↓ n y` creates 2024 Day 04. | 16 | `n` is absent from the compact footer. Creation asks for confirmation, then reports completion in the status line while the page remains the puzzle workspace. |  16 (unchanged). The recommended primary action for a day without a solver is `n Create day NN`, so `n` is visible on the Dashboard and the footer. |
| Run and test | `P r` runs both Day 01 parts and opens Result. `Esc t` opens native test results. | 12 / 14 | Running replaces the workspace with a result screen. `Esc` is required before `t`. At 50×20, the workspace shows only the first answer card and labels the action `r Run`. |  12 / 14 (unchanged keys). Result and workspace share an answer-first card with the exact puzzle and part in the title and a single status chip. |
| Read and copy answer | `P r` shows both answers. `1` / `2` copies the corresponding part (code-read). | 12 / 13 | Result puts status and time above each answer. Copy hints share a wrapped footer with navigation and other actions. The system clipboard was untouched. |  12 / 13 (unchanged). The answer is the first line under each part header. The footer reads `c Copy part N` for the focused part. |
| Panic and stale result | `P ↓ r Esc R` on Day 02 with a successful part 2 seeded, then its panic restored before `R`. `Esc Enter ↓` focuses stale part 2 in the workspace. | 15 / 18 | A green `READY` badge sits beside `Failed`. The compact result shows the `Runner diagnostics` heading with the message below the fold. The compact workspace initially shows the fresh part 1 card while the latest attempt reports a panic. |  15 / 18 (unchanged). The chip is red `Run failed`, never `READY`. Stale answers carry "Stale result from earlier success" and are never offered to submission. |
| Failing test, compile error and recovery | Continue the previous flow with `Esc t`, then after a bad edit `Esc r`, then after repairing it `R`. | 20 / 22 / 23 | Test details and compiler diagnostics require scrolling at 50×20. Compile failure retains both earlier answers as stale. Retry is labelled `R Rerun` in Result and `R Retry` on the attempt card. |  20 / 22 / 23 (unchanged). Diagnostics show in the compact result at 50×20 and `d Details` opens the rest. |
| Rerun and cancel | `P r R l x` with a slow fixture edit before `R`. | 15 | The cancel hint appears during work. The result and Console have separate navigation, and the Console is needed to see the cancellation attached to an attempt. |  15 (unchanged). Cancelled runs use a yellow chip, the same single status line as other outcomes. |
| Watch and live console | `P r Esc W l`. Edit the fixture, then `Esc D` for the watched result and `W` to stop. | 15 / 17 / 18 | Logs live on a separate screen. At 100×30 the Console header identifies the attempt and status. `W Stop` in the footer indicates the watch is still attached. |  15 / 17 / 18 (unchanged). The attempt strip shows the watch state, and the Console header names attempt and status. |
| Benchmark, history and compare | `P b s` runs the benchmark. `h ↓ Enter` opens Compare for the newest fixed fixture. | 13 / 16 | The live macOS run has no comparable baseline among the fixed Linux fixtures. History requires choosing a fixture row. At 200×50, the results page devotes two large panels to one trend sample and a pair of caveats. |  13 / 16 (unchanged). The overview shows median Parse and Execution times, samples and a no-verdict line. Detailed timing, caveats and baselines sit one deliberate key (`d`) away. |
| Command palette and mouse | `P r Esc :` opens the palette. Separately, `P Tab`, click **Puzzles**, `Ctrl+K`, type `test`. | 14 / 18 | The palette covers the workspace and leads with unavailable actions. At 50×20 only the first portion of the unfiltered action list fits. |  14 / 18 (unchanged). Same actions and order. Unavailable entries still lead the list and explain why, so at 50×20 the first screen is still mostly unavailable items (not changed; see limitations). |
| Auth and privacy | Session label in the header. CLI auth uses `aoc auth login`, `status`, or `logout`. Privacy uses `aoc privacy audit`, `install-hooks` or `gitignore`. `i h` shows the opt-in at project creation. | 0 TUI auth actions / 2 for hook toggle | No session workflow in the TUI. The compact header omits the recognized-session status. CLI actions and hook installation were code-read. The hook toggle was exercised. |  Unchanged. Still no TUI auth screens, which is out of scope. Session state stays in the header. |
| Official puzzle page and submission fallback | `P o` opens the official puzzle (code-read). `P r S` displays the live-submission-disabled dialog. `Enter` would open its URL (code-read). | 12 / 13 / 14 | `S Submit` leads to a browser handoff. The URL and notice share a scrollable dialog at small sizes. Browser launch and live submission were skipped. |  12 / 13 / 14 (unchanged). Live submission remains disabled and every submission still needs explicit confirmation. |

## Verified baseline findings

- **Green READY after failure:** `view.rs:225` renders the idle badge with `success_fill`, so `READY` stays green beside `Failed 2024 / Day 02` (`compile-error-*`, `panic-diagnostics-*`).
- **Repeated run status:** the workspace shows `Ran OK` in the Part 1 card, the Part 2 card and the Latest run attempt card, plus `Finished 2024 / Day 01` in the status line (`workspace-100x30`).
- **Footer wall:** result and console footers carry 9–11 shortcuts on two or three wrapped lines (`results-100x30`, `watch-console-output-100x30`).
- Not verified: Windows and Linux rendering, real clipboard, real browser launch, live submission, real AoC session.

## Captures

Each name is followed by `-50x20`, `-100x30`, `-120x38` and `-200x50` in [`before/`](before/). Regenerate with `python3 demos/capture.py --binary PATH --all --out-dir DIR` (see `demos/README.md`).

| Scenario | PNG names |
| --- | --- |
| `dashboard`, `demo-dashboard` | `dashboard`, `demo-dashboard` |
| `workspace` | `workspace`, `results`, `tests` |
| `stale-and-error` | `panic-diagnostics`, `stale-and-error`, `failing-test`, `compile-error`, `recovered` |
| `watch-live-console` | `watch-live-console`, `watch-console-output` |
| `benchmark` | `benchmark`, `benchmark-history`, `benchmark-compare` |
| `palette`, `mouse` | `palette`, `mouse` |
| `welcome` | `welcome`, `init-confirmation`, `initialized` |
| `create-solver`, `cancel`, `calendar`, `submission` | the same names |

Compact (50×20) workspace, palette and dashboard views are the `-50x20` files of `workspace`, `palette` and `dashboard`. Not captured: authentication and privacy (no TUI screens), copy keys, browser launch.

## Usability walkthrough (after)

Captured at 50×20, 100×30, 120×38 and 200×50 with the real binary in a synthetic sandbox ([after/](after/)).

1. **Dashboard** (`dashboard-*`). The selected day, its state and one primary action (`r Run day 01`) come first. Verified stars, local-only progress counts (`2 unfinished · 22 unregistered`), the `Partial snapshot` marker, the calendar, recent executions and `a Support AoC` follow. The footer lists only what applies: `r`, `?`, `:`, arrows, `Enter`, `Tab`, `q`.
2. **Workspace** (`workspace-*`). Two part cards show exact puzzle and part, status, the answer, timing and `1 Copy` / `d Details`. Primary actions `r Run both`, `t Tests`, `W Watch`, `b Bench`, `o Puzzle` sit above. One compact strip shows the latest attempt.
3. **Result** (`results-*`). The answer is the first line under each part. The status chip is green only after success.
4. **Failure and recovery** (`compile-error-*`, `panic-diagnostics-*`, `stale-and-error-*`, `recovered-*`). The chip is red `Run failed`. Earlier answers read `Stale result from earlier success` and are never prefilled into submission. Runner diagnostics follow the answers, with `d Details` for the rest.
5. **Watch and console** (`watch-*`). The console header names the attempt, status, elapsed time and follow state.
6. **Benchmark** (`benchmark-*`). Median Parse and Execution per part, sample count and a plain no-verdict line. History, Compare and Trend stay in tabs, and `d` opens details.
7. **Palette and compact** (`palette-*`, `*-50x20`). All actions remain reachable through `:` / `Ctrl+K`, `?` help and `Settings`. At 50×20 the answer, status chip and the first diagnostic line remain visible.

## Acceptance matrix

| Requirement | Evidence |
| --- | --- |
| Dashboard: next puzzle, verified stars, primary action, recent executions, warnings; calendar and counts kept | `dashboard-*`; `src/cli/commands/tui/tests/dashboard.rs` |
| Answer-first workspace; exact puzzle and part; stale never current or prefilled; long and multiline answers preserved | `workspace-*`, `compile-error-*`; `tests/workspace.rs` (10 tests) |
| Contextual footer, all shortcuts documented and preserved, mouse and focus consistent | `docs/tui.md`; `tests/shell.rs`, `tests/mouse.rs`, no existing assertion weakened |
| Benchmark overview simplified; medians, history, baselines, comparisons, caveats and no-verdict preserved | `benchmark-*`; `benchmark/tests.rs` |
| Visual quality: AoC Winter components, ASCII theme, no idle redraw, reduced motion | ASCII theme tested in `tests/workspace.rs`; mono and terminal themes not separately tested |
| Responsive validation of the real binary | 96 PNGs in `after/` (24 views × 4 sizes) |
| Before and after screenshots, synthetic only, outside the crate | `before/`, `after/`; `Cargo.toml` excludes `/docs/assets` and `/demos` |
| Live submission disabled; no HTTP, transport, release or license changes | No files under `src/client`, `.github` or license packaging touched (`git diff --stat origin/main...HEAD`) |
| Validation | See the PR description for commands that ran |

## Limitations

- Interaction counts are keystroke counts for the same flows and are unchanged: no shortcut was moved or removed. The gains are legibility and discoverability, not fewer keys.
- Not verified: Windows and Linux rendering, a real terminal emulator beyond the PTY and pyte renderer, the system clipboard, browser launch, live submission, a real AoC session.
- Not done: separate parse timing in the workspace (not in the data model), a mono / `NO_COLOR` theme test, a palette that sorts unavailable actions last.
