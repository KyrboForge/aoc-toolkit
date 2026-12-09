# Live submission activation plan

Status: **NO-GO.** The gate stays closed. Browser submission remains the only
way to submit an answer in 0.1.0 until every condition below is met. This page
is a design for a separate, later pull request ([#108]). It does not open the
gate, remove the release-build guard or approve activation.

The maintainer wants confirmed live submission in 0.1.0 Stable, subject to
safety qualification. A wish to ship is not evidence. Activation needs the
evidence listed here, reviewed by the maintainer, and it can be reversed.

## Decision: why NO-GO today

| Condition | State |
| --- | --- |
| Approved, monitored public maintainer contact in the User-Agent of every request ([#107]) | **Missing.** No approved contact exists. The `release_contact` test stays ignored and failing by design. |
| Current Advent of Code rules support programmatic submission | **Not established.** The About page contains no automation rules. The community automation FAQ could not be read from the official site in this review, only through third-party excerpts, and no official text on programmatic submission was found. A maintainer must read the official FAQ and decide. |
| One real, deliberate, maintainer-run validation ([live validation](live-validation.md)) | **Not performed.** It is manual and maintainer-only. Agents and CI never run it. |
| Independent review of the submission code path | **Not performed.** |
| Mocked safeguards (below) | Covered by synthetic tests, not by real service behavior. |

If the official rules forbid or discourage programmatic submission, the result
is permanent NO-GO: remove the live-POST code path in a later cleanup rather
than ship it disabled, and document browser submission as the supported route.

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
answer path.

## Required changes for activation

A single later PR, reviewed by the maintainer, changes only the following.

1. **Compile-time gate.** Today `LIVE_SUBMISSION_ENABLED` is
   `cfg!(aoc_live_submission)` in `src/application/submission.rs`, with
   `compile_error!` guards for release builds, unit-test builds and a missing
   contact. Activation replaces the debug-only guard with an explicit,
   reviewed release-build opt-in (for example a dedicated Cargo feature that is
   not in `default` or `--all-features` for non-release use, or a documented
   cfg set only by the release workflow). Pick one mechanism, record the reason
   in an ADR, and keep the contact requirement as a hard build error.
2. **Release safety.** Keep the CI step that proves an unapproved build cannot
   enable submission. Change it to prove the *new* opt-in is required: a
   release build without it must have submission disabled; a build with it but
   no valid contact must fail to compile. Do not edit shared licensing or
   release environment settings ([#105], [#106]); the release workflow sets the
   opt-in only through a reviewed change.
3. **CI uses mocked transport only.** No CI job holds a session or contacts
   Advent of Code. Enabled-path tests use an in-process transport. Keep the
   rule that the library's unit tests refuse the live flag, and add an
   enabled-path integration test target that uses the mock only.
4. **Disabled builds and browser fallback.** A build without the opt-in keeps
   the current behavior: the puzzle URL is shown and no POST can occur. Both
   enabled and disabled messages must be tested. `cargo install` users get the
   build that the published crate defines; state which in the install docs.
5. **Documentation.** Update [answer submission](submission.md),
   [responsible automation](responsible-automation.md), the
   [release qualification](release-qualification.md) blockers and the README
   only after the gate changes, so docs never claim more than the build does.
6. **Interface.** TUI changes are coordinated with #89.

## Preconditions (all required, in order)

1. The maintainer supplies an approved monitored contact; the User-Agent
   carries it on every network path for prebuilt releases and `cargo install`.
2. The maintainer reads the official Advent of Code automation guidance and
   records, in the PR, that programmatic submission is acceptable. Anything
   short of that is a NO-GO.
3. The maintainer completes [live validation](live-validation.md) on a
   non-final puzzle they solved themselves and posts the redacted record.
4. An independent reviewer (not the author) reviews the submission path and the
   gate change, including the threat that a release build submits unexpectedly.
5. CI is green with only mocked transport.

## Reversal plan

- Revert the activation PR. The previous gate (closed in all shipped builds)
  returns with it. No stored data needs migration: history, cooldowns and
  fingerprints are unchanged by activation.
- If a released build misbehaves, yank the release, publish a patch that closes
  the gate and tell users to submit in the browser. Reconciliation and history
  commands keep working offline.
- A server rate limit or an unfinished-request marker is handled by the shared
  coordinator and `aoc recover-requests`, not by retrying.

[#105]: https://github.com/KyrboForge/aoc-toolkit/issues/105
[#106]: https://github.com/KyrboForge/aoc-toolkit/issues/106
[#107]: https://github.com/KyrboForge/aoc-toolkit/issues/107
[#108]: https://github.com/KyrboForge/aoc-toolkit/issues/108
