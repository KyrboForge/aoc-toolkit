# 0.1.0 release qualification (#28)

Evidence collected on 2026-12-09 against `main` at `a0bae6e`, plus the fixes in the pull request that adds this file. It is a snapshot: re-run the [RC checklist](#release-candidate-checklist) on the commit you tag.

**Verdict: not ready to tag 0.1.0.** See [release blockers](#release-blockers). Nothing was published, tagged or sent to Advent of Code, and live answer submission stays disabled.

## Status meanings

| Status | Meaning |
| --- | --- |
| PASS | Executed or inspected, with the stated evidence. |
| FAIL | Does not meet the criterion. |
| NOT VERIFIED | Not executed. A successful compile is not runtime verification. |
| BLOCKED | Needs a maintainer decision or another issue. |
| NOT APPLICABLE | Out of 0.1.0 scope. |

Unless stated otherwise, local runs used macOS ARM64, stable Rust, synthetic sessions and inputs, and an isolated cache.

## Release blockers

In priority order. All of them block 0.1.0; items 1 and 2 should also be settled before `v0.1.0-rc.1`, because a release candidate publishes a crate, binaries and a Homebrew formula update.

| # | Blocker | Status | Needed |
| --- | --- | --- | --- |
| 1 | The `release` and `release-prepare` environments have a deployment branch/tag policy but **no required reviewers**, and administrators can bypass them. [Releasing](releasing.md) says publication requires approval. Today a pushed `v*` tag, or one run of *Prepare release*, publishes without approval. Tag creation is still restricted by ruleset. | FAIL | Maintainer adds required reviewers to `release`, or accepts the current setting and corrects the guide. |
| 2 | Binary archives contain `README.md` and `LICENSE` only: no third-party notices. `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext` and `selectors` are MPL-2.0 only and reach the binary through `scraper` and `dirs`; MPL-2.0 asks distributors of executables to say where the source is. | FAIL | Maintainer decides how to ship notices (a notices file in the archives is the usual answer). |
| 3 | No monitored maintainer contact. A stock build sends `aoc-toolkit/<version> (https://github.com/KyrboForge/aoc-toolkit/issues)`. #63 requires an approved contact before release. `release.yml` does not set `AOC_TOOLKIT_MAINTAINER_CONTACT`, and a build-time variable cannot reach `cargo install` users, so the approved contact belongs in the source default (`src/client/http.rs`). | BLOCKED | Maintainer supplies the contact. |
| 4 | #89 (UX polish) and #27 (README, branding, recordings; PR #100) are open. | BLOCKED | Close both, then re-run the smoke checks. |
| 5 | Maintainer dogfooding of rerun, watch and TUI on the release candidate, and of the published artifacts. | NOT VERIFIED | Required by #28. |

## Acceptance criteria

| Criterion (#28) | Status | Evidence or reason |
| --- | --- | --- |
| Public API and compatibility checked | PASS | [Compatibility](#public-api-and-compatibility) |
| Feature matrix and dependency boundaries | PASS | [Platforms and features](#platforms-and-features) |
| Clean install and upgrade | PASS on macOS ARM64 | [Installation](#installation-upgrade-and-packaging) |
| No sensitive fixtures or packaged assets | PASS | Package list and pattern scan. |
| Privacy guards (#64) and HTTP safeguards (#63) demonstrated | PASS, except blocker 3 and the [deviation below](#known-limitations) | [Security](#security-and-privacy) |
| Submission safety (#61) | PASS offline; live path NOT VERIFIED | [Submission](#submission-safety) |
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
| beta.1 release assets | PASS | 6 archives, 6 checksums verified; each has `aoc(.exe)`, `README.md`, `LICENSE`; architectures match names. |
| Homebrew formula | PASS for beta.1 | Both macOS checksums match; [tap PR 6](https://github.com/KyrboForge/homebrew-tap/pull/6) ran install and test. |
| `cargo package --locked` | PASS | 12 templates present, demo assets excluded, no credential patterns. `.github/workflows/trusted-auto-merge.yml` is now included (harmless). |
| RC or stable release run end to end | NOT VERIFIED | Not executed. |
| crates.io "require Trusted Publishing" setting | NOT VERIFIED | Not visible without registry access. |

Release channel behaviour, from reading the workflows: `v0.1.0-rc.1` is marked as a GitHub prerelease **and may advance the Homebrew formula** (`allow-prerelease: true`); `v0.1.0` replaces it; after a stable release, later prereleases are skipped.

## CI and dependencies

| Check | Status | Notes |
| --- | --- | --- |
| `CI Gate` required on `main` | PASS | Covers format, lint, feature builds, platform tests, packaging and the live-submission release guard. |
| Tag rulesets, immutable releases | PASS | |
| Dependency audit | PASS with warnings | `cargo audit` exit 0, no vulnerabilities. Unmaintained: `chrono`, `zbus_names`, `zvariant`, `zvariant_derive`. Runs outside `CI Gate`, on manifest changes and weekly. |
| Yanked locked dependencies | FAIL until PR #99 | `pin-project-lite` is updated here. `serde`, `serde_core`, `serde_derive` 1.0.229 remain; merge #99 before tagging. |
| License policy | FAIL | No automated license check; see blocker 2. |
| Reproducible builds | NOT APPLICABLE | Not claimed: floating stable toolchain and runner images, archive timestamps. |

## Security and privacy

All tests use synthetic data and mocked transports. No real credential store entry, session, input or answer was read.

| Area | Status | Evidence |
| --- | --- | --- |
| Account-isolated cache and sessions | PASS | `isolates_inputs_between_accounts`, `reuses_cache_after_session_rotation`, `rejects_invalid_override_without_fallback` |
| Redaction, temporary reports and cleanup | PASS | `src/client/error.rs`, `src/adapters/process.rs`, runner report tests |
| Git audit and hooks | PASS after fix | A session token or input in a *file name* was not reported; fixed here with `staged_audit_blocks_a_session_in_the_filename_without_printing_it`. |
| Ignore patterns, agent instructions, packaged files, fixtures | PASS | |
| Browser extension | PASS (code) | Requests only `nativeMessaging`; desktop registration NOT VERIFIED. |
| Cache-first and offline reads | PASS | `returns_cached_input_without_http_client`, `failed_refresh_preserves_existing_input`, `reads_cached_progress_without_an_http_request` |
| Request coordination | PASS | 60 s spacing, 15 min calendar interval, at least 15 min backoff on 429/403, no redirects or retries; `concurrent_submission_processes_do_not_queue_and_backoff_survives` |
| Cancellation and process-tree cleanup | PASS on macOS | An HTTP request already in flight finishes first. Linux and Windows: CI only. |
| Real OS keychain, terminal paste and restore, hooks on Linux and Windows | NOT VERIFIED | |

"Offline" means cached data: `run`, `bench` and `watch` fetch a missing input once at startup.

## Submission safety

**Live submission is unavailable in this release and the maintainer go/no-go decision is outstanding.** 0.1.0 may ship this way. The [live validation checklist](live-validation.md) was not executed.

| Gate | Status | Evidence |
| --- | --- | --- |
| Explicit confirmation with a fresh code | PASS | `displays_the_exact_selection_and_requires_the_shown_code` |
| Cancellation | PASS | `cancelled_and_wrong_codes_cannot_confirm_send_or_release` |
| Stale answer invalidation | PASS | `palette_and_watch_rerun_cannot_confirm_a_superseded_result` |
| Persistent cooldowns, duplicates, account isolation | PASS | `persists_duplicates_bounds_and_per_account_cooldown_without_raw_answers` |
| Unknown outcome and reconciliation | PASS | `interrupted_post_leaves_a_durable_hold`, `reconciliation_releases_only_the_matching_hold_and_keeps_cooldown_and_history` |
| No concurrent requests | PASS | `concurrent_submission_rejects_without_queueing` |
| One POST, no automatic retry | PASS | `one_post_has_the_exact_form_and_redirect_is_not_followed`, `ambiguous_failure_reserves_before_post_and_keeps_cooldown_without_retry` |
| No submission from `run`, `test`, `watch`, `bench` | PASS | A plain command never submits. `run --submit` is the one explicit opt-in flag; it goes through the same closed gate, terminal requirement and confirmation (`src/cli/commands/submit.rs`). |
| Browser fallback | PASS | `closed_gate_only_offers_the_puzzle_page`; release `submit` exits 1 and prints the puzzle URL |
| Verified star updates | PASS | `confirmed_stars_survive_missing_and_stale_snapshots` |
| Release build rejects `--cfg aoc_live_submission` | PASS | Expected compile error; also checked in CI. |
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

Local, macOS ARM64, on the tree of the pull request that adds this file:

| Command | Result |
| --- | --- |
| `cargo fmt-check`, `lint`, `lint-core`, `lint-client`, `lint-runner`, `lint-cli` | PASS |
| `cargo check-all`; default and `--no-default-features` checks | PASS |
| `cargo test-all` | PASS: 765 passed, 5 ignored |
| `cargo test --locked` (default features) | PASS: 709 passed, 5 ignored |
| `cargo test-core` / `test-client` / `test-runner` / `test-cli` | PASS: 3 / 97 / 54 / 533 passed (`test-cli`: 3 ignored) |
| `cargo test-scaffold` | PASS: 32 passed |
| `cargo test --locked --lib`, 8 consecutive runs | PASS: 641 passed, 5 ignored each time |
| `cargo package --locked --allow-dirty` | PASS: 264 files, 529.4 KiB compressed |
| Release build with `--cfg aoc_live_submission` | PASS: fails with the expected compile error |

Ignored tests are subprocess fixtures and manual checks; they were not run on their own.

Four process tests failed intermittently on unmodified `a0bae6e`. Both causes were in the test fixtures and are fixed here: generated runner projects shared one executable name in a shared Cargo target directory, and the benchmark metadata tests raced the child's PID file. No production code changed for this.

CI on the pull request head `f142db9` (all jobs succeeded, including `CI Gate`, the dependency audit and the platform matrix):

`Quality` (fmt-check, lint, lint-core), `Features` (core, client, runner, cli, default), `Package verification`, and `Platform` on `macos-15`, `macos-15-intel`, `ubuntu-24.04`, `ubuntu-24.04-arm`, `windows-2025`, `windows-11-arm`.

This is test execution on CI runners, not manual runtime verification of the installed binaries.

## Known limitations

Accepted for 0.1.0, not blockers:

- Privacy hooks can be bypassed and scanning is heuristic; new refs scan full history; path redaction applies to rendered output only.
- A cache override inside a project, local output and crash leftovers can hold private data.
- Request coordination is per OS user, not across users or devices.
- Submission history reveals past guesses.
- While POST is disabled, the residual submission limitations in PR #97 (pasted codes, chance matches, manual entry after a mixed run, deferred Part 2 text) have no live effect.
- Windows `.sha256` files use CRLF, so plain `shasum -c` fails on them (shared packaging action).

Needs maintainer sign-off as a deviation from #63's wording:

- There is no per-input negative cache and `aoc fetch --all` has no second confirmation. The explicit flag is the consent, a request inside the 60 s window fails instead of waiting, and bulk fetching stops on the first error, so it cannot burst. Repeating the command can repeat a failing request, at most once per window.

Future enhancements, not release criteria: automated license policy check, dependency audit inside `CI Gate`, macOS notarization and Windows signing, musl or older-glibc Linux builds.

## Corrections for #27 and other documentation

PR #100 already replaces the alpha.3 install instructions. Still to apply, preferably in #100 or after it:

- Install and runner version pins must move from `0.1.0-beta.1` to the released version.
- State the exact stock User-Agent and the cold-cache fetch in any "offline" claim.
- Document that privacy audits also report session tokens and inputs found in file names.
- The watch ignore list should read `.env` and `.env.*`, not `.env*`.
- Add the glibc and macOS floors to the installation page.
- [Releasing](releasing.md) describes manual tagging only and omits the *Prepare release* workflow.

Outside this repository (not modified): the CRLF checksum files come from `KyrboForge/actions`.

## Maintainer checks

1. Settle blockers 1 to 3.
2. Merge #99, then #100 and #89's work.
3. Sign off the `fetch --all` deviation.
4. Record the submission go/no-go (the default is: stays disabled).
5. Dogfood the TUI, watch, rerun and a real keychain on each platform you claim; install the RC artifacts.

## Release candidate checklist

Do not tag while any of these holds: a required check is red; `cargo audit` reports a vulnerability; a locked dependency is yanked; the package contains private data; a release build accepts `aoc_live_submission`; blocker 1 or 2 is unsettled.

- [ ] `CI Gate` and dependency audit green on the commit to tag
- [ ] `cargo package --locked` contents reviewed
- [ ] Release notes list the behaviour changes above
- [ ] Release approval setting confirmed
- [ ] Six archives and six checksums verified; binaries run on each claimed platform
- [ ] `cargo install` and upgrade from beta.1 checked from crates.io
- [ ] Homebrew tap PR reviewed
- [ ] Dogfooding recorded in #28
