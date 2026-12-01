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

Iteration controls:

- `--iterations <N>`: measured iterations per part (`1` to `100000`, default `100`).
- `--warmup <N>`: warmup iterations per part (`0` to `10000`, default `10`).

Invalid selector combinations or out-of-range `--iterations` / `--warmup` values
are rejected before project discovery, session resolution, or cache access.

For missing puzzle inputs, `aoc bench` uses the same account-specific global
cache and on-demand fetch path as `aoc run`.

## Output, units, and statistics

`aoc bench` prints a plain-text summary table for completed days with columns:

`Year`, `Day`, `Part`, `Phase`, `Samples`, `Min`, `Median`, `Mean`, `Max`

Each completed part has two rows: `parse` and `execute`. `Samples` equals the
configured `--iterations` count.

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
- **Constructed fresh per iteration**: a new solver instance (`new_solver()`) and an owned copy of the input string are created before each iteration outside both timer windows.
- **No timer-overhead subtraction**: timings use `std::time::Instant` directly without subtracting clock overhead.
- **Excluded from timings**: Cargo compilation, runner startup and planning, input acquisition and file reading, solver construction and input cloning, warmup iterations, answer comparison across iterations, JSON report serialization, statistics calculation, and terminal table rendering.

## Interpretation cautions

- Benchmarks are inherently noisy: OS scheduling, CPU frequency scaling, background processes, cache state, and timer resolution all affect single-process measurements, especially at sub-microsecond scales.
- `aoc bench` runs Cargo with `runner.profile` from `aoc.toml` (the same setting as `aoc run`). Projects created with `aoc init` default to `"release"`, while a custom `"dev"` profile benchmarks unoptimized debug code.

## Failure behavior and compatibility

- **Per-day isolation**: panics are caught per part. If a day fails due to missing/unreadable/empty input, a solver panic, nondeterministic output, or a sample exceeding `2^53 - 1` nanoseconds, that day is recorded as failed and the runner continues benchmarking remaining planned days.
- **Within a day**: parts run in order (`1`, then `2`). If part 1 fails, part 2 is skipped for that day.
- **Determinism check**: the runner records the answer from the first iteration (warmup if `--warmup > 0`, otherwise the first measured iteration) and fails the day as `nondeterministic` if any subsequent iteration returns a different string.
- **Failed days output and exit status**: failed days appear under a `Failed days` section as `<year> Day <day>[ Part <part>] [<kind>] <message>` where `<kind>` is `panic`, `nondeterministic`, or `runner`. `aoc bench` exits `0` only when all planned days complete; otherwise it exits `1`.
- **Older runners**: if the project's local runner does not implement `bench` (exiting `2` with Clap's `unrecognized subcommand 'bench'` and no report), `aoc bench` fails with an explicit upgrade message and never falls back to repeated `aoc run` invocations.

## Privacy and out-of-scope features

- The runner process does not receive `SESSION_ID` or any other credential variables, and the benchmark report schema carries no puzzle inputs, puzzle answers, or panic payloads.
- Persistent benchmark history/comparison and watch mode are out of scope for the current release and remain future work (tracked separately from `aoc bench`).
