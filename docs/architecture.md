# Architecture

The project is a single Cargo package, `aoc-toolkit`, with library `aoc_toolkit` and global executable `aoc`. Internal Rust modules and additive Cargo features separate responsibilities. The core-only build must not require external dependencies.

See [privacy safeguards](privacy.md) for local audits, hooks and diagnostic redaction.

- `core`: Rust solver contracts, registry and execution primitives; always available.
- `benchmark`: shared benchmark options, integer-nanosecond statistics and versioned report validation; gated on `any(feature = "runner", feature = "cli")` so core-only builds remain dependency-free.
- `benchmark/history`: answer-free benchmark history domain (run records, atomic local store, comparison, noise band and trend series); gated on `cli` with zero new dependencies, and independent of the runner, client and presentation.
- `client`: optional authentication, HTTP and account-specific global input cache.
- `runner`: local Rust solver execution; independent of the client feature.
- `application`: use cases independent of presentation, including `benchmark` (measurement) and `benchmark_history` (recording, listing and comparison).
- `application/submission` checks eligibility and records account-specific cooldowns, history and confirmed stars. See [answer submission domain](submission.md).
- `project`: configuration and project discovery.
- `adapters`: language-specific execution and scaffolding.
- `scaffold`: template rendering, filesystem planning and safe application.
- `cli`: argument parsing and terminal presentation.
- `tui`: a Ratatui frontend using the same application use cases, including the benchmark workspace (`cli/commands/tui/benchmark/`: run configuration, history browser, comparison, trend and offline `--demo` data).

The global CLI discovers a project through aoc.toml and invokes its configured language adapter. The Rust adapter invokes Cargo; the local runner is compiled with the user's solutions. No dynamic Rust plugin ABI is required.

## Runner execution protocol

The global CLI orchestrates execution through the configured language adapter:

1. Planning: invoke the local runner with the internal `run --plan` flag. The runner resolves its registry and returns JSON year/day pairs.
2. Preparation: resolve the active session and account once, then ensure the required inputs exist in the account-specific cache. The `fetch` command uses the same acquisition logic independently of any project.
3. Execution: invoke the local runner with the prepared account-specific `--input-dir`. The runner reads the input files, executes solvers, and reports results.

For `aoc bench`, `application/benchmark` coordinates the same three-step flow with clear responsibility boundaries:

- **Planning and preparation**: validate `BenchmarkOptions` (`--iterations` `1..=100000`, default `100`; `--warmup` `0..=10000`, default `10`) and selectors before project discovery, run `run --plan` cancellably, build `ExpectedBenchmark`, and prepare missing inputs into the account-specific cache.
- **Adapter invocation**: host-side process execution and report collection for `bench` are language-independent in `adapters/benchmark`: it creates a temporary directory, passes a new report path via `AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE`, scrubs `SESSION_ID` and runner report environment variables, suppresses stdout, captures up to 32 KiB of stderr on nonzero exit, enforces a bounded report read limit, and handles process-tree cancellation. A language adapter only supplies the runner command line (for Rust, `cargo run --quiet --profile <profile> --manifest-path <manifest> [--bin <bin>] -- bench` with the shared selectors, `--iterations`, `--warmup`, and hidden `--input-dir <account-root>`); adapters must not import from another language adapter.
- **Runner measurement**: the local runner's `bench` subcommand accepts selectors, `--iterations`, `--warmup`, hidden `--input-dir`, and hidden `--report-file` (which takes precedence over `AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE`). It executes warmup and measured iterations sequentially per day/part, benchmarks every selected part independently (never skipping the other part or other days on failure), records day-level `input_failed` or per-part `completed`/`failed` outcomes using language-neutral typed `BenchmarkFailure` fields (`stage`, `kind`, `phase`, `iteration`, `completed_iterations`), writes the schema-v1 JSON report atomically once with `File::create_new` (failing if the file already exists), and exits `0` iff no failure occurred anywhere or `1` if any day or part failed (still writing the report).
- **Host validation and cancellation**: `application/benchmark` rejects missing/oversized/malformed reports, rejects exit `0` with failures or exit `1` with an entirely successful report, checks `BenchmarkReport::validate` against the plan and options, and computes `Statistics` from raw samples. Its result model separates day-level input failures from part results so every requested part is accounted for exactly once (designed for reuse by future history or TUI features). Exit code `2` with no report and Clap's `error: unrecognized subcommand 'bench'` produces an explicit runner-upgrade error with no fallback to repeated `aoc run`. Cooperative cancellation (`AtomicBool`, wired to `Ctrl+C` via the optional `ctrlc` dependency gated on `cli`, exiting `130` on interrupt) stops planning, compilation, input preparation (after any in-flight HTTP request), and the runner's Unix process group or Windows Job Object, removing the temporary report directory (automated cancellation tests currently exercise Unix). See [structured execution reports](structured-execution.md#benchmark-report-schema-v1) and [the benchmarking guide](benchmarking.md).

### Benchmark history

`application/benchmark_history` records a completed measurement through one lifecycle: validate the execution summary, execute the benchmark, validate the runner report, collect metadata outside the timed region (`adapters::runtime_version` hook, bounded, cancellable and process-group killed through `adapters/process.rs`, bounded `git` revision/dirty state, OS, architecture, logical CPU count), convert the execution into a `RunRecord`, and save it atomically (`NamedTempFile` in `runs/`, flush, `persist_noclobber`, best-effort directory sync). Records live at `.aoc-toolkit/benchmarks/<language>/runs/<run-id>.json`, are strictly validated on read, and invalid files are skipped with warnings and never modified. Listing is a bounded, newest-first, streaming `query` with a typed cursor and explicit scan limits (no index or database); baseline search decodes lazily until each part has a baseline. Comparison (`benchmark/history`) is pure, offline and deterministic: a comparable-run selector, a `NOISE_PERCENT = 5` heuristic band on median deltas, and cross-environment comparisons that omit verdicts. The CLI (`aoc bench`, `history`, `compare`) and the TUI benchmark workspace call the same use cases and receive typed results; only `cli/output` and the TUI views render text. History is separate from the runner protocol: the runner never sees or writes history, and no runner protocol change is involved. Cancelled runs, malformed reports and `--no-history` runs are not recorded. See [benchmark history](benchmark-history.md) for behavior, limits and privacy guarantees.

The Rust adapter currently invokes Cargo twice. The second invocation can reuse compilation artifacts. The protocol is internal and may change before v0.1.0; the CLI and runner must use compatible versions. Input preparation currently fails fast if any planned input cannot be acquired.

The runner does not depend on HTTP, credential storage, session management, or the `client` feature. The Rust adapter removes `SESSION_ID` and runner report environment variables from subprocess environments, and benchmark reports omit puzzle inputs, answers, and panic payloads. This is a responsibility boundary, not a sandbox for arbitrary solver code.

## Input storage

Use the platform cache directory with a `kyrboforge/aoc-toolkit` suffix, or an explicit absolute `AOC_TOOLKIT_CACHE_DIR` override. Store inputs under `inputs/<account-id>/<year>/<day>.txt` and verified account associations under `sessions/<session-fingerprint>.txt`. The session fingerprint is SHA-256; raw tokens are never used as file names. Session tokens are resolved from the process environment, then the nearest `.env`, then the OS credential store. `.env` is read without mutating the process environment. Invalid overrides or malformed configuration fail closed. All session consumers share this resolution policy; `auth status` reports the effective source and cached account binding without HTTP, `auth status --verify` explicitly checks the server, and `setup` refuses to replace an expired override with a stored credential that would remain inactive. Cached inputs can be reused after session rotation once the new session has been associated with the same account.

Session-to-account bindings are immutable for a given token fingerprint: writes acquire `sessions.lock`, check the existing mapping, and reject conflicting identities or malformed mappings instead of silently overwriting them. A rotated token may be associated with the same account. Writes use a temporary file in the destination directory followed by atomic replacement. There is no project-local input cache or migration fallback.

## Session verification

Session verification requests the fixed AoC settings endpoint without following redirects, requires HTTP 200 with a `text/html` response and valid UTF-8, and parses the document with `scraper`. It requires an actual logout anchor and exactly one anonymous display-name radio option with its adjacent span containing a positive numeric account ID. Unrelated display-name text and duplicate options are not accepted as identity evidence. A markup change may cause verification to fail closed. The HTML parser is gated behind the `client` feature and is not included in the runner.

## CLI presentation

Commands parse arguments, coordinate use cases and determine exit status. Application services return typed results and reports, while `cli/output` renders terminal messages. Interactive input remains in the command layer. The global terminal presentation is centralized in `cli/output` for authentication, browser registration, setup, fetch, benchmark reports, scaffold reports and top-level errors. The local runner has its own output layer; the TUI consumes application results and structured runner reports.

The fetch use case resolves the requested unlocked puzzles through the edition calendar before accessing credentials. Bulk acquisition is sequential, stops on the first error and shares the same cache and download path as run. A persistent `download.lock` file at the cache root coordinates downloads across accounts and processes using the same cache. Cache hits bypass the lock; misses recheck the cache after acquiring it, then download and atomically persist the input if still absent. An explicit forced fetch (`--force` or TUI `F`) bypasses both cache checks but still uses the shared lock, response validation, atomic replacement and cooldown; a failed refresh leaves an existing input untouched. Settings verification acquires the same lock. All HTTP paths also acquire a shared network lock under the platform cache directory, independently of the configurable input cache root. The coordinator persists a request reservation before sending, spaces request starts by at least 60 seconds, and applies a global 15-minute calendar interval and persisted server backoff. Requests during cooldown return a deferred error instead of sleeping or retrying. This coordinates processes sharing the same platform cache directory, not separate OS users or devices. Bulk force is rejected at both the CLI and application boundaries.

The global CLI opens the TUI by default only when no subcommand is supplied,
the TUI feature is enabled, and both stdin and stdout are terminals. Otherwise
bare invocation prints help. A missing project opens a welcome screen; project
initialization requires explicit confirmation, leaves privacy hooks off unless
chosen there, and uses the existing scaffold use case. Malformed or unreadable
project configuration remains an error.

The TUI keeps the terminal event loop on the calling thread and runs one project
operation at a time on a background worker. It uses the same registry, runner,
scaffold, and progress services as the CLI. Its startup checks only local
session and cache metadata. For TUI runs, the CLI opts into execution report
version 2 with solver answers. Older runners can still return version 1.
Answers stay in the temporary report and the TUI session. Progress reports
and snapshots use their existing answer-free format. Failed background Cargo
commands supply a bounded stderr tail for the diagnostics view. Cancellable Cargo commands run in a process group
on Unix or a Job Object on Windows. The terminal is restored before shutdown
waits for the worker.

## Watch mode

`application/watch` is shared by `aoc watch` and the TUI and keeps four concerns apart. The monitor turns native filesystem notifications into wake-ups; the debouncer waits for a 300 ms quiet period; a content snapshot of the non-ignored files decides whether anything changed, so atomic saves and the toolkit's own writes do not loop; execution runs one pinned target (operation, year, day, part) through the existing runner and test services. Presentation stays in the frontends.

Only one execution runs at a time. A change during a run cancels it, with a per-run flag separate from shutdown, so a hanging solver cannot block its own fix. Only session preparation may acquire input; every later execution reads the cache directory captured then and never touches credentials or HTTP. Ignore rules and platform limits are listed in the README.

Before each watched execution, the toolkit checks that the project root and validated `aoc.toml` settings still match the loaded project. Restart `aoc` to apply settings changes. Snapshots compare files larger than 64 MiB by size and modification time.

## Rust managed registries

Both frontends use the same Rust scaffold plan. When adding a solver, the
adapter accepts managed registry files with missing registration metadata,
formatting differences or an omitted final entry comma, provided the actual
registrations match the supported template structure. Metadata must not
reference absent registrations; custom code, inconsistent registrations and
unsupported layouts are rejected. A successful scaffold normalizes the
affected year file and repairs the main registry if needed, without
overwriting existing solver files. No directory scan or arbitrary Rust code
execution is used for recovery.

## Architectural constraints

- Keep dependencies optional and gated by the features that need them.
- No direct dependencies on consumer solution repositories.
- Keep shared application and project logic language-independent. Prefer concrete adapters until a second language establishes real abstraction needs.
- Do not use shell string interpolation to invoke project runners; pass arguments as separate values.
- Treat project configuration and templates as potentially untrusted inputs; prevent accidental overwrites and directory traversal.
- Keep puzzle input private, cache it, and avoid unnecessary network requests. Network clients must identify themselves and respect service limits.
- Do not assume macOS for authentication or filesystem paths. Credentials belong in OS-backed secure storage where available (macOS Keychain, Windows Credential Manager, Linux Secret Service or equivalent). Desktop macOS, Windows and Linux are the authentication support targets. Headless servers are not a supported target; an explicit environment-variable override may be retained for development and CI. Do not silently fall back to plaintext. Never log the session cookie.
- Generated AGENTS.md and CLAUDE.md apply to consumer projects, not the toolkit repository.

The current execution protocol and authentication backend are implemented but remain subject to hardening before v0.1.0. Additional language adapters are planned.

## Integration qualification

Generated Rust project integration tests exercise initialization, solver registration, explicit and default execution, individual parts, per-year and multi-year execution, nested project discovery, the internal JSON planning protocol, and cached single/bulk fetches. Failure-path coverage includes unregistered days and years, solver panics and mixed-success executions, missing prepared input directories and files, invalid selectors, session override precedence, dotenv resolution, and rejection of invalid overrides without exposing tokens. Tests use synthetic inputs, a temporary cache and a local toolkit dependency with Cargo offline mode. They do not require live credentials or real AoC inputs. A rejecting proxy is used for HTTP requests in these tests; this is not an operating-system network sandbox.

## Planned progress export (P3)

Progress tracking will distinguish local solver registration and execution from stars verified by Advent of Code. The planned `aoc progress --sync` explicitly refreshes remote progress. An opt-in README export will render a year/day/star matrix and totals from stored progress, updating only a bounded managed Markdown section. Repeated exports must be idempotent and preserve unrelated user content. Preview/stdout and explicit update modes are planned; no puzzle inputs, answers, tokens, or account identifiers will be exported. A normal `aoc run` must not silently overwrite README files or trigger a remote sync.
