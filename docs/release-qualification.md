# 0.1.0 release qualification (#28)

Evidence collected on 2026-12-09 against `main` at `0b6b287`, plus the changes in the pull request for #107 and #108 that updates this file. Statuses below that depend on that pull request hold only once it is merged. It is a snapshot: re-run the [RC checklist](#release-candidate-checklist) on the commit you tag.

**Verdict: not ready to tag 0.1.0.** See [release blockers](#release-blockers). Nothing was published, tagged or sent to Advent of Code, and that evidence was collected with live submission closed. The [activation change for 0.1.0-rc.2](#010-rc2-live-submission) enables it in release builds and is **not approved** until the open conditions in the [activation plan](submission-activation.md) are met.

## Status meanings

| Status | Meaning |
| --- | --- |
| PASS | Executed or inspected, with the stated evidence. |
| FAIL | Does not meet the criterion. |
| NOT VERIFIED | Not executed. A successful compile is not runtime verification. |
| BLOCKED | Needs a maintainer decision or another issue. |
| NOT APPLICABLE | Out of 0.1.0 scope. |

Unless stated otherwise, local runs used macOS ARM64, stable Rust, synthetic sessions and inputs, and an isolated cache.

Evidence classes, which this page keeps apart:

- **Implemented and inspected:** read in the source, not executed.
- **Mock evidence:** unit, process and integration tests with synthetic transports and clocks. They prove request counts and local behaviour, not real service behaviour.
- **CI execution:** the same tests on the CI runners. Not manual runtime verification.
- **Manual and unverified:** anything that needs a real platform, keychain, terminal or Advent of Code account. Marked NOT VERIFIED.
- **Maintainer decisions:** contact, policy reading, notices, release approval. Marked BLOCKED.

## Release blockers

In priority order. All of them block 0.1.0; items 1 and 2 should also be settled before `v0.1.0-rc.1`, because a release candidate publishes a crate, binaries and a Homebrew formula update.

| # | Blocker | Status | Needed |
| --- | --- | --- | --- |
| 1 | Release approval is not enforced. Audit of 2026-12-09: the `release` and `release-prepare` environments have a deployment tag or branch policy but **no required reviewers**, and administrators can bypass them. [Releasing](releasing.md) now documents this. Enforced today: tag creation and tag update/deletion rulesets, `v*`-only release trigger, exact-tag validation and CI, same-run artifact promotion, draft-then-publish order, immutable releases, least-privilege job permissions. Missing: required reviewers, administrator bypass off, release App key scope. Until then a pushed `v*` tag, or one run of *Prepare release*, publishes without approval. Once configured, approving `release-prepare` authorizes the job to start; the tag then points to the job's generated version-bump commit, not the reviewed main commit ([what approval covers](releasing.md#what-approval-covers)). | FAIL | Maintainer applies the [setup checklist](releasing.md#one-time-maintainer-setup), re-audits the settings and records the evidence here. |
| 2 | Third-party notices (#105): archives now ship `THIRD_PARTY_NOTICES.md` (`third-party-notices: required`, policy `.github/about.toml`, verified by `verify-notices` before publication). `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext` and `selectors` are MPL-2.0 only; the notice gives a Source Code Form link for each. Evidence so far: locally, the shared generator (pinned cargo-about 0.8.4, PowerShell 7.7.1 on macOS ARM64) succeeded for all six targets on the locked graph with default features and was deterministic, and the verification script and its self-test pass. CI: #114 is merged; its `release-dry-run.yml` run [48344686971](https://github.com/KyrboForge/aoc-toolkit/actions/runs/48344686971) on head `0d80507` succeeded (six archives built, dry-run verification and script self-test passed). That is a dry run without a tag: the real `release.yml` `verify-notices` job has not run. Issue #105 is still open. | PENDING | Exercise `release.yml` on the release candidate; legal review of the residual items in [releasing](releasing.md#third-party-notices). |
| 3 | Maintainer contact ([#107](https://github.com/KyrboForge/aoc-toolkit/issues/107)). **Resolved by explicit maintainer decision:** GitHub Issues (`https://github.com/KyrboForge/aoc-toolkit/issues`) is the public, monitored contact for 0.1.0. This is not a formal Advent of Code approval of the contact method. The default User-Agent is `aoc-toolkit/<version> (https://github.com/KyrboForge/aoc-toolkit) contact: https://github.com/KyrboForge/aoc-toolkit/issues`. The source constant `APPROVED_MAINTAINER_CONTACT` in `src/client/http.rs` carries it, so `cargo install` users get it too (`release.yml` sets no variable). A valid build-time `AOC_TOOLKIT_MAINTAINER_CONTACT` (HTTPS URL or email) still overrides it, which allows a later move to a dedicated KyrboForge email. `cargo test --lib release_contact` now passes. Public reachability of the repository and issues pages was checked unauthenticated on 2026-12-09 (HTTP 200). | DECIDED (maintainer); verify again before tagging | Recheck that the Issues page is public and that the maintainer monitors it on the commit you tag. |
| 4 | #89 (UX polish, now tracked as `[rc.1]`) and #27 (README, branding, recordings) are still open on 2026-12-09; PR #100 is merged. The TUI submission item (session-token rotation between review and send) is fixed on `main` by #112: Send rechecks the reviewed binding through `SubmissionSession::ensure_current` (`src/cli/commands/tui/submission.rs`, tests in `src/cli/commands/tui/submission/tests.rs`). | BLOCKED | Close both, then re-run the smoke checks. |
| 5 | Live submission: no maintainer GO, no official policy text on programmatic submission, no live validation ([#108](https://github.com/KyrboForge/aoc-toolkit/issues/108)). | BLOCKED | Blocks merging and tagging the activation change. See the [activation plan](submission-activation.md). |
| 6 | Maintainer dogfooding of rerun, watch and TUI on the release candidate, and of the published artifacts. | NOT VERIFIED | Required by #28. |

## Acceptance criteria

| Criterion (#28) | Status | Evidence or reason |
| --- | --- | --- |
| Public API and compatibility checked | PASS | [Compatibility](#public-api-and-compatibility) |
| Feature matrix and dependency boundaries | PASS | [Platforms and features](#platforms-and-features) |
| Clean install and upgrade | PASS on macOS ARM64 | [Installation](#installation-upgrade-and-packaging) |
| No sensitive fixtures or packaged assets | PASS | Package list and pattern scan. |
| Privacy guards (#64) and HTTP safeguards (#63) demonstrated | PASS with mock evidence, except the manual platform checks and the pre-tag contact recheck | [Security](#security-and-privacy) |
| Submission safety (#61) | PASS offline with mock evidence; live path NOT VERIFIED, activation not approved | [Submission](#submission-safety) |
| Green CI on the supported platforms | PASS | [Test results](#test-results) |
| Release candidate tested before 0.1.0 | NOT VERIFIED | No RC exists. |
| All release-blocking issues closed | FAIL | Blockers above. |

## Platforms and features

| Platform | CI tests | Release binary built | Runtime checked by hand |
| --- | --- | --- | --- |
| macOS ARM64 | PASS (`macos-15`) | beta.1 | PASS (local runs and beta.1 asset) |
| macOS x86_64 | PASS (`macos-15-intel`) | beta.1 | NOT VERIFIED |
| Linux x86_64 / ARM64 (GNU) | PASS (`ubuntu-24.04`, `ubuntu-24.04-arm`) | beta.1 | NOT VERIFIED |
| Windows x86_64 (MSVC) | PASS (`windows-2025`) | beta.1 | NOT VERIFIED |
| Windows ARM64 (MSVC) | PASS (`windows-11-arm`, informational) | beta.1 | NOT APPLICABLE (outside the stated support target) |

Binary floors read from the beta.1 assets: macOS 11.0 (ARM64), macOS 10.12 (x86_64), **glibc 2.39** (Linux). Nothing was executed at those floors. [Releasing](releasing.md) requires documenting them before claiming stable binary compatibility; glibc 2.39 excludes distributions such as Ubuntu 22.04 and Debian 12.

| Features | Contents | Status |
| --- | --- | --- |
| `--no-default-features` | Core only | PASS: `cargo tree` shows no dependencies |
| `client` | Session, cache, HTTP | PASS |
| `runner` | Solver runner | PASS: no client, HTTP or authentication dependencies |
| `cli` | Global CLI and scaffolding (no separate scaffold feature) | PASS |
| default (`tui`) | CLI and TUI | PASS |
| all features | Everything | PASS |

## Public API and compatibility

Compared with the published `0.1.0-alpha.*` and `0.1.0-beta.1` releases. `tests/compat.rs` keeps the beta.1 solver contract, the first `aoc.toml` schema and the beta.1 history format covered.

| Surface | Status | Notes |
| --- | --- | --- |
| `Day`, `Registry`, `runner::run` against beta.1 | PASS | Unchanged. |
| Library API against alpha.5 | FAIL (accepted pre-1.0) | Struct literals need `ReadmeSettings.update_on_sync`, `FetchOptions.force`, `EditionProgress.confirmations_unavailable`; new variants in `ClientError`, `FetchError`, `StarSyncOutcome`, `StarStoreError`; `StarSyncError::Throttled` has fields. Belongs in release notes. |
| Generated projects from alpha.2 to beta.1 | PASS | Build and run after updating the runner dependency; solver and `aoc.toml` untouched. alpha.1 needs manual setup. |
| Discovery, `aoc.toml` schema v1, managed registries | PASS | |
| New CLI with an old project runner | PASS for alpha.3 to beta.1; FAIL for alpha.1 and alpha.2 | Old runners reject `--plan` or lack `--input-dir` (exit 2). Fix: update the runner dependency. |
| Execution and progress reports | PASS for alpha.5 and beta.1 | alpha.3 has none, alpha.4 progress only. |
| Benchmark protocol and history | PASS for beta.1 | alpha.5 runners get an upgrade diagnostic. |
| CLI commands, flags, exit codes | PASS | None removed. |

Behaviour changes since alpha.5, for release notes:

- Bare `aoc` opens the TUI in a terminal and prints help (exit 0) elsewhere.
- Requests share persistent cooldowns across processes.
- `progress --sync` updates the README block when enabled.
- The runtime variable `AOC_TOOLKIT_CONTACT` is replaced by the build-time `AOC_TOOLKIT_MAINTAINER_CONTACT`.
- Benchmarking needs a runner from beta.1 or later.
- Old privacy hook bodies need [manual migration](privacy.md).

Since beta.1: submitting a solver result requires cached input, CLI confirmation uses the displayed code, a concurrent request blocks submission, and privacy scans decode BOM-marked UTF-16.

## Installation, upgrade and packaging

| Check | Status | Evidence |
| --- | --- | --- |
| Clean `cargo install` (path, crates.io beta.1 locked and unlocked, `--features cli` only) | PASS | |
| In-place upgrade from alpha.5 and beta.1 to this source | PASS | A beta-created project runs with both binaries; file hashes unchanged. |
| beta.1 release assets | PASS | 6 archives, 6 checksums verified; each has `aoc(.exe)`, `README.md`, `LICENSE`; architectures match names. beta.1 predates `THIRD_PARTY_NOTICES.md`; the new archive contents are PENDING CI (blocker 2). |
| Homebrew formula | PASS for beta.1 | Both macOS checksums match; [tap PR 6](https://github.com/KyrboForge/homebrew-tap/pull/6) ran install and test. |
| `cargo package --locked` | PASS | 12 templates present, demo assets excluded, no credential patterns. `.github/workflows/trusted-auto-merge.yml` is now included (harmless). |
| RC or stable release run end to end | NOT VERIFIED | Not executed. |
| crates.io "require Trusted Publishing" setting | NOT VERIFIED | Not visible without registry access. |

Release channel behaviour, from reading the workflows: `v0.1.0-rc.1` is marked as a GitHub prerelease **and may advance the Homebrew formula** (`allow-prerelease: true`); `v0.1.0` replaces it; after a stable release, later prereleases are skipped.

## CI and dependencies

| Check | Status | Notes |
| --- | --- | --- |
| `CI Gate` required on `main` | PASS | Covers format, lint, feature builds, platform tests, packaging and the live-submission release guard. |
| Tag rulesets, immutable releases | PASS | Read-only API audit, 2026-12-09: "Release tag creation" (bypass: organization admin role and integration 4705724), "Release tag protection" (no bypass), immutable releases enabled. The identity of integration 4705724 (presumed the release App) is NOT VERIFIED. |
| Environment protections | FAIL | 2026-12-09: `release` (tags `v*`) and `release-prepare` (branch `main`) have deployment policies, no required reviewers and administrator bypass on. See blocker 1. |
| Release workflow policy test | REMOVED | Repository-local Rust YAML validation was removed. Workflow configuration is unchanged; automated regression checks for the release-specific invariants are not currently replaced. Centralized workflow policy validation is a separate follow-up. |
| Exact-tag CI and artifact promotion | PASS (implemented and inspected, CI execution) | `release.yml`: tag validation, `ci.yml` on the exact tag, same-run artifacts verified (six archives, six checksums) before a draft, crate, then publication. Prior runs of alpha.1 to alpha.5 and beta.1 succeeded. |
| Homebrew PR lifecycle | PASS (implemented and inspected) | Shared `update-homebrew-tap.yml` at the pinned SHA: formula-only PR from `release/<package>-<tag>`, auto-merge only with a required status check, downgrades refused. The tap ruleset (PR and `CI Gate` required, auto-merge allowed) was verified 2026-12-09. The job runs in no environment. |
| Release App secret scope | OPEN | The key is an organization secret with visibility "selected repositories" that includes this repository (read-only API, 2026-12-09), not an environment secret. Any workflow run here that receives secrets can reference it. Scoping needs an upstream `KyrboForge/actions` change first. PROPOSAL and maintainer decision pending: [releasing](releasing.md#proposal-environment-scoped-release-app-key). |
| Dependency audit | PASS with warnings | `cargo audit` exit 0, no vulnerabilities. Unmaintained: `chrono`, `zbus_names`, `zvariant`, `zvariant_derive`. Runs outside `CI Gate`, on manifest changes and weekly. |
| Yanked locked dependencies | NOT VERIFIED | #99 is merged and `Cargo.lock` now has `serde`, `serde_core`, `serde_derive` 1.0.230 (was 1.0.229). The yanked status of the current lock was not re-checked here; confirm with the dependency audit on the commit to tag. |
| License policy | PENDING CI | Notice generation fails closed on any license outside `.github/about.toml` (shared list plus `CC0-1.0`, `BSL-1.0`). Passed locally for six targets; not yet run in CI. No separate cargo-deny gate. |
| Reproducible builds | NOT APPLICABLE | Not claimed: floating stable toolchain and runner images, archive timestamps. |

## Security and privacy

All tests use synthetic data and mocked transports. No real credential store entry, session, input or answer was read.

| Area | Status | Evidence |
| --- | --- | --- |
| Account-isolated cache and sessions | PASS | `isolates_inputs_between_accounts`, `reuses_cache_after_session_rotation`, `rejects_invalid_override_without_fallback` |
| Redaction, temporary reports and cleanup | PASS | `src/client/error.rs`, `src/adapters/process.rs`, runner report tests |
| Git audit and hooks | PASS after fixes | A session token or input in a *file name* was not reported; fixed with `staged_audit_blocks_a_session_in_the_filename_without_printing_it`. The outgoing-push audit used one history boundary for all refs, so a second ref could skip commits it did not share with the first; it now scans each ref against its own old tip and fails closed on an unknown tip (`tests/privacy.rs`). |
| Answer-bearing execution reports | PASS after fix on Unix | Reports are created owner-only (0600) in a searchable directory (`answer_reports_are_private_in_a_searchable_directory`). Windows relies on the default ACLs of the temporary directory; NOT VERIFIED. |
| Optional GitHub Actions privacy example | PASS (mock) | The example installs a pinned commit that has the filename and UTF-16 checks, because the published beta lacks them, and runs from a temporary directory. Exercised with synthetic data only. Must be re-pinned to the release before the tag. |
| Per-input negative cache (#63) | PASS (mock) | Only an unlock 404 with the exact AoC message, as one or two lines, is stored. It is keyed by account, year and day and expires after five minutes, or at the puzzle's unlock time if that comes sooner. Generic 404, 401/403, redirects, 429, 5xx and transport errors are never stored, `--force` bypasses it and a stored input is never overwritten. Request counts in `src/client/inputs/tests.rs` use a local test server and a fixed clock. The exact live wording is NOT VERIFIED; a mismatch fails safe by storing nothing. |
| Bulk fetch and multi-day runs (#63) | PASS (mock) | `aoc fetch --all` lists missing inputs, needs a verified local account, a terminal and a typed `yes`, and downloads at most one missing day per invocation. Every other missing day is reported as not attempted, the summary counts cached, downloaded, failed and not-attempted days, and the exit status is 0 only if every selected day is cached or downloaded. Non-interactive use and a declined confirmation fail closed with no request. Process-level regression tests cover cold, partially cached and all-cached runs; the one allowed download and the declined confirmation are covered at unit level, because the CLI cannot be pointed at the in-process server and there is no pty helper. Multi-day `run` and `bench` use cached inputs only and report the missing days; single-day `run`, `watch` and `fetch` are unchanged (`tests/cli_workflow.rs`). |
| User-Agent on every network path | PASS (mock) | Wire-capture tests cover input, calendar, authentication check and submission requests. The default contact, GitHub Issues, is asserted exactly on the wire; a valid override replaces it, and with none the stock agent is sent (`src/client/http/tests/contact_headers.rs`, `src/client/http/tests.rs`). |
| Ignore patterns, agent instructions, packaged files, fixtures | PASS | |
| Browser extension | PASS (code) | Requests only `nativeMessaging`; desktop registration NOT VERIFIED. |
| Cache-first and offline reads | PASS | `returns_cached_input_without_http_client`, `failed_refresh_preserves_existing_input`, `reads_cached_progress_without_an_http_request` |
| Request coordination | PASS | 180 s spacing, 15 min calendar interval, at least 15 min backoff on 429/403, a valid `Retry-After` honored in full across restarts (`honors_a_valid_wait_beyond_a_day_across_restart`, `an_overflowing_retry_after_saturates_instead_of_wrapping`), malformed values fall back to 15 min (`malformed_retry_after_falls_back_to_the_minimum_backoff`), no redirects or retries; `concurrent_submission_processes_do_not_queue_and_backoff_survives`; state saved by the earlier 60 s policy still loads and is never shortened (`state_saved_by_the_sixty_second_policy_still_loads_and_is_never_shortened`) |
| Cancellation and process-tree cleanup | PASS on macOS | An HTTP request already in flight finishes first. Linux and Windows: CI only. |
| Real OS keychain, terminal paste and restore, hooks on Linux and Windows | NOT VERIFIED | |

"Offline" means cached data: single-day `run`, `bench` and `watch` fetch a missing input once at startup; multi-day `run` and `bench` use cached inputs only.

## Submission safety

**0.1.0-rc.1 and earlier cannot submit.** The activation change enables live submission in release builds; the maintainer decision is outstanding (see the [activation plan](submission-activation.md)). The [live validation checklist](live-validation.md) was not executed, and no toolkit run in this review contacted Advent of Code. All gates below are mock evidence. Real response wording, redirects and server limits are NOT VERIFIED.

| Gate | Status | Evidence |
| --- | --- | --- |
| Explicit confirmation with a fresh code | PASS | `displays_the_exact_selection_and_requires_the_shown_code` |
| Cancellation | PASS | `cancelled_and_wrong_codes_cannot_confirm_send_or_release` |
| Stale answer invalidation | PASS | `palette_and_watch_rerun_cannot_confirm_a_superseded_result` |
| Persistent cooldowns, duplicates, account isolation | PASS | `persists_duplicates_bounds_and_per_account_cooldown_without_raw_answers` |
| Unknown outcome and reconciliation | PASS | `interrupted_post_leaves_a_durable_hold`, `reconciliation_releases_only_the_matching_hold_and_keeps_cooldown_and_history` |
| No concurrent requests | PASS | `concurrent_submission_rejects_without_queueing` |
| One POST, no automatic retry | PASS | `one_post_has_the_exact_form_and_redirect_is_not_followed`, `ambiguous_failure_reserves_before_post_and_keeps_cooldown_without_retry` |
| No submission from `run`, `test`, `watch`, `bench` | PASS | A plain command never submits. `run --submit` is the one explicit opt-in flag; it goes through the same gate, terminal requirement and confirmation (`src/cli/commands/submit.rs`). |
| Browser fallback | PASS | `closed_gate_only_offers_the_puzzle_page`; a debug `submit` exits 1 and prints the puzzle URL |
| Verified star updates | PASS | `confirmed_stars_survive_missing_and_stale_snapshots` |
| Account binding between review and send | PASS (mock), CLI and TUI | The CLI send rechecks the reviewed token and account binding before the POST (`src/client/submission.rs`). The TUI does the same since #112: Send calls `SubmissionSession::ensure_current` (`src/cli/commands/tui/submission.rs`, tests in `src/cli/commands/tui/submission/tests.rs`). |
| No force, bulk, queued or background submission; no implicit submission | PASS | Process-level tests in `tests/submission_process.rs`: no such option exists, non-interactive submission exits 1 with zero requests in both debug and release builds, and `run`, `test`, `watch` and `bench` send nothing. |
| Release builds include live submission; default debug builds and library unit tests do not | PASS | `non_interactive_submission_exits_one_without_a_request` under `cargo test --release`, checked in CI; `live_submission_is_disabled_in_test_builds`. A build that can submit checks the contact at compile time. |
| Live response wording and final-day rules | NOT VERIFIED | Needs the live checklist. |

## Smoke tests

Deterministic and offline, run on macOS ARM64.

| Workflow | Test |
| --- | --- |
| Init, discovery, run with cached input | `initializes_project_from_cli`, `initializes_registers_and_runs_solver` |
| New day | `creates_solver_from_cli` |
| Solver tests; failed run then rerun | `direct_test_reports_native_test_outcomes_without_input`, `direct_run_succeeds_after_fixing_a_failed_solver` |
| Watch, cancellation | `watch_recovers_from_failures_and_cancels_stale_runs`, `cancels_running_benchmark_on_sigint_and_cleans_up_process_tree_and_tmpdir` |
| Benchmark and history | `benchmarks_selected_parts_and_continues_after_solver_failures`, `bench_auto_records_one_record_compares_and_protects_privacy` |
| Offline progress, privacy audit | `reads_cached_progress_without_an_http_request`, `audits_index_and_only_staged_changes_when_requested` |
| Disabled submission | `live_commands_fail_before_project_discovery_session_resolution_or_prompting` |
| TUI without a terminal | `tui_exposes_demo_and_rejects_non_interactive_sessions` |

Interactive TUI startup and shutdown: NOT VERIFIED (maintainer dogfooding).

## Test results

Local, macOS ARM64, on the pull request branch based on `origin/main` (`0b6b287`) with the uncommitted changes of this pull request. Platform CI results are separate evidence and are read from the pull request checks, not from this table:

| Command | Result |
| --- | --- |
| `cargo fmt-check`, `lint`, `lint-core`, `lint-client`, `lint-runner`, `lint-cli` | PASS |
| `cargo check-all` | PASS |
| `cargo test-all` | PASS: 717 library tests passed, 5 ignored; all integration suites passed |
| `cargo test-core` / `test-client` / `test-runner` / `test-cli` | PASS (library tests: 2 / 110 / 44 / 488 with 3 ignored) |
| `cargo test-scaffold` | NOT RE-RUN on this tree: no template or scaffolding change; last PASS (32 passed) was on an earlier commit |
| `cargo package --locked` | NOT RE-RUN on this tree: no packaging change; last PASS was on an earlier commit |
| Per-ref pre-push audit | PASS | Each updated ref is scanned against its own remote tip only, so another ref's old tip cannot hide a commit (`pre_push_does_not_let_another_refs_old_tip_hide_a_commit_in_this_refs_range` and the existing new-ref, delete and force-rewrite cases in `tests/privacy.rs`). |
| `cargo test --lib release_contact` | PASS (no longer ignored) |

Ignored tests are subprocess fixtures and manual checks; they were not run on their own.

CI for this pull request: not available when this was written. Read the check results on the pull request; they are execution on CI runners, not manual runtime verification of installed binaries.

Earlier flaky process tests (shared runner executable name, PID-file race) were fixed in the previous qualification pull request. No new flakiness was observed in the local runs above.

## Independent audit of the implementation (#107, #108)

Method: the implementation was read on `0b6b287` (source and tests), not only the PR descriptions. Everything below is mock or unit evidence on macOS unless marked otherwise.

**Fixed in this pull request, with regression tests**

- A 24 h cap on `Retry-After` was proposed and withdrawn after maintainer review: a valid server wait must never be shortened. The existing behaviour (saturating arithmetic, persisted fail-closed state, 15 min fallback for malformed values) is now pinned by regression tests (see Request coordination).
- A negative-cache marker dated in the future (clock moved backwards) was ignored, so the next command re-requested the input. It now counts as written now (`a_future_dated_negative_entry_still_defers_the_request`).
- `Answer::new` accepted zero-width and bidirectional formatting characters, so the confirmed text could look different from what is sent. They are now rejected (`validates_inputs_and_hides_answers_from_debug`).
- The monitored contact is configured and tested at unit and wire level (see blocker 3).

**Verified (mock tests, code reading)**: account isolation and session binding in CLI and TUI (`SubmissionSession::ensure_current`); persisted spacing and cross-process locking; negative cache keyed by account, year and day; confirmation and the one-missing-day bound of `fetch --all`; durable holds for ambiguous POSTs with local-only reconciliation; keyed fingerprints; verified-star handling; release-build compile guard (since replaced by the [activation change](#010-rc2-live-submission)).

**For the maintainer to decide**

- `--force` bypasses the negative input cache by documented design. The request coordinator spacing still applies. Left unchanged.

**Found and not fixed (low severity, accepted)**: answers such as `007` and `7` are different fingerprints (no canonical form for integers); `AlreadySolved`/`Locked` outcomes do not clear a stored fingerprint; no bounds check on plaintext integer answers; cache and data directory environment variables (`AOC_TOOLKIT_CACHE_DIR`, `XDG_*`, `HOME`) can redirect storage, which also resets request spacing, cooldowns and duplicate rejection; a corrupt coordinator state file offers no self-service remedy. Submission-related items have a live effect in builds that can submit.

**Not verified**

- Sources: the official About page was read. The community automation wiki on Reddit was inaccessible to automated clients during this audit; a later PR reviewer read it (see [Request intervals](#request-intervals-against-the-published-guidance)).
- Linux and Windows runtime behaviour, file permissions and hook behaviour; the real OS keychain; live Advent of Code response wording; browser registration. CI covers builds and tests on those platforms but is not manual verification.
- A manual-check list stays in [live validation](live-validation.md); it has not been run.
- Live-only behaviour: real response wording, redirects and server limits; Windows `LockFileEx` locking; a real kill of a process mid-POST (the in-process tests simulate it); a CLI process racing a TUI worker (same locks and code path, but no test mixes them); TUI quit during an in-flight Send.

## Submission concurrency review and request intervals (#108, #61)

Date: 2026-12-09, on `6d1dbda`. Offline: code reading and the existing mock tests, plus a full `cargo test-all` baseline. An independent read-only review of the submission path ran separately from the author's own read, and nothing contacted Advent of Code. This closes the previously unfinished concurrency review. It found no release blocker.

| Area | Result | Evidence |
| --- | --- | --- |
| One POST in flight, no queueing | PASS (mock) | The per-account store lock is held across the POST; the global request lock is taken with `try_lock` for submissions (`concurrent_submission_processes_do_not_queue_and_backoff_survives` is a real multi-process test; `concurrent_submission_rejects_without_queueing`). Lock order is account then request lock, so no cycle. CLI and TUI share this path. |
| Persistent cooldowns | PASS (mock) | `persists_cooldown_between_instances`, `clock_rollback_does_not_bypass_cooldown`, saturating arithmetic. |
| Interrupted requests | PASS (mock) | Reservation and the coordinator's unsettled marker are written before the POST; a kill leaves both and blocks later requests until `aoc recover-requests` after 15 minutes (`interrupted_post_leaves_a_durable_hold`, `interrupted_operation_leaves_a_persistent_hold`, `recovery_waits_fifteen_minutes_and_preserves_every_cooldown`). |
| Ambiguous delivery | PASS (mock) | Timeout, reset, oversized or invalid body and 5xx keep the hold and are never retried; only provably unsent cases roll back (`peer_closing_after_receiving_the_post_leaves_an_ambiguous_attempt`, `not_sent_restores_previous_history_and_cooldown`). |
| Account isolation, duplicates | PASS (mock) | State, lock and cooldown are keyed per account; the reviewed binding is rechecked in CLI and TUI; `ConfirmedSubmission` is consumed once. |

Non-blocking findings:

- A very large valid `Retry-After` (or body wait) blocks all requests for that long, and `aoc recover-requests` does not shorten it. This is the documented decision above: a valid server wait must be observed in full. Do not delete or edit the request state file to shorten it; that would bypass a known server wait and discard other safety markers. `aoc recover-requests` clears only an unfinished-request marker and preserves every cooldown.
- A failed directory sync after the reservation is written, before the POST, leaves an unreconciled hold for a request that was never sent. It fails closed and needs `aoc submit reconcile`.
- When another process holds the shared request lock, a submission reports "not sent" with a retry delay of `None`; the message does not say a request is in flight. The behaviour is safe.
- The history hold is per answer fingerprint: a different answer for the same part is allowed after the five-minute cooldown (documented in [submission](submission.md)).

### Request intervals against the published guidance

Sources:

- The official [About](https://adventofcode.com/about) page states no automation or rate rules.
- The community [automation wiki](https://www.reddit.com/r/adventofcode/wiki/faqs/automation/) and the 2018 post [Please don't spam requests to AoC](https://www.reddit.com/r/adventofcode/comments/a1qovy/please_dont_spam_requests_to_aoc/) were not readable by the agent that wrote this section. A PR reviewer read both on 2026-12-09 and reported the following. This is reviewer-read evidence, not this review's own retrieval and not maintainer approval:
  - The wiki discusses intervals of several minutes for automated statistics and 15 minutes for private leaderboard JSON, and asks for input caching and a maintainer contact.
  - The 2018 post asks tools to throttle requests to once every few minutes.
  - Neither source explicitly endorses a specific spacing for explicit user-initiated operations (the toolkit formerly used 60 s), and neither explicitly authorizes programmatic answer submission.
- A newer 2025 reminder surfaced in search, but its full text was inaccessible. Its scope is not inferred here.

| Operation | Trigger | Interval enforced | Notes |
| --- | --- | --- | --- |
| Input download | User command, once per missing puzzle | 180 s between any two requests, per OS user, across processes | Cached after download; an unlock 404 is remembered for up to five minutes; no polling or retry loop; `fetch --all` downloads at most one missing day per invocation. |
| Authentication check | User command (`auth status --verify`) | Same 180 s | Never in the background. |
| Calendar and star sync | User command or explicit TUI key; never scheduled | 15 min between calendar requests | Verified local progress is read without a request. |
| Submission | One explicit, confirmed POST | 180 s spacing, per-account cooldown (at least one minute, five for unknown outcomes), at least 15 min after 429/403 | One POST, no retry, no redirects. |
| Scheduled or statistical requests | None exist | Not applicable | There is no daemon, timer or background polling. The calendar throttle is the closest equivalent, and the toolkit runs it only when a person asks. |

Conclusion: every request is user-initiated and spaced at or above the figures the toolkit documents. The calendar throttle (15 min) matches the guidance for automated statistics. The maintainer approved raising the spacing for explicit user operations from 60 s to 180 s (3 minutes) in #107 and #108, which brings it to the "every few minutes" wording; the sources do not explicitly endorse a specific figure. This is not a claim of formal compliance. No release that can submit is approved until the separate activation GO, and the other pending decisions stay pending. State saved by earlier versions remains valid and is never shortened.

### Readiness for the controlled live validation

**Verdict: CONDITIONAL GO for the maintainer-run validation in [live validation](live-validation.md); activation not approved.** The code path has no known release-blocking defect. The validation can start once:

1. The maintainer records the date and the decision that programmatic submission is acceptable; neither the community sources nor this review establish it. This stays pending. The 180 s spacing for explicit user operations is already approved (#107, #108).
2. The commit to build has green CI, and the maintainer confirms the GitHub Issues contact is public and monitored.
3. The maintainer runs the checklist by hand with their own account. Agents and CI must not.

Outstanding after the validation: Linux and Windows runtime checks, a real keychain and the live response wording. Activation needs its own decision ([activation plan](submission-activation.md)).

## Known limitations

Accepted for 0.1.0, not blockers:

- Privacy hooks can be bypassed and scanning is heuristic; new refs scan full history; path redaction applies to rendered output only.
- A cache override inside a project, local output and crash leftovers can hold private data.
- Request coordination is per OS user, not across users or devices.
- Submission history reveals past guesses.
- Builds that can submit carry the residual limitations from PR #97: pasted codes, chance matches, manual entry after a mixed run, deferred Part 2 text.
- Windows `.sha256` files use CRLF, so plain `shasum -c` fails on them (shared packaging action).

Resolved since the previous snapshot: the per-input negative cache and the `fetch --all` confirmation now exist (see Security and privacy), so the earlier deviation from #63's wording no longer needs sign-off. A cache miss that is not an unlock 404 is still retried by the next command, at most once per persisted request window.

Privacy and submission limits that remain, by design or for lack of a platform check:

- Privacy scanning is heuristic and does not catch every secret; hooks can be bypassed (`--no-verify`) and checks in other tools are not covered. See [privacy](privacy.md) for the manual checklist, which stays outstanding.
- Windows file permissions for reports, hook behaviour on Linux and Windows, the OS keychain and browser registration are NOT VERIFIED.

Future enhancements, not release criteria: automated license policy check, dependency audit inside `CI Gate`, macOS notarization and Windows signing, musl or older-glibc Linux builds.

## Corrections for #27 and other documentation

PR #100 already replaces the alpha.3 install instructions. Still to apply, preferably in #100 or after it:

- Install and runner version pins must move from `0.1.0-beta.1` to the released version.
- State the exact stock User-Agent and the cold-cache fetch in any "offline" claim.
- Document that privacy audits also report session tokens and inputs found in file names.
- The watch ignore list should read `.env` and `.env.*`, not `.env*`.
- Add the glibc and macOS floors to the installation page.

Outside this repository (not modified): the CRLF checksum files come from `KyrboForge/actions`.

## Maintainer checks

1. Settle blockers 1 and 2.
2. Finish #89 and #27 (#99, #100 and #112 are merged).
3. Recheck that the GitHub Issues contact is public and monitored, and run `cargo test --lib release_contact` (#107).
4. Read the official Advent of Code automation guidance and record the submission go/no-go (without a GO, do not merge the activation change, #108).
5. Dogfood the TUI, watch, rerun and a real keychain on each platform you claim; install the RC artifacts.

## 0.1.0-rc.2 live submission

The activation change makes release-profile builds with the `cli` feature able to submit, so the published RC.2 archives, Homebrew formula, shell installer and `cargo install` all behave the same. It stays a draft until the open [activation conditions](submission-activation.md#conditions) are met.

Release notes draft, to add above the generated list when tagging after a GO:

```text
Live answer submission is enabled in this release candidate.

- `aoc submit`, `aoc run --submit` and the TUI send one answer after you confirm
  it with a four-digit code in an interactive terminal. Nothing submits on its
  own, nothing retries and there is no force option.
- Requests are spaced 180 seconds apart and server cooldowns are respected.
- The response handling has only been checked live for a correct answer on
  macOS ARM64. Other outcomes are covered by mocks. Linux and Windows
  submission is unverified. Check the puzzle page if anything looks wrong.
- This is not approved or endorsed by Advent of Code.
- Debug builds cannot submit.
```

## Release candidate checklist

Do not tag while any of these holds: a required check is red; `cargo audit` reports a vulnerability; a locked dependency is yanked; the package contains private data; a default debug build can submit without the maintainer cfg; the build can submit without a recorded GO; blocker 1 or 2 is unsettled.

- [ ] `CI Gate` and dependency audit green on the commit to tag
- [ ] `cargo package --locked` contents reviewed
- [ ] Release notes list the behaviour changes above
- [ ] Release approval setting confirmed
- [ ] Six archives and six checksums verified; binaries run on each claimed platform
- [ ] `cargo install` and upgrade from beta.1 checked from crates.io
- [ ] Homebrew tap PR reviewed
- [ ] Dogfooding recorded in #28
