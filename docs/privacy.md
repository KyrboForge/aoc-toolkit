# Privacy safeguards (`aoc privacy`)

AOC Toolkit keeps puzzle inputs in an account-specific system cache outside your repository and never writes session tokens into generated project files. The `aoc privacy` commands help prevent accidental leaks of Advent of Code inputs, credentials, and puzzle content in your solution repository.

See [Advent of Code — About](https://adventofcode.com/about) for Advent of Code's rules on inputs and puzzle redistribution. Using small, manually selected public examples in local unit tests is not blocked by these checks, but this toolkit does not grant blanket copyright permission to redistribute puzzle content.

## What is checked

All checks run locally with no network access and exit nonzero when findings are detected. Output reports only the file path and matching rule—never secret values, input contents, or matched lines.

| Command | Scope |
| --- | --- |
| `aoc privacy audit` | All tracked files and staged index entries |
| `aoc privacy audit --staged` | Staged index changes (used by `pre-commit`) |
| `aoc privacy audit --pre-push <remote>` | Commits about to be pushed to `<remote>` |

Detectors:

- **Prohibited paths**: `.env*` (excluding `.env.example`), `.aoc-toolkit/`, `input.txt`, `*.input.txt`, `inputs/**/*.txt`, `input/**/*.txt`, and `puzzle.md`, `puzzle.html`, `puzzle.txt`. Paths with `example` in a file or directory name are exempt from the input and puzzle path rules.
- **Cached input fingerprints**: matches against inputs stored in your local AOC Toolkit cache (whole-file matches, plus copies embedded anywhere in a file for cached inputs of at least 32 bytes). Line endings and trailing whitespace are ignored.
- **AoC session tokens**: Known session fingerprints and Advent of Code session cookie/token shapes.
- **AoC puzzle-page markers**: Characteristic Advent of Code puzzle-page HTML/text markers.

Small manually included public examples in test code are not flagged.

## Setup, hook chaining, and migrating existing projects

- **New projects**: pass `--privacy-hooks` to opt in during initialization:

  ```sh
  aoc init my-aoc --privacy-hooks
  ```

- **Existing projects (`.gitignore`)**: append missing privacy ignore patterns without overwriting existing rules:

  ```sh
  aoc privacy gitignore
  ```

  If sensitive paths are already tracked by Git, `aoc privacy gitignore` lists them with a `git rm --cached` hint and never modifies the Git index or history for you.

- **Existing projects (Git hooks)**: install `pre-commit` (`--staged`) and `pre-push` (`--pre-push`) hooks:

  ```sh
  aoc privacy install-hooks
  aoc privacy install-hooks --chain
  ```

  Hook installation is opt-in, honors `core.hooksPath`, and refuses shared or global hook directories outside the repository. It never overwrites foreign hooks; `--chain` inserts a marked AOC Toolkit block into an existing POSIX shell hook. Installed hooks require `aoc` on `PATH` and fail closed if `aoc` is unavailable or returns an error. On Unix, `--chain` refuses foreign hooks that their owner cannot execute without modifying either hook; enable the existing hook yourself only if you intend Git to run it. Re-running installation on a marked AOC Toolkit hook remains safe. Git 2.31 or newer is required.

  A chained `pre-commit` audits both before and after the existing body. The hook re-runs itself as a child process to execute the body, which stays unmodified at the end of the file, so `exit`, `exec`, `set -e`, directory/environment changes and traps cannot skip the final audit. Its nonzero exit status is preserved even if the final audit also fails. An initial audit failure prevents the existing body from running. Fresh hooks and chained `pre-push` hooks still audit once before any existing body; pre-push stdin is replayed for that body.

  For manual integration, keep those same audit boundaries and preserve failures. Hook installation recognizes its existing marker and does not migrate previously installed hook bodies; review or replace older guards manually when upgrading.

## Limitations

- **`.gitignore` does not untrack files**: once a file is committed or staged, ignoring it later has no effect until you untrack it.
- **Hooks are bypassable**: `git commit --no-verify` and `git push --no-verify` skip local hooks. Passing hooks is not proof that a repository has no leaks.
- **Partial or edited copies**: modified, reformatted, or truncated puzzle prose and personal puzzle answers are not reliably detected.
- **Short inputs**: embedded fingerprint scanning skips cached inputs shorter than 32 bytes (exact whole-file fingerprints still apply).
- **Commit messages are not scanned**: do not paste answers, tokens, or puzzle text into commit messages.
- **CI has no local input cache**: input fingerprints are derived only from inputs cached on the current machine, so CI runs path, puzzle-marker, and token-shape rules only.
- **Not a general secret scanner**: `aoc privacy` targets AoC artifacts and session tokens rather than arbitrary third-party API keys.
- **Local output is not covered**: `aoc run` prints answers, and a solver panic or `stderr` output can show input fragments. Do not redirect that output into tracked files or paste it into public issues. The TUI passes answers through a temporary report that is removed afterwards, but a killed process can leave it in the OS temporary directory.
- **Outgoing history scope**: pre-push audits exclude only remote commit OIDs reported by Git on hook stdin that resolve locally. Local `refs/remotes/*` are never trusted, including stale refs after a branch deletion or force push. A new ref, or an unknown remote OID, therefore audits its whole reachable history (fail closed), even if some commits already exist on another remote ref. Large histories can take longer. The `--pre-push <remote>` argument remains required for hook compatibility.

## Cache-path diagnostics

Client and star-snapshot filesystem error messages replace the numeric account component in `inputs/<account-id>/...` and `stars/<account-id>/...` with `[account]` and the SHA-256 filename component in `sessions/<fingerprint>.txt` with `[session]`. This covers both the primary path and paths embedded in the underlying I/O error message, including Unix separators and raw or escaped Windows separators. The cache location, year/day, filename suffix and useful operating-system error text remain visible.

This protects rendered (`Display`) client errors used by the CLI and TUI. Raw typed errors, their `Debug` representation and underlying sources retain diagnostic data; library callers must not publish them. It is layout-specific redaction, not a general scrubber for arbitrary paths or subprocess output. Privacy audit findings continue to report exact repository-relative paths, with the existing control-character escaping and recognizable-secret protection.

## False positives

- Paths containing `example` (such as `example.input.txt`, `inputs/day1_example.txt` or `tests/examples/input.txt`) are exempt only from input and puzzle path rules. Cached input matches (exact or embedded), credentials and puzzle markers are still checked, including in `*.example` files.
- If a legitimate file triggers a path, marker, or token-shape rule, inspect the reported path and rule locally—`audit` does not print file contents—and verify whether sensitive data is actually present rather than bypassing the check.

## Remediation

Nothing is automated by `aoc privacy` when a leak is found:

1. **Staged but uncommitted**: unstage safely with `git restore --staged <path>` (or `git reset HEAD -- <path>`).
2. **Tracked in the working branch**: add ignore rules (`aoc privacy gitignore`), then untrack without deleting your local file:

   ```sh
   git rm --cached <path>
   ```

3. **Exposed AoC session token**: rotate the token immediately by logging out of Advent of Code in your browser and signing back in, then re-run `aoc auth login` (and update any `.env` or CI secrets).
4. **Already pushed to remote history**: a follow-up commit does not remove data from Git history. Clean history manually (for example with `git filter-repo` followed by force-pushing and re-cloning), and rotate any exposed session token.

## Optional GitHub Actions workflow

If you want a secondary check in a generated solution repository, you can add a workflow like `.github/workflows/privacy.yml`:

```yaml
name: Privacy audit

on:
  pull_request:
  push:

permissions:
  contents: read

jobs:
  privacy:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Install aoc-toolkit
        run: cargo install aoc-toolkit --version <release-with-aoc-privacy> --locked --no-default-features --features cli
      - name: Run privacy audit
        run: aoc privacy audit
```

Caveats for CI:

- **Set the version yourself**: `0.1.0-alpha.5` and earlier releases do not contain `aoc privacy`, so the pinned install above works only after you replace the version with a later release that includes it.
- **Scope in CI**: CI runners have no local AoC input cache, so CI enforces path, puzzle-marker, and token-shape checks, not local input-fingerprint matching.

## Maintainer verification checklist before release

- Run `cargo fmt-check`, `cargo lint`, `cargo lint-core`, `cargo test-all`, and `cargo check-all` (plus feature-isolated test targets) using synthetic offline fixtures only.
- Run `cargo package --locked --list` and inspect the file list carefully (`Cargo.toml` excludes only the demo sources, `tests/demo.rs` and `docs/assets/`, so any other untracked or non-ignored files in the working tree must not leak into the tarball when packaging).
- Confirm no real session tokens, `.env` files, personal AoC inputs, answers, or puzzle prose exist in the repository, docs, templates, or demo data.
- Verify `aoc privacy` unit/integration tests and hook-chaining behavior on temporary repositories without touching global Git config or real caches.
