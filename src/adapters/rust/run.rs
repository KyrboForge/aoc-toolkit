use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::atomic::AtomicBool;

use crate::adapters::process::{
    output_cancellable, read_optional_report, scrub_runner_env, wait_with_diagnostics,
};
use crate::application::run::RunOptions;
use crate::project::Project;

pub(super) fn cargo_command(project: &Project) -> Command {
    let mut command = Command::new("cargo");
    scrub_runner_env(&mut command);
    command
        .current_dir(&project.root)
        .arg("run")
        .arg("--quiet")
        .arg("--profile")
        .arg(&project.config.runner.profile)
        .arg("--manifest-path")
        .arg(project.manifest_path());

    if let Some(binary) = &project.config.runner.binary {
        command.arg("--bin").arg(binary);
    }

    command.arg("--");
    command
}

fn command(project: &Project, options: &RunOptions) -> Command {
    let mut command = cargo_command(project);
    command.arg("run");
    append_selectors(&mut command, options);
    command
}

pub(super) fn append_selectors(command: &mut Command, options: &RunOptions) {
    if let Some(year) = options.year {
        command.arg("--year").arg(year.to_string());
    }

    if let Some(day) = options.day {
        command.arg("--day").arg(day.to_string());
    }

    if let Some(part) = options.part {
        command.arg("--part").arg(part.to_string());
    }

    if options.all {
        command.arg("--all");
    }
}

pub(crate) fn list_registered_days(project: &Project) -> io::Result<Output> {
    cargo_command(project).arg("registry").output()
}

pub(crate) fn plan(project: &Project, options: &RunOptions) -> io::Result<Output> {
    command(project, options)
        .arg("--plan")
        .stderr(Stdio::inherit())
        .output()
}

pub(crate) fn plan_cancellable(
    project: &Project,
    options: &RunOptions,
    cancelled: &AtomicBool,
) -> io::Result<Option<Output>> {
    let mut command = command(project, options);
    command.arg("--plan");
    output_cancellable(command, cancelled)
}

#[cfg(feature = "tui")]
pub(crate) fn registry_cancellable(
    project: &Project,
    cancelled: &AtomicBool,
) -> io::Result<Option<Output>> {
    let mut command = cargo_command(project);
    command.arg("registry");
    output_cancellable(command, cancelled)
}

/// Executes the local Rust runner using prepared puzzle inputs.
///
/// # Errors
///
/// Returns an error if the runner process cannot be executed.
pub fn run(project: &Project, options: &RunOptions, input_dir: &Path) -> io::Result<ExitStatus> {
    run_command(project, options, input_dir).status()
}

fn run_command(project: &Project, options: &RunOptions, input_dir: &Path) -> Command {
    let mut command = command(project, options);
    command.arg("--input-dir").arg(input_dir);
    command
}

pub(crate) struct RunnerReports {
    pub status: ExitStatus,
    pub progress: Option<Vec<u8>>,
    pub execution: Option<Vec<u8>>,
    pub stderr: Vec<u8>,
}

pub(crate) fn run_with_report(
    project: &Project,
    options: &RunOptions,
    input_dir: &Path,
    cancelled: Option<&AtomicBool>,
    include_answers: bool,
) -> io::Result<Option<RunnerReports>> {
    let directory = tempfile::tempdir()?;
    let progress_path = directory.path().join("progress.json");
    let execution_path = directory.path().join("execution.json");

    let mut command = run_command(project, options, input_dir);
    command
        .env("AOC_TOOLKIT_RUNNER_REPORT_FILE", &progress_path)
        .env("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE", &execution_path);

    if include_answers {
        command.env("AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS", "1");
    }

    let (status, stderr) = if let Some(cancelled) = cancelled {
        command.stdout(Stdio::null());
        let Some(result) = wait_with_diagnostics(command, cancelled)? else {
            return Ok(None);
        };
        result
    } else {
        (command.status()?, Vec::new())
    };

    Ok(Some(RunnerReports {
        status,
        progress: read_optional_report(&progress_path, None)?,
        execution: read_optional_report(&execution_path, None)?,
        stderr,
    }))
}
