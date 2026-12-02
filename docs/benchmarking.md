# Benchmarking (`aoc bench`)

`aoc bench` measures parse and execute timings for registered solvers in an
existing Advent of Code project. It is a local measurement command: it never
submits answers, updates local progress snapshots, syncs verified stars, or
modifies `README.md`.

## Usage and selectors

`aoc bench` uses the same puzzle selectors as `aoc run`:

```sh
aoc bench                         # Latest registered day (both parts)
aoc bench --year 2024             # Latest registered day in 2024
aoc bench --year 2024 --day 7     # Both parts of 2024 day 7
aoc bench -y 2024 -d 7 -p 2       # Part 2 of 2024 day 7
aoc bench --year 2024 --all       # All registered days in 2024
aoc bench --all                   # All registered solutions
```

Selector rules:

- `-y` / `--year <YEAR>` selects an edition (default: latest registered year).
- `-d` / `--day <DAY>` selects a day from `1` to `25` (default: latest registered day for the selected year).
- `-p` / `--part <PART>` selects part `1` or `2` (default: both parts).
- `--all` benchmarks all registered days (or all registered days in `--year`) and conflicts with `--day` and `--part`.
- `--day` is required when combining `--year` with `--part`.

Iteration and history controls:

- `--iterations <N>`: measured iterations per part (`1` to `100000`, default `100`).
- `--warmup <N>`: warmup iterations per part (`0` to `10000`, default `10`).
- `--no-history`: skip saving the benchmark summary to local history and skip the post-run comparison.

Invalid selector combinations or out-of-range `--iterations` / `--warmup` values
are rejected before project discovery, session resolution, or cache access.

For missing puzzle inputs, `aoc bench` uses the same account-specific global
cache and on-demand fetch path as `aoc run`.

## History and comparison (`aoc bench history`, `aoc bench compare`)

Unless `--no-history` is passed, `aoc bench` saves an answer-free summary record under `.aoc-toolkit/benchmarks/<language>/runs/<run-id>.json` and prints a concise per-part comparison against the most recent earlier comparable run of each part. Verdicts are shown only when input identity, runtime and hardware identity are known and equal; otherwise deltas are descriptive with no verdict. You can also inspect and compare saved runs completely offline (or via the TUI Benchmark Workspace):

```sh
aoc bench history                         # Latest 20 runs for the project language
aoc bench history -y 2024 -d 7 --limit 5  # Filter saved runs
aoc bench compare                         # Newest matching run vs previous comparable run
aoc bench compare --baseline <ID> --target <ID> --allow-incomparable
```

See [benchmark history, comparison, and TUI workspace](benchmark-history.md) for all subcommand flags, comparability rules, ±5% heuristic noise band, privacy guarantees, storage limits, TUI shortcuts, and `.gitignore`/cleanup instructions.

## Output, units, and statistics

`aoc bench` prints progress to `stderr` before long operations (planning/building the runner, preparing inputs, and running benchmarks), then prints per-day results:

- **Completed parts**: rendered in a plain-text summary table with columns `Year`, `Day`, `Part`, `Phase`, `Samples`, `Min`, `Median`, `Mean`, `Max`. Each completed part has two rows (`parse` and `execute`), where `Samples` equals `--iterations`.
- **Failed parts and days**: failed parts print a typed failure line (`stage`, `kind`, `phase`, `iteration`, `completed_iterations`) next to successful parts. Partial samples from failed parts are discarded and never presented as statistics.
- **Summary**: ends with a concise summary of completed vs. failed parts.

Statistics are computed by the host from the runner's integer-nanosecond
samples:

- `Min` / `Max`: minimum and maximum integer-nanosecond sample.
- `Mean`: arithmetic mean rounded to the nearest nanosecond, with half-way ties rounded up.
- `Median`: middle sample for an odd sample count, or the arithmetic mean of the two middle samples rounded to the nearest nanosecond with half-way ties rounded up for an even count.
- Displayed durations use whole nanoseconds below `1 us` (`0 ns` to `999 ns`), and `us`, `ms`, or `s` for larger values with three fractional digits **truncated** (not rounded), so a value never rounds up into the next unit.

## What is measured and what is excluded

Inside the local runner, days and selected parts execute sequentially. For each
selected part, the runner executes `--warmup` unrecorded iterations followed by
`--iterations` measured iterations:

- **Measured (`parse` phase)**: `solver.parse(input)`.
- **Measured (`execute` phase)**: `part.execute(solver.as_ref())`, wrapped in `std::hint::black_box` (during both warmup and measured iterations).
- **Constructed fresh per iteration and part**: a new solver instance (`new_solver()`) and an owned copy of the input string are created before each iteration outside both timer windows.
- **No timer-overhead subtraction**: timings use `std::time::Instant` directly without subtracting clock overhead.
- **Excluded from timings**: Cargo compilation, runner startup and planning, input acquisition and file reading, solver construction and input cloning, warmup iterations, answer comparison across iterations, JSON report serialization, statistics calculation, and terminal table rendering.

## Interpretation cautions

- **Solver I/O distorts timings**: any I/O performed inside user solver implementations (reading files, `stdin`/`stdout`/`stderr` printing, network calls, sleeping, or environment access) is part of the measured workload and may distort results. Keep solvers pure and leave input reading outside the solver.
- **Noisy environments and scope**: benchmarks are inherently noisy on shared machines—OS scheduling, CPU frequency scaling, background processes, cache state, and timer resolution all affect single-process measurements, especially at sub-microsecond scales. `aoc bench` is a convenient AoC runner measurement tool, not a replacement for Criterion.
- **Process isolation**: runner process isolation is not a security sandbox.
- **Build profile**: `aoc bench` runs Cargo with `runner.profile` from `aoc.toml` (the same setting as `aoc run`). Projects created with `aoc init` default to `"release"`, while a custom `"dev"` profile benchmarks unoptimized debug code.

## Failure behavior, cancellation, and compatibility

- **Per-part isolation**: every selected part is benchmarked independently. A part failure never skips the other part, other days, or discards successful measurements from completed parts.
- **Day-level input failures**: if a day's input cannot be prepared or read, that day is recorded with `input_failed` (`stage: input`, `kind: input_unavailable`), accounting for all planned parts for that day, and the runner continues benchmarking remaining planned days.
- **Part-level failures and no partial samples**: panics (`construction`, `parse`, `execute`, or `teardown`), answer mismatches (`verification` / `answer_mismatch`), and internal measurement errors (`internal` in the `measured` phase during `parse` or `execute`, such as a sample exceeding `2^53 - 1` ns) fail only that part. Partial samples of failed parts are discarded and never presented as statistics.
- **Determinism check**: the runner records the answer from the first iteration (warmup if `--warmup > 0`, otherwise the first measured iteration) and fails the part (`stage: verification`, `kind: answer_mismatch`) if any subsequent iteration returns a different answer.
- **Exit status and host validation**: the runner exits `0` if and only if no failure occurred anywhere, and `1` if any day or part failed (the report is still written). The host rejects exit `0` with failures, exit `1` with an entirely successful report, and any report whose failure metadata or outcome combination does not match the requested options or plan.
- **CLI exit codes**:

  | Code | Meaning |
  | --- | --- |
  | `0` | Measurements succeeded and history was saved (or `--no-history` was passed), or `history`/`compare` succeeded. |
  | `1` | One or more benchmark days/parts failed, or a CLI/store/comparison error occurred. |
  | `2` | Argument parsing failure (invalid/conflicting flags or malformed run IDs). |
  | `3` | All measurements succeeded, **but saving local history failed** (results still print to `stdout`; warning prints to `stderr`). |
  | `130` | Cancelled via `Ctrl+C` (`128 + 2`, used uniformly across platforms); no history record is written. |

- **Cancellation (`Ctrl+C`)**: pressing `Ctrl+C` (including during compilation) stops the runner process tree, removes temporary report files, and exits with status `130`. Cancellation works on Unix and Windows via the optional `ctrlc` dependency (gated by the `cli` feature); automated tests currently exercise it only on Unix.
- **Older runners**: if the project's local runner does not implement `bench` (exiting `2` with no report and Clap's exact line `error: unrecognized subcommand 'bench'`), `aoc bench` fails with an actionable upgrade diagnostic and never falls back to repeated `aoc run` invocations.

## Privacy and history scope

- The runner process does not receive `SESSION_ID` or any other credential variables, and the benchmark report schema carries only language-neutral typed failure fields—no free-text messages, puzzle inputs, puzzle answers, or panic payloads.
- The result model separates day-level input failures from part results so every requested part is accounted for exactly once. Validated executions (including mixed and typed-failure runs) are persisted to local history using the same privacy guarantees; see [the benchmark history guide](benchmark-history.md).
