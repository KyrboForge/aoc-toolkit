# Adding a language adapter

Discuss the proposal before implementation. Rust is the reference integration, not a requirement to use Cargo or Rust-specific solver types in other languages.

## Acceptance criteria

- Provide project initialization, day scaffolding and execution using the existing user-facing commands, or explicitly document missing capabilities for experimental support.
- Support specific years, days, parts and batch execution where the language claims stable support.
- Respect the shared project configuration, including configurable year-directory prefixes and the default YYYY layout for new projects.
- Use shared application logic and reports rather than coupling to Clap or Ratatui.
- Agree on a versioned process/reporting protocol before adding another language. The current Rust runner is the reference implementation and uses internal, pre-1.0 JSON report formats (`progress`, `execution`, and [benchmark v1](../structured-execution.md#benchmark-report-schema-v1)); a stable cross-language protocol is still planned.
- If supporting `aoc bench`, split responsibilities at the shared adapter boundary: host-side process execution and report collection are language-independent in `src/adapters/benchmark.rs` (managing the temporary report path via `AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE`, scrubbed environment, `stdout` suppression, and process-tree cancellation); the language adapter only constructs the command line for its runner and must not import from another language adapter. The language's local runner must implement the `plan` and `bench` protocols, benchmark each selected part independently, write the schema-v1 JSON report atomically once with create-new semantics (omitting answers, inputs, free-text messages, and panic payloads), and exit `0` iff no failure occurred or `1` if any day/part failed (still writing the report). The host application owns plan checking, schema validation, and statistics aggregation. Do not claim `aoc bench` support unless end-to-end tests with synthetic projects qualify it.
- If supporting `aoc bench`, history works through shared code: records are language-scoped under `.aoc-toolkit/benchmarks/<language>/runs/` (language ID `^[a-z0-9_-]{1,32}$`) and are created by `application/benchmark_history`, not by the adapter. The adapter must provide a runtime-version metadata hook dispatched from `src/adapters/mod.rs` (like Rust's verified `rustc -vV`: run through the shared `adapters/process.rs` bounded helper with a timeout, output cap and cancellation so no child is orphaned, returning `unavailable` rather than failing when the toolchain cannot be queried, returning `unverified` when wrapper or configuration overrides mean the queried tool may differ from the one the build uses, never presenting a guess as available, and never including paths or credentials). It must not write history files itself, and history records must stay answer-free. Add tests with synthetic projects covering recording, comparison and the hook's failure path.
- Detect missing or unsupported runtimes and report actionable errors.
- Pass subprocess arguments without a shell; handle nonzero exits, cancellation and output correctly.
- Use embedded, language-specific templates and shared educational guidelines (AGENTS.md and CLAUDE.md).
- Preserve user files; reject unsafe paths and never silently overwrite existing solutions.
- Reuse shared authentication and cache infrastructure rather than implementing a separate credential store.
- Test on claimed platforms with synthetic fixtures, no personal puzzle inputs or real network credentials.
- Document the supported runtime versions, installation steps, known limitations and maintenance owner.

For stable support, add automated end-to-end coverage for initializing a temporary project, scaffolding a day, executing a synthetic solver and reporting failure. Until the common protocol exists, new adapters remain proposals or explicitly experimental.

## Layout

Place language-specific implementation under src/adapters/<language>/ and templates under templates/<language>/. Shared templates remain under templates/shared/. Do not add a separate published Cargo package solely for an adapter without a demonstrated need.
