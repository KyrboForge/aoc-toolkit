# Releasing

The package and executable share one SemVer version. A version tag (vX.Y.Z) must match Cargo.toml. Release tags must point to reviewed commits on main.

## One-time maintainer setup

In GitHub repository settings:

- Enable immutable releases.
- Protect main with required checks and review. Restrict changes to release workflows through review and appropriate repository access.
- Assign the Maintain role directly to approved maintainers of this repository; no organization team is required. Create a tag ruleset for v* restricting creations, with only the Maintain role and repository administrators as bypass actors. Create a separate tag ruleset for v* restricting updates and deletions with no bypass actors.
- Create environment **release** with individual required reviewers limited to approved release maintainers, deployment tags restricted to v*, and admin bypass disabled where possible. If there is only one maintainer, allow self-review; with multiple independent reviewers, prefer preventing self-review.
- Keep environment and repository administration restricted to trusted maintainers. No RELEASE_ACTORS variable is required. Tag creation is the only release trigger. Re-running an existing workflow does not bypass the protected environment. GitHub users with Write access can still create releases manually for existing tags; limit Write access to trusted collaborators.

The repository settings are not applied by this workflow.

## First crate publication

Trusted Publishing cannot create a new crate. Verify the crate name is available and the intended owner is correct before the first release. An individual crates.io owner is sufficient; organization teams are optional. To bootstrap through CI, create a crates.io API token with the minimum permissions supported for initial publication. Store it ONLY as the **release** environment secret CRATES_IO_BOOTSTRAP_TOKEN and set environment variable CRATES_IO_BOOTSTRAP to true.

After the first successful publication, configure Trusted Publishing in the crate's settings: GitHub owner KyrboForge, repository aoc-toolkit, workflow release.yml, environment release. Revoke the bootstrap token, delete the secret and remove CRATES_IO_BOOTSTRAP. Subsequent runs authenticate using OIDC via rust-lang/crates-io-auth-action. Consider enforcing Trusted Publishing in crates.io settings after setup is verified.

Do not put real credentials in the repository or workflow logs.

## Release procedure

1. Update Cargo.toml and Cargo.lock, and update README.md or other documentation when user-facing behavior changes. Review and merge through the normal PR flow. GitHub Releases is the source of release history; release notes are generated automatically. Use descriptive PR titles.
2. Run CI and review package contents and dependency audit.
3. An authorized maintainer creates and pushes a version tag on the reviewed main commit.
4. The workflow validates the protected tag, runs CI, builds five native binaries and verifies the archives and SHA-256 checksums.
5. The protected release environment requires approval. The workflow creates a draft GitHub release with ten assets (five archives and five checksums), verifies the draft, publishes the crate to crates.io, then publishes the GitHub release automatically. Prerelease versions are marked as prereleases.
6. Verify both registries and the workflow outcome.

GitHub and crates.io are independent services; publication is not atomic. If draft creation or crate publication fails, the release must remain unpublished. If crates.io succeeds but the final GitHub publication fails, the crate version is permanent: inspect the registry and draft and finish publishing the verified draft deliberately. The workflow fails closed when a release already exists; it never overwrites existing assets or attempts to republish a crate automatically. Do not delete a published release to retry a build.

Release builds use native hosted runners: Linux GNU x86_64/ARM64, macOS x86_64/ARM64 and Windows MSVC x86_64. The GNU builds are not static or musl builds. macOS signing/notarization and Windows signing are not implemented. Document any minimum OS/glibc requirements before claiming stable binary compatibility.

Never publish a private session, puzzle input or answer. The released tool must be usable without repository source files; embedded templates must be included in the Cargo package.
