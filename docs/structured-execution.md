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

A runner that returns only a progress report remains compatible with
`aoc run`. The TUI shows outcomes and any available timings with older
runners. To display or copy answers in the TUI, update the solver project's
`aoc-toolkit` dependency to a runner that supports execution v2. The upgrade
test checks that the solver, project settings, and saved progress survive.
The standard `aoc run` output continues to print solver results in the terminal.

## Interactive workflow

Run `aoc tui` from an existing Advent of Code project. The dashboard shows
the latest unlocked day, registration progress, cached verified stars, and
the last run from the current session. Select a day or part, fetch the selected
input, create a solver, open the puzzle in a browser, or rerun the previous
selection. The result view shows answers, timings, and available diagnostics.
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
