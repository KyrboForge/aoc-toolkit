# Benchmark History, Comparison, and TUI Workspace

AOC Toolkit records local benchmark summaries under `.aoc-toolkit/benchmarks/` and provides offline history inspection, run-to-run comparison, and an interactive TUI benchmark workspace.

All `aoc bench history` and `aoc bench compare` operations run **completely offline** without network requests, session resolution, or solver execution.

## CLI syntax and examples

Measurement flags on `aoc bench` conflict with the `history` and `compare` subcommands (`args_conflicts_with_subcommands`); run either a benchmark measurement or a subcommand.

### Recording or suppressing history (`aoc bench`)

```sh
aoc bench                                   # Measure and save to local history, then compare
aoc bench --year 2024 --day 7               # Measure both parts of 2024 Day 07 and save
aoc bench -y 2024 -d 7 -p 2 --no-history    # Measure without saving or post-run comparison
```

By default, `aoc bench` saves a validated summary record after measurement completes and prints a concise comparison against the most recent earlier comparable run (if one exists). Pass `--no-history` to skip both saving and the post-run comparison.

### Listing saved runs (`aoc bench history`)

```sh
aoc bench history                           # Latest 20 saved runs for the project language
aoc bench history -y 2024 -d 7              # Runs containing 2024 Day 07
aoc bench history -y 2024 -d 7 -p 2         # Runs containing 2024 Day 07 Part 2
aoc bench history --limit 5                 # Show at most 5 runs (1 to 1000, default 20)
aoc bench history --language rust           # Inspect a specific language store
```

Options:

| Flag | Values / Default | Description |
| --- | --- | --- |
| `-y`, `--year <YEAR>` | `2015`–`9999` | Filter runs that include puzzles from this Advent of Code year |
| `-d`, `--day <DAY>` | `1`–`25` | Filter runs that include this puzzle day |
| `-p`, `--part <PART>` | `1` or `2` | Filter runs that include this puzzle part |
| `--limit <LIMIT>` | `1`–`1000` (default `20`) | Maximum number of runs to display |
| `--language <LANGUAGE>` | `[a-z0-9_-]{1,32}` | Override the project language store to inspect |

Runs are listed newest-first (`recorded_at` descending, then `run_id` descending). When part/day/year filters are active, only matching parts are rendered under each matching run.

### Comparing runs (`aoc bench compare`)

```sh
aoc bench compare                           # Newest matching run vs previous comparable run
aoc bench compare -y 2024 -d 7 -p 1         # Scope comparison to 2024 Day 07 Part 1
aoc bench compare --target 20261202T103000000Z-d12a0006
aoc bench compare --baseline 20261201T120000000Z-d12a0001 --target 20261202T103000000Z-d12a0006
aoc bench compare --baseline <ID> --target <ID> --allow-incomparable
aoc bench compare --language rust
```

Options:

| Flag | Values / Default | Description |
| --- | --- | --- |
| `-y`, `--year <YEAR>` | `2015`–`9999` | Scope comparison to puzzles from this year |
| `-d`, `--day <DAY>` | `1`–`25` | Scope comparison to this puzzle day |
| `-p`, `--part <PART>` | `1` or `2` | Scope comparison to this puzzle part |
| `--baseline <ID>` | `RunId` (optional) | Baseline run ID (defaults to the most recent earlier comparable run) |
| `--target <ID>` | `RunId` (optional) | Target run ID (defaults to the newest matching run) |
| `--allow-incomparable` | flag | Allow comparing runs across incompatible profiles, OSes, architectures, or methodologies |
| `--language <LANGUAGE>` | `[a-z0-9_-]{1,32}` | Override the project language store to compare |

Rules:

- Passing identical `--baseline` and `--target` IDs is rejected before project discovery.
- Omitting `--target` selects the newest run matching the filters; omitting `--baseline` selects the most recent earlier comparable run that shares at least one measured matching phase with the target.
- Without `--allow-incomparable`, incomparable pairs exit with an error and suggest re-running with `--allow-incomparable` (unless the pair has no matching puzzle parts).

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success: `aoc bench` measured all selected parts and saved history (or `--no-history` was used), or `history` / `compare` completed cleanly. |
| `1` | Measurement failure (one or more benchmark days/parts failed; valid mixed/failure records are still persisted unless `--no-history`), or a CLI/store/comparison error (missing runs, no baseline, incomparable runs without `--allow-incomparable`, I/O or validation error). |
| `2` | Argument parsing failure from Clap (unknown flags, conflicting arguments such as `--all --day 1` or `--iterations 5 history`, out-of-range `--limit`, or malformed `--baseline`/`--target` run ID). |
| `3` | `aoc bench` measured all selected parts successfully, **but saving local history failed** (or the execution summary failed record validation). Measured results are still printed to `stdout`, and an explicit warning is written to `stderr`. |
| `130` | `aoc bench` was cancelled via `Ctrl+C` (`128 + 2`, used uniformly across platforms). Runner processes are stopped, temp report files are removed, and no history record is written. |

Note: when a measurement fails *and* history saving fails, `aoc bench` exits with `1` and still prints the history-save warning to `stderr`.

## TUI benchmark workspace and demo mode

In `aoc` / `aoc tui`, press `b` from the Dashboard, Day list, Part list (pre-selects Part 1 or Part 2), or Run Result screen to open the **Benchmark Workspace** for the selected puzzle.

The workspace has four tabs:

1. **Run (`b`)**: configure part (`Both parts`, `Part 1`, `Part 2`), `Iterations` (`1..=100000`, default `100`), and `Warmup` (`0..=10000`, default `10`), launch benchmarks, inspect per-phase medians and detailed statistics (`min`/`mean`/`max`), recording status, and an inline comparison against the previous comparable run.
2. **History (`h`)**: browse saved runs for the selected puzzle (newest-first), filter by part, inspect selected-run details, pin a baseline (`[BASE]`), or open a comparison.
3. **Compare (`c`)**: inspect side-by-side phase deltas, comparability status, caveats, and details; cycle candidate baselines or confirm cross-environment raw comparisons.
4. **Trend (`t`)**: view an ASCII/Braille chart (or compact sparkline on smaller viewports) of comparable median timings oldest-to-newest for a selected `(part, phase)` series, anchored to the newest valid measurement (requires at least 2 comparable points).

### Workspace keyboard shortcuts

Global workspace shortcuts (when not editing a field, viewing warnings, or running):

| Key | Action |
| --- | --- |
| `b` / `h` / `c` / `t` | Switch to Run / History / Compare / Trend tab |
| `r` | Rerun the previous benchmark configuration (when not busy and puzzle is runnable) |
| `u` | Reload benchmark history from disk (disabled in `--demo` mode or when busy) |
| `w` | Open the skipped-record warnings modal (when warnings exist) |
| `?` | Open the keyboard shortcuts help screen |
| `q` / `Ctrl+C` | Quit the TUI |

While a benchmark is running:

| Key | Action |
| --- | --- |
| `Esc` / `c` / `x` | Cancel the running benchmark |

Tab-specific shortcuts:

| Tab / Mode | Keys | Action |
| --- | --- | --- |
| **Run** | `↑` / `↓` | Move focus across Part, Iterations, Warmup, and Result (scrolls Result when focused) |
| | `←` / `→` / `Space` (on Part), `Tab` / `p` | Cycle part selection (`Both parts`, `Part 1`, `Part 2`) |
| | `e` | Enter edit mode on Iterations/Warmup (`Enter`/`Esc` finishes; digits/`Backspace`/`Delete` also edit when focused) |
| | `s` / `Enter` | Start benchmark with current configuration |
| | `d` | Toggle detailed statistics (`n`, `min`, `mean`, `max`), caveats, and sanitized diagnostics |
| | `PageUp` / `PageDown` | Scroll result |
| | `Esc` (or `Backspace` on Part/Result) | Close benchmark workspace |
| **History** | `↑` / `↓` / `PageUp` / `PageDown` | Select run |
| | `Tab` / `←` / `→` | Cycle part filter (`All parts`, `Part 1`, `Part 2`) |
| | `Space` | Pin or unpin the selected run as `[BASE]` |
| | `Enter` | Open Compare tab for the selected run (or start a benchmark if puzzle has no history) |
| | `s` | Switch to Run tab and start a benchmark |
| | `Esc` / `Backspace` | Return to Run tab |
| **Compare** | `←` / `[` and `→` / `]` | Cycle baseline run among recorded runs for this puzzle |
| | `Tab` | Cycle part filter (`All parts`, `Part 1`, `Part 2`) |
| | `y` | Confirm cross-environment raw delta comparison (omits directional verdicts) |
| | `d` | Toggle comparison details (iterations, warmup, runtime, hardware) |
| | `↑` / `↓` / `PageUp` / `PageDown` | Scroll comparison |
| | `s` | Switch to Run tab and start a benchmark |
| | `Esc` / `Backspace` | Return to Run tab |
| **Trend** | `Tab` | Cycle `(part, phase)` series (`P1 execute` → `P1 parse` → `P2 execute` → `P2 parse`) |
| | `p` | Toggle Part 1 / Part 2 |
| | `←` / `→` | Toggle `execute` / `parse` phase |
| | `↑` / `↓` / `PageUp` / `PageDown` | Scroll trend points list |
| | `s` | Switch to Run tab and start a benchmark |
| | `Esc` / `Backspace` | Return to Run tab |
| **Warnings modal** | `↑` / `↓` / `PageUp` / `PageDown` | Scroll warnings |
| | `Esc` / `Backspace` / `w` | Close warnings modal |

### `aoc tui --demo` behavior

`aoc tui --demo` runs completely offline without a project. It loads deterministic, in-memory synthetic history covering successes, improvements, slowdowns, partial failures, cross-environment runs, mixed `release`/`dev` profiles, constant timings, single-point and failed-only trends, and empty-history puzzles. Starting a benchmark in demo mode synthesizes deterministic in-memory timings and compares against the in-memory demo history without spawning any solver process, shows `Recording: Not recorded (demo mode)`, never modifies `.aoc-toolkit/` on disk, and disables `u` reload.

## Recording rules and suppression

What **is** persisted:

- **Success** (`status = "success"`): all planned parts completed.
- **Partial / mixed** (`status = "partial"`): some parts completed and other parts failed (or had day-level `input_failed`).
- **Typed failure** (`status = "failed"`): all planned parts failed with typed failure metadata (`input_unavailable`, `panic`, `answer_mismatch`, `internal`). For a failed part, if failure occurred at `input`, `construction`, or `parse`, `parse` stores `failed` and `execute` stores `missing`; if failure occurred at `execute`, `teardown`, or `verification`, `parse` stores `missing` and `execute` stores `failed` (because the runner discards partial samples of failed parts).

What is **not** persisted:

- Cancelled benchmarks (`Ctrl+C` in CLI or `Esc`/`c`/`x` in TUI).
- Incomplete, missing, oversized, or malformed runner reports, exit-status inconsistencies, or process errors.
- Older runners that do not support `aoc bench` (`RunnerLacksBenchmarkSupport`).
- Runs invoked with `aoc bench --no-history`.
- Executions whose summary fails record invariant validation (`NotRecordedReason::InvalidExecution`).
- Synthetic runs in `aoc tui --demo`.

## Storage layout, schema, limits, and invalid records

- **Layout**: `<project_root>/.aoc-toolkit/benchmarks/<language>/runs/<run-id>.json`.
- **Language ID**: validated against `^[a-z0-9_-]{1,32}$`.
- **Run ID format**: `YYYYMMDDTHHMMSSmmmZ-<8 lowercase hex>` (28 characters: UTC calendar-validated timestamp plus an 8-hex-digit per-process randomized sequence suffix).
- **Atomic no-clobber writes**: records are written to a `NamedTempFile` in the destination `runs/` directory, flushed and `sync_all()`ed, persisted via `persist_noclobber` (failing with `AlreadyExists` rather than overwriting), followed by a best-effort directory `sync_all()`. Failed saves leave no partial temp files or overwritten records.
- **Symlink rejection**: `symlink_metadata` checks reject symbolic links at `.aoc-toolkit`, `benchmarks`, `<language>`, `runs`, and target `.json` files.
- **Schema versioning & validation**:
  - Current record schema: `schema_version = 1`; current measurement methodology: `methodology_version = 1`.
  - Decoding uses strict `deny_unknown_fields`: an unsupported `schema_version` fails with `UnsupportedSchema`, and unknown fields or violated invariants (`RunId`, UTC RFC 3339 timestamp, `min <= median <= max`, `min <= mean <= max`, `samples == iterations`, `max_ns <= 2^53 - 1`, `1 <= iterations <= 100000`, `0 <= warmup <= 10000`, `1 <= parts.len() <= 2048`, unique `(year, day, part)` entries, valid failure combinations, bounded text without control characters or absolute paths) are rejected.
- **Size & scan limits**:
  - `MAX_RECORD_BYTES = 262_144` (256 KiB). Records are pretty-printed when they fit within 256 KiB and compact-serialized otherwise; records exceeding 256 KiB are rejected. Reads are bounded with `Read::take(MAX_RECORD_BYTES + 1)`.
  - `MAX_PARTS_PER_RECORD = 2048`.
  - `MAX_RECORDS_SCANNED = 10_000` `.json` files per listing (sorted descending by filename so newest `<run-id>.json` files are scanned first; up to `100_000` directory entries read). Exceeding the scan limit emits a warning.
- **Invalid-record handling**:
  - Hidden dot-files (such as `.tmp*`) and non-`.json` entries in `runs/` are ignored.
  - Corrupt JSON, unsupported schema versions, oversized files, symlinks, non-regular files, language/filename mismatches, and invariant violations are **skipped with warnings** and **never deleted or overwritten**.

## Stored metadata and privacy guarantees

Each schema-v1 record stores:

- **Identity & versioning**: `schema_version`, `run_id`, `recorded_at` (UTC RFC 3339), `toolkit_version`, `methodology_version`.
- **Project scope**: `project.id` (sanitized final directory name of `project_root` up to 64 ASCII alphanumeric/`_`/`-` characters, defaulting to `"project"` — never parent paths) and `project.name` (`Metadata<String>`, currently `unavailable: not_available`).
- **Toolchain & environment** (collected outside measured timing windows):
  - `language`, `profile` (from `runner.profile`, e.g. `"release"` or `"dev"`).
  - `runtime`: `Metadata<String>` from the language adapter's `runtime_version` hook (for Rust, `rustc --version` with a 5-second timeout, bounded output, and path/control-char rejection).
  - `environment`: `{ os, arch, hardware }` (`std::env::consts::{OS, ARCH}` and `available_parallelism` formatted as `"<N> logical cpus"`).
- **Selection & VCS**:
  - `selection`: `{ year, day, part, all, iterations, warmup }`.
  - `vcs`: `Metadata<{ revision, dirty }>` from `git -C <project_root> rev-parse --short=12 HEAD` and `git -C <project_root> status --porcelain` (with `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE` removed and a 5-second timeout; never remote URLs).
  - `input_identity`: `Metadata<String>` (currently `unavailable: not_collected`).
- **Outcomes**:
  - `parts`: per `(year, day, part)` `parse` and `execute` phase outcomes — `measured` (`samples`, `min_ns`, `median_ns`, `mean_ns`, `max_ns`), `failed` (typed `stage`, `kind`, `phase`, `iteration`, `completed_iterations`, and optional sanitized message), or `missing`.
  - `summary`: `{ parts_total, parts_ok, parts_failed, status }`.

**Privacy guarantees**: history records and store errors **never** persist or expose puzzle answers, puzzle inputs, raw per-iteration sample arrays, session tokens, `stdout`/`stderr` output, panic payloads, environment dumps, usernames, hostnames, git remote URLs, or absolute filesystem paths.

## Comparability, deltas, noise band, and partial failures

### Comparability levels

- **Comparable**: same project scope, language, build profile, OS, CPU architecture, methodology version, at least one matching `(year, day, part)`, **and** matching clean VCS revision, runtime version, hardware metadata, iteration/warmup counts, and available matching `input_identity`.
- **Comparable with caveats** (`WithCaveats`): structural axes match and matching parts exist, so verdicts are computed, with explicit caveats attached for `DifferentSolverRevision`, `DirtyWorkingTree`, `MissingMetadata` (`vcs`, `runtime`, or `hardware`), `DifferentRuntimeVersion`, `DifferentHardware`, `DifferentIterations`, `DifferentWarmup`, `UnknownInputIdentity` (expected while `input_identity` is `not_collected`), or `DifferentInputIdentity`.
- **Not comparable** (`NotValid`): structural mismatch on `DifferentProject`, `DifferentLanguage`, `DifferentProfile`, `DifferentOs`, `DifferentArch`, `DifferentMethodology`, or `NoMatchingParts`.

### Percentage interpretation and noise band

- **Delta**: `delta_ns = target_median_ns - baseline_median_ns` (`i128`, signed nanoseconds). Negative means faster; positive means slower.
- **Percentage**: `(T - B) / B * 100`, computed deterministically in integer basis points (`0.01%` increments, rounded half away from zero) when `baseline_median_ns > 0`.
- **Zero baseline (`B == 0`)**: percentage is omitted (`n/a`). If `target_median_ns == 0`, the verdict is `similar`; if `target_median_ns > 0`, the verdict is `slower`.
- **Noise band (`NOISE_PERCENT = 5`)**: differences with `delta_ns == 0` or `|percent| < 5.00%` are classified as `similar` (`within noise ±5%`). Differences at or above `±5.00%` are classified as `faster` or `slower`.
- **No statistical significance claims**: medians and the `±5%` band are deterministic summary heuristics only—they do not compute variance, confidence intervals, p-values, or statistical significance.

### Cross-environment comparisons and partial failures

- **Cross-environment behavior**: by default, incompatible runs are rejected (`aoc bench compare` errors; automatic baseline selection skips them; the TUI prompts `[y]` to confirm). With `--allow-incomparable` (CLI) or `y` (TUI), raw deltas and percentages are shown alongside a prominent cross-environment warning (`cross_environment_caveat = true`), and directional verdicts (`faster`/`slower`/`similar`) are **omitted** (`-` / `— no verdict`). Comparisons with `NoMatchingParts` remain invalid.
- **Partial failures & unmatched parts**: `parse` and `execute` are compared independently per matching `(year, day, part)`. If either side failed or is missing for one phase, only that phase is marked `Excluded` (with a typed reason such as `target failed` or `baseline phase missing`) while the other measured phase still compares normally. Parts present in only one run are listed separately under `Unmatched parts`.

## Ignoring and removing local history

- **Git ignore**: new projects created with `aoc init` already ignore `/.aoc-toolkit/` in `.gitignore`. The toolkit **never silently modifies** `.gitignore` in existing repositories; add `/.aoc-toolkit/` to `.gitignore` manually if you do not want local progress or benchmark history tracked.
- **Removing history**: history files are self-contained JSON files. Delete `.aoc-toolkit/benchmarks/<language>/runs/` (or individual `<run-id>.json` files inside it, or `.aoc-toolkit/benchmarks/` for all languages) to clear saved runs.
