use std::fmt::Write as _;

use crate::application::privacy::{AuditReport, GitignoreReport, HookReport, Rule};

pub(crate) fn print_audit(report: &AuditReport) {
    if report.cached_inputs == 0 {
        println!("No cached inputs are known. Input fingerprint matching is inactive.");
    }
    if report.findings.is_empty() {
        println!("Privacy audit passed.");
    }
    for finding in &report.findings {
        let path = escape_path(&finding.path);
        let rule = match finding.rule {
            Rule::ProhibitedPath => "prohibited path",
            Rule::CachedInput => "cached input",
            Rule::SessionCredential => "session credential",
            Rule::PuzzleProse => "puzzle prose",
        };
        if let Some(commit) = &finding.commit {
            eprintln!("{path} ({commit}) — {rule}");
        } else {
            eprintln!("{path} — {rule}");
        }
    }
}

pub(crate) fn print_hooks(report: &HookReport) {
    if report.installed.is_empty() {
        println!("Git privacy hooks are already installed.");
    }
    for path in &report.installed {
        println!(
            "Installed Git privacy hook {}",
            escape_path(path.as_os_str().as_encoded_bytes())
        );
    }
}

pub(crate) fn print_hook_help() {
    eprintln!(
        "To configure hooks manually, run `aoc privacy audit --staged` in pre-commit and \
         `aoc privacy audit --pre-push \"$1\"` with Git's stdin in pre-push. \
         Abort the hook if its audit fails."
    );
}

pub(crate) fn print_gitignore(report: &GitignoreReport) {
    println!(
        "Added {} privacy patterns to .gitignore.",
        report.added_patterns
    );
    for path in &report.tracked_paths {
        eprintln!("{} — tracked prohibited path", escape_path(path));
    }
    if !report.tracked_paths.is_empty() {
        eprintln!(
            "Review the paths above and run `git rm --cached <path>` to untrack each one you want to keep locally."
        );
    }
}

fn escape_path(path: &[u8]) -> String {
    let mut escaped = String::new();
    for chunk in path.utf8_chunks() {
        escaped.extend(chunk.valid().chars().flat_map(char::escape_debug));
        for byte in chunk.invalid() {
            let _ = write!(escaped, "\\x{byte:02x}");
        }
    }
    escaped
}
