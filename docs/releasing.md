# Releasing

The package and executable share one SemVer version. A version tag (vX.Y.Z) must match Cargo.toml. Do not tag an unreviewed or failing commit.

1. Update Cargo.toml, Cargo.lock and CHANGELOG.md; review and merge through the normal PR flow.
2. Run CI and review package contents and dependency audit.
3. Enable immutable releases in the repository settings before the first public release. Create and push a version tag on the reviewed main commit. Alternatively, dispatch the Release workflow with the existing version tag selected as its ref (not main).
4. The Release workflow validates the tag, runs CI again, builds five native binaries, packages them and verifies SHA-256 checksums. Only after all builds succeed does it create a draft release and attach all ten assets (five archives and five checksum files).
5. The workflow verifies the draft assets and publishes the release automatically. Prerelease versions are marked as prereleases. Inspect the workflow outcome and release page.
6. Publish the crate deliberately with cargo publish --locked from the same clean tag after verifying the package name and crates.io permissions. Automated crates.io publishing is not enabled yet; configure trusted publishing before automating this step.

Saving a draft in GitHub Releases does not trigger GitHub Actions. If a release already exists, automation fails closed instead of overwriting assets. If an upload or publication fails after draft creation, inspect the draft and complete or remove that draft deliberately before retrying. Never delete or replace a published release to retry a build. A release must have all assets before publication when immutability is enabled.

Release builds use native hosted runners: Linux GNU x86_64/ARM64, macOS x86_64/ARM64 and Windows MSVC x86_64. The GNU builds are not static or musl builds. macOS signing/notarization and Windows signing are not implemented. Document any minimum OS/glibc requirements before claiming stable binary compatibility.

Never publish a private session, puzzle input or answer. The released tool must be usable without repository source files; embedded templates must be included in the Cargo package.
