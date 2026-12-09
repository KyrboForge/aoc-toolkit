# Installation and upgrades

The latest published release is **0.1.0-beta.1**, a prerelease. Pin the version when installing from Cargo. See [GitHub Releases](https://github.com/KyrboForge/aoc-toolkit/releases) for release notes.

## Cargo

With a current stable Rust toolchain and Cargo:

```sh
cargo install aoc-toolkit --version 0.1.0-beta.1 --locked
```

## Homebrew

The formula is available for macOS:

```sh
brew install KyrboForge/tap/aoc-toolkit
```

## Prebuilt binaries

Download the archive for your system and its companion `.sha256` file from the [v0.1.0-beta.1 release](https://github.com/KyrboForge/aoc-toolkit/releases/tag/v0.1.0-beta.1). Verify the archive against the checksum, extract it, and put the executable on your `PATH`.

| System | Published archives | Format |
| --- | --- | --- |
| macOS | `aarch64-apple-darwin`, `x86_64-apple-darwin` | `.tar.gz` |
| Linux | `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-gnu` | `.tar.gz` |
| Windows | `x86_64-pc-windows-msvc` (supported), `aarch64-pc-windows-msvc` (published, unsupported) | `.zip` |

Archives use the name `aoc-toolkit-v0.1.0-beta.1-<target>` followed by the archive extension. Linux builds target GNU libc. macOS binaries lack notarization and Windows binaries lack signing. Windows ARM64 is not a supported release target: its archive is published, but nothing promises it works. See [language and platform support](language-support.md) and [credential backend verification](authentication.md#credential-backends).

### Binary compatibility floors

Reading the `0.1.0-beta.1` archives gives these minimum operating system versions:

| Archive | Minimum |
| --- | --- |
| macOS ARM64 | macOS 11.0 |
| macOS x86_64 | macOS 10.12 |
| Linux (GNU), both architectures | glibc 2.39 |

These numbers come from artifact metadata. They are not verified runtime support, and no archive was run at its floor. glibc 2.39 is newer than the versions in Ubuntu 22.04 and Debian 12, so the Linux archives do not run there. Install with Cargo on such systems. Platform tests ran on current CI images, not on the oldest systems the metadata allows.

A prebuilt global executable still needs Rust and Cargo to build and execute your local Rust runner. Check that the selected executable is on your path:

```sh
aoc --version
aoc --help
```

Continue with [authentication](authentication.md) and [Rust project setup](rust-projects.md).

## Upgrading an existing project

Update the global executable and the runner dependency in the solution package together. See the [runner dependency example](rust-projects.md#integrate-an-existing-rust-project). Use the manifest identified by `runner.manifest` in `aoc.toml`. When switching to crates.io, remove any old Git revision or path override for the toolkit, then refresh the lockfile:

```sh
cargo update --manifest-path <runner-manifest> -p aoc-toolkit
```

Replace `<runner-manifest>` with the actual manifest path. If you keep a Git or local dependency, update its revision or checkout instead. Keep your existing project, configuration, and solver files. Verify your session, fetch an unlocked puzzle, and run an implemented solver after upgrading.

### Changes from alpha.2 to alpha.3

Alpha.3 changed the runner protocol. A global CLI using the new protocol requires an updated local runner. Inputs moved to the [account-specific global cache](configuration.md#global-cache). Old project-local input files have no automatic migration or fallback. The CLI acquires missing inputs on demand. A previously stored valid session can be reused.
