# Reproducible demos

Terminal recordings and screenshots are generated from the real `aoc` binary against a
throwaway sandbox with invented data. Nothing here needs an Advent of Code account.

## Tools

Only recording needs these; building, testing and `setup.sh` do not.

| Tool | Version | Install |
| --- | --- | --- |
| [VHS](https://github.com/charmbracelet/vhs) | 0.9.0 or newer (`Wait`) | `brew install vhs` or the project releases |
| [ttyd](https://github.com/tsl0922/ttyd) | 1.7.4 or newer | `brew install ttyd` or the project releases |
| [ffmpeg](https://ffmpeg.org/download.html) | any recent release | `brew install ffmpeg` or your package manager |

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

| Tape | Shows | Data | Target length |
| --- | --- | --- | --- |
| `dashboard` | dashboard and help | built-in sample data (`aoc tui --demo`) | 10-15 s |
| `quickstart` | `init`, `new`, `run` | sandbox | 15-25 s |
| `workflow` | run, tests, a panic | sandbox, edition 2024 | 15-20 s |
| `benchmark` | history and comparison | sandbox, edition 2024 | 10-15 s |
| `themes` | `catppuccin`, `terminal`, `mono` | sandbox, edition 2024 | 5-10 s |

`dashboard` uses `--demo`. In project mode the dashboard shows the year selected on
Puzzles, so the 2024 fixtures can drive it too.

`quickstart` hides two steps: copying `Cargo.lock` so Cargo resolves offline, and writing
the solution (the invented day 1 solver is copied in).

Shared appearance is defined in `settings.tape`. The TUI writes to the system clipboard
and never reads it. VHS `Paste` reads the clipboard, so keep it and paste shortcuts out
of tapes. Copy commands or the TUI copy keys (`1`, `2` and `c` on a run result
screen) overwrite the user's clipboard. `c` in the benchmark workspace opens comparison.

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
