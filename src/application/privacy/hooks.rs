use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::scaffold::error::ScaffoldError;
use crate::scaffold::filesystem::{ScaffoldPlan, read_file};

use super::PrivacyError;
use super::git::Git;

const MARKER: &str = "# BEGIN AOC Toolkit privacy guard";
const PREFLIGHT: &str = r"if ! command -v aoc >/dev/null 2>&1; then
    printf '%s\n' 'AOC Toolkit privacy guard: aoc is required on PATH.' >&2
    exit 1
fi
";
const PRE_COMMIT: &str = "aoc privacy audit --staged || exit $?\n";
const PRE_PUSH: &str = "aoc privacy audit --pre-push=\"${1-}\" || exit $?\n";
// The hook re-runs itself so the original body stays unmodified at the end of the file,
// where exit, exec, traps and environment changes cannot skip the final audit.
const CHAINED_COMMIT: &str = r#"if [ "${aoc_privacy_chained-}" != 1 ]; then
    aoc privacy audit --staged || exit $?
    aoc_privacy_status=0
    aoc_privacy_chained=1 "$0" "$@" || aoc_privacy_status=$?
    aoc privacy audit --staged || {
        aoc_privacy_audit_status=$?
        [ "$aoc_privacy_status" -ne 0 ] || aoc_privacy_status=$aoc_privacy_audit_status
    }
    exit "$aoc_privacy_status"
fi
unset aoc_privacy_chained
"#;
const CHAINED_PUSH: &str = r#"aoc_privacy_stdin=$(mktemp "${TMPDIR:-/tmp}/aoc-privacy.XXXXXXXX") || exit 1
trap 'rm -f -- "$aoc_privacy_stdin"' 0
trap 'exit 1' HUP INT TERM
cat >"$aoc_privacy_stdin" || exit 1
aoc privacy audit --pre-push="${1-}" <"$aoc_privacy_stdin" || exit $?
exec <"$aoc_privacy_stdin"
rm -f -- "$aoc_privacy_stdin" || exit 1
trap - 0 HUP INT TERM
unset aoc_privacy_stdin
"#;

#[derive(Debug)]
pub struct HookReport {
    pub installed: Vec<PathBuf>,
}

/// Installs local Git hooks without changing Git configuration.
///
/// # Errors
/// Returns an error if no repository was found, an existing hook cannot be preserved,
/// or a hook cannot be installed safely.
pub fn install_hooks(directory: &Path, chain: bool) -> Result<HookReport, PrivacyError> {
    let git = Git::discover(directory)?;
    let hooks = git.path(&["--git-path", "hooks"])?;
    let common = git.path(&["--git-common-dir"])?;
    let worktree = if git.is_bare()? {
        None
    } else {
        Some(git.worktree()?)
    };
    let (root, relative) = worktree
        .as_ref()
        .and_then(|root| {
            hooks
                .strip_prefix(root)
                .ok()
                .map(|relative| (root, relative))
        })
        .or_else(|| {
            hooks
                .strip_prefix(&common)
                .ok()
                .map(|relative| (&common, relative))
        })
        .ok_or(PrivacyError::SharedHooks)?;

    let mut plan = ScaffoldPlan::default();
    let paths = ["pre-commit", "pre-push"].map(|hook| (hook, relative.join(hook)));
    for (name, path) in &paths {
        let existing = match existing_file(root, path) {
            Err(ScaffoldError::Io { source, .. }) if source.kind() == ErrorKind::InvalidData => {
                return Err(if chain {
                    PrivacyError::UnsupportedHook(name)
                } else {
                    PrivacyError::ExistingHook(name)
                });
            }
            result => result?,
        };
        if existing
            .as_ref()
            .is_some_and(|text| text.lines().any(|line| line == MARKER))
        {
            continue;
        }
        #[cfg(unix)]
        if chain && existing.is_some() {
            use std::os::unix::fs::PermissionsExt;
            let metadata = root
                .join(path)
                .symlink_metadata()
                .map_err(PrivacyError::HookPermissions)?;
            // Owner bit only: Git ignores a hook its owner cannot execute.
            if metadata.permissions().mode() & 0o100 == 0 {
                return Err(PrivacyError::InactiveHook(name));
            }
        }
        let content = hook_content(name, existing.as_deref(), chain)?;
        plan_file(&mut plan, path, existing, content)?;
    }

    let report = plan.apply(root)?;
    #[cfg(unix)]
    for (_, path) in &paths {
        make_executable(&root.join(path))?;
    }
    Ok(HookReport {
        installed: report.created.into_iter().chain(report.updated).collect(),
    })
}

pub(super) fn existing_file(root: &Path, path: &Path) -> Result<Option<String>, ScaffoldError> {
    match read_file(root, path) {
        Ok(content) => Ok(Some(content)),
        Err(ScaffoldError::FileNotFound(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn plan_file(
    plan: &mut ScaffoldPlan,
    path: &Path,
    existing: Option<String>,
    content: String,
) -> Result<(), ScaffoldError> {
    if let Some(existing) = existing {
        plan.update_file(path, existing, content)
    } else {
        plan.add_file(path, content)
    }
}

fn hook_content(
    name: &'static str,
    existing: Option<&str>,
    chain: bool,
) -> Result<String, PrivacyError> {
    let (script, chained) = match existing {
        Some(_) if !chain => return Err(PrivacyError::ExistingHook(name)),
        Some(script) => (script.replace("\r\n", "\n"), true),
        None => ("#!/bin/sh\n".to_owned(), false),
    };
    let (shebang, body) = script.split_once('\n').unwrap_or((&script, ""));
    if !shell_shebang(shebang) {
        return Err(PrivacyError::UnsupportedHook(name));
    }

    let audit = match (name, chained) {
        ("pre-commit", true) => CHAINED_COMMIT,
        ("pre-commit", false) => PRE_COMMIT,
        (_, true) => CHAINED_PUSH,
        (_, false) => PRE_PUSH,
    };
    Ok(format!(
        "{shebang}\n{MARKER}\n{PREFLIGHT}{audit}# END AOC Toolkit privacy guard\n{body}"
    ))
}

fn shell_shebang(line: &str) -> bool {
    let Some(interpreter) = line.strip_prefix("#!") else {
        return false;
    };
    let mut words = interpreter.split_ascii_whitespace();
    let Some(program) = words.next().filter(|program| program.starts_with('/')) else {
        return false;
    };
    let program = program.rsplit('/').next().unwrap_or(program);
    let shell = if program == "env" {
        match words.next() {
            Some("-S") => words.next(),
            shell => shell,
        }
    } else {
        Some(program)
    };
    matches!(shell, Some("sh" | "bash" | "dash" | "zsh"))
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), PrivacyError> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let metadata = path
        .symlink_metadata()
        .map_err(PrivacyError::HookPermissions)?;
    if !metadata.is_file() {
        return Err(ScaffoldError::NotFile(path.to_path_buf()).into());
    }
    let mut permissions = metadata.permissions();
    let mode = permissions.mode();
    if mode & 0o100 == 0 {
        permissions.set_mode(mode | 0o100);
        fs::set_permissions(path, permissions).map_err(PrivacyError::HookPermissions)?;
    }
    Ok(())
}
