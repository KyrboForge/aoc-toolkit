# Maintainer live validation

This procedure lets a maintainer send **one** real submission from a local
debug build, to check the parts that synthetic tests cannot. It does not enable
live submission for anyone else. It is for a human maintainer: automated agents
and CI must not build this binary for use, run it or confirm a submission.

## How the opt-in works

Live submission is compiled in only with the custom compiler flag
`--cfg aoc_live_submission`. It is not a Cargo feature, so `--all-features` and
default builds stay disabled, and nothing can switch it on at runtime. With the
flag, the build fails if:

- debug assertions are off, as in any standard release build, including a plain
  `cargo install`;
- `AOC_TOOLKIT_MAINTAINER_CONTACT` is unset or blank;
- the library's unit tests are being compiled, so `cargo test` fails.

CI tests that normal builds are disabled and checks that a release build with
the flag does not compile.

The flag guards against enabling submission by accident, not against someone
changing the build. Forcing debug assertions on in a release profile,
`cargo install --debug` or compiling a single integration test would all get
past it, as would editing the code.

The HTTP policy and every submission safeguard are the same as in any other
build. The CLI and TUI both require an interactive terminal and the four-digit
code shown with each submission or reconciliation review. The TUI rejects
paste events reported by the terminal. A code pasted after it is shown arrives
as ordinary input in the CLI and in the TUI on terminals without bracketed paste.

## Before building

Stop if any of these is not true.

- [ ] You reviewed the gates and unverified assumptions in
      [Before live submission](submission.md#before-live-submission) and decided
      to run this one validation.
- [ ] You reviewed the current Advent of Code rules and automation guidance.
- [ ] CI is green on the commit you will build, and your checkout is clean.
- [ ] You have a puzzle part that you solved yourself, with an answer you have
      reason to believe is right, and that your account has **not** submitted.
      Use a non-final day. Part 1 is simplest.
- [ ] You have a solution project with `[progress.readme] enabled = true`
      (see [progress](progress.md)) and `update_on_sync` not set to `false`.

## Build

Set both variables on this one command. Do not export them: solver builds
started from the same shell would inherit the flag.

```sh
RUSTFLAGS="--cfg aoc_live_submission" \
AOC_TOOLKIT_MAINTAINER_CONTACT="<monitored contact URL or email>" \
cargo build --locked --bin aoc --target-dir target/live-validation
```

In PowerShell, set both with `$env:`, build, then remove both with
`Remove-Item Env:RUSTFLAGS, Env:AOC_TOOLKIT_MAINTAINER_CONTACT`.

The binary is `target/live-validation/debug/aoc`. Run it by its full path from
the solution project. It uses your usual session, history and progress files.

## Smoke test

Below, `aoc` means that binary, and `Y`, `D`, `P` are the chosen part.

1. - [ ] `aoc auth status --verify` reports an authenticated session.
2. - [ ] `aoc progress --year Y --sync`, once. The part is not shown as earned.
     Note the "last synced" timestamp.
3. - [ ] Note `next_progress_at` in the request state file:
     `~/Library/Caches/kyrboforge/aoc-toolkit/network/state.json` on macOS,
     `~/.cache/kyrboforge/aoc-toolkit/network/state.json` on Linux (under
     `$XDG_CACHE_HOME` if set), or
     `%LOCALAPPDATA%\kyrboforge\aoc-toolkit\network\state.json` on Windows.
     Only calendar requests change this value.
4. - [ ] Wait at least a minute. Then run
     `aoc submit --year Y --day D --part P --prompt` and type your answer.
     Check the account, edition, day, part and answer in the confirmation
     before typing the four-digit code shown. If anything is wrong, press
     Enter with a blank response to cancel.
5. - [ ] The result is `Correct`. For any other result, go to
     [If the result is not Correct](#if-the-result-is-not-correct).
6. - [ ] The command reports the README update, and the managed section shows
     the new star.
7. - [ ] `aoc submit history --year Y` lists one `Correct` attempt for the part
     and shows no answer.
8. - [ ] `aoc progress --year Y`, **without** `--sync`, shows the star earned
     and the same "last synced" timestamp as step 2.
9. - [ ] `aoc tui` shows the star earned. Do not press `s`.
10. - [ ] Run the step 4 command again with the same answer. It must refuse
      because the part already has a verified star, **before** showing a
      confirmation. If a confirmation appears, do not type the code: the check
      failed.
11. - [ ] `next_progress_at` still has the value from step 3.
12. - [ ] The puzzle page in your browser shows the star.

Then delete the enabled binary:

```sh
rm -rf target/live-validation
```

The final-day assumptions and the other response wordings stay unverified after
this test.

### If the result is not Correct

Do not submit again. Note the result category, check the puzzle page in your
browser, and, if the toolkit reports uncertain delivery, use
`aoc submit reconcile` as described in [answer submission](submission.md). If
the toolkit says requests are unfinished, see
[request recovery](../README.md#request-recovery). Record the run as failed.

## What is tested only synthetically

Incorrect, too high, too low, rate limits, timeouts, redirects, dropped
connections and other ambiguous outcomes are covered by mock responses in the
test suite. Never submit a wrong answer on purpose or try to trigger a server
limit.

Running the solver as part of submission (`--submit`, or `aoc submit` without an
answer) is not part of this test and is likewise covered only synthetically.

## Record

Post only this to [#61](https://github.com/KyrboForge/aoc-toolkit/issues/61):

```text
Date:
Commit:
OS and architecture:
Edition / day / part:
Result category:
Checks 1–12 (pass/fail):
Notes:
```

Never include the answer, the account ID, the session, puzzle input or text,
response bodies, terminal output, screenshots or local state files. Your
terminal scrollback shows the answer.
