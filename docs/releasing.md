# Releasing

The package and executable share one SemVer version. A version tag (vX.Y.Z) must match Cargo.toml. Do not tag an unreviewed or failing commit.

1. Update Cargo.toml, Cargo.lock and CHANGELOG.md; review and merge through the normal PR flow.
2. Run CI and review package contents and dependency audit.
3. In GitHub Releases, create a release with a version tag pointing at the reviewed main commit, then publish it. Saving a draft does not trigger the workflow.
4. The Release workflow validates the tag, runs CI again, builds native binaries for the target matrix, packages them and verifies SHA-256 checksums. It uploads assets to the existing release only after all builds succeed.
5. Verify the Release workflow and inspect the attached archives and checksums. The release is visible before assets are ready. Failed builds leave the published release without new assets. Uploads do not overwrite existing files; if a partial upload fails, inspect and remove only the incomplete or conflicting assets before retrying.
6. Publish the crate deliberately with cargo publish --locked from the same clean tag after verifying the package name and crates.io permissions. Automated crates.io publishing is not enabled yet; configure trusted publishing or an appropriately scoped credential before automating this step.

This flow requires mutable GitHub releases. If immutable releases are enabled, build and attach assets to a draft before publishing instead. Do not enable immutability without changing the workflow.

Release builds use native hosted runners: Linux GNU x86_64/ARM64, macOS x86_64/ARM64 and Windows MSVC x86_64. The GNU builds are not static or musl builds. macOS signing/notarization and Windows signing are not implemented. Document any minimum OS/glibc requirements before claiming stable binary compatibility.

Never publish a private session, puzzle input or answer. The released tool must be usable without repository source files; embedded templates must be included in the Cargo package.
