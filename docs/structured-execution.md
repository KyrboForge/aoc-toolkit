# Structured execution reports and terminal UI

This document tracks the proposed alpha.5 work in [#22](https://github.com/KyrboForge/aoc-toolkit/issues/22) and [#23](https://github.com/KyrboForge/aoc-toolkit/issues/23).

## Execution reports

Alpha.4 provides a structured planning protocol and a progress report for recording local part outcomes. Alpha.5 will add a presentation-neutral execution report that includes measured durations and distinguishes runner errors from cancellation. The existing terminal output and progress report remain the compatibility baseline.

The Rust runner can write an execution report identified by `kind: execution` and `schema_version: 1`. Completed parts include integer seconds and nanoseconds. The existing progress report retains its schema. Both file formats omit solver answers and raw error messages. The runner accepts a separate execution report path through `AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE` or its internal command-line flag. An integration test requests both reports from one run and checks their contents after a partial solver failure.

The global CLI will validate the structured report against the execution plan. The runner will remain independent of HTTP, credentials, and terminal UI dependencies. Progress files will continue to store only progress data.

## Terminal UI

The Rust-first terminal UI will use the shared application services for navigation, solver execution, scaffolding, and progress. Qualification will cover keyboard interactions, terminal restoration, cancellation, and supported platforms. Automated fixtures and demo mode will use synthetic data.
