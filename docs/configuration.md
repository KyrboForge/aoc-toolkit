# Configuration

## Project configuration

The global CLI searches the current directory and its ancestors for the nearest `aoc.toml`. Use paths relative to the directory containing the file. A single-package Rust project can use:

```toml
schema_version = 1

[project]
language = "rust"
solutions = "src"

[runner]
manifest = "Cargo.toml"
profile = "release"
```

| Field | Meaning |
| --- | --- |
| `schema_version` | Required. Currently `1`. |
| `project.language` | Required. Currently `"rust"`. |
| `project.solutions` | Required. Directory containing the solutions, relative to the project root. |
| `project.year_prefix` | Optional Rust year-directory and module prefix. The default is an empty string. |
| `runner.manifest` | Required. Path to the solution package's Cargo manifest. For a workspace, point to the member package. |
| `runner.profile` | Required. Cargo profile for solver runs and benchmarking. New projects use `"release"`. |
| `runner.binary` | Optional Cargo binary target name. Set it if Cargo needs an explicit target. |

See [progress README settings](progress.md#readme-export) for `[progress.readme]` and [terminal settings](tui.md#settings) for display preferences.

## Global cache

The cache is shared across projects. Default input directories:

| Platform | Default input directory |
| --- | --- |
| macOS | `~/Library/Caches/kyrboforge/aoc-toolkit/inputs` |
| Linux | `$XDG_CACHE_HOME/kyrboforge/aoc-toolkit/inputs`, or `~/.cache/kyrboforge/aoc-toolkit/inputs` by default |
| Windows | `%LOCALAPPDATA%/kyrboforge/aoc-toolkit/inputs` |

Under the cache root, inputs live at `inputs/<account-id>/<year>/<day>.txt`. Cached session-to-account associations live at `sessions/<session-fingerprint>.txt`, with SHA-256 fingerprints of session tokens. Rotating a token preserves input reuse once the new session is associated with the same account. Keep cache data private.

## Environment variables

| Variable | Purpose |
| --- | --- |
| `SESSION_ID` | Override the session source. See [authentication precedence](authentication.md#session-precedence). |
| `AOC_TOOLKIT_CACHE_DIR` | Override the toolkit cache root with an absolute path for development or tests. The shared HTTP coordinator still uses the platform cache directory. |
| `AOC_TOOLKIT_MAINTAINER_CONTACT` | Build-time contact for the HTTP User-Agent. See [contact and reporting](responsible-automation.md#contact-and-reporting). |
