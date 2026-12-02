use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

use super::benchmark::{
    self, BenchmarkDayOutcome, BenchmarkError, BenchmarkExecution, BenchmarkPartOutcome,
    BenchmarkPhase, BenchmarkRequest,
};
use crate::adapters::{self, scrub_runner_env};
use crate::benchmark::FailureStage;
use crate::benchmark::history::{
    BenchmarkRecord, ComparePolicy, Comparison, EnvironmentMetadata, FailureRecord,
    HISTORY_SCHEMA_VERSION, HistoryCursor, HistoryFilter, HistoryPage, HistoryQuery,
    HistoryQueryError, HistoryStoreError, LocalHistoryStore, METHODOLOGY_VERSION, Metadata,
    MetadataUnavailableReason, NoBaselineReason, PartBaselineOutcome, PartBaselineResult,
    PartRecord, PhaseRecord, ProjectScope, RecordError, RecordStatus, RecordSummary, RunId,
    SelectionMetadata, VcsMetadata, compare_scoped,
};
use crate::project::{Language, Project};

/// Suggested CLI exit status when measurements succeeded but persisting history failed.
pub const HISTORY_SAVE_FAILED_EXIT_CODE: u8 = 3;

const SUBPROCESS_TIMEOUT: Duration = Duration::from_secs(5);
const GIT_REVISION_MAX_BYTES: u64 = 128;

/// Controls whether a benchmark execution is recorded into local history.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RecordMode {
    #[default]
    Record,
    Skip,
}

/// Complete outcome of executing and optionally recording a benchmark run.
#[derive(Debug)]
pub struct RecordedBenchmark {
    pub execution: BenchmarkExecution,
    pub recording: RecordingOutcome,
    /// Per-part automatic baselines for the saved run; `None` when nothing was
    /// recorded or the history could not be listed.
    pub comparison: Option<Vec<PartBaselineResult>>,
}

impl RecordedBenchmark {
    /// Computes the CLI exit status matching the documented benchmark history policy:
    /// `1` when any benchmark day/part failed, `3` when all benchmarks succeeded
    /// but history persistence failed, and `0` otherwise.
    #[must_use]
    pub fn suggested_exit_code(&self) -> u8 {
        if !self.execution.is_success() {
            1
        } else if self.recording.is_failed()
            || matches!(
                self.recording,
                RecordingOutcome::NotRecorded(NotRecordedReason::InvalidExecution)
            )
        {
            HISTORY_SAVE_FAILED_EXIT_CODE
        } else {
            0
        }
    }
}

/// Outcome of attempting to persist a benchmark execution into local history.
#[derive(Debug)]
pub enum RecordingOutcome {
    Saved {
        run_id: RunId,
        relative_path: PathBuf,
    },
    Skipped(SkipReason),
    NotRecorded(NotRecordedReason),
    Failed(HistoryStoreError),
}

impl RecordingOutcome {
    /// Returns `true` when persisting to local history failed due to a storage error.
    #[must_use]
    pub const fn is_failed(&self) -> bool {
        matches!(self, Self::Failed(_))
    }

    /// Returns the underlying storage error when [`RecordingOutcome::Failed`].
    #[must_use]
    pub const fn error(&self) -> Option<&HistoryStoreError> {
        match self {
            Self::Failed(err) => Some(err),
            Self::Saved { .. } | Self::Skipped(_) | Self::NotRecorded(_) => None,
        }
    }
}

/// Reason recording was intentionally bypassed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    NoHistory,
}

/// Reason a completed execution could not be recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotRecordedReason {
    InvalidExecution,
}

/// Errors returned by offline benchmark history queries and comparisons.
#[derive(Debug, Error)]
pub enum BenchmarkHistoryError {
    #[error(transparent)]
    InvalidFilter(#[from] HistoryQueryError),

    #[error(transparent)]
    Store(#[from] HistoryStoreError),

    #[error("No recorded benchmark runs match the requested filter")]
    NoRunsFound,

    #[error("No comparable baseline run found for `{target_run_id}`")]
    NoBaselineFound { target_run_id: RunId },
}

/// Host metadata captured outside measured benchmark regions for record construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordContext {
    pub run_id: RunId,
    pub recorded_at: String,
    pub toolkit_version: String,
    pub project: ProjectScope,
    pub language: String,
    pub profile: String,
    pub runtime: Metadata<String>,
    pub environment: EnvironmentMetadata,
    pub vcs: Metadata<VcsMetadata>,
    pub input_identity: Metadata<String>,
}

impl RecordContext {
    /// Collects non-sensitive host, runtime, hardware, and VCS metadata after
    /// solver measurements complete.
    #[must_use]
    pub fn collect(project: &Project, cancelled: &AtomicBool) -> Self {
        let (run_id, recorded_at) = RunId::generate_with_timestamp();
        let hardware = match std::thread::available_parallelism() {
            Ok(count) => Metadata::Available(format!("{count} logical cpus")),
            Err(_) => Metadata::Unavailable(MetadataUnavailableReason::NotAvailable),
        };
        Self {
            run_id,
            recorded_at,
            toolkit_version: env!("CARGO_PKG_VERSION").to_owned(),
            project: ProjectScope::from_root(
                &project.root,
                Metadata::Unavailable(MetadataUnavailableReason::NotAvailable),
            ),
            language: language_id(project.config.project.language).to_owned(),
            profile: project.config.runner.profile.clone(),
            runtime: adapters::runtime_version(project, cancelled),
            environment: EnvironmentMetadata {
                os: std::env::consts::OS.to_owned(),
                arch: std::env::consts::ARCH.to_owned(),
                hardware,
            },
            vcs: collect_vcs_metadata(&project.root),
            input_identity: Metadata::Unavailable(MetadataUnavailableReason::NotCollected),
        }
    }
}

/// Converts a validated [`BenchmarkExecution`] and [`BenchmarkRequest`] into a
/// validated [`BenchmarkRecord`].
///
/// # Errors
///
/// Returns [`RecordError`] if the execution options mismatch, the parts are
/// empty/invalid, or any record invariant fails.
pub fn record_from_execution(
    execution: &BenchmarkExecution,
    request: &BenchmarkRequest,
    context: &RecordContext,
) -> Result<BenchmarkRecord, RecordError> {
    if execution.options != request.options() {
        return Err(RecordError::InvalidSelection);
    }

    let request_selection = request.selection();
    let year = request_selection
        .year
        .map(u16::try_from)
        .transpose()
        .map_err(|_| RecordError::InvalidSelection)?;
    let selection = SelectionMetadata {
        year,
        day: request_selection.day,
        part: request_selection.part,
        all: request_selection.all,
        iterations: execution.options.iterations(),
        warmup: execution.options.warmup(),
    };

    let mut parts = Vec::new();
    for day in &execution.days {
        match &day.outcome {
            BenchmarkDayOutcome::Measured { parts: day_parts } => {
                for part in day_parts {
                    let (parse, execute) = match part.outcome {
                        BenchmarkPartOutcome::Completed { parse, execute } => {
                            (PhaseRecord::Measured(parse), PhaseRecord::Measured(execute))
                        }
                        BenchmarkPartOutcome::Failed(failure) => {
                            let record = FailureRecord::from(failure);
                            match failure.stage {
                                FailureStage::Input
                                | FailureStage::Construction
                                | FailureStage::Parse => {
                                    (PhaseRecord::Failed(record), PhaseRecord::Missing)
                                }
                                FailureStage::Execute
                                | FailureStage::Teardown
                                | FailureStage::Verification => {
                                    (PhaseRecord::Missing, PhaseRecord::Failed(record))
                                }
                            }
                        }
                    };
                    parts.push(PartRecord {
                        year: day.year,
                        day: day.day,
                        part: part.part,
                        parse,
                        execute,
                    });
                }
            }
            BenchmarkDayOutcome::InputFailed {
                parts: planned_parts,
                failure,
            } => {
                for &part_num in planned_parts {
                    parts.push(PartRecord {
                        year: day.year,
                        day: day.day,
                        part: part_num,
                        parse: PhaseRecord::Failed(FailureRecord::from(*failure)),
                        execute: PhaseRecord::Missing,
                    });
                }
            }
        }
    }

    let parts_ok = parts.iter().filter(|part| part.is_success()).count();
    let parts_failed = parts.iter().filter(|part| part.is_failed()).count();
    let status = if parts_failed == 0 {
        RecordStatus::Success
    } else if parts_ok > 0 {
        RecordStatus::Partial
    } else {
        RecordStatus::Failed
    };

    let record = BenchmarkRecord {
        schema_version: HISTORY_SCHEMA_VERSION,
        run_id: context.run_id.clone(),
        recorded_at: context.recorded_at.clone(),
        toolkit_version: context.toolkit_version.clone(),
        methodology_version: METHODOLOGY_VERSION,
        project: context.project.clone(),
        language: context.language.clone(),
        profile: context.profile.clone(),
        runtime: context.runtime.clone(),
        environment: context.environment.clone(),
        selection,
        vcs: context.vcs.clone(),
        input_identity: context.input_identity.clone(),
        parts,
        summary: RecordSummary {
            parts_total: parts_ok + parts_failed,
            parts_ok,
            parts_failed,
            status,
        },
    };
    record.validate()?;
    Ok(record)
}

/// Runs a project benchmark and, unless [`RecordMode::Skip`], persists the
/// summary to local history and compares against the previous comparable baseline.
///
/// Cancelled, invalid-report, or unsupported-protocol executions propagate as
/// `Err(BenchmarkError)` and are never recorded. Storage failures preserve
/// `execution` intact and surface via [`RecordingOutcome::Failed`].
///
/// # Errors
///
/// Returns [`BenchmarkError`] if validation, planning, input preparation,
/// execution, or cancellation occurs.
pub fn record_benchmark(
    project: &Project,
    request: &BenchmarkRequest,
    cancelled: &AtomicBool,
    on_phase: &mut dyn FnMut(BenchmarkPhase),
    mode: RecordMode,
) -> Result<RecordedBenchmark, BenchmarkError> {
    let execution = benchmark::execute(project, request, cancelled, on_phase)?;
    if cancelled.load(Ordering::Relaxed) {
        return Err(BenchmarkError::Cancelled);
    }
    record_execution(project, request, execution, cancelled, on_phase, mode)
}

/// Records an already-completed [`BenchmarkExecution`] using freshly collected
/// host metadata, notifying `on_phase` with [`BenchmarkPhase::Recording`].
///
/// # Errors
///
/// Returns [`BenchmarkError::Cancelled`] if `cancelled` is set after metadata
/// collection; nothing is written in that case.
pub fn record_execution(
    project: &Project,
    request: &BenchmarkRequest,
    execution: BenchmarkExecution,
    cancelled: &AtomicBool,
    on_phase: &mut dyn FnMut(BenchmarkPhase),
    mode: RecordMode,
) -> Result<RecordedBenchmark, BenchmarkError> {
    if mode == RecordMode::Skip {
        return Ok(RecordedBenchmark {
            execution,
            recording: RecordingOutcome::Skipped(SkipReason::NoHistory),
            comparison: None,
        });
    }
    on_phase(BenchmarkPhase::Recording);
    let context = RecordContext::collect(project, cancelled);
    if cancelled.load(Ordering::Relaxed) {
        return Err(BenchmarkError::Cancelled);
    }
    Ok(record_execution_with_context(
        project, request, execution, &context, mode,
    ))
}

/// Records an already-completed [`BenchmarkExecution`] with explicit [`RecordContext`].
///
/// Useful for deterministic tests without spawning `rustc` or `git`.
#[must_use]
pub fn record_execution_with_context(
    project: &Project,
    request: &BenchmarkRequest,
    execution: BenchmarkExecution,
    context: &RecordContext,
    mode: RecordMode,
) -> RecordedBenchmark {
    if mode == RecordMode::Skip {
        return RecordedBenchmark {
            execution,
            recording: RecordingOutcome::Skipped(SkipReason::NoHistory),
            comparison: None,
        };
    }

    let Ok(record) = record_from_execution(&execution, request, context) else {
        return RecordedBenchmark {
            execution,
            recording: RecordingOutcome::NotRecorded(NotRecordedReason::InvalidExecution),
            comparison: None,
        };
    };

    let store = match LocalHistoryStore::new(&project.root, &context.language) {
        Ok(store) => store,
        Err(err) => {
            return RecordedBenchmark {
                execution,
                recording: RecordingOutcome::Failed(err),
                comparison: None,
            };
        }
    };

    let saved = match store.save(&record) {
        Ok(saved) => saved,
        Err(err) => {
            return RecordedBenchmark {
                execution,
                recording: RecordingOutcome::Failed(err),
                comparison: None,
            };
        }
    };

    let comparison = store
        .find_baselines(&record, &HistoryFilter::default(), BASELINE_SCAN_LIMIT)
        .ok();

    RecordedBenchmark {
        execution,
        recording: RecordingOutcome::Saved {
            run_id: saved.run_id,
            relative_path: saved.relative_path,
        },
        comparison,
    }
}

/// Page size used when a history filter carries no explicit `limit`.
pub const DEFAULT_PAGE_LIMIT: usize = 50;

/// Maximum records inspected when searching for an automatic baseline.
pub const BASELINE_SCAN_LIMIT: usize = 1_000;

/// Queries one bounded page of locally stored benchmark history without network or
/// session access. `filter.limit` is the page size; `cursor` continues a previous page.
///
/// # Errors
///
/// Returns [`BenchmarkHistoryError`] if `filter` is invalid or store access fails.
pub fn list_history(
    project: &Project,
    filter: &HistoryFilter,
    cursor: Option<&HistoryCursor>,
) -> Result<HistoryPage, BenchmarkHistoryError> {
    filter.validate()?;
    let language = filter
        .language
        .as_deref()
        .unwrap_or_else(|| language_id(project.config.project.language));
    let store = LocalHistoryStore::new(&project.root, language)?;
    let mut query = HistoryQuery::new(filter.clone(), filter.limit.unwrap_or(DEFAULT_PAGE_LIMIT));
    query.cursor = cursor.cloned();
    Ok(store.query(&query)?)
}

/// Loads exactly one stored record by id (one file read; the directory is not listed).
///
/// # Errors
///
/// Returns [`BenchmarkHistoryError`] if the record is missing, invalid or inaccessible.
pub fn load_history_record(
    project: &Project,
    run_id: &RunId,
) -> Result<BenchmarkRecord, BenchmarkHistoryError> {
    let store =
        LocalHistoryStore::new(&project.root, language_id(project.config.project.language))?;
    Ok(store.load(run_id)?)
}

/// Result of [`compare_runs`].
#[derive(Debug)]
pub enum RunComparison {
    /// Both runs were named (or the target was resolved against a named baseline).
    Explicit {
        comparison: Comparison,
        baseline: Box<BenchmarkRecord>,
        target: Box<BenchmarkRecord>,
    },
    /// No baseline was named: each part of `target` has its own baseline.
    Automatic {
        target: Box<BenchmarkRecord>,
        parts: Vec<PartBaselineResult>,
    },
}

/// Compares locally stored benchmark runs without network or session access.
///
/// Resolves an omitted `target` to the newest matching run. With an explicit
/// `baseline` the two runs are compared as a pair. Without one, every
/// successful part of the target gets its own baseline from the most recent
/// earlier comparable run that measured that part successfully.
///
/// # Errors
///
/// Returns [`BenchmarkHistoryError`] if the filter is invalid, store access or
/// explicit run lookup fails, no matching run exists, or no part of the target
/// has any baseline.
pub fn compare_runs(
    project: &Project,
    baseline: Option<&RunId>,
    target: Option<&RunId>,
    filter: &HistoryFilter,
    policy: ComparePolicy,
) -> Result<RunComparison, BenchmarkHistoryError> {
    filter.validate()?;
    let language = filter
        .language
        .as_deref()
        .unwrap_or_else(|| language_id(project.config.project.language));
    let store = LocalHistoryStore::new(&project.root, language)?;
    let selection_filter = HistoryFilter {
        limit: None,
        ..filter.clone()
    };

    let (baseline_record, target_record) = match (baseline, target) {
        (Some(baseline_id), Some(target_id)) => (store.load(baseline_id)?, store.load(target_id)?),
        (Some(baseline_id), None) => {
            let baseline_record = store.load(baseline_id)?;
            let page = store.query(&HistoryQuery::new(selection_filter.clone(), 2))?;
            let target_record = page
                .records
                .into_iter()
                .map(|stored| stored.record)
                .find(|candidate| candidate.run_id != *baseline_id)
                .ok_or(BenchmarkHistoryError::NoRunsFound)?;
            (baseline_record, target_record)
        }
        (None, target_id) => {
            let target_record = match target_id {
                Some(id) => store.load(id)?,
                None => store
                    .query(&HistoryQuery::new(selection_filter.clone(), 1))?
                    .records
                    .into_iter()
                    .next()
                    .map(|stored| stored.record)
                    .ok_or(BenchmarkHistoryError::NoRunsFound)?,
            };
            let parts =
                store.find_baselines(&target_record, &selection_filter, BASELINE_SCAN_LIMIT)?;
            let scan_limited = parts.iter().any(|part| {
                matches!(
                    part.outcome,
                    PartBaselineOutcome::NoBaseline(NoBaselineReason::NotFoundWithinScanLimit(_))
                )
            });
            if !scan_limited
                && !parts
                    .iter()
                    .any(|part| matches!(part.outcome, PartBaselineOutcome::Baseline(_)))
            {
                return Err(BenchmarkHistoryError::NoBaselineFound {
                    target_run_id: target_record.run_id,
                });
            }
            return Ok(RunComparison::Automatic {
                target: Box::new(target_record),
                parts,
            });
        }
    };

    let comparison = compare_scoped(
        &baseline_record,
        &target_record,
        filter.year,
        filter.day,
        filter.part,
        policy,
    );
    Ok(RunComparison::Explicit {
        comparison,
        baseline: Box::new(baseline_record),
        target: Box::new(target_record),
    })
}

const fn language_id(language: Language) -> &'static str {
    match language {
        Language::Rust => "rust",
    }
}

fn collect_vcs_metadata(project_root: &Path) -> Metadata<VcsMetadata> {
    if !project_root.is_dir() {
        return Metadata::Unavailable(MetadataUnavailableReason::NotAvailable);
    }

    let rev_cmd = git_command(project_root, &["rev-parse", "--short=12", "HEAD"]);
    let rev_bytes = match run_bounded_stdout(rev_cmd, SUBPROCESS_TIMEOUT, GIT_REVISION_MAX_BYTES) {
        Ok(bytes) => bytes,
        Err(reason) => return Metadata::Unavailable(reason),
    };
    let Some(revision) = parse_git_revision(&rev_bytes) else {
        return Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput);
    };

    let status_cmd = git_command(
        project_root,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--",
            ".",
            ":(exclude).aoc-toolkit",
        ],
    );
    let dirty = match run_bounded_non_empty(status_cmd, SUBPROCESS_TIMEOUT) {
        Ok(dirty) => dirty,
        Err(reason) => return Metadata::Unavailable(reason),
    };

    Metadata::Available(VcsMetadata { revision, dirty })
}

fn git_command(project_root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    scrub_runner_env(&mut command);
    command
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .arg("-C")
        .arg(project_root)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn run_bounded_stdout(
    mut command: Command,
    timeout: Duration,
    max_bytes: u64,
) -> Result<Vec<u8>, MetadataUnavailableReason> {
    let mut file = spawn_and_wait(&mut command, timeout)?;
    if file.seek(SeekFrom::Start(0)).is_err() {
        return Err(MetadataUnavailableReason::InvalidOutput);
    }
    let mut bytes = Vec::new();
    if file.take(max_bytes).read_to_end(&mut bytes).is_err() {
        return Err(MetadataUnavailableReason::InvalidOutput);
    }
    Ok(bytes)
}

fn run_bounded_non_empty(
    mut command: Command,
    timeout: Duration,
) -> Result<bool, MetadataUnavailableReason> {
    let file = spawn_and_wait(&mut command, timeout)?;
    let len = file
        .metadata()
        .map_err(|_| MetadataUnavailableReason::InvalidOutput)?
        .len();
    Ok(len > 0)
}

fn spawn_and_wait(
    command: &mut Command,
    timeout: Duration,
) -> Result<std::fs::File, MetadataUnavailableReason> {
    let stdout = tempfile::tempfile().map_err(|_| MetadataUnavailableReason::NotAvailable)?;
    let writer = stdout
        .try_clone()
        .map_err(|_| MetadataUnavailableReason::NotAvailable)?;
    command.stdout(writer);

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(MetadataUnavailableReason::NotAvailable);
        }
        Err(_) => return Err(MetadataUnavailableReason::CommandFailed),
    };

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(MetadataUnavailableReason::TimedOut);
            }
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(MetadataUnavailableReason::CommandFailed);
            }
        }
    };

    if !status.success() {
        return Err(MetadataUnavailableReason::CommandFailed);
    }
    Ok(stdout)
}

fn parse_git_revision(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?.trim();
    if !(4..=64).contains(&text.len()) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(text.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::ExitStatus;

    use tempfile::tempdir;

    use super::*;
    use crate::application::benchmark::{BenchmarkDayResult, BenchmarkPartResult};
    use crate::application::run::RunOptions;
    use crate::benchmark::history::NoBaselineReason;
    use crate::benchmark::history::{
        Comparability, PhaseComparison, PhaseExclusionReason, RecordStatus,
    };
    use crate::benchmark::{
        BenchmarkFailure, BenchmarkOptions, FailureKind, FailurePhase, Statistics,
    };
    use crate::project::ProjectConfig;

    fn test_project(root: &Path) -> Project {
        let config: ProjectConfig = toml::from_str(
            r#"
schema_version = 1

[project]
language = "rust"
solutions = "src"

[runner]
manifest = "Cargo.toml"
profile = "release"
"#,
        )
        .unwrap();
        Project {
            root: root.to_path_buf(),
            config,
        }
    }

    fn context(root: &Path, id: &str, ts: &str) -> RecordContext {
        RecordContext {
            run_id: RunId::parse(id).unwrap(),
            recorded_at: ts.to_owned(),
            toolkit_version: "0.1.0-alpha.5".to_owned(),
            project: ProjectScope::from_root(
                root,
                Metadata::Unavailable(MetadataUnavailableReason::NotAvailable),
            ),
            language: "rust".to_owned(),
            profile: "release".to_owned(),
            runtime: Metadata::Available("rustc 1.100.0 (synthetic)".to_owned()),
            environment: EnvironmentMetadata {
                os: std::env::consts::OS.to_owned(),
                arch: std::env::consts::ARCH.to_owned(),
                hardware: Metadata::Available("8 logical cpus".to_owned()),
            },
            vcs: Metadata::Available(VcsMetadata {
                revision: "0123456789ab".to_owned(),
                dirty: false,
            }),
            input_identity: Metadata::Unavailable(MetadataUnavailableReason::NotCollected),
        }
    }

    fn exit_status(code: u8) -> ExitStatus {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            ExitStatus::from_raw(i32::from(code) << 8)
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::ExitStatusExt;
            ExitStatus::from_raw(u32::from(code))
        }
    }

    fn part_one() -> RunOptions {
        RunOptions {
            part: Some(1),
            ..RunOptions::default()
        }
    }

    fn success_execution(parse_ns: u64, execute_ns: u64) -> BenchmarkExecution {
        BenchmarkExecution {
            options: BenchmarkOptions::new(3, 1).unwrap(),
            status: exit_status(0),
            diagnostics: String::new(),
            days: vec![BenchmarkDayResult {
                year: 2024,
                day: 7,
                outcome: BenchmarkDayOutcome::Measured {
                    parts: vec![BenchmarkPartResult {
                        part: 1,
                        outcome: BenchmarkPartOutcome::Completed {
                            parse: Statistics::from_samples(&[parse_ns, parse_ns, parse_ns])
                                .unwrap(),
                            execute: Statistics::from_samples(&[
                                execute_ns, execute_ns, execute_ns,
                            ])
                            .unwrap(),
                        },
                    }],
                },
            }],
        }
    }

    fn mixed_execution() -> BenchmarkExecution {
        BenchmarkExecution {
            options: BenchmarkOptions::new(3, 1).unwrap(),
            status: exit_status(1),
            diagnostics: "synthetic diagnostics".to_owned(),
            days: vec![
                BenchmarkDayResult {
                    year: 2024,
                    day: 7,
                    outcome: BenchmarkDayOutcome::Measured {
                        parts: vec![
                            BenchmarkPartResult {
                                part: 1,
                                outcome: BenchmarkPartOutcome::Completed {
                                    parse: Statistics::from_samples(&[10, 10, 10]).unwrap(),
                                    execute: Statistics::from_samples(&[100, 100, 100]).unwrap(),
                                },
                            },
                            BenchmarkPartResult {
                                part: 2,
                                outcome: BenchmarkPartOutcome::Failed(BenchmarkFailure {
                                    stage: FailureStage::Execute,
                                    kind: FailureKind::Panic,
                                    phase: Some(FailurePhase::Measured),
                                    iteration: Some(2),
                                    completed_iterations: 1,
                                }),
                            },
                        ],
                    },
                },
                BenchmarkDayResult {
                    year: 2024,
                    day: 8,
                    outcome: BenchmarkDayOutcome::InputFailed {
                        parts: vec![1, 2],
                        failure: BenchmarkFailure {
                            stage: FailureStage::Input,
                            kind: FailureKind::InputUnavailable,
                            phase: None,
                            iteration: None,
                            completed_iterations: 0,
                        },
                    },
                },
            ],
        }
    }

    fn typed_failure_execution() -> BenchmarkExecution {
        BenchmarkExecution {
            options: BenchmarkOptions::new(3, 1).unwrap(),
            status: exit_status(1),
            diagnostics: String::new(),
            days: vec![BenchmarkDayResult {
                year: 2024,
                day: 7,
                outcome: BenchmarkDayOutcome::Measured {
                    parts: vec![BenchmarkPartResult {
                        part: 1,
                        outcome: BenchmarkPartOutcome::Failed(BenchmarkFailure {
                            stage: FailureStage::Verification,
                            kind: FailureKind::AnswerMismatch,
                            phase: Some(FailurePhase::Measured),
                            iteration: Some(1),
                            completed_iterations: 0,
                        }),
                    }],
                },
            }],
        }
    }

    fn explicit(result: RunComparison) -> Comparison {
        match result {
            RunComparison::Explicit { comparison, .. } => comparison,
            RunComparison::Automatic { .. } => panic!("expected explicit comparison"),
        }
    }

    #[test]
    fn records_success_and_compares_against_previous_baseline_without_touching_progress() {
        let root = tempdir().unwrap();
        let readme_path = root.path().join("README.md");
        fs::write(&readme_path, "# Synthetic Project\n").unwrap();
        let project = test_project(root.path());
        let request = BenchmarkRequest::new(part_one(), 3, 1).unwrap();

        let first = record_execution_with_context(
            &project,
            &request,
            success_execution(50, 1_000),
            &context(
                root.path(),
                "20261202T000001000Z-00000001",
                "2026-12-02T00:00:01.000Z",
            ),
            RecordMode::Record,
        );
        assert_eq!(first.suggested_exit_code(), 0);
        assert!(matches!(
            first.comparison.as_deref(),
            Some([PartBaselineResult {
                outcome: PartBaselineOutcome::NoBaseline(NoBaselineReason::NoEarlierResult),
                ..
            }])
        ));
        assert!(matches!(first.recording, RecordingOutcome::Saved { .. }));

        let second = record_execution_with_context(
            &project,
            &request,
            success_execution(50, 700),
            &context(
                root.path(),
                "20261202T000002000Z-00000002",
                "2026-12-02T00:00:02.000Z",
            ),
            RecordMode::Record,
        );
        assert_eq!(second.suggested_exit_code(), 0);
        let auto = second.comparison.as_ref().unwrap();
        let PartBaselineOutcome::Baseline(found) = &auto[0].outcome else {
            panic!("expected a baseline");
        };
        let cmp = &found.comparison;
        assert_eq!(
            found.baseline_run_id.as_str(),
            "20261202T000001000Z-00000001"
        );
        assert!(matches!(
            cmp.parts[0].execute,
            PhaseComparison::Measured { delta_ns: -300, .. }
        ));

        // Progress and README remain untouched.
        assert!(!root.path().join(".aoc-toolkit").join("progress").exists());
        assert_eq!(
            fs::read_to_string(&readme_path).unwrap(),
            "# Synthetic Project\n"
        );

        // Offline list_history and compare_runs work without session/network.
        let listing = list_history(&project, &HistoryFilter::default(), None).unwrap();
        assert_eq!(listing.records.len(), 2);

        let explicit_cmp = explicit(
            compare_runs(
                &project,
                Some(&RunId::parse("20261202T000001000Z-00000001").unwrap()),
                Some(&RunId::parse("20261202T000002000Z-00000002").unwrap()),
                &HistoryFilter::default(),
                ComparePolicy::default(),
            )
            .unwrap(),
        );
        assert_eq!(&explicit_cmp, cmp);

        let RunComparison::Automatic { parts, .. } = compare_runs(
            &project,
            None,
            None,
            &HistoryFilter::default(),
            ComparePolicy::default(),
        )
        .unwrap() else {
            panic!("expected automatic comparison");
        };
        assert_eq!(&parts, auto);
    }

    #[test]
    fn records_mixed_and_typed_failure_runs_without_sensitive_diagnostics() {
        let root = tempdir().unwrap();
        let project = test_project(root.path());
        let request = BenchmarkRequest::new(
            RunOptions {
                all: true,
                ..RunOptions::default()
            },
            3,
            1,
        )
        .unwrap();

        let mixed = record_execution_with_context(
            &project,
            &request,
            mixed_execution(),
            &context(
                root.path(),
                "20261202T000001000Z-00000001",
                "2026-12-02T00:00:01.000Z",
            ),
            RecordMode::Record,
        );
        assert_eq!(mixed.suggested_exit_code(), 1);
        let RecordingOutcome::Saved { run_id, .. } = &mixed.recording else {
            panic!("expected mixed execution to be saved");
        };
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let stored_mixed = store.load(run_id).unwrap();
        assert_eq!(stored_mixed.summary.status, RecordStatus::Partial);
        assert_eq!(stored_mixed.summary.parts_ok, 1);
        assert_eq!(stored_mixed.summary.parts_failed, 3);
        let json_text = String::from_utf8(stored_mixed.to_json_bytes().unwrap()).unwrap();
        assert!(!json_text.contains("synthetic diagnostics"));

        let failed = record_execution_with_context(
            &project,
            &BenchmarkRequest::new(part_one(), 3, 1).unwrap(),
            typed_failure_execution(),
            &context(
                root.path(),
                "20261202T000002000Z-00000002",
                "2026-12-02T00:00:02.000Z",
            ),
            RecordMode::Record,
        );
        assert_eq!(failed.suggested_exit_code(), 1);
        let RecordingOutcome::Saved { run_id, .. } = &failed.recording else {
            panic!("expected typed failure execution to be saved");
        };
        let stored_failed = store.load(run_id).unwrap();
        assert_eq!(stored_failed.summary.status, RecordStatus::Failed);
        assert!(matches!(
            stored_failed.parts[0].execute,
            PhaseRecord::Failed(_)
        ));
    }

    #[test]
    fn skip_mode_and_pre_cancelled_never_persist_anything() {
        let root = tempdir().unwrap();
        let project = test_project(root.path());
        let request = BenchmarkRequest::new(part_one(), 3, 1).unwrap();

        let mut phases = Vec::new();
        let skipped = record_execution(
            &project,
            &request,
            success_execution(10, 20),
            &AtomicBool::new(false),
            &mut |phase| phases.push(phase),
            RecordMode::Skip,
        )
        .unwrap();
        assert_eq!(phases, []);
        assert_eq!(skipped.suggested_exit_code(), 0);
        assert!(matches!(
            skipped.recording,
            RecordingOutcome::Skipped(SkipReason::NoHistory)
        ));
        assert!(skipped.comparison.is_none());
        assert!(!root.path().join(".aoc-toolkit").exists());

        let cancelled = AtomicBool::new(true);
        let mut phases = Vec::new();
        let err = record_benchmark(
            &project,
            &request,
            &cancelled,
            &mut |phase| phases.push(phase),
            RecordMode::Record,
        )
        .unwrap_err();
        assert!(matches!(err, BenchmarkError::Cancelled));
        assert_eq!(phases, []);
        assert!(!root.path().join(".aoc-toolkit").exists());

        // Invalid execution (e.g. empty days) is not recorded while keeping execution intact.
        let invalid_exec = BenchmarkExecution {
            options: BenchmarkOptions::new(3, 1).unwrap(),
            status: exit_status(0),
            diagnostics: String::new(),
            days: Vec::new(),
        };
        let invalid_outcome = record_execution_with_context(
            &project,
            &request,
            invalid_exec,
            &context(
                root.path(),
                "20261202T000003000Z-00000003",
                "2026-12-02T00:00:03.000Z",
            ),
            RecordMode::Record,
        );
        assert!(matches!(
            invalid_outcome.recording,
            RecordingOutcome::NotRecorded(NotRecordedReason::InvalidExecution)
        ));
        assert_eq!(
            invalid_outcome.suggested_exit_code(),
            HISTORY_SAVE_FAILED_EXIT_CODE
        );
    }

    #[test]
    fn cancel_after_metadata_collection_writes_nothing() {
        let root = tempdir().unwrap();
        let project = test_project(root.path());
        let request = BenchmarkRequest::new(part_one(), 3, 1).unwrap();
        let cancelled = AtomicBool::new(false);
        let err = record_execution(
            &project,
            &request,
            success_execution(15, 250),
            &cancelled,
            &mut |_| cancelled.store(true, Ordering::Relaxed),
            RecordMode::Record,
        )
        .unwrap_err();
        assert!(matches!(err, BenchmarkError::Cancelled));
        assert!(!root.path().join(".aoc-toolkit").exists());
    }

    #[test]
    fn git_command_does_not_inherit_session_id() {
        let command = git_command(Path::new("."), &["status"]);
        let removed = command
            .get_envs()
            .any(|(name, value)| name == "SESSION_ID" && value.is_none());
        assert!(removed);
    }

    #[test]
    fn storage_failure_keeps_execution_intact_and_suggests_exit_3() {
        let root = tempdir().unwrap();
        let project = test_project(root.path());
        let request = BenchmarkRequest::new(part_one(), 3, 1).unwrap();

        // Block `.aoc-toolkit` with a regular file so storage fails safely.
        fs::write(root.path().join(".aoc-toolkit"), b"blocking file").unwrap();

        let outcome = record_execution_with_context(
            &project,
            &request,
            success_execution(15, 250),
            &context(
                root.path(),
                "20261202T000001000Z-00000001",
                "2026-12-02T00:00:01.000Z",
            ),
            RecordMode::Record,
        );
        assert!(outcome.execution.is_success());
        assert!(outcome.recording.is_failed());
        assert!(outcome.recording.error().is_some());
        assert_eq!(outcome.suggested_exit_code(), HISTORY_SAVE_FAILED_EXIT_CODE);
        assert!(outcome.comparison.is_none());

        // Measured failure + storage failure keeps exit code 1.
        let failed_outcome = record_execution_with_context(
            &project,
            &request,
            typed_failure_execution(),
            &context(
                root.path(),
                "20261202T000002000Z-00000002",
                "2026-12-02T00:00:02.000Z",
            ),
            RecordMode::Record,
        );
        assert!(failed_outcome.recording.is_failed());
        assert_eq!(failed_outcome.suggested_exit_code(), 1);
    }

    #[test]
    fn collects_safe_metadata_outside_git_repo_without_failing() {
        let root = tempdir().unwrap();
        let project = test_project(root.path());
        let collected = RecordContext::collect(&project, &AtomicBool::new(false));
        assert_eq!(collected.language, "rust");
        assert_eq!(collected.profile, "release");
        assert!(matches!(
            collected.input_identity,
            Metadata::Unavailable(MetadataUnavailableReason::NotCollected)
        ));
        assert!(collected.environment.hardware.is_available());
        // Tempdir outside git repo gracefully marks VCS unavailable.
        assert!(!collected.vcs.is_available());
    }

    #[test]
    fn compare_runs_handles_missing_baseline_and_incomparable_explicit_baseline() {
        let root = tempdir().unwrap();
        let project = test_project(root.path());
        let request = BenchmarkRequest::new(part_one(), 3, 1).unwrap();

        let id1 = RunId::parse("20261202T000001000Z-00000001").unwrap();
        let mut ctx1 = context(root.path(), id1.as_str(), "2026-12-02T00:00:01.000Z");
        ctx1.profile = "dev".to_owned();
        let saved1 = record_execution_with_context(
            &project,
            &request,
            success_execution(10, 500),
            &ctx1,
            RecordMode::Record,
        );
        assert!(matches!(saved1.recording, RecordingOutcome::Saved { .. }));

        let id2 = RunId::parse("20261202T000002000Z-00000002").unwrap();
        let ctx2 = context(root.path(), id2.as_str(), "2026-12-02T00:00:02.000Z");
        let saved2 = record_execution_with_context(
            &project,
            &request,
            success_execution(10, 100),
            &ctx2,
            RecordMode::Record,
        );
        assert!(matches!(saved2.recording, RecordingOutcome::Saved { .. }));

        // Auto baseline for id2 fails because id1 has a different profile.
        assert!(matches!(
            compare_runs(
                &project,
                None,
                Some(&id2),
                &HistoryFilter::default(),
                ComparePolicy::default(),
            ),
            Err(BenchmarkHistoryError::NoBaselineFound { .. })
        ));

        // Explicit cross-profile compare with allow_incomparable=true sets caveat and omits verdict.
        let cross = explicit(
            compare_runs(
                &project,
                Some(&id1),
                Some(&id2),
                &HistoryFilter::default(),
                ComparePolicy {
                    allow_incomparable: true,
                },
            )
            .unwrap(),
        );
        assert!(!cross.comparability.is_comparable());
        assert!(cross.cross_environment_caveat);
        assert!(matches!(
            cross.parts[0].execute,
            PhaseComparison::Measured { verdict: None, .. }
        ));

        // Verify PhaseExclusionReason compiles/maps cleanly when comparing failed vs measured.
        let id3 = RunId::parse("20261202T000003000Z-00000003").unwrap();
        let saved3 = record_execution_with_context(
            &project,
            &request,
            typed_failure_execution(),
            &context(root.path(), id3.as_str(), "2026-12-02T00:00:03.000Z"),
            RecordMode::Record,
        );
        assert!(matches!(saved3.recording, RecordingOutcome::Saved { .. }));
        let failed_cmp = explicit(
            compare_runs(
                &project,
                Some(&id2),
                Some(&id3),
                &HistoryFilter::default(),
                ComparePolicy::default(),
            )
            .unwrap(),
        );
        assert!(matches!(
            failed_cmp.comparability,
            Comparability::WithCaveats(_)
        ));
        assert_eq!(
            failed_cmp.parts[0].execute,
            PhaseComparison::Excluded {
                reason: PhaseExclusionReason::TargetFailed,
            }
        );
    }

    #[test]
    fn record_execution_emits_recording_phase_and_collects_git_metadata_without_remotes() {
        let root = tempdir().unwrap();
        let run_git = |args: &[&str]| {
            Command::new("git")
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_INDEX_FILE")
                .arg("-C")
                .arg(root.path())
                .args(args)
                .output()
        };
        let Ok(init_out) = run_git(&["init"]) else {
            return;
        };
        if !init_out.status.success() {
            return;
        }
        let _ = run_git(&["config", "user.email", "synthetic@example.invalid"]);
        let _ = run_git(&["config", "user.name", "Synthetic"]);
        let _ = run_git(&[
            "remote",
            "add",
            "origin",
            "https://synthetic.example.invalid/private/repo.git",
        ]);
        fs::write(root.path().join("aoc.toml"), "schema_version = 1\n").unwrap();
        if !run_git(&["add", "aoc.toml"]).is_ok_and(|o| o.status.success()) {
            return;
        }
        if !run_git(&["commit", "-m", "init"]).is_ok_and(|o| o.status.success()) {
            return;
        }

        let project = test_project(root.path());
        let request = BenchmarkRequest::new(part_one(), 3, 1).unwrap();
        let mut phases = Vec::new();
        let clean = record_execution(
            &project,
            &request,
            success_execution(10, 100),
            &AtomicBool::new(false),
            &mut |phase| phases.push(phase),
            RecordMode::Record,
        )
        .unwrap();
        assert_eq!(phases, vec![BenchmarkPhase::Recording]);
        let RecordingOutcome::Saved { run_id, .. } = clean.recording else {
            panic!("expected recorded run to be saved");
        };

        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let stored_clean = store.load(&run_id).unwrap();
        assert!(matches!(
            stored_clean.vcs,
            Metadata::Available(VcsMetadata { dirty: false, .. })
        ));
        let json_text = String::from_utf8(stored_clean.to_json_bytes().unwrap()).unwrap();
        assert!(!json_text.contains("synthetic.example.invalid"));
        assert!(!json_text.contains("origin"));
        assert!(!json_text.contains(&root.path().display().to_string()));

        // Dirty tree is flagged without exposing untracked filenames.
        fs::write(root.path().join("untracked_secret_name.txt"), b"x").unwrap();
        let dirty_ctx = RecordContext::collect(&project, &AtomicBool::new(false));
        assert!(matches!(
            dirty_ctx.vcs,
            Metadata::Available(VcsMetadata { dirty: true, .. })
        ));
    }
}
