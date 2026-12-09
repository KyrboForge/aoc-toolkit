# Watch mode

From a toolkit project:

```sh
aoc watch                              # Latest registered solution
aoc watch --year 2025 --day 1
aoc watch --year 2025 --day 1 --part 2
aoc watch --year 2025 --day 1 --test    # Run unit tests instead of the solver
```

Watch runs the target once and again after source, fixture, or configuration changes. The year, day, and part stay fixed once resolved. File changes are debounced for 300 ms. A save that leaves content unchanged does not trigger a run. A change during a run cancels it and schedules a fresh execution. Compile errors, solver panics, and failing tests leave watch running. `Ctrl+C` stops the active runner process tree and exits with status `130`.

Only startup can acquire a missing input. Later executions use the prepared cache and make no Advent of Code requests. If the cached input is missing, [fetch it separately](cli.md#fetch-inputs). Watch records local run progress without syncing verified stars. Restart `aoc` to apply changes to `aoc.toml` settings.

To watch in the terminal interface, see [TUI watch controls](tui.md#watch-mode) and the [live console](tui.md#live-console).

## Ignored paths

Watch ignores `target/`, directories containing `CACHEDIR.TAG`, `.git`, `.aoc-toolkit`, names starting with `.env` (such as `.env`, `.env.local` and `.envrc`), `Cargo.lock`, the managed progress README, a configured cache directory inside the project, `puzzle.md`, `puzzle.html`, `puzzle.txt`, and common editor temporary files.

## Limits

- Synthetic project tests cover watch behavior. Manual verification across platforms remains pending. Automated `Ctrl+C` shutdown tests cover Unix.
- Solvers and tests that write changing files under the project can retrigger themselves. Place generated output under `target/`.
- Files larger than 64 MiB use size and modification time to detect changes.
- A file saved and restored within the debounce window does not trigger a run, even if an active build read the intermediate version. Save a changed version again to rerun.
- Watch only cancels active executions. Background processes a solver leaves after it returns can remain running.
- Path dependencies outside the project root and symlinked directories are outside the watch scope.
- Large trees can exceed Linux inotify limits. Network or virtual filesystems may fail to deliver notifications.
