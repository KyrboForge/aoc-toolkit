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
| `--limit <LIMIT>` | `1`–`1000` (default `20`) | Maximum number of runs to display; when older matching runs exist the output ends with an explicit truncation line |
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
| `--baseline <ID>` | `RunId` (optional) | Baseline run ID (defaults to a per-part automatic baseline, see below) |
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

1. **Run (`b`)**: configure part (`Both parts`, `Part 1`, `Part 2`), `Iterations` (`1..=100000`, default `100`), `Warmup` (`0..=10000`, default `10`), and `Record` (`Yes` by default), launch benchmarks, inspect per-phase medians and detailed statistics (`min`/`mean`/`max`), recording status, and an inline comparison against the previous comparable run.
2. **History (`h`)**: browse saved runs for the selected puzzle (newest-first), filter by part, inspect selected-run details, pin a baseline (`[BASE]`), or open a comparison.
3. **Compare (`c`)**: inspect side-by-side phase deltas, comparability status, caveats, and details; cycle candidate baselines or confirm cross-environment raw comparisons.
4. **Trend (`t`)**: view an ASCII/Braille chart (or compact sparkline on smaller viewports) of comparable median timings oldest-to-newest for a selected `(part, phase)` series, anchored to the newest valid measurement (requires at least 2 comparable points).

History is not read at TUI startup. The first page (the newest records) loads when the History, Compare or Trend tab is first opened; `m` appends older pages. A finished recording is added to the loaded window in memory without re-reading the directory. Compare and Trend cover only the loaded window and say so (`N most recent loaded · m load more`). Demo mode keeps its in-memory history and ignores `u`/`m`.

The `Record` row is the third field after `Warmup` (reach it with `↓`/`↑`). `Space`, `←` or `→` toggle it between `Yes` (save the run to history, the default) and `No`. With `No` the run is measured but nothing is written, no baseline comparison is computed and history is not reloaded; the result shows `Recording: Not recorded (disabled for this run)`. The setting is per benchmark run, and `r` reruns with the previous run's setting. In `--demo` the row reads `[No] (demo: not recorded)` and cannot be toggled.

### Workspace keyboard shortcuts

Global workspace shortcuts (when not editing a field, viewing warnings, or running):

| Key | Action |
| --- | --- |
| `b` / `h` / `c` / `t` | Switch to Run / History / Compare / Trend tab |
| `r` | Rerun the previous benchmark configuration (when not busy and puzzle is runnable) |
| `u` | Reload the first page of benchmark history from disk (disabled in `--demo` mode or when busy) |
| `m` | Load the next older page of history (History / Compare / Trend, when more is available) |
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
- Runs invoked with `aoc bench --no-history` or with the TUI `Record` row set to `No`.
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
  - Queries are bounded and streaming: file names are enumerated and sorted descending (newest `<run-id>.json` first; up to `MAX_DIR_ENTRIES_READ = 100_000` directory entries), then one file at a time is decoded, filtered immediately and discarded unless it is one of the `limit` newest matches. A limit-N query therefore decodes about N files, and a selective filter stops as soon as the page is full.
  - Each query also has `max_scanned` (default `MAX_RECORDS_SCANNED = 10_000` decoded files). Hitting it is never silent: the page carries a typed truncation reason (scan limit or directory-entry limit) and a cursor to resume with older records.
  - Warnings are reported in newest-first file order and capped at `MAX_WARNINGS_PER_PAGE = 64`; further ones are only counted (`suppressed_warnings`).
  - Explicit run-id lookups (`aoc bench compare --baseline/--target`) load exactly those files and never list the directory.
- **Invalid-record handling**:
  - Hidden dot-files (such as `.tmp*`) and non-`.json` entries in `runs/` are ignored.
  - Corrupt JSON, unsupported schema versions, oversized files, symlinks, non-regular files, language/filename mismatches, and invariant violations are **skipped with warnings** and **never deleted or overwritten**.

## Stored metadata and privacy guarantees

Each schema-v1 record stores:

- **Identity & versioning**: `schema_version`, `run_id`, `recorded_at` (UTC RFC 3339), `toolkit_version`, `methodology_version`.
- **Project scope**: `project.id` (sanitized final directory name of `project_root` up to 64 ASCII alphanumeric/`_`/`-` characters, defaulting to `"project"` — never parent paths) and `project.name` (`Metadata<String>`, currently `unavailable: not_available`).
- **Toolchain & environment** (collected outside measured timing windows):
  - `language`, `profile` (from `runner.profile`, e.g. `"release"` or `"dev"`).
  - `runtime`: `Metadata<String>` from the language adapter's `runtime_version` hook (for Rust, `rustc -vV` first line, available only when **verified**: queried with the same resolution Cargo uses, that is `$RUSTC` or `rustc` run in the project root with the inherited environment, and no `RUSTC_WRAPPER`, `RUSTC_WORKSPACE_WRAPPER`, `CARGO_BUILD_RUSTC*` variable or Cargo config file (project ancestors, `CARGO_HOME`) mentioning `rustc` or `include`, and `CARGO_HOME`/`HOME` known). Otherwise it is stored as `unavailable` with reason `unverified`; the PATH `rustc` is never recorded as authoritative. Collection uses a 5-second timeout, a 4 KiB output cap, path/control-char rejection, a scrubbed environment and cancellation, and kills and reaps the whole process group (job object on Windows). The check is conservative: an unrelated config mention of `rustc` yields `unverified`. Limit: a non-rustup `cargo` that prefers a sibling `rustc` is not distinguished. An `unverified` or otherwise unavailable runtime is treated like an unknown runtime (a `runtime` metadata caveat, no verdict) and never counts as a matching runtime.
  - `environment`: `{ os, arch, hardware }` (`std::env::consts::{OS, ARCH}` and `available_parallelism` formatted as `"<N> logical cpus"`).
- **Selection & VCS**:
  - `selection`: `{ year, day, part, all, iterations, warmup }`.
  - `vcs`: `Metadata<{ revision, dirty }>` from `git -C <project_root> rev-parse --short=12 HEAD` and `git -C <project_root> status --porcelain` (with `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE` removed and a 5-second timeout; never remote URLs).
  - `input_identity`: `Metadata<String>` (currently `unavailable: not_collected`).
- **Outcomes**:
  - `parts`: per `(year, day, part)` `parse` and `execute` phase outcomes — `measured` (`samples`, `min_ns`, `median_ns`, `mean_ns`, `max_ns`), `failed` (typed `stage`, `kind`, `phase`, `iteration`, `completed_iterations`; no free-text message is stored), or `missing`.
    - A part is successful only when both `parse` and `execute` are `measured`. Valid failed parts have `parse` failed (stage `input`, `construction` or `parse`) with `execute` `missing`, or `parse` `missing` with `execute` failed (stage `execute`, `teardown` or `verification`). A failed part discards all of its samples, so any other combination is rejected, including `measured` next to `failed` or `missing`. Comparison and trend extraction only use phases of fully successful parts.
    - A record without `all` describes exactly one resolved `(year, day)` even when `selection.year`/`day` are `null` (resolved from project defaults): with a `part` filter it holds that single part, otherwise parts 1 and 2; explicit selectors must match the recorded parts. With `all`, every recorded day must contain both parts.
    - The timestamp encoded in the run ID must equal `recorded_at` at millisecond precision, so file-name order, cursor pagination, baseline early termination and comparison all share one chronological order. Measured statistics must be consistent with `samples` (ordering, bounds, exact values for 1, 2 or 3 samples or equal min/max, and a rounded mean within the possible range).
    - Records that violate these rules (or contain a legacy `message` field) are invalid: `list` reports them as warnings and `load` fails, and the files are never modified or deleted.
  - `summary`: `{ parts_total, parts_ok, parts_failed, status }`.

**Privacy guarantees**: history records and store errors **never** persist or expose puzzle answers, puzzle inputs, raw per-iteration sample arrays, session tokens, `stdout`/`stderr` output, panic payloads or other free-text failure messages, environment dumps, usernames, hostnames, git remote URLs, or absolute filesystem paths.

## Comparability, deltas, noise band, and partial failures

### Comparability levels

- **Comparable**: same project scope, language, build profile, OS, CPU architecture, methodology version, at least one matching `(year, day, part)`, **and** known and equal input identity, runtime and hardware identity. Verdicts are shown.
- **Comparable with caveats** (`WithCaveats`): structural axes match and matching parts exist, but a caveat is attached. Deltas and percentages are shown; the **verdict is withheld** (`no verdict`) when any of these caveats is present: `UnknownInputIdentity` ("input identity unknown"), `MissingMetadata` for `runtime` or `hardware`, `DifferentRuntime`, `DifferentHardware`, `HardwareNotIdentified`. A different or dirty VCS revision, different iteration/warmup counts or missing `vcs` metadata are caveats only and keep verdicts.
- **Not comparable** (`NotValid`): mismatch on `DifferentProject`, `DifferentLanguage`, `DifferentProfile`, `DifferentOs`, `DifferentArch`, `DifferentMethodology`, `DifferentInputIdentity` (both identities known and different) or `NoMatchingParts`. With `--allow-incomparable` (or `y` in the TUI) descriptive deltas are shown without verdicts.

**Verdict rule (one predicate shared by `compare`, automatic baseline selection, trend, CLI and TUI):** a verdict is allowed only if input identity is known and equal, runtime is known and equal, hardware identity is known and equal, and OS, architecture and profile are equal. A known difference or an unknown value withholds the verdict with a typed caveat. The logical CPU count (`"<N> logical cpus"`) is not a hardware identity: different counts are a mismatch and equal counts only give the caveat "hardware not identified". No additional hardware data is collected. Output uses descriptive wording; differences are not attributable to a code change.

### Automatic per-part baselines

When no `--baseline` is given (`aoc bench` post-run comparison and `aoc bench compare`), each successful `(year, day, part)` of the target gets its own baseline: the most recent strictly older run (store order, `RunId` tie-break) that measured the same part successfully and is comparable or comparable with caveats. Failed or incomplete parts are never baselines or targets. The search walks backwards from the target decoding lazily and stops as soon as every part has a baseline, so a baseline older than any displayed page is still found. The application caps this search at `BASELINE_SCAN_LIMIT = 1_000` records. If the cap is reached first, the remaining parts report `no baseline found within the last N records scanned`, which is distinct from `no earlier run recorded this part`. Parts without a baseline are listed with a typed reason (`no earlier run recorded this part`, `no earlier run measured this part successfully`, `no earlier successful result is comparable`). Explicit `--baseline`/`--target` comparisons are unchanged apart from the policy above. Exit codes are unchanged; `compare` without any part baseline reports no comparable baseline.

### Trend grouping

A trend series is anchored to the newest valid measurement. Other points join only if project, language, profile, OS, architecture, methodology, input identity, runtime and hardware equal the anchor. Unknown never equals known; points whose value is unknown on both sides group together. Excluded points are counted and the TUI note names the differing axes (for example `1 excluded: differs in build profile`).

The Trend tab is a descriptive timing history, not a verified trend. Whenever input identity, runtime or hardware among the plotted points is unverified (unknown input identity, unavailable runtime, hardware not identified such as a logical CPU count only), the summary area shows an `Unverified: input, runtime, hardware` line (listing only the affected axes) next to the exclusion note. It is derived from the same caveats that withhold verdicts in `compare`, and it is absent when all plotted points are verified comparable. The tab never attributes timing differences to solver changes.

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
