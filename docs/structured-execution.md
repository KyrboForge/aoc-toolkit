# Structured execution reports and terminal UI

This document tracks the proposed alpha.5 work in [#22](https://github.com/KyrboForge/aoc-toolkit/issues/22) and [#23](https://github.com/KyrboForge/aoc-toolkit/issues/23).

## Execution reports

Alpha.4 provides a structured planning protocol and a progress report for recording local part outcomes. Alpha.5 will add a presentation-neutral execution report that includes measured durations and distinguishes runner errors from cancellation. The existing terminal output and progress report remain the compatibility baseline.

The Rust runner can write an execution report identified by `kind: execution` and `schema_version: 1`. Completed parts include integer seconds and nanoseconds. The existing progress report retains its schema. Both file formats omit solver answers and raw error messages. The runner accepts a separate execution report path through `AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE` or its internal command-line flag. An integration test requests both reports from one run and checks their contents after a partial solver failure.

The Rust adapter requests both reports from a single process. The application validates the progress report against the execution plan, then checks the execution report against the validated outcomes and checks duration bounds. A runner that sends only the progress report remains supported. A macOS smoke test used the runner from `v0.1.0-alpha.4` with synthetic cached input. The development CLI ran both parts and saved both outcomes to the local progress snapshot. The runner will remain independent of HTTP, credentials, and terminal UI dependencies. Progress files will continue to store only progress data.

The application exposes an opt-in cancellation flag for execution. The Rust adapter runs Cargo in a process group on Unix or a Job Object on Windows, so cancellation targets the runner process tree. The cancellable path does not inherit terminal input or output. The existing `aoc run` terminal path retains its usual process handling. A pre-cancelled run skips planning. Cancellation requested during planning is checked before input preparation. A test starts a process tree, waits for its descendant to connect over loopback, and checks that cancellation closes the connection. Platform qualification of in-flight cancellation is pending.

## Terminal UI

The Rust-first terminal UI will use the shared application services for navigation, solver execution, scaffolding, and progress. Qualification will cover keyboard interactions, terminal restoration, cancellation, and supported platforms. Automated fixtures and demo mode will use synthetic data.
