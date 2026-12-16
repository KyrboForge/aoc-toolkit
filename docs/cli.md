# CLI reference

| Command | Purpose and options |
| --- | --- |
| `aoc`, `aoc tui` | Open the [terminal interface](tui.md). |
| `aoc init`, `aoc new` | Initialize a project and register a solver. See [Rust projects](rust-projects.md). |
| `aoc run` | Execute registered solvers. See [Run solvers](#run-solvers). |
| `aoc test` | Run solver unit tests. See [Rust projects](rust-projects.md#test-puzzle-examples). |
| `aoc fetch` | Prepare inputs with or without a project. See [Fetch inputs](#fetch-inputs). |
| `aoc setup`, `aoc auth`, `aoc browser` | Set up a session and manage [authentication and optional browser integration](authentication.md). |
| `aoc watch` | [Rerun on changes](watch.md). |
| `aoc bench` | [Measure solver timings](benchmarking.md) or inspect [saved runs](benchmark-history.md). |
| `aoc progress` | Read or sync verified stars and [export progress](progress.md). |
| `aoc submit` | Print the puzzle URL or manage [local submission history](submission.md). |
| `aoc privacy` | [Audit Git content and set up guards](privacy.md). |
| `aoc recover-requests` | [Recover request coordination](responsible-automation.md#request-recovery) after an interrupted request. |

Pass `--help` after a command or subcommand to see the options supported by your installed build.

## Run solvers

Inside a toolkit project:

```sh
aoc run                         # Latest registered solution, both parts
aoc run --year 2025             # Latest registered day in that edition
aoc run --year 2025 --day 1      # Both parts of a specific day
aoc run --year 2025 --day 1 --part 2
aoc run --year 2025 --all        # All registered days in that edition (cached inputs only)
aoc run --all                   # All registered solutions (cached inputs only)
```

Use `-y`, `-d`, and `-p` as short forms. `--all` conflicts with `--day` and `--part`. Combining an explicit year with a part also requires a day. The CLI prepares inputs before starting execution and saves reported [local outcomes](progress.md#local-progress). Only `--submit` can send an answer, after an interactive confirmation. See [Answer submission](submission.md).

A selection of several days (`--all`) uses cached inputs only on `main`: it never downloads, and fails with an error naming the first missing day. Run `aoc fetch` first. A single selected day may still download a missing input once, subject to the [request limits](responsible-automation.md#caching-and-request-limits). Release `0.1.0-beta.1` prepared missing inputs for multi-day selections sequentially; that behavior changed on `main` and ships in the next release.

## Fetch inputs

```sh
aoc fetch                              # Latest unlocked day of the current edition
aoc fetch --year 2025                   # Latest unlocked day of that edition
aoc fetch --year 2025 --day 1
aoc fetch --year 2025 --day 1 --force    # Refresh a single input
aoc fetch --year 2025 --all             # List missing unlocked days; download at most one
```

Use `-y` and `-d` as short forms. The unlock calendar uses midnight UTC−5 in December. Editions 2015–2024 have 25 days. The calendar uses 12 days from 2025 onward. Before the current year's event, specify an earlier year.

The command reports whether each input came from cache or was downloaded.

On `main`, `aoc fetch --all` is a deliberate, partial operation. It reuses cached inputs, lists the missing unlocked days, and needs a locally verified account, an interactive terminal and a typed `yes`. It then downloads at most one missing day per invocation; every other missing day is reported as **not attempted**. The summary shows cached, downloaded, failed and not-attempted counts. The command exits `0` only when every selected day is cached or downloaded. Any failed, deferred or not-attempted day, a declined confirmation, or a non-interactive run exits nonzero, and a non-interactive or declined run sends no request. Run the command again to fetch the next missing day; the shared [request limits](responsible-automation.md#caching-and-request-limits) still apply, so a run can also be deferred by a saved cooldown.

The attempt is not guaranteed to be exactly one HTTP request. Identifying an account that has no local binding can itself make a request, and the request coordinator can defer the download before anything is sent. Release `0.1.0-beta.1` instead downloaded all unlocked days sequentially and stopped at the first error; the one-download behavior is on `main` and ships in the next release.

`--all` conflicts with `--day` and `--force`. A forced refresh follows the same [request policy](responsible-automation.md) and preserves the existing file if the refresh fails.
