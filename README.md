# AOC Toolkit

[![CI](https://github.com/KyrboForge/aoc-toolkit/actions/workflows/ci.yml/badge.svg)](https://github.com/KyrboForge/aoc-toolkit/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

See [privacy safeguards](docs/privacy.md) for local audits, hooks and diagnostic redaction.

A developer toolkit for [Advent of Code](https://adventofcode.com/), built in Rust and designed to support multiple solution languages through a unified CLI.

**Alpha.3 documentation:** Rust is currently the only implemented adapter. This version supports project initialization, day scaffolding, solution execution, secure session storage, account-specific global input caching, calendar-aware input fetching, progress tracking, and benchmarking. An interactive terminal UI (present in development builds under the default `tui` feature) and other language adapters remain planned. The alpha.3 release candidate may be ahead of the latest published version; see GitHub Releases.

## Responsible automation

AoC Toolkit is an independent community project, not affiliated with or endorsed by Advent of Code or Eric Wastl.

Advent of Code is maintained by an individual creator. Our goal is to make solving puzzles more enjoyable, not to place unnecessary load on its infrastructure. We aim to follow the [official Advent of Code guidance](https://adventofcode.com/about) and the community's [automation guidelines](https://www.reddit.com/r/adventofcode/wiki/faqs/automation/).

The project is designed around local execution, account-isolated input caching, explicit progress synchronization and no background network polling. Keep personal inputs, session credentials and full puzzle descriptions out of public repositories, logs, demos and AI prompts. Short public examples manually included in solution unit tests are not blocked by our privacy policy; this does not grant permission to redistribute puzzle content. AoC Toolkit itself uses original synthetic fixtures in tests, demos and documentation.

Before the stable 0.1.0 release, we are tracking a [responsible automation audit](https://github.com/KyrboForge/aoc-toolkit/issues/63) and [privacy safeguards](https://github.com/KyrboForge/aoc-toolkit/issues/64) as release blockers. These issues document planned protections, not a claim that every safeguard is already implemented. If you notice excessive requests or a privacy issue, please report it without including private data.

## Installation

Once alpha.3 is published, install it with Cargo:

```sh
cargo install aoc-toolkit --version 0.1.0-alpha.3 --locked
```

For alpha releases, explicitly select the version listed in GitHub Releases. Keep the global CLI and the project's runner dependency on compatible versions.

Alternatively, obtain a prebuilt executable from [GitHub Releases](https://github.com/KyrboForge/aoc-toolkit/releases). The release pipeline targets Linux and macOS (x86_64 and ARM64), and Windows (x86_64). Running Rust solutions requires a compatible Rust toolchain and Cargo even when the global CLI is installed from a prebuilt binary.

```sh
aoc --help
aoc --version
```

## Getting started

After installing AOC Toolkit, run:

```sh
aoc setup
```

To authenticate without automatically opening your browser:

```sh
aoc setup --manual
```

For manual authentication instructions, run:

```sh
aoc auth login --help
```

Your Advent of Code session is stored in the system
credential store.

Check the effective session or remove the stored credential:

```sh
aoc auth status
aoc auth logout
```

Browser extension integration is currently experimental
and is not required to use AOC Toolkit.

### Authentication support and headless use

| Platform | Credential backend | Manual verification |
| --- | --- | --- |
| macOS | Keychain | Verified during development on macOS ARM64; final release smoke test pending |
| Windows | Native credential store | Not yet manually verified |
| Linux desktop | Native credential backend (requires an available credential service) | Not yet manually verified |
| Headless / CI | Explicit `SESSION_ID` environment override | Synthetic offline integration tests; live headless authentication not yet verified |

Cross-platform CI tests compilation and synthetic workflows, not real desktop credential-store integration. Login/logout manage stored credentials only. An explicit session override avoids accessing the credential store for input acquisition and status. Browser registration is experimental and macOS-specific. Never put secrets into command arguments, logs, or version control.

## Creating a project

```sh
aoc init my-aoc
cd my-aoc
aoc new --year 2025 --day 1
# Implement the generated solver in src/2025/day1.rs.
aoc run
```

Use a puzzle that has already unlocked.

## Using an existing Rust project

The global CLI searches the current directory and its ancestors for an `aoc.toml` file. Configure a Rust project that exposes a local runner binary.

Example for a single-package project:

```toml
schema_version = 1

[project]
language = "rust"
solutions = "src"

[runner]
manifest = "Cargo.toml"
profile = "release"
```

Set `runner.binary` if Cargo needs an explicit binary target. Paths are relative to the project root. For a workspace, point `runner.manifest` to the solution package's manifest.

In the solution package, use the same toolkit version with the runner feature:

```toml
[dependencies.aoc-toolkit]
version = "=0.1.0-alpha.3" # Match the installed CLI version
default-features = false
features = ["runner"]
```

Implement the `aoc_toolkit::core::Day` trait for each solver, register your solvers in a static `Registry`, and pass that registry to `aoc_toolkit::runner::run` from your local binary. The global CLI delegates execution to that binary through Cargo. Use `aoc init` and `aoc new` to generate and register solvers automatically.

### Upgrading from 0.1.0-alpha.2 to 0.1.0-alpha.3

After alpha.3 is published, update the global CLI with `cargo install aoc-toolkit --version 0.1.0-alpha.3 --locked` (or replace the prebuilt binary). Update the existing solution package's toolkit dependency to `version = "=0.1.0-alpha.3"`, retaining `default-features = false` and `features = ["runner"]`. Remove any old git/rev or path override if switching to the published crate, and run `cargo update -p aoc-toolkit` in the solution workspace to refresh its lockfile. Do not regenerate the project or overwrite solvers.

The new runner protocol is not compatible with alpha.2 runners. Inputs are now acquired in the account-specific global cache, without a project-local fallback or automatic migration. Existing project-local input files are not used; the toolkit obtains missing inputs on demand. A previously stored valid session can be reused. Verify authentication, fetch an unlocked puzzle, and run an implemented solver after upgrading.

### Run solutions

```sh
aoc run                         # Latest registered solution
aoc run --year 2023             # Latest registered day in 2023
aoc run --year 2023 --day 1      # Both parts of a specific day
aoc run --year 2023 --day 1 --part 2
aoc run --year 2023 --all        # All registered days in a year
aoc run --all                   # All registered solutions
```

### Watch mode

```sh
aoc watch                                  # Latest registered solution, then every change
aoc watch --year 2023 --day 1
aoc watch --year 2023 --day 1 --part 2
aoc watch --year 2023 --day 1 --test       # Run the solver's tests instead
```

`aoc watch` runs the selected puzzle once and again after source, fixture or configuration changes in the project. The year and day are resolved once and stay fixed. Changes are debounced (300 ms), unchanged content does not rerun, and a change during a run cancels that run and starts a fresh one. Compile errors, panics and failing tests keep watching. `Ctrl+C` stops the runner process tree and exits with status `130`.

Only startup may fetch a missing input. Later runs use the cache and never contact Advent of Code; if the input is missing, run `aoc fetch` for that day. Local progress is recorded, stars are not synced.

Restart `aoc` to apply changes to settings in `aoc.toml`. Files larger than 64 MiB are compared by size and modification time.

Ignored: `target/` and directories containing `CACHEDIR.TAG`, `.git`, `.aoc-toolkit`, `.env*`, `Cargo.lock`, the managed progress README, an `AOC_TOOLKIT_CACHE_DIR` inside the project, `puzzle.md`/`puzzle.html`/`puzzle.txt` and editor temporary files.

Limitations:

- Support is verified by automated tests with synthetic projects, not by hand on each platform. `Ctrl+C` shutdown is tested on Unix only, not on Windows.
- A solver or test that writes changing content into the project retriggers itself. Write generated files under `target/`.
- A change to `Cargo.lock` alone does not rerun.
- A file saved and restored within the debounce window does not rerun, even if the active build read the intermediate version. Save again to rerun.
- A background process that a solver leaves running after it returns is not stopped.
- Path dependencies outside the project root are not watched, and symlinked directories are not followed.
- Large trees can exceed Linux inotify limits, and network or virtual filesystems may not deliver notifications.

### Puzzle inputs

The global CLI downloads inputs on demand and stores them outside the project. Inputs are shared across projects and isolated by Advent of Code account identity.

| Platform | Default input cache |
| --- | --- |
| macOS | `~/Library/Caches/kyrboforge/aoc-toolkit/inputs` |
| Linux | `$XDG_CACHE_HOME/kyrboforge/aoc-toolkit/inputs` (defaults to `~/.cache/...`) |
| Windows | `%LOCALAPPDATA%/kyrboforge/aoc-toolkit/inputs` |

Input files are stored under `inputs/<account-id>/<year>/<day>.txt`. The toolkit remembers verified session-to-account associations using SHA-256 fingerprints, not raw session tokens, in a separate cache directory. Rotating a session token does not invalidate input files once the new session is associated with the same account.

The global CLI manages authentication and prepares inputs before launching the local runner. The runner receives the account-specific input directory, not the session token, and does not depend on the HTTP client or credential store. Known session associations and cached inputs can be used without a network request. A configured session token is still needed to select the account; a known cached binding does not prove that the token remains valid remotely.

All session-consuming commands (`run`, `fetch`, `auth status`, and `setup`) resolve the same effective session: environment `SESSION_ID`, then `SESSION_ID` in the nearest `.env`, then the system credential store. Invalid overrides fail closed rather than falling back to another account. The status command identifies the session source and cached account binding without displaying the token or contacting Advent of Code. Use `aoc auth status --verify` for explicit online verification. A locally recognized session is not proof of current server validity. Login and logout manage the credential store only; overrides remain active until removed or changed. An absolute `AOC_TOOLKIT_CACHE_DIR` can override the toolkit cache root for development and testing.

Fetch inputs without a project:

```sh
aoc fetch                         # Latest unlocked day of the current edition
aoc fetch --year 2025 --day 1       # Specific puzzle
aoc fetch --year 2025 --day 1 --force # Replace cached input after a successful download
aoc fetch --year 2025               # Latest unlocked day of that edition
aoc fetch --year 2025 --all         # All unlocked days of that edition
```

The command uses the Advent of Code unlock calendar (midnight UTC-5 in December). Editions 2015–2024 have 25 days; the current policy for 2025 onward is 12 days. Before the current year's event, specify an earlier year. Bulk fetching runs sequentially and stops on the first acquisition error, returning a nonzero exit status. The command reports whether each attempted input was cached or downloaded. All toolkit HTTP requests share a cross-process coordinator in the platform cache directory, independent of `AOC_TOOLKIT_CACHE_DIR`. Request starts are spaced by at least 60 seconds; calendar requests are additionally spaced by at least 15 minutes. Cooldowns persist across restarts. HTTP 429 and 403 impose at least 15 minutes of backoff, honoring a longer valid `Retry-After`. No automatic retry is performed; a deferred request must be retried manually. Cache hits do not need the network lock. Use `--force` to refresh a single input while preserving the previous cached copy if a download fails. Combining `--all` and `--force` is rejected. Forced downloads obey the same limits. Keep inputs and credentials private; never publish them in version control.

### Request recovery

Before each request the coordinator records that its outcome is not yet saved, and clears that mark afterwards together with any server backoff. If the save fails, or the process is interrupted or crashes during a request, the mark stays and every later `aoc` process refuses to send requests. It does not expire, because a server-requested backoff may have been lost. Fix the cause, check the site in your browser and wait out any limit it reports, then run `aoc recover-requests` in an interactive terminal and type `yes`. Recovery is refused until 15 minutes after the unfinished request, sends nothing and keeps every saved cooldown. A longer `Retry-After` that could not be saved is not restored.

## Progress tracking (0.1.0-alpha.4)

The development CLI records local part outcomes after `aoc run`. Use `aoc progress` to view the current edition, `aoc progress --year 2025` for a specific edition, or `aoc progress --all` for all editions. To refresh verified stars for one edition, add `--sync`.

Use `aoc progress --all --readme --dry-run` to preview the Markdown. See [progress tracking and README export](docs/progress.md) for the opt-in settings and managed section markers.

## Answer submission

Live submission is disabled in this build pending the release safety gates.
Use the puzzle page in your browser. `aoc submit --year Y --day D --part P`
and `aoc run --year Y --day D --part P --submit` print that URL before any
solver or prompt runs.

`aoc submit history --year Y` shows account-specific attempts and cooldowns
without displaying answers. The stored data can still reveal them: numeric
bounds give rejected integer guesses exactly. After checking an uncertain attempt on the puzzle
page, use `aoc submit reconcile --year Y --day D --part P` to release its
hold. It uses hidden answer entry and shows the exact answer, account and
puzzle part. Enter the four-digit code shown with each review to confirm.
The CLI and TUI use the same code prompt for reconciliation and for live
submission when enabled. The TUI rejects paste events reported by the
terminal. Use `--prompt` for hidden entry because `--answer` can expose the
answer in shell history or process listings.
See the [submission guide](docs/submission.md) for limits and storage details.

## Terminal UI

Run `aoc` from an Advent of Code project to open the interactive dashboard.
`aoc tui` is the explicit equivalent. Both stdin and stdout must be terminals
for the automatic launch; without a terminal or in a CLI-only build, bare
`aoc` prints help and exits successfully. Explicit CLI commands, including
`aoc --help` and `aoc --version`, never open the TUI.

Outside a project, the welcome screen offers initialization in the current
directory (`i`, then `y`; `h` adds the optional privacy Git hooks) using the
default Rust scaffold and inferred package name. Quit with `q` or use
`aoc init --help` for custom initialization options.
Invalid existing project configurations still produce an error.

The dashboard shows the edition
summary, the latest unlocked puzzle, verified stars, and the last run from
this session. Browse the calendar for solver registration, local outcomes,
and the selected puzzle's input cache status.

| Keys | Action |
| --- | --- |
| Tab / t | Switch between dashboard and puzzles / jump to the latest puzzle from the dashboard |
| ← / → | Change year from the day list |
| ↑ / ↓ | Select a day or part |
| Enter / Esc | Open day details / return to the day list |
| Ctrl+K or : | Command palette with the current screen's actions |
| , / a | Settings / Support Advent of Code |
| t / T in puzzles | Run native tests / show the last test result |
| W / D | Start or stop watch mode / open the watched result |
| S / H | Submit answer (browser fallback while live submission is disabled) / submission history |
| r / Enter in details | Run both parts from the day list, or the selected part in details |
| R / d | Rerun the shown result, or else the last run or test (same day and parts) / reopen the result or diagnostics |
| f / F | Fetch the selected unlocked puzzle's input / force refresh from Advent of Code |
| c / 1 / 2 | Copy the selected available answer / copy a specific part (result or day cards) |
| n, then y | Create and register a solver for an unlocked day |
| o | Open the selected puzzle in the browser |
| u / s | Reload local project data / refresh verified stars for the year |
| b | Open the benchmark workspace for the selected puzzle (dashboard, day list, parts, result) |
| l | Open the live Console for solver and test output |
| x | Cancel registry loading, solver execution or tests |
| ? / q | Show help / quit |

Registry loading and solver runs use the configured local Cargo runner and run
in the background. Cancellation stops the Cargo process tree during planning
or execution. An input request already in flight may take until its timeout.
The scrollable result shows outcomes, measured times, solver answers, and
compiler diagnostics. On the result screen, `c` copies an available answer
to the system clipboard. When both answers are shown, `1` and `2` copy the
corresponding part. On Linux, paste while the TUI is open if there is no
clipboard manager to keep the selection after exit.

If the result tells you to update the runner, update `aoc-toolkit` in the
solver package's `Cargo.toml` to a version that supports execution report v2.
Use the runner manifest path configured in `aoc.toml` and keep
`default-features = false` and `features = ["runner"]`. For a crates.io
dependency, update the project's lockfile with
`cargo update --manifest-path <runner-manifest> -p aoc-toolkit`. For a Git or
local dependency, update its revision or checkout instead. Rerun the same day
to see the answer. Existing solutions and settings can stay in place.

Answers are transferred through a temporary execution report and are not saved
in the project's progress or README. The TUI saves progress through the same
store as the CLI, including an opted-in README refresh after a run.

The account and cache indicators use local data. Opening the TUI does not
verify the session over the network. Running a solver or pressing `f` can fetch its input.
Press `F` to explicitly refresh the selected input, even if cached.
`s` explicitly requests a star refresh. `aoc tui --demo` works offline with
sample data and requires no project. See the [execution report guide](docs/structured-execution.md)
for compatibility and cancellation behavior.
See the [TUI guide](docs/tui.md) for all shortcuts, mouse support, saved settings,
calendar markers, and terminal compatibility.

## Benchmarking

Measure parse and execute timings for registered solvers locally without submitting answers or modifying progress:

```sh
aoc bench                         # Latest registered day (both parts)
aoc bench --year 2025 --day 1     # Both parts of 2025 day 1
aoc bench -y 2025 -d 1 -p 2       # Part 2 only
aoc bench --all                   # All registered solutions
aoc bench --iterations 200 --warmup 20
```

Each selected part runs `--warmup` untimed iterations (default `10`, range `0`–`10000`) followed by `--iterations` measured iterations (default `100`, range `1`–`100000`) with a fresh solver instance and pre-cloned input per iteration. `parse` and `execute` are timed separately; answers are checked for consistency across iterations and never reported.

Parts are benchmarked independently: a failure in one part (panic, answer mismatch, or measurement error) does not skip other parts or days, though partial samples of a failed part are discarded. Pressing `Ctrl+C` (including during compilation) stops the runner process tree, cleans up temporary report files, and exits with status `130`.

By default each successful or partially failed measurement is saved as an answer-free summary under `.aoc-toolkit/benchmarks/<language>/runs/` and compared with the previous comparable run; pass `--no-history` to skip both. Inspect and compare saved runs offline:

```sh
aoc bench history -y 2025 -d 1 --limit 5
aoc bench compare                          # newest run vs previous comparable run
aoc bench compare --baseline <ID> --target <ID> --allow-incomparable
```

Generated projects already ignore `/.aoc-toolkit/`; in an existing project add it to `.gitignore` yourself, because the toolkit never edits an existing `.gitignore`. Answers, inputs, tokens, `stdout`/`stderr`, panic payloads, environment, usernames, hostnames, remote URLs and absolute paths are never stored. In the TUI, press `b` on a puzzle to open the benchmark workspace (run, history, compare and trend tabs); `aoc tui --demo` uses synthetic in-memory history. See [benchmark history](docs/benchmark-history.md) for flags, exit codes (`3` means measurements succeeded but history could not be saved), shortcuts and limits.

Any I/O inside a solver (file reads, `stdin`/`stdout`/`stderr` printing, network calls, sleeping, or environment access) is included in the measured workload and can distort results; keep solvers pure and leave input reading outside the solver. See [the benchmarking guide](docs/benchmarking.md) for output details, failure metadata, and caveats.

## Cargo features

| Feature | Purpose |
| --- | --- |
| No default features | Minimal Rust solver contracts and registry |
| `client` | Authentication, HTTP and account-specific global input caching |
| `runner` | Local Rust solution execution, independent of authentication and HTTP |
| `cli` | Global aoc executable, project configuration and adapters |
| `tui` (default) | Interactive terminal frontend, including the `cli` feature |

## Development roadmap

- [x] Rust solver contracts and registry
- [x] Local Rust runner and global CLI delegation
- [x] Cross-platform build and test matrix
- [x] Project initialization and day scaffolding
- [x] Desktop authentication, global input caching and fetch (manual platform limits above)
- [x] Progress tracking and benchmarking
- [ ] Interactive terminal UI
- [ ] Additional language adapters

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), [architecture](docs/architecture.md) and [language support](docs/language-support.md). Release history is available in [GitHub Releases](https://github.com/KyrboForge/aoc-toolkit/releases).

## ❤️ Acknowledgements

A huge thank you to [Eric Wastl](https://was.tl/) for creating and maintaining [Advent of Code](https://adventofcode.com/). The creativity, care and countless hours behind the puzzles are what make this tradition so special. Thank you for giving developers around the world something to look forward to every December.

A special thank you to [@UncleScientist](https://github.com/UncleScientist) and [aoclib-rs](https://github.com/UncleScientist/aoclib-rs). Discovering that project inspired me to start building my own Advent of Code solutions and tooling. AoC Toolkit was later extracted from that personal project into a standalone toolkit for others to use.

Neither project would have been possible without the inspiration and work of this community.

If you enjoy Advent of Code and are able to do so, please consider [supporting Eric directly](https://adventofcode.com/support). ❤️

## License

[MIT](LICENSE).

### Test puzzle examples

```bash
aoc test
aoc test --year 2026 --day 1
aoc test --year 2026 --day 1 --part 2
aoc test --year 2026 --all
aoc test --all
```

The test command uses the registered solver selection (like `aoc run`) but
does not authenticate with Advent of Code or fetch puzzle inputs. Cargo may
resolve Rust dependencies in the usual way. Tests run in Cargo's test profile.
New solvers include `task1` and `task2` tests in the same `mod tests`
with a shared `INPUT`. Fill in the public example and expected answers,
then remove the corresponding `#[ignore]` attributes. Add additional
tests such as `task1_edge_case` and separate inputs whenever needed.
Part-specific selection recognizes these names and legacy `task_1` /
`task_2`, `test_part1_*` / `test_part2_*`, and `part1` / `part2`
variants. Day-wide selection runs every test in that day's module.
No tests and ignored-only selections are not successful test runs.
The generator is embedded in the installed CLI; update or reinstall that
binary before creating new days. Already created solver files are never
overwritten; add example tests manually to those files.
In the puzzle picker, press `t` to test the selected day or part, `T` to
reopen its latest report, `R` in the report to repeat it, or `x` to cancel.
