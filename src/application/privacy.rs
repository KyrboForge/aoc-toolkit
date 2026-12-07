//! Offline privacy checks for Git content and local hook installation.

mod detect;
mod git;
mod hooks;

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use thiserror::Error;

use crate::project::{Project, ProjectError};
use crate::scaffold::{error::ScaffoldError, filesystem::ScaffoldPlan};

use self::detect::{Detector, prohibited_path};
use self::git::Git;
use self::hooks::{existing_file, plan_file};

/// Privacy defaults shared with the Rust project template.
pub const GITIGNORE_PATTERNS: &[&str] = &[
    "input.txt",
    "*.input.txt",
    "/inputs/**/*.txt",
    "/input/**/*.txt",
    "puzzle.md",
    "puzzle.html",
    "puzzle.txt",
    "!**/*example*/**/input.txt",
    "!**/*example*/**/*.input.txt",
    "!**/*example*/**/puzzle.md",
    "!**/*example*/**/puzzle.html",
    "!**/*example*/**/puzzle.txt",
    "!*example*.input.txt",
    "!/inputs/**/*example*.txt",
    "!/inputs/**/*example*/**/*.txt",
    "!/input/**/*example*.txt",
    "!/input/**/*example*/**/*.txt",
    "/.aoc-toolkit/",
    "*/**/.aoc-toolkit/",
    ".env",
    ".env.*",
    "!.env.example",
];

#[derive(Debug, Error)]
pub enum PrivacyError {
    #[error("Run this command inside a Git repository")]
    NotRepository,

    #[error("Run this command inside a Git worktree or an Advent of Code project")]
    NotProject,

    #[error("Cannot run Git: {0}")]
    GitIo(#[source] io::Error),

    #[error("Git {0} failed during privacy checks")]
    Git(&'static str),

    #[error("Git returned unexpected data during privacy checks")]
    GitData,

    #[error("Cannot audit an unmerged Git index")]
    UnmergedIndex,

    #[error("Invalid pre-push input from Git")]
    PushInput,

    #[error("Cannot resolve an outgoing ref to a commit")]
    OutgoingCommit,

    #[error("Cannot determine the local privacy cache location")]
    CacheLocation,

    #[error("Cannot inspect the local privacy cache: {0}")]
    CacheIo(#[source] io::Error),

    #[error("Effective Git hooks directory is outside this worktree and its Git common directory")]
    SharedHooks,

    #[error("Existing {0} hook requires --chain")]
    ExistingHook(&'static str),

    #[error("Cannot chain {0}: expected a UTF-8 sh, bash, dash, or zsh script with a shebang")]
    UnsupportedHook(&'static str),

    #[error("Cannot chain {0}: existing hook is not executable")]
    InactiveHook(&'static str),

    #[error("Cannot set Git hook permissions: {0}")]
    HookPermissions(#[source] io::Error),

    #[error(transparent)]
    Scaffold(#[from] ScaffoldError),

    #[error(transparent)]
    Project(#[from] ProjectError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    ProhibitedPath,
    CachedInput,
    SessionCredential,
    PuzzleProse,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    /// Git path bytes, relative to the repository root.
    pub path: Vec<u8>,
    pub rule: Rule,
    pub commit: Option<String>,
}

#[derive(Debug, Default)]
pub struct AuditReport {
    pub findings: Vec<Finding>,
    pub cached_inputs: usize,
}

#[derive(Debug, Clone, Copy)]
pub enum AuditScope<'a> {
    Index,
    Staged,
    PrePush { updates: &'a [u8] },
}

/// Audits Git blobs using local data and returns path and rule metadata.
///
/// # Errors
/// Returns an error if Git history, the index, or the privacy cache cannot be inspected.
pub fn audit(directory: &Path, scope: AuditScope<'_>) -> Result<AuditReport, PrivacyError> {
    let git = Git::discover(directory)?;
    let detector = Detector::from_local_cache()?;
    let mut report = AuditReport {
        cached_inputs: detector.input_count(),
        ..AuditReport::default()
    };
    let mut blob_rules = HashMap::new();
    let mut scan = |entry: git::Entry<'_>, commit: Option<&str>| {
        let path_is_prohibited = prohibited_path(entry.path);
        let mut rules = Vec::new();
        if path_is_prohibited {
            rules.push(Rule::ProhibitedPath);
        }
        if let Some(oid) = entry.blob {
            let detected = match blob_rules.entry(oid.to_owned()) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let blob = git.blob(oid)?;
                    entry.insert(detector.content_rules(&blob))
                }
            };
            rules.extend_from_slice(detected);
        }
        if !rules.is_empty() {
            let path = detector.public_path(entry.path);
            report
                .findings
                .extend(rules.into_iter().map(|rule| Finding {
                    path: path.clone(),
                    rule,
                    commit: commit.map(str::to_owned),
                }));
        }
        Ok(())
    };

    match scope {
        AuditScope::Index => git.index(|entry| scan(entry, None))?,
        AuditScope::Staged => git.staged(|entry| scan(entry, None))?,
        AuditScope::PrePush { updates } => git.outgoing(updates, scan)?,
    }
    Ok(report)
}

#[derive(Debug)]
pub struct GitignoreReport {
    pub added_patterns: usize,
    /// Repository-relative paths already in the index.
    pub tracked_paths: Vec<Vec<u8>>,
}

/// Adds missing privacy patterns to the Git worktree or project root's .gitignore.
///
/// # Errors
/// Returns an error if the root, index, or .gitignore cannot be inspected or updated safely.
pub fn update_gitignore(directory: &Path) -> Result<GitignoreReport, PrivacyError> {
    let mut tracked_paths = Vec::new();
    let root = match Git::discover(directory) {
        Ok(git) => {
            let root = git.worktree()?;
            let detector = Detector::from_local_cache()?;
            let mut seen = HashSet::new();
            git.index(|entry| {
                if prohibited_path(entry.path) && seen.insert(entry.path.to_vec()) {
                    tracked_paths.push(detector.public_path(entry.path));
                }
                Ok(())
            })?;
            root
        }
        Err(PrivacyError::NotRepository) => match Project::discover(directory) {
            Ok(project) => project.root,
            Err(ProjectError::NotFound { .. }) => return Err(PrivacyError::NotProject),
            Err(error) => return Err(error.into()),
        },
        Err(error) => return Err(error),
    };

    let path = Path::new(".gitignore");
    let existing = existing_file(&root, path)?;
    let original = existing.as_deref().unwrap_or_default();
    let lines: HashSet<_> = original.lines().collect();
    let mut content = original.to_owned();
    let mut added_patterns = 0;
    // shortcut: Existing pattern precedence is preserved, review conflicting rules manually.
    for pattern in GITIGNORE_PATTERNS {
        // A negation must follow any ignore rule appended above it, even if already present.
        if !lines.contains(pattern) || (added_patterns != 0 && pattern.starts_with('!')) {
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(pattern);
            content.push('\n');
            added_patterns += 1;
        }
    }

    if added_patterns != 0 {
        let mut plan = ScaffoldPlan::default();
        plan_file(&mut plan, path, existing, content)?;
        plan.apply(&root)?;
    }
    Ok(GitignoreReport {
        added_patterns,
        tracked_paths,
    })
}

pub use hooks::{HookReport, install_hooks};
