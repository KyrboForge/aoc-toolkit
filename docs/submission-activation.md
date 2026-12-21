# Live submission activation plan

Status: **implemented, not approved.** The activation change for 0.1.0-rc.2
([#108]) enables live submission in release builds. It must not be merged or
tagged until every open condition below is met and the maintainer records an
explicit GO in [#61]. Releases up to 0.1.0-rc.1 cannot submit.

A wish to ship is not evidence. Activation needs the evidence listed here,
reviewed by the maintainer, and it can be reversed.

## Conditions

| Condition | State |
| --- | --- |
| Approved, monitored public maintainer contact in the User-Agent of every request ([#107]) | **Decided (maintainer).** GitHub Issues (`https://github.com/KyrboForge/aoc-toolkit/issues`) is the public contact for 0.1.0. This is not a formal Advent of Code approval. A build that can submit checks at compile time that a contact exists; an invalid build-time override silently falls back to the reviewed source contact. The check validates the *format* only, so monitoring is the maintainer's commitment. Recheck public reachability before tagging. |
| TUI binds the reviewed session to the send ([#89]) | **Done.** Send rechecks a redacted fingerprint of the reviewed account and token through `SubmissionSession::ensure_current`, the check the CLI POST uses. A mismatch sends nothing. Tests: `src/cli/commands/tui/submission/tests.rs` and `src/client/submission.rs`. |
| Mocked safeguards (below) | **Done** with synthetic tests, not real service behavior. |
| Current Advent of Code guidance on programmatic submission | **Open.** No official text on programmatic submission has been found, and the community automation FAQ could not be read by the agent preparing this change. The maintainer reads it and records the decision. This is not formal approval by Advent of Code. |
| One deliberate, maintainer-run [live validation](live-validation.md) | **Open.** Maintainer-only; agents and CI never run it. |
| Independent review of the submission path and the gate | **Open** until recorded on the activation pull request. |
| Explicit maintainer GO ([#61]) | **Open.** |

If the guidance forbids or discourages programmatic submission, the result is
permanent NO-GO: do not merge the activation change, remove the live-POST code
path in a later cleanup and document browser submission as the supported route.

## Mechanism

`LIVE_SUBMISSION_ENABLED` in `src/application/submission.rs` is true when the
`cli` feature is on, the code is not the library's unit-test target and either debug assertions
are off (any standard release profile) or `--cfg aoc_live_submission` is set
(maintainer validation). There is no runtime flag, environment variable or
configuration key.

Why this and not an opt-in:

- Every official distribution is a release-profile build, including
  `cargo install`, so all of them behave the same without any user action.
- A Cargo feature would have to be in `default`, which also enables it under
  `--all-features` in tests, or stay out of it, which gives `cargo install`
  users a different tool than the release archives.
- A cfg or variable set only by the release workflow never reaches crates.io
  installs.

The trade-off: `cargo build --release` or `cargo run --release` from source can
submit, like an installed release. The terminal requirement, the account binding
and the four-digit code still apply. Default debug builds (`cargo run`,
`cargo test`, `cargo install --debug`) cannot. The gate follows the profile:
`cargo test --release`, or a debug profile with debug assertions turned off, can.
A release profile that turns debug assertions on is closed; the demo recordings
use that.

Request spacing, cooldowns and duplicate rejection are client-side files owned by
the user. Deleting them, or pointing `HOME` or `XDG_*` elsewhere on Linux or
macOS, resets them. Each POST still needs a typed confirmation.

CI proves both directions with a synthetic session and a local proxy that
records any connection: debug test jobs show the closed build, and
`cargo test --release --test submission_process` shows that the release build
requires a terminal and sends nothing without one. Enabled-path behavior is
tested through in-process mock transports. No CI job holds a session or contacts
Advent of Code.

## What mock evidence already covers

These run in CI against synthetic transport and are not evidence of real
service behavior: exact account, edition, day, part and answer binding; a fresh
four-digit confirmation code per review; cancellation and wrong code; stale
answer and account change between review and execution; concurrent and
duplicate submission; persistent cooldown; unknown-outcome hold and
reconciliation; verified stars only from a recognized correct response; no
retries; no bulk or queued submission; no force option; no submission from
`run`, `test`, `watch` or `bench`; and no extra request to verify a response.
See [answer submission](submission.md) for each behavior.

Real response wordings, redirects, status codes and server limits are
**unverified**. The validation checklist deliberately tests only the correct
answer path, on macOS ARM64. Real submission on Linux and Windows stays
unverified.

## Reversal plan

- Revert the activation PR. The previous gate (closed in all release builds)
  returns with it. No stored data needs migration: history, cooldowns and
  fingerprints are unchanged by activation.
- If a released build misbehaves, yank the release, publish a patch that closes
  the gate and tell users to submit in the browser. Reconciliation and history
  commands keep working offline.
- A server rate limit or an unfinished-request marker is handled by the shared
  coordinator and `aoc recover-requests`, not by retrying.

[#89]: https://github.com/KyrboForge/aoc-toolkit/issues/89
[#105]: https://github.com/KyrboForge/aoc-toolkit/issues/105
[#106]: https://github.com/KyrboForge/aoc-toolkit/issues/106
[#107]: https://github.com/KyrboForge/aoc-toolkit/issues/107
[#108]: https://github.com/KyrboForge/aoc-toolkit/issues/108
