# Releasing

The package and executable share one SemVer version. A version tag (vX.Y.Z) must match Cargo.toml. Release tags point to commits on main. Through *Prepare release* the tagged commit is a generated version-bump commit on top of the reviewed main tip, not the reviewed commit itself (see [What approval covers](#what-approval-covers)).

## What is enforced and where

Audited read-only on 2026-12-09. `tests/release_workflow_policy.rs` checks the structure of the checked-in release workflows (triggers, job `needs` chain, what `ci`, `build` and `verify-notices` execute, permissions, environments); its CI result is PENDING in the [release qualification](release-qualification.md). In the workflow files, `release.yml` triggers only on `v*` tags; only `publish-release` has `contents: write` and `id-token: write` and uses `environment: release`; *Prepare release* is dispatch-only, main-only and uses `environment: release-prepare`.

What these checks do not show: which workflow files can read the Release App key. The checked-in workflows reference it only in *Prepare release* and in the `update-homebrew-tap` job of `release.yml`, but that is a property of today's files, not an access control. See [Release App key](#release-app-key-capability-and-residual-risk).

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
| Release App key readable only by the release jobs | Secret scope | NOT ENFORCED; PROPOSAL, see [below](#proposal-environment-scoped-release-app-key) |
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
3. Release App private key (`RELEASE_APP_PRIVATE_KEY`): no change in this checklist. Scoping it to environments is an [open proposal](#proposal-environment-scoped-release-app-key) that needs an upstream change first. Do not change the organization secret or its repository selection in the meantime: the `release` environment's publish job does not use it, but *Prepare release* and the Homebrew job do.
4. Optional decisions, not applied:
   - Disable "Allow GitHub Actions to create and approve pull requests" (Settings, Actions, General) only after confirming that trusted auto-merge, Renovate and Dependabot do not need it.
   - Enable "Require actions to be pinned to a full-length commit SHA". The repository already pins by SHA.
5. crates.io: configure the trusted publisher and require it (see [Crates.io Trusted Publishing](#cratesio-trusted-publishing)).

Already in place and to be kept: immutable releases enabled; the "Release tag creation" ruleset (creation of `v*`, bypass limited to the organization admin role and the release App); the "Release tag protection" ruleset (update, deletion and non-fast-forward of `v*`, no bypass); "Protect default branch" and the required `CI Gate` on main.

Keep environment and repository administration restricted to trusted maintainers. Re-running an existing workflow run still waits at a configured environment. Users with Write access can create releases manually for existing tags; limit Write access to trusted collaborators.

After applying the checklist, re-audit the settings and record the evidence in the [release qualification](release-qualification.md). With a single maintainer, approval is a deliberate confirmation step that stops accidental or ambient publication; it is not a two-person control.

## What approval covers

Approving the `release-prepare` deployment authorizes the *Prepare release* job to start. It is not the moment the tag is pushed. After approval the job (`prepare-release.yml`) bumps `Cargo.toml` and `Cargo.lock` to the requested version, runs the lint and test aliases and `cargo package --locked --allow-dirty`, mints the release App token, creates a generated commit `chore(release): v<version>` and pushes it to main together with the tag `v<version>` in one atomic push. It aborts if main moved since the job's checkout, or if anything other than `Cargo.toml` and `Cargo.lock` changed.

Consequences for review:

- The tag points to that generated version-bump commit, not to the reviewed main commit the workflow ran on. The reviewer approves a main tip and a requested version; the version-bump diff is produced after approval and is visible in the job log (`git diff -- Cargo.toml Cargo.lock`) and in the pushed commit.
- The checks in the job run on the pre-commit working tree. `release.yml` then validates and runs CI on the exact tagged commit.
- Approving the `release` deployment later is the point of publication, after CI and archive verification have run on the tag.

## Release App key: capability and residual risk

`RELEASE_APP_PRIVATE_KEY` is an organization secret with visibility "selected repositories" (read-only API check, 2026-12-09); this repository can read it and has no repository-level secret of its own. Not being referenced by another checked-in workflow does not make it inaccessible. Any workflow run in this repository that receives secrets can reference it, for example a workflow file pushed on a branch in this repository by someone with Write access. Pull requests from forks do not receive secrets.

What the key can do, traced from the workflow files:

- **Push tags and main.** *Prepare release* creates an installation token with `KyrboForge/actions/release-token` (scoped to this repository; the action sets no `permission-*` limits, so the token has the App installation's permissions, which are NOT VERIFIED here). The tag-creation ruleset lists integration 4705724 as a bypass actor (presumed this App, NOT VERIFIED), so the token can push `v*` tags. A pushed `v*` tag triggers `release.yml`.
- **Publishing still needs the `release` environment.** `publish-release` is the only job with `id-token: write` and `contents: write` and it uses `environment: release`. Today that environment has no required reviewers (audit above), so until the checklist is applied a tag push publishes without a pause. After it is applied, an approval is required before publication.
- **crates.io.** Trusted Publishing is bound to the workflow file and environment as configured on crates.io. That configuration is NOT VERIFIED from GitHub. Whether another workflow or environment could obtain a crates.io token depends on it.
- **Homebrew tap.** The `update-homebrew-tap` job (no environment) passes the key to the shared workflow, which creates a token scoped to the tap with `contents: write` and `pull-requests: write`. It can push the `release/<package>-<tag>` branch, open the formula pull request and enable auto-merge. The tap ruleset (pull request and `CI Gate` required) limits what merges; it was read 2026-12-09.

Residual risk: a workflow with secret access in this repository can mint a token that bypasses the tag-creation ruleset, and so start `release.yml`, without passing the `release-prepare` approval. Publication would still wait at `release`, once reviewers are configured. Write access, branch protection and review of workflow changes therefore remain the controls.

Do not remove or narrow the shared organization secret globally, and do not copy the key into the `release` environment: `publish-release` does not use it.

## PROPOSAL: environment-scoped Release App key

Status: PROPOSAL awaiting maintainer approval. This pull request changes no setting, secret or shared workflow.

1. **Upstream, additive.** In `KyrboForge/actions`, let `update-homebrew-tap.yml` accept an optional `environment` input, applied at the called job (`jobs.update.environment`). A caller job that uses `uses:` cannot declare an environment or pass environment secrets itself ([reusable workflows](https://docs.github.com/en/actions/how-tos/reuse-automations/reuse-workflows)), so the called job must carry it. The default (empty) must leave current consumers unchanged.
2. **Prepare release.** Its job already declares `environment: release-prepare` (`prepare-release.yml`), so it can read an environment secret there without workflow changes beyond the secret itself.
3. **Per repository, in order:** create the environment and its environment secret; pin the new actions SHA; set the `environment` input; verify on a release or dry run; only then remove this repository from the organization secret's selected repositories. Remove it earlier and *Prepare release* or the Homebrew job fails.
4. **Decision point (maintainer decision): how does tap promotion get its credential?**
   - Recommended: its own environment, for example `homebrew-tap`, with deployment tags `v*`, administrator bypass off and no extra required reviewer, because publication was already approved at `release`. Trade-off: the key is still an App key with the permissions above, and the environment adds a policy gate but not a second approval.
   - Alternative: a separate credential scoped only to the tap repository (for example a second App installation). Trade-off: smaller blast radius, but another secret to create, rotate and audit.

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
   Before tagging, run `cargo test --lib release_contact`, and confirm that `https://github.com/KyrboForge/aoc-toolkit/issues` (or the replacement contact) is publicly reachable and monitored.
3. Create the tag with the *Prepare release* workflow (manual dispatch, main only, environment `release-prepare`). Once the setup above is applied, approving the deployment authorizes the job to start; the job then bumps the version, runs checks and `cargo package`, mints a release App token, commits the bump and pushes main and the tag `v<version>` atomically. The tag points to that generated commit (see [What approval covers](#what-approval-covers)). Tag creation relies on the App's bypass in the tag-creation ruleset. Creating a tag by hand is limited by ruleset to organization admins.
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
