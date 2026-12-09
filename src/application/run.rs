mod execution_report;
mod progress_report;

pub use execution_report::{
    ExecutionDay, ExecutionDuration, ExecutionPart, ExecutionReportError, RunnerExecutionReport,
};
pub use progress_report::{
    DayFailure, DayProgress, PartProgress, PartStatus, ProgressReport, ProgressReportError,
};

use super::output::OutputLog;
#[cfg(feature = "tui")]
use super::output::OutputStatus;
use crate::client::inputs::has_input;
use crate::project::{Language, Project};
use crate::{ClientError, InputStore, adapters};
use std::path::Path;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Default, Clone, Copy)]
pub struct RunOptions {
    pub year: Option<usize>,
    pub day: Option<u8>,
    pub part: Option<u8>,
    pub all: bool,
}

/// Executes a project's configured runner.
///
/// # Errors
///
/// Returns an error if planning, input preparation, or process execution fails.
pub fn execute(project: &Project, options: &RunOptions) -> Result<ExitStatus, RunError> {
    execute_inner(project, options, false, None, false, None).map(|(execution, _)| execution.status)
}

/// Executes a project's configured runner and requests its reports.
///
/// # Errors
///
/// Returns an error if planning, input preparation, process execution,
/// or report loading fails.
pub fn execute_with_report(
    project: &Project,
    options: &RunOptions,
) -> Result<RunExecution, RunError> {
    execute_inner(project, options, true, None, false, None).map(|(execution, _)| execution)
}

/// Executes a runner whose execution process can be cancelled by the caller.
///
/// An individual input request finishes before cancellation is checked.
///
/// The runner does not use the caller's terminal streams. The caller receives
/// the process status and any structured reports produced by the runner.
///
/// # Errors
///
/// Returns `RunError::Cancelled` if cancellation is observed before or during
/// execution. Also returns errors from planning, input preparation, and reporting.
pub fn execute_with_cancellable_runner(
    project: &Project,
    options: &RunOptions,
    cancelled: &AtomicBool,
) -> Result<RunExecution, RunError> {
    execute_inner(project, options, true, Some(cancelled), false, None)
        .map(|(execution, _)| execution)
}

#[cfg(feature = "tui")]
pub(crate) fn execute_for_tui(
    project: &Project,
    options: &RunOptions,
    cancelled: &AtomicBool,
    log: Option<&OutputLog>,
) -> Result<(RunExecution, Option<u64>), RunError> {
    let result = execute_inner(project, options, true, Some(cancelled), true, log);
    if let Some(log) = log {
        log.finish(match &result {
            Ok((execution, _)) if execution.status.success() => OutputStatus::Finished,
            Err(RunError::Cancelled) => OutputStatus::Cancelled,
            _ => OutputStatus::Failed,
        });
    }
    result
}

/// Runs the selected solver and requests a structured answer report.
pub(crate) fn execute_for_submission(
    project: &Project,
    options: &RunOptions,
) -> Result<(RunExecution, Option<u64>), RunError> {
    execute_inner(project, options, true, None, true, None)
}

pub struct RunExecution {
    pub status: ExitStatus,
    pub progress_report: Option<ProgressReport>,
    pub execution_report: Option<RunnerExecutionReport>,
    pub diagnostics: String,
}

fn execute_inner(
    project: &Project,
    options: &RunOptions,
    request_report: bool,
    cancelled: Option<&AtomicBool>,
    include_answers: bool,
    log: Option<&OutputLog>,
) -> Result<(RunExecution, Option<u64>), RunError> {
    options.validate()?;

    if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(RunError::Cancelled);
    }

    let output = if let Some(flag) = cancelled {
        adapters::plan_cancellable_with_output(project, options, flag, log)?
            .ok_or(RunError::Cancelled)?
    } else {
        match project.config.project.language {
            Language::Rust => adapters::rust::plan(project, options)?,
        }
    };

    if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(RunError::Cancelled);
    }

    if !output.status.success() {
        return Ok((
            RunExecution {
                status: output.status,
                progress_report: None,
                execution_report: None,
                diagnostics: String::from_utf8_lossy(&output.stderr).into_owned(),
            },
            None,
        ));
    }

    let days = decode_plan(&output.stdout)?;
    let inputs = if include_answers && cancelled.is_none() {
        let inputs = InputStore::for_submission_run()?;
        for &(year, day) in &days {
            inputs.require_cached(year, day)?;
        }
        inputs
    } else {
        prepare_inputs(&days, cancelled)?.ok_or(RunError::Cancelled)?
    };

    let account = Some(inputs.account_id());
    if request_report {
        return run_prepared(
            project,
            options,
            &days,
            inputs.account_root(),
            cancelled,
            include_answers,
            cancelled.is_some(),
            log,
        )
        .map(|execution| (execution, account));
    }

    let status = match project.config.project.language {
        Language::Rust => adapters::rust::run(project, options, inputs.account_root())?,
    };

    Ok((
        RunExecution {
            status,
            progress_report: None,
            execution_report: None,
            diagnostics: String::new(),
        },
        account,
    ))
}

/// Runs the planned `days` with already prepared inputs and loads the reports.
/// With `capture`, a cancellable runner does not use the terminal streams.
#[expect(
    clippy::too_many_arguments,
    reason = "Execution inputs and presentation are independent"
)]
pub(super) fn run_prepared(
    project: &Project,
    options: &RunOptions,
    days: &[(usize, usize)],
    input_dir: &Path,
    cancelled: Option<&AtomicBool>,
    include_answers: bool,
    capture: bool,
    log: Option<&OutputLog>,
) -> Result<RunExecution, RunError> {
    let reports = adapters::run_with_report(
        project,
        options,
        input_dir,
        cancelled,
        include_answers,
        capture,
        log,
    )?
    .ok_or(RunError::Cancelled)?;

    let progress_report = reports
        .progress
        .as_deref()
        .map(|bytes| ProgressReport::decode(bytes, days, options.part))
        .transpose()?;
    let execution_report = reports
        .execution
        .as_deref()
        .map(|bytes| {
            RunnerExecutionReport::decode(bytes, progress_report.as_ref(), include_answers)
        })
        .transpose()?;

    Ok(RunExecution {
        status: reports.status,
        progress_report,
        execution_report,
        diagnostics: String::from_utf8_lossy(&reports.stderr).into_owned(),
    })
}

pub(super) fn decode_plan(bytes: &[u8]) -> Result<Vec<(usize, usize)>, RunError> {
    let days: Vec<(usize, usize)> = serde_json::from_slice(bytes).map_err(RunError::InvalidPlan)?;
    if days.is_empty()
        || days
            .iter()
            .any(|(year, day)| !(2015..=9999).contains(year) || !(1..=25).contains(day))
    {
        return Err(RunError::InvalidPlanDays);
    }
    Ok(days)
}

pub(super) fn prepare_inputs(
    days: &[(usize, usize)],
    cancelled: Option<&AtomicBool>,
) -> Result<Option<InputStore>, ClientError> {
    if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Ok(None);
    }
    let bulk = days.len() > 1;
    let mut inputs = if bulk {
        InputStore::for_bulk()?
    } else {
        InputStore::global()?
    };
    for &(year, day) in days {
        if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Ok(None);
        }
        if bulk {
            if !has_input(inputs.account_root(), year, day)? {
                return Err(ClientError::BulkInputMissing { year, day });
            }
        } else {
            inputs.get(year, day)?;
        }
    }
    Ok(Some(inputs))
}

#[derive(Debug, thiserror::Error)]
pub enum RunOptionsError {
    #[error("Day must be between 1 and 25")]
    InvalidDay,

    #[error("Part must be either 1 or 2")]
    InvalidPart,

    #[error("--all cannot be combined with --day or --part")]
    AllConflict,

    #[error("--day is required when using --year with --part")]
    MissingDay,
}

impl RunOptions {
    /// # Errors
    ///
    /// Returns an error if the options are invalid.
    pub fn validate(&self) -> Result<(), RunOptionsError> {
        if self.day.is_some_and(|day| !(1..=25).contains(&day)) {
            return Err(RunOptionsError::InvalidDay);
        }

        if self.part.is_some_and(|part| !(1..=2).contains(&part)) {
            return Err(RunOptionsError::InvalidPart);
        }

        if self.all && (self.day.is_some() || self.part.is_some()) {
            return Err(RunOptionsError::AllConflict);
        }

        if self.year.is_some() && self.part.is_some() && self.day.is_none() {
            return Err(RunOptionsError::MissingDay);
        }

        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error(transparent)]
    InvalidOptions(#[from] RunOptionsError),

    #[error("Failed to execute runner: {0}")]
    Process(#[from] std::io::Error),

    #[error("Cannot decode runner execution plan: {0}")]
    InvalidPlan(#[source] serde_json::Error),

    #[error("Runner returned an invalid execution plan")]
    InvalidPlanDays,

    #[error(transparent)]
    Client(#[from] ClientError),

    #[error(transparent)]
    InvalidProgressReport(#[from] ProgressReportError),

    #[error(transparent)]
    InvalidExecutionReport(#[from] ExecutionReportError),

    #[error("Runner execution was cancelled")]
    Cancelled,
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::{RunError, RunOptions, execute_with_cancellable_runner};
    use crate::project::{Project, ProjectConfig};

    #[cfg(unix)]
    #[test]
    fn submission_runner_requires_cached_input_without_contacting_http() {
        use std::{fs, net::TcpListener, os::unix::fs::PermissionsExt, process::Command};

        use sha2::{Digest, Sha256};

        const CHILD: &str = "AOC_SUBMISSION_MISSING_INPUT_CHILD";
        const SESSION: &str = "synthetic-missing-cache";
        const NAME: &str = "application::run::tests::submission_runner_requires_cached_input_without_contacting_http";
        if std::env::var_os(CHILD).is_some() {
            let project = Project::discover(&std::env::current_dir().unwrap()).unwrap();
            let options = RunOptions {
                year: Some(2025),
                day: Some(1),
                part: Some(1),
                all: false,
            };
            assert!(matches!(
                super::execute_for_submission(&project, &options),
                Err(RunError::Client(crate::ClientError::InputUnavailable))
            ));
            return;
        }

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(
            root.join("aoc.toml"),
            "schema_version = 1\n[project]\nlanguage = 'rust'\nsolutions = 'src'\n\
             [runner]\nmanifest = 'Cargo.toml'\nprofile = 'dev'\n",
        )
        .unwrap();
        let cargo = root.join("cargo");
        fs::write(
            &cargo,
            r#"#!/bin/sh
case "$*" in
    *--plan) printf '[[2025,1]]' ;;
    *) printf 'unexpected execution' > ran; exit 1 ;;
esac
"#,
        )
        .unwrap();
        fs::set_permissions(cargo, fs::Permissions::from_mode(0o700)).unwrap();
        let sessions = root.join("cache/sessions");
        fs::create_dir_all(&sessions).unwrap();
        let fingerprint = hex::encode(Sha256::digest(SESSION.as_bytes()));
        fs::write(sessions.join(format!("{fingerprint}.txt")), "1").unwrap();

        // A regression attempting HTTP can reach only this loopback proxy.
        let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        proxy.set_nonblocking(true).unwrap();
        let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", NAME, "--nocapture"])
            .env_clear()
            .current_dir(root)
            .env(CHILD, "1")
            .env("SESSION_ID", SESSION)
            .env("HOME", root)
            .env("XDG_CACHE_HOME", root.join("platform-cache"))
            .env("AOC_TOOLKIT_CACHE_DIR", root.join("cache"))
            .env("PATH", root)
            .env("HTTPS_PROXY", &proxy_url)
            .env("ALL_PROXY", &proxy_url)
            .spawn()
            .unwrap();
        // Drain any unexpected connection to make an attempted HTTP request fail promptly.
        let mut child = child;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        let mut contacted = false;
        let status = loop {
            match proxy.accept() {
                Ok(_) => contacted = true,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => panic!("Loopback proxy failed: {error}"),
            }
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if std::time::Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("Submission child did not finish");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(status.success());
        assert!(!contacted && !root.join("ran").exists());
    }

    #[test]
    fn pre_cancelled_run_skips_planning() {
        let directory = tempfile::tempdir().unwrap();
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

        let project = Project {
            root: directory.path().join("nonexistent-project"),
            config,
        };
        let cancelled = AtomicBool::new(true);

        assert!(matches!(
            execute_with_cancellable_runner(&project, &RunOptions::default(), &cancelled),
            Err(RunError::Cancelled),
        ));
    }
}
