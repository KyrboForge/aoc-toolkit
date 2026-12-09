# Privacy safeguards (`aoc privacy`)

AOC Toolkit keeps puzzle inputs in an account-specific system cache outside your repository and never writes session tokens into generated project files. The `aoc privacy` commands help prevent accidental leaks of Advent of Code inputs, credentials, and puzzle content in your solution repository.

See [Advent of Code — About](https://adventofcode.com/about) for Advent of Code's rules on inputs and puzzle redistribution. Using small, manually selected public examples in local unit tests is not blocked by these checks, but this toolkit does not grant blanket copyright permission to redistribute puzzle content.

## What is checked

All checks run locally with no network access and exit nonzero when findings are detected. Output reports only the file path and matching rule—never secret values, input contents, or matched lines.

| Command | Scope |
| --- | --- |
| `aoc privacy audit` | All tracked paths and blobs in the Git index |
| `aoc privacy audit --staged` | Staged index changes (used by `pre-commit`) |
| `aoc privacy audit --pre-push <remote>` | Commits about to be pushed to `<remote>` |

Detectors:

- **Prohibited paths**: `.env*` (excluding `.env.example`), `.aoc-toolkit/`, `input.txt`, `*.input.txt`, `inputs/**/*.txt`, `input/**/*.txt`, and `puzzle.md`, `puzzle.html`, `puzzle.txt`. Paths with `example` in a file or directory name are exempt from the input and puzzle path rules.
- **Cached input fingerprints**: matches against inputs stored in your local AOC Toolkit cache (whole-file matches, plus copies embedded anywhere in a file for cached inputs of at least 32 bytes). Line endings and trailing whitespace are ignored.
- **AoC session tokens**: Known session fingerprints and Advent of Code session cookie/token shapes. Checks match both indexed filenames and blob content. Cached input matches also apply to filenames. Findings replace a filename containing either match with `[redacted path]`.
- **AoC puzzle-page markers**: Characteristic Advent of Code puzzle-page HTML/text markers.

Small manually included public examples in test code are not flagged.

## Setup, hook chaining, and migrating existing projects

- **New projects**: pass `--privacy-hooks` to opt in during initialization:

  ```sh
  aoc init my-aoc --privacy-hooks
  ```

  The TUI welcome screen offers the same choice: press `i`, then `h` to add the hooks (off by default), then `y`. Cancelling the confirmation clears the choice. Hooks need an existing Git repository whose `pre-commit` and `pre-push` hooks are not already in use. If they cannot be installed, the project is still created and the TUI says why before you continue (`Enter`) or quit (`q`); Git is not initialized and existing hooks are not changed. `aoc init --privacy-hooks` instead exits with an error. To finish later, run `git init` and `aoc privacy install-hooks`, or chain existing hooks with `aoc privacy install-hooks --chain`.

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

### Updating an existing solution project

Upgrading `aoc` does not change the files or hooks already in your repository. Nothing below deletes data, rewrites history, or overwrites your files.

1. Add missing ignore rules with `aoc privacy gitignore`, then run `aoc privacy audit`. Handle findings as described under [Remediation](#remediation).
2. Install hooks with `aoc privacy install-hooks` (`--chain` if you already have hooks). To refresh an older AOC Toolkit guard, delete the lines from `# BEGIN AOC Toolkit privacy guard` through `# END AOC Toolkit privacy guard` yourself, then run `aoc privacy install-hooks --chain`.
3. Pick up newer AI-assistant and privacy guidance by generating a throwaway reference project outside your repository and comparing it by hand:

   ```sh
   aoc init ../aoc-reference
   git diff --no-index AGENTS.md ../aoc-reference/AGENTS.md
   ```

   Do the same for `CLAUDE.md` and the Privacy section of `README.md`. Copy over only what you want; keep your own rules and solutions.

## Limitations

- **`.gitignore` does not untrack files**: once a file is committed or staged, ignoring it later has no effect until you untrack it.
- **Hooks are bypassable**: `git commit --no-verify` and `git push --no-verify` skip local hooks. Passing hooks is not proof that a repository has no leaks.
- **Partial or edited copies**: modified, reformatted, or truncated puzzle prose and personal puzzle answers are not reliably detected.
- **Short inputs**: embedded fingerprint scanning skips cached inputs shorter than 32 bytes (exact whole-file fingerprints still apply).
- **Cache location**: The default cache is outside the solution repository. Keep any `AOC_TOOLKIT_CACHE_DIR` override outside tracked paths and accessible only to your account.
- **Git scope**: Audits read Git blobs, including the bytes stored as a symlink target. They do not follow links, descend into submodule repositories, or scan unstaged files, ref names, commit messages, or tag messages. Shallow repositories cannot audit history beyond their shallow boundary.
- **Encodings and size**: The audit scans raw bytes, including binary blobs, and decodes UTF-16 blobs that start with a byte-order mark. The decoder does not handle unmarked UTF-16, other encodings, or compressed data. Blobs are read into memory, so very large files can exhaust available memory.
- **CI has no local input cache**: input fingerprints are derived only from inputs cached on the current machine, so CI runs path, puzzle-marker, and token-shape rules only.
- **Not a general secret scanner**: `aoc privacy` targets AoC artifacts and session tokens rather than arbitrary third-party API keys.
- **Local output**: `aoc run` prints answers, and solver panic messages or `stderr` can expose input fragments. Keep that output out of tracked files and public issues. Plain CLI run and benchmark reports contain statuses and timings without answers or inputs. TUI runs and CLI submissions that obtain answers from a solver use a temporary report with answers. The host cleans up the report directory on success, failure, and cancellation. A killed `aoc` process can leave it in the OS temporary directory. On Unix the host creates the directory with mode `0700` and the current runner creates answer reports with mode `0600`, subject to a stricter umask. On Windows access depends on the temporary directory's permissions.
- **Submission history is answer data**: Answer fingerprints use a per-installation random key and HMAC-SHA-256. Someone with the history and its neighboring key can test candidate answers, especially in small answer spaces. Numeric bounds can reveal rejected integer guesses. The submission store restricts file permissions on Unix. See [answer submission](submission.md#history-can-reveal-answers).
- **Outgoing history scope**: Each pushed ref excludes only commits reachable from its own old tip, when Git reports that tip on hook stdin and it resolves locally. New refs and unresolved old tips scan all locally reachable history. Local `refs/remotes/*` and other ref updates do not shorten that range. Large histories can take longer. The `--pre-push <remote>` argument remains required for hook compatibility.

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

For a secondary check in a solution repository, add `.github/workflows/privacy.yml` yourself:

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
        working-directory: ${{ runner.temp }}
        run: >-
          cargo install aoc-toolkit --git https://github.com/KyrboForge/aoc-toolkit
          --rev eaa102065bd68b3fdc8c0b47636ddaa99bf3bc6c
          --locked --no-default-features --features cli
      - name: Run privacy audit
        run: aoc privacy audit
```

The workflow needs no secrets: do not give it `SESSION_ID`.

- **Pinned source**: This revision includes both BOM-marked UTF-16 scanning and detection of session tokens in filenames. The published `0.1.0-beta.1` misses those cases. Use a release that includes both checks when moving the pin to a crates.io version.
- **Scope in CI**: With no local AoC input cache, CI applies path, puzzle-marker, and token-shape rules to the checkout's index. Earlier commits are outside that audit's scope.

## Maintainer verification checklist before release

### Covered by automated tests

Confirm CI is green on the release commit. Tests use synthetic data and temporary repositories.

| Behavior | Tests |
| --- | --- |
| Findings do not print secrets or input contents | `detects_full_cached_inputs_credentials_and_prose_without_printing_them` |
| Staged versus unstaged, and outgoing history per ref | `audits_index_and_only_staged_changes_when_requested`, `pre_push_*` |
| Hooks are opt-in and existing hooks are preserved | `init_installs_hooks_only_when_explicitly_requested`, `privacy_hooks_stay_off_unless_toggled_on_the_confirmation_screen`, `cancelling_the_confirmation_forgets_the_hook_selection`, `failed_hooks_keep_the_project_without_touching_git`, `hook_failure_notice_explains_and_waits_for_a_choice`, `refuses_foreign_hook_without_changing_either_and_honors_hooks_path`, `refuses_shared_hooks_and_non_shell_hooks`, `refuses_symlink_hooks_and_gitignore`, `refuses_inactive_hook_without_modifying_either_hook`, `chained_*` |
| Real commits and local pushes are blocked | `hooks_block_real_commit_and_local_push` |
| No files are deleted or unstaged; example paths are kept | `gitignore_appends_missing_defaults_and_leaves_index_and_files_in_place`, `example_paths_exempt_only_path_rules_in_staged_and_outgoing_content` |
| Scaffold and migration ignore the same paths | `scaffold_and_migration_use_the_same_privacy_patterns` |
| Generated agent guidance keeps its privacy rules | `tests/cli_init.rs` |
| UTF-16 files with a byte-order mark are read | `detects_bom_marked_utf16_content_without_printing_it`, `detects_raw_content_in_bom_marked_files_without_duplicate_findings` in `tests/privacy.rs` |
| Run reports are removed after failure and cancellation, and answer reports are owner-only on Unix | `runner_reports_stay_private_and_are_removed_after_failure_and_cancellation`, `answer_reports_are_private_in_a_searchable_directory` |
| Account identifiers are redacted from rendered errors | `io_display_redacts_*`, `read_error_redacts_account_id`, `pending_store_and_errors_redact_paths_and_account_ids` |
| Demo sources hold no private-data shapes, and demo sandboxes are isolated | `demo_files_contain_no_private_data_shapes`, `sandbox_is_deterministic_isolated_and_shows_every_state` |
| Demo sources and media stay out of the published crate | CI package check in `.github/workflows/ci.yml` |

Some hook-chaining, symlink, and permission tests run on Unix only.

### Checked by reading the code, with no automated guard

Recheck when these areas change.

- Generated `README.md` carries its Privacy section, and `AGENTS.md` keeps its no-solving rules (tests check only its privacy heading and the `CLAUDE.md` include).
- The CLI and generated runner print error messages, not their `Debug` form.
- Stored benchmark records contain no inputs or answers and live under the ignored `.aoc-toolkit/`.
- The browser extension's native host only answers a ping.

### Needs a maintainer

None of these is complete until checked off for the release.

- [ ] Commit and push with installed hooks on a real Linux desktop.
- [ ] The same on Windows with Git for Windows.
- [ ] Welcome-screen initialization with hooks in real terminals.
- [ ] OS-backed keychain access on supported desktops and TUI terminal paste and restore.
- [ ] Temporary answer report access under the Windows user profile and a browser round trip using the registered extension.
- [ ] The optional workflow above on a GitHub Actions runner.
- [ ] `cargo package --locked --list`: no inputs, `.env` files, or local reports. `Cargo.toml` sets no `include` and excludes only `demos/`, `tests/demo.rs`, and `docs/assets/`, so check everything else in the list.
- [ ] No real tokens, inputs, answers, or puzzle prose in the repository, docs, templates, or demo data.
