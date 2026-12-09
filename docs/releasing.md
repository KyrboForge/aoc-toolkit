# Releasing

The package and executable share one SemVer version. A version tag (vX.Y.Z) must match Cargo.toml. Release tags must point to reviewed commits on main.

## What is enforced and where

Audited read-only on 2026-12-09. `tests/release_workflow_policy.rs` pins the workflow invariants in CI: `release.yml` triggers only on `v*` tags; only `publish-release` has `contents: write` and `id-token: write` and uses `environment: release`; *Prepare release* is dispatch-only, main-only and uses `environment: release-prepare`; no other workflow holds release secrets or `id-token`.

| Control | Enforced by | Status |
| --- | --- | --- |
| Tag creation limited to the organization admin role and the release App | Ruleset "Release tag creation" | ENFORCED |
| Tag update, deletion and force-move blocked, no bypass | Ruleset "Release tag protection" | ENFORCED |
| Only `v*` tag pushes trigger a release | `release.yml` trigger | ENFORCED |
| Tag equals HEAD, commit is on main, Cargo version equals tag | `validate` job | ENFORCED |
| CI on the exact tag | `ci` job | ENFORCED |
| Artifacts built once and promoted from the same run, six archives and six checksums verified | `build` and `publish-release` jobs | ENFORCED |
| Draft first, crate second, GitHub release last; an existing release fails the run | `publish-release` job | ENFORCED |
| Published releases cannot be changed | Immutable releases | ENFORCED |
| Deployment tags `v*` (`release`) and branch `main` (`release-prepare`) | Environment policies | ENFORCED |
| Least-privilege job permissions | Workflow files, pinned by `tests/release_workflow_policy.rs` | ENFORCED |
| Required reviewers on `release` and `release-prepare` | Environment settings | MANUAL, not yet applied |
| Administrator bypass of environment protections disabled | Environment settings | MANUAL, not yet applied |
| Release App key limited to the release environments | Secret scope | MANUAL, not yet applied |
| crates.io trusted publisher and "Require Trusted Publishing" | crates.io settings | NOT VERIFIED |
| Identity of the ruleset bypass integration 4705724 (presumed the release App) | GitHub apps | NOT VERIFIED |

At the 2026-12-09 audit both environments had no required reviewers and allowed administrator bypass, so neither *Prepare release* nor the publish job paused for approval. Until the checklist is applied, the tag rulesets are what limits who can start a release.

## One-time maintainer setup

None of these settings is applied by any workflow, and the pull request that added this checklist did not change them. In GitHub repository settings:

1. Environment **release** (Settings, Environments):
   - Add the maintainer (Obryko) as required reviewer.
   - Leave "Prevent self-review" OFF. With one maintainer it would block every release. Turn it ON once a second maintainer exists.
   - Uncheck "Allow administrators to bypass configured protection rules".
   - Keep deployment tags restricted to `v*`.
2. Environment **release-prepare**: the same reviewer and bypass settings; keep the deployment branch restricted to `main`.
3. Release App private key (`RELEASE_APP_PRIVATE_KEY`): today an organization secret shared with selected repositories, so any workflow run in this repository can read it. Move it to environment secrets on `release-prepare` and `release`, then remove the organization secret. The `update-homebrew-tap` job runs in no environment and also passes this secret to the shared workflow. **Open maintainer decision:** keep the organization secret scoped to this repository only, or request an upstream `KyrboForge/actions` change adding an environment input to `update-homebrew-tap.yml`. Do not remove the organization secret before this is decided, or the Homebrew job fails.
4. Optional decisions, not applied:
   - Disable "Allow GitHub Actions to create and approve pull requests" (Settings, Actions, General) only after confirming that trusted auto-merge, Renovate and Dependabot do not need it.
   - Enable "Require actions to be pinned to a full-length commit SHA". The repository already pins by SHA.
5. crates.io: configure the trusted publisher and require it (see [Crates.io Trusted Publishing](#cratesio-trusted-publishing)).

Already in place and to be kept: immutable releases enabled; the "Release tag creation" ruleset (creation of `v*`, bypass limited to the organization admin role and the release App); the "Release tag protection" ruleset (update, deletion and non-fast-forward of `v*`, no bypass); "Protect default branch" and the required `CI Gate` on main.

Keep environment and repository administration restricted to trusted maintainers. Re-running an existing workflow run still waits at a configured environment. Users with Write access can create releases manually for existing tags; limit Write access to trusted collaborators.

After applying the checklist, re-audit the settings and record the evidence in the [release qualification](release-qualification.md). With a single maintainer, approval is a deliberate confirmation step that stops accidental or ambient publication; it is not a two-person control.

## Crates.io Trusted Publishing

The crate has been bootstrapped. All subsequent publications use Trusted Publishing (OIDC); the release workflow has no long-lived API token fallback.

Configure the trusted publisher in the crate's settings:

- GitHub repository owner: KyrboForge
- Repository: aoc-toolkit
- Workflow filename: release.yml
- Environment: release

Require Trusted Publishing in the crate's settings to prevent publication using ordinary API tokens. Revoke any obsolete bootstrap token and remove its environment secret and variable if still present.

The protected release job has `id-token: write` and obtains a short-lived registry token through `rust-lang/crates-io-auth-action`. Cargo receives this token only during the publish step. If OIDC authentication fails, publication stops; investigate the publisher configuration and environment protection rather than adding an API token fallback.

Do not put real credentials in the repository or workflow logs.

## Release procedure

1. Update Cargo.toml and Cargo.lock, and update README.md or other documentation when user-facing behavior changes. Review and merge through the normal PR flow. GitHub Releases is the source of release history; release notes are generated automatically. Use descriptive PR titles.
2. Run CI and review package contents and dependency audit.
   Before tagging, run `cargo test --lib release_contact -- --ignored` and confirm it passes with the approved public, monitored source contact.
3. Create the tag with the *Prepare release* workflow (manual dispatch, main only, environment `release-prepare`). It bumps the version, runs checks and `cargo package`, mints a release App token and pushes main and the tag `v<version>` atomically; tag creation relies on the App's bypass in the tag-creation ruleset. Once the setup above is applied, approving the `release-prepare` deployment is the moment the App pushes main and the tag. Creating a tag by hand is limited by ruleset to organization admins.
4. The tag push starts `release.yml`, which validates the tag, runs CI on it, builds six native binaries with required third-party notices, and verifies the archives and SHA-256 checksums (`verify-notices` job; publication waits for it).
5. The publish job uses environment `release`. Once the setup above is applied it pauses for approval, and approving the `release` deployment is the point of publication. Until then it does not pause: the job runs without approval. After approval it creates a draft GitHub release with twelve assets (six archives and six checksums), verifies the draft, publishes the crate to crates.io, then publishes the GitHub release automatically. Prerelease versions are marked as prereleases.
6. After publication, `update-homebrew-tap` opens a pull request in the Homebrew tap from `release/<package>-<tag>` that changes the formula only. Auto-merge is enabled only when the tap requires a status check, so it merges once the required `CI Gate` passes. The workflow refuses to downgrade the formula. This job runs in no environment. If it fails the release stays published; rerun that job.
7. Verify both registries, the tap pull request and the workflow outcome.

To abort, reject the pending deployment review. A draft release can be deleted before publication. Once published, a release is immutable and a crate version is permanent.

GitHub and crates.io are independent services; publication is not atomic. If draft creation or crate publication fails, the release must remain unpublished. If crates.io succeeds but the final GitHub publication fails, the crate version is permanent: inspect the registry and draft and finish publishing the verified draft deliberately. The workflow fails closed when a release already exists; it never overwrites existing assets or attempts to republish a crate automatically. Do not delete a published release to retry a build.

Release builds use native hosted runners: Linux GNU x86_64/ARM64, macOS x86_64/ARM64 and Windows MSVC x86_64/ARM64. The GNU builds are not static or musl builds. macOS signing/notarization and Windows signing are not implemented. Document any minimum OS/glibc requirements before claiming stable binary compatibility.

## Third-party notices

Each archive contains `aoc` (`aoc.exe` on Windows), `README.md`, `LICENSE` and `THIRD_PARTY_NOTICES.md`. The checksum is computed over the final archive, so the release still has twelve assets.

- `build` calls the shared `rust-release.yml` with `third-party-notices: required`. For each target it runs pinned cargo-about 0.8.4 over the locked graph (default features, build and dev dependencies excluded) before packaging. Any failure, such as an unaccepted or missing license or an MPL-2.0 crate without a source link, fails the job and no archive is produced. The notice differs per target (for example Windows-only crates).
- The notice lists every crate with its license, authors and source link, the full license texts and any Apache-2.0 `NOTICE` file in a crate root. MPL-2.0 crates (`cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext`, `selectors`) carry a `MPL Source Code Form` link (crates.io download URL of the exact version) as MPL-2.0 section 3.2(a) asks.
- The license policy is `.github/about.toml`, passed as `third-party-notices-config`. It repeats the shared accepted list and adds `CC0-1.0` (`notify`) and `BSL-1.0` (`xxhash-rust`, plus `clipboard-win` and `error-code` on Windows). Any other license still fails. A new dependency with another license needs a reviewed addition there.
- `.github/scripts/verify-release-notices.sh <assets-dir> <repo-root>` is verify-only. It checks the six archive names and targets, checksums, the four-file inventory, `LICENSE` byte-identical to the repository, and the notice (LF only, target, license texts, no unresolved license title, no absolute path, MPL-2.0 text and a source link for each crate in `EXPECTED_MPL_CRATES`). It is checked against `Cargo.lock`; update the default list in the script if the MPL-2.0 crates change. The `verify-notices` job runs it, and `.github/scripts/test-verify-release-notices.sh` is its offline self-test.
- To re-verify a release, download the archives and checksums into one directory and run the script from a checkout of the tagged commit.
- `release-dry-run.yml` rehearses the build and verification without a tag, release, publication, environment or secret. It runs on pull requests that touch release files and on manual dispatch.

Residual review for maintainers, not covered by the tooling (see the shared `docs/third-party-notices.md` in KyrboForge/actions): bundled C code in `-sys` crates, Rust standard library and toolchain notices, the `OR` choice for dual-licensed crates, NOTICE files outside crate roots, custom or low-confidence license texts, and whether MPL source links stay available for the support period. This is not legal advice.

Never publish a private session, puzzle input or answer. The released tool must be usable without repository source files; embedded templates must be included in the Cargo package.

## CI concurrency

Automatic CI groups runs by branch or pull request. A newer run in the same group cancels the running predecessor. Manually dispatched CI runs and CI called by the tag-based release workflow use a run-specific group.
