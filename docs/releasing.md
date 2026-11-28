# Releasing

The package and executable share one SemVer version. A version tag (vX.Y.Z) must match Cargo.toml. Do not tag an unreviewed or failing commit.

1. Update Cargo.toml, Cargo.lock and CHANGELOG.md; review and merge through the normal PR flow.
2. Run CI and review package contents and dependency audit.
3. Create and push a version tag on the reviewed main commit.
4. The Release workflow validates the tag, runs CI again, builds native binaries for the target matrix, packages them and verifies SHA-256 checksums. It creates a draft GitHub release.
5. Inspect the archives, checksums and release notes; publish the draft manually when ready.
6. Publish the crate deliberately with cargo publish --locked from the same clean tag after verifying the package name and crates.io permissions. Automated crates.io publishing is not enabled yet; configure trusted publishing or an appropriately scoped credential before automating this step.

Release builds use native hosted runners: Linux GNU x86_64/ARM64, macOS x86_64/ARM64 and Windows MSVC x86_64. The GNU builds are not static or musl builds. macOS signing/notarization and Windows signing are not implemented. Document any minimum OS/glibc requirements before claiming stable binary compatibility.

Never publish a private session, puzzle input or answer. The released tool must be usable without repository source files; embedded templates must be included in the Cargo package.
