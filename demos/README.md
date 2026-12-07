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

The script builds the release binary, creates a fresh sandbox for each tape in
`/tmp/aoc-toolkit-demo` (override with an absolute `AOC_DEMO_DIR`), and writes GIFs to
`docs/assets/demos/` and screenshots to `docs/assets/screenshots/`.

To explore a sandbox by hand:

```sh
cargo build --locked
demos/setup.sh /tmp/aoc-toolkit-demo "$PWD/target/debug/aoc"
bash --norc
. /tmp/aoc-toolkit-demo/env.sh && cd /tmp/aoc-toolkit-demo/aoc-demo
aoc progress --year 2024
```

Source `env.sh` only in a disposable shell: it replaces `HOME`, the cache location and the
session. Sandbox paths may contain only letters, digits, `/ . _ -`. The script deletes an
existing directory only if it created it.

## Isolation

- A fake `SESSION_ID` takes precedence over `.env` and the OS credential store.
- Cache, `HOME`, XDG directories and temporary files live inside the sandbox.
- HTTP proxies point at a closed local port and Cargo runs offline.
- Cargo and rustup keep using their usual homes.
- A copy of this checkout inside the sandbox keeps your paths out of build output.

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

In project mode the TUI dashboard always shows the current edition, so the 2024 fixtures
cannot drive it; that is why `dashboard` uses `--demo`.

`quickstart` hides two steps: copying `Cargo.lock` so Cargo resolves offline, and writing
the solution (the invented day 1 solver is copied in).

Shared appearance is defined in `settings.tape`. Do not add the keys `1`, `2` or `c` to a
run result screen: they copy to your real system clipboard.

## Publishing media

Before committing generated files:

- watch every GIF and open every screenshot, checking for names, home paths and anything
  else private;
- confirm the intended screen is visible (re-check after TUI changes);
- keep the hero GIF at 5 MB or less and check durations against the table above.

`cargo test --locked --all-features --test demo` checks the sandbox states, determinism and
isolation. It does not run VHS.
