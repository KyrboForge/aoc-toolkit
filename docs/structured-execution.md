# Structured execution reports and terminal UI

Version 0.1.0-alpha.5 adds structured execution results and the interactive
`aoc tui` frontend. See the [terminal UI guide](../README.md#terminal-ui) for
keyboard shortcuts and instructions for updating a project's runner.

## Reports and compatibility

The global CLI plans an execution through the configured local runner, prepares
the requested inputs using the account-specific cache, and collects reports
from a single execution. It validates progress against the plan and verifies
that execution outcomes and timing values match the progress report.

| Report | Contents |
| --- | --- |
| Progress v1 | Local part outcomes and day-level failures. The project progress snapshot and README export use the same answer-free data as before. |
| Execution v1 | Part outcomes and elapsed times, with durations represented as integer seconds and nanoseconds. |
| Execution v2 | Execution v1 data with answers for completed parts. The TUI requests this version, and the runner returns answers through a temporary report. |
| Benchmark v1 | Answer-free `parse_ns` and `execute_ns` raw integer-nanosecond sample series per completed part, or language-neutral typed failure metadata (`input_failed` per day or `failed` per part). See [the benchmarking guide](benchmarking.md) for `aoc bench` usage and timing semantics. |

A runner that returns only a progress report remains compatible with
`aoc run`. The TUI shows outcomes and any available timings with older
runners. To display or copy answers in the TUI, update the solver project's
`aoc-toolkit` dependency to a runner that supports execution v2. The upgrade
test checks that the solver, project settings, and saved progress survive.
The standard `aoc run` output continues to print solver results in the terminal.

For `aoc bench`, older runners that lack the `bench` subcommand are not
emulated by repeated `aoc run` calls; when the runner exits with code `2`,
writes no report, and emits Clap's `error: unrecognized subcommand 'bench'`,
the CLI fails and instructs the user to upgrade the project's runner.

### Benchmark report schema (v1)

Benchmark reports are written by the local runner as JSON (`schema_version: 1`)
without free-text messages, answers, inputs, panic payloads, or tokens. Unknown
fields are rejected at every object level (`BenchmarkReport`, `DayBenchmark`,
`DayBenchmarkOutcome`, `PartBenchmark`, `PartBenchmarkOutcome`, `BenchmarkFailure`).

```json
{
  "schema_version": 1,
  "iterations": 2,
  "warmup": 1,
  "days": [
    {
      "year": 2025,
      "day": 1,
      "outcome": {
        "status": "measured",
        "parts": [
          {
            "part": 1,
            "outcome": {
              "status": "completed",
              "parse_ns": [420, 415],
              "execute_ns": [1250, 1210]
            }
          },
          {
            "part": 2,
            "outcome": {
              "status": "failed",
              "failure": {
                "stage": "verification",
                "kind": "answer_mismatch",
                "phase": "measured",
                "iteration": 2,
                "completed_iterations": 1
              }
            }
          }
        ]
      }
    },
    {
      "year": 2025,
      "day": 2,
      "outcome": {
        "status": "input_failed",
        "failure": {
          "stage": "input",
          "kind": "input_unavailable",
          "phase": null,
          "iteration": null,
          "completed_iterations": 0
        }
      }
    }
  ]
}
```

The host validates the report against the requested options and ordered
execution plan, and rejects exit `0` with failures or exit `1` with an entirely
successful report:

- `schema_version` must equal `1`.
- `iterations` and `warmup` must match the requested options.
- `days` must match the planned `(year, day)` sequence in order with no duplicates.
- Day outcomes are tagged by `status`:
  - `"measured"`: `parts` must match the planned parts (`[1, 2]` or the single selected part) in plan order with no duplicates. Each part outcome is tagged by `status`:
    - `"completed"`: `parse_ns` and `execute_ns` must each have `iterations` samples, all at most `2^53 - 1` (`9007199254740991`) nanoseconds.
    - `"failed"`: carries `failure` with no samples (partial samples of failed parts are discarded).
  - `"input_failed"`: day-level input failure accounting for all planned parts for that day; `failure` must have `stage: "input"`, `kind: "input_unavailable"`, `phase: null`, `iteration: null`, `completed_iterations: 0`.
- Part `failure` objects (`{ stage, kind, phase, iteration, completed_iterations }`) use only typed fields and must satisfy:
  - `stage` in `"construction"`, `"parse"`, `"execute"`, `"teardown"`, or `"verification"` (never `"input"`).
  - `phase` (`"warmup"` or `"measured"`) and 1-based `iteration` are required.
  - `"warmup"` failures require `warmup > 0`, `iteration` in `1..=warmup`, and `completed_iterations: 0`.
  - `"measured"` failures require `iteration` in `1..=iterations` and `completed_iterations: iteration - 1`.
  - `kind` constraints: `"panic"` requires `stage` in `construction|parse|execute|teardown`; `"answer_mismatch"` requires `stage: "verification"`; `"internal"` requires `stage` in `parse|execute` and `phase: "measured"`.

Benchmark history records (`.aoc-toolkit/benchmarks/<language>/runs/<run-id>.json`) are a separate, host-owned format derived from validated benchmark results. The runner protocol above is unchanged and the runner never reads or writes history; see [benchmark history](benchmark-history.md).

## Interactive workflow

Run `aoc tui` from an existing Advent of Code project. The dashboard shows
the latest unlocked day, registration progress, cached verified stars, and
the last run from the current session. A successful run updates the puzzle workspace
in place; `d` opens its result view. Select a day or part, fetch the selected
input, create a solver, open the puzzle in a browser, or rerun the previous
run or test with `R`. In a result view, `R` repeats the shown run or test, or
reloads the project from registry diagnostics. A run or test that cannot
produce a result opens its diagnostics, where `R` retries it. The result view
shows answers, timings, and available diagnostics.
Use `c` to copy the currently available answer, or `1` or `2` to copy a
specific part. Run `aoc tui --demo` for offline sample data without a project.

Startup reads local session and cache metadata. Fetching an uncached input,
running a solver that needs an input download, and explicitly syncing stars
can contact Advent of Code. Answers and captured diagnostics stay in the local
TUI session and its temporary runner files. Progress snapshots and README
exports remain free of puzzle answers.

## Cancellation and testing

The TUI keeps the keyboard and rendering responsive while Cargo is running.
Press `x` during registry loading or solver execution to cancel the Cargo
process tree. The adapter uses a Unix process group or Windows Job Object.
Cancellation can stop registry loading, execution planning, and solver
execution. An HTTP request already in flight can finish before cancellation
takes effect. On exit, the TUI restores the terminal before joining the worker.

Platform CI covers the Rust protocol, keyboard and layout tests, process-tree
cancellation, and the historical runner upgrade using synthetic data on Linux,
macOS, and Windows. An interactive Linux pseudoterminal test also covered
resizing, executing and cancelling a solver, and restoring the terminal.
