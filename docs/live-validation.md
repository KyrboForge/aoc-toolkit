# Maintainer live validation

This checklist is for a **human maintainer**. It sends **one** real submission
from a local debug build to check what synthetic tests cannot. It does not
enable live submission for anyone else. Automated agents and CI must never
build this binary for use, run it, hold the credentials for it or confirm a
submission. Activation is a separate decision; see the
[activation plan](submission-activation.md).

## How the opt-in works

Live submission is compiled in only with the custom compiler flag
`--cfg aoc_live_submission`. It is not a Cargo feature, so `--all-features` and
default builds stay disabled, and nothing can switch it on at runtime. With the
flag, the build fails if:

- debug assertions are off, as in any standard release build, including a plain
  `cargo install`;
- no valid maintainer contact is available: either a valid build-time
  `AOC_TOOLKIT_MAINTAINER_CONTACT`, or a valid source contact (currently GitHub Issues,
  [#107](https://github.com/KyrboForge/aoc-toolkit/issues/107));
- the library's unit tests are being compiled, so `cargo test` fails.

CI checks that normal builds are disabled and that a release build with the
flag does not compile. The flag guards against enabling submission by accident,
not against someone changing the build: forcing debug assertions in a release
profile, `cargo install --debug` or editing the code would get past it.

The HTTP policy and every submission safeguard are identical in this build. The
CLI and TUI require an interactive terminal and the four-digit code shown with
each review. A code pasted after it is shown arrives as ordinary input in the
CLI and in the TUI on terminals without bracketed paste.

## Stop conditions

Stop immediately, do not retry, and record the run as failed if any of these
happens:

- a prerequisite below is not true;
- the confirmation shows an account, edition, day, part or answer you did not
  intend;
- the result is anything other than `Correct`, the toolkit reports uncertain
  delivery, a cooldown, rate limiting, a redirect, or unfinished requests;
- any step expects a second submission, a wrong answer or a repeated request.

**Never manufacture evidence.** Do not submit a wrong or repeated answer on
purpose, trigger a rate limit, or loop requests to observe server behavior.
Incorrect, too high, too low, cooldown, timeout, redirect and dropped-connection
outcomes are covered only by mock responses. Final-day behavior and other
response wordings stay unverified after this test. Running the solver as part of
submission (`--submit`) is likewise not tested here.

## Prerequisites

Stop if any of these is not true.

- [ ] **Approved contact.** The approved public maintainer contact (GitHub Issues) is
      the source default, and you have confirmed it is reachable and that you
      monitor it. `cargo test --lib release_contact` passes. A build-time
      override must also be a public, monitored contact.
- [ ] **Policy evidence.** You read the current official Advent of Code
      [About](https://adventofcode.com/about) page and the automation FAQ on the
      official community wiki, and you decided programmatic submission is
      acceptable. Record the date and your conclusion; the toolkit repository
      does not contain official text on programmatic submission.
- [ ] You reviewed [Before live submission](submission.md#before-live-submission)
      and decided to run this single validation.
- [ ] CI is green on the commit you build, and your checkout is clean.
- [ ] You use an **isolated build** (`--target-dir target/live-validation`) and
      confirm that the session you will use belongs to the **account you intend**
      (step 1). Use your own account only.
- [ ] You picked **one puzzle part you solved yourself**, with an answer you
      have reason to believe is right, that your account has **not** submitted.
      Use a non-final day; Part 1 is simplest.
- [ ] `AOC_TOOLKIT_CACHE_DIR` is unset in your shell, so the session, history
      and the request state file in step 3 come from the platform cache.
- [ ] You have a solution project with `[progress.readme] enabled = true`
      (see [progress](progress.md)) and `update_on_sync` not `false`.

## Build

Set the variables on this one command. Do not export them: solver builds
started from the same shell would inherit the flag. Omit
`AOC_TOOLKIT_MAINTAINER_CONTACT` to use the approved source contact (GitHub Issues).

```sh
RUSTFLAGS="--cfg aoc_live_submission" \
AOC_TOOLKIT_MAINTAINER_CONTACT="<monitored contact URL or email>" \
cargo build --locked --bin aoc --target-dir target/live-validation
```

In PowerShell, set the variables with `$env:`, build, then remove them with
`Remove-Item Env:RUSTFLAGS, Env:AOC_TOOLKIT_MAINTAINER_CONTACT`.

The binary is `target/live-validation/debug/aoc`. Run it by its full path from
the solution project. It uses your usual session, history and progress files.

## Procedure

Below, `aoc` means that binary, and `Y`, `D`, `P` are the chosen part.

1. - [ ] `aoc auth status --verify` reports an authenticated session for the
     intended account.
2. - [ ] Wait at least 3 minutes after step 1 (the shared coordinator spaces
     every request by 180 seconds), then run `aoc progress --year Y --sync`,
     once. The part is not shown as earned. Note the "last synced" timestamp.
3. - [ ] Note `next_progress_at` in the request state file:
     `~/Library/Caches/kyrboforge/aoc-toolkit/network/state.json` on macOS,
     `~/.cache/kyrboforge/aoc-toolkit/network/state.json` on Linux (under
     `$XDG_CACHE_HOME` if set), or
     `%LOCALAPPDATA%\kyrboforge\aoc-toolkit\network\state.json` on Windows.
     Only calendar requests change this value.
4. - [ ] Wait at least 3 minutes (180 seconds) after step 2, then run
     `aoc submit --year Y --day D --part P --prompt` and type your answer. This
     is the **one deliberate submission**. Review the account, edition, day,
     part and exact answer in the confirmation before typing the four-digit
     code. If anything is wrong, press Enter with a blank response to cancel.
5. - [ ] The result is `Correct`. For any other result follow
     [If the result is not Correct](#if-the-result-is-not-correct) and stop.
6. - [ ] The command reports the README update and the managed section shows
     the new star.
7. - [ ] `aoc submit history --year Y` lists one `Correct` attempt for the part,
     shows no answer, and reports the persistent cooldown (at least one
     minute).
8. - [ ] `aoc progress --year Y`, **without** `--sync`, shows the star earned
     and the same "last synced" timestamp as step 2 (verified local progress
     without an extra request).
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

### If the result is not Correct

Do not submit again. Note the result category and check the puzzle page in your
browser. If the toolkit reports uncertain delivery, use `aoc submit reconcile`
as described in [answer submission](submission.md) only after you have checked
the page. If it reports an unfinished request, see
[request recovery](responsible-automation.md#request-recovery) and observe any
server wait. Record the run as failed. A cooldown is a stop, not a prompt to
retry.

## Evidence and redaction

Post only this to [#61](https://github.com/KyrboForge/aoc-toolkit/issues/61):

```text
Date:
Commit:
OS and architecture:
Edition / day / part:
Result category:
Contact source (source default / build-time), not the value:
Policy decision date:
Checks 1–12 (pass/fail):
Notes:
```

Never include the answer, the account ID, the session, puzzle input or text,
response bodies, terminal output, screenshots or local state files. Terminal
scrollback shows the answer; clear it. The submission history directory holds
answer-derived data and fingerprint keys; do not attach or publish it.

A passing record satisfies only the live-validation criterion. It does not
activate submission and does not approve release.
