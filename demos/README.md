# Reproducible demos

Terminal recordings and screenshots are generated from the real `aoc` binary against a
throwaway sandbox with invented data. Nothing here needs an Advent of Code account.

## Tools

Only recording needs these; building, testing and `setup.sh` do not.

| Tool | Version | Install |
| --- | --- | --- |
| [VHS](https://github.com/charmbracelet/vhs) | 2.0.0 tested; needs `Wait` (0.9.0 or newer) | `brew install vhs` or the project releases |
| [ffmpeg](https://ffmpeg.org/download.html) | any recent release | `brew install ffmpeg` or your package manager |
| [ttyd](https://github.com/tsl0922/ttyd) | optional: VHS 2.0.0 runs without it; older VHS needs 1.7.4 or newer | `brew install ttyd` or the project releases |
| [gifsicle](https://www.lcdf.com/gifsicle/) | optional: optimizes GIFs | `brew install gifsicle` or your package manager |

The tapes also expect the JetBrains Mono font. Dependencies of this repository must already
be in Cargo's cache (`cargo fetch --locked`), because the sandbox builds offline.

## Recording

```sh
demos/record.sh                      # all tapes
demos/record.sh workflow benchmark   # selected tapes
```

The script acquires a recording lock at `docs/assets/.record.lock` before building the
release binary offline. It creates and removes a fresh sandbox for each tape. GIFs go to
`docs/assets/demos/` and screenshots go to `docs/assets/screenshots/`. A session killed
with `SIGKILL` leaves the empty lock directory behind; once no recording is running, remove
it with `rmdir docs/assets/.record.lock`.

After each tape, `record.sh` runs `gifsicle -O3 --lossy=80 --colors 128` on every GIF the
tape writes and prints the size before and after. Without gifsicle it warns, skips the
pass and keeps the raw VHS output. Nothing is uploaded: the `vhs publish` hint in VHS's
output is not used.

To explore a sandbox by hand, build the binary and start a clean shell:

```sh
cargo build --locked --offline
demo_dir=$(demos/setup.sh "$PWD/target/debug/aoc") &&
  env -i PATH="$PATH" TERM="${TERM:-xterm-256color}" LANG="${LANG:-C}" \
    AOC_DEMO_DIR="$demo_dir" bash --noprofile --norc
```

Inside that shell, source the environment and enter the synthetic project:

```sh
. "$AOC_DEMO_DIR/env.sh" && cd "$AOC_DEMO_DIR/aoc-demo" && aoc progress --year 2024
exit
```

`setup.sh <aoc-binary>` prints the new sandbox path to stdout and sends build output to
stderr. It removes the sandbox if setup fails. After manual exploration, run
`rm -rf -- "$demo_dir"` from the original shell to remove the directory returned by setup.

## Real-terminal screenshots

`demos/capture.py` drives the real `aoc tui` in a sandbox over a PTY and renders PNGs. It
needs `pip install pyte pillow`; it contacts no network and removes its sandbox.

```sh
python3 demos/capture.py --list
python3 demos/capture.py --binary target/debug/aoc --all --out-dir docs/assets/review/after
```

`--all` covers every scenario at 50x20, 100x30, 120x38 and 200x50 (about 190 PNGs per run, several MB). Only a representative set of 16 before and 16 after PNGs (eight views at 50x20 and 100x30) is committed; regenerate the full matrix locally and do not commit it. Use `--scenario` and
`--size` to narrow it, and `--dump-text` to print the screen text.

## Isolation boundary

- Inside the sandbox, a synthetic session takes precedence over other session sources.
  HOME, XDG directories, temporary files and the AoC Toolkit cache use sandbox paths.
- Cargo and rustup share your usual homes. Build processes can read their configuration
  and credentials files. A local copy of the toolkit keeps the checkout path out of
  normal build output.
- Cargo runs offline in the sandbox. HTTP proxy variables point to a closed local port
  and are advisory. Processes still run as your user with normal filesystem access.
  The sandbox provides neither OS-level network isolation nor protection against hostile
  local users. Use a container or VM with networking disabled for hard isolation
  guarantees.

## Sandbox contents

All puzzle data is invented. Fixed fixtures live in `fixtures/`; run state is produced by
real `aoc` commands.

| Edition 2024 | State |
| --- | --- |
| Day 1 | successful run, passing tests, two verified stars |
| Day 2 | part 2 panics, one test fails, one star earned and one missing |
| Day 3 | registered solver, never run |
| Day 4 | no solver |
| Day 5 onwards | stars unknown |

Three fixed benchmark records for day 1 show part 1 getting faster and part 2 slower. They
are not measurements of your machine. Durations printed by `aoc run` are live and will
differ between recordings.

## Tapes

Durations and sizes are measured from the committed GIFs (1100x700, 20 fps, Catppuccin
Mocha terminal theme, optimized with gifsicle). A few seconds of hidden setup precede each
visible scene, so nothing idle is recorded.

| Tape | Shows | Data | Length | Size (KiB) |
| --- | --- | --- | --- | --- |
| `hero` | dashboard, calendar browsing, day 1 opened and run, result screen for both parts | sandbox, edition 2024 | 12.4 s | 161 |
| `watch` | `W` watch mode: a hidden edit fixes day 2, so a panic turns into `Ran OK` | sandbox, edition 2024 | 10.3 s | 105 |
| `benchmark` | benchmark run, history, comparison (part 1 faster, part 2 slower) | sandbox, edition 2024 | 11.3 s | 170 |
| `submit` | `S` shows "Submit in your browser": the browser fallback, no request | sandbox, edition 2024 | 8.2 s | 101 |
| `quickstart` | `init`, `new`, `run` | sandbox | 14.2 s | 51 |
| `workflow` | run, tests, a panic | sandbox, edition 2024 | 14.7 s | 373 |
| `themes` | `catppuccin`, `terminal`, `mono` | sandbox, edition 2024 | 7.3 s | 106 |

The goals are 10-15 s and 5 MB or less for the hero, and 3 MB or less for the others.
The hero also writes `docs/assets/screenshots/hero.png`.

In project mode the dashboard shows the year selected on Puzzles, so each tape hides the
Puzzles navigation to edition 2024 and day 1 before the visible scene.

- `watch` hides a detached background job that copies `src/2024/day2.rs` aside, applies a
  one-line fix 8 s later and restores the original after 20 s. It touches only the
  sandbox copy, never `demos/fixtures`. The edit is timing-based, so a very slow machine
  may need the delay raised.
- `benchmark` turns Record off before starting, so the history remains the three fixed
  fixture records. A recorded live run would add a row with a real date and your machine.
- `submit` must never press Enter on the dialog: Enter opens the puzzle page in the real
  system browser. Live submission is disabled in this build and the scene advertises only
  the fallback.
- `quickstart` hides two steps: copying `Cargo.lock` so Cargo resolves offline, and
  writing the solution (the invented day 1 solver is copied in). Its `init` output shows
  the random sandbox path under `/tmp`, never a home path.
- `themes` restarts the TUI per theme with `AOC_THEME`, and waits briefly after each
  launch because the previous screen can still match `Dashboard`.

Shared appearance is defined in `settings.tape`. The TUI writes to the system clipboard
and never reads it. VHS `Paste` reads the clipboard, so keep it and paste shortcuts out
of tapes. Copy commands or the TUI copy keys (`1`, `2` and `c` on a run result
screen) overwrite the user's clipboard. `c` in the benchmark workspace opens comparison.

Remaining caveats: durations printed by `aoc run` are live; the browser fallback has been
checked only without pressing Enter. `record.sh` builds
the binary before any tape runs, so `WaitTimeout` (60 s) covers only TUI waits.

## Publishing media

All output remains provisional until the UX work in issue #89 is complete and the
maintainer has visually approved it. Do not treat it as release media before then.

Review every recording and screenshot by eye before publishing:

- watch every GIF and open every screenshot, checking for names, home paths and anything
  else private;
- confirm the intended screen is visible (re-check after TUI changes);
- keep the hero GIF at 5 MB or less and check durations against the table above.

`cargo test --locked --all-features --test demo` checks the sandbox states, determinism and
isolation. It does not run VHS.
