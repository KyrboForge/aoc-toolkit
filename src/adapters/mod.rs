use std::io;
use std::path::Path;
use std::process::{ExitStatus, Output};
use std::sync::atomic::AtomicBool;

use crate::application::{output::OutputLog, run::RunOptions};
use crate::benchmark::BenchmarkOptions;
use crate::benchmark::history::Metadata;
use crate::project::{Language, Project};

pub(crate) mod benchmark;
pub(crate) mod browser;
mod process;
pub(crate) use process::scrub_runner_env;
pub mod rust;

pub(crate) fn plan_cancellable(
    project: &Project,
    options: &RunOptions,
    cancelled: &AtomicBool,
) -> io::Result<Option<Output>> {
    plan_cancellable_with_output(project, options, cancelled, None)
}

pub(crate) fn plan_cancellable_with_output(
    project: &Project,
    options: &RunOptions,
    cancelled: &AtomicBool,
    log: Option<&OutputLog>,
) -> io::Result<Option<Output>> {
    match project.config.project.language {
        Language::Rust => rust::plan_cancellable(project, options, cancelled, log),
    }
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
    capture: bool,
    log: Option<&OutputLog>,
) -> io::Result<Option<RunnerReports>> {
    match project.config.project.language {
        Language::Rust => rust::run_with_report(
            project,
            options,
            input_dir,
            cancelled,
            include_answers,
            capture,
            log,
        ),
    }
}

pub(crate) fn benchmark(
    project: &Project,
    selection: &RunOptions,
    options: BenchmarkOptions,
    input_dir: &Path,
    read_limit: u64,
    cancelled: &AtomicBool,
) -> io::Result<Option<benchmark::RunnerBenchmark>> {
    match project.config.project.language {
        Language::Rust => rust::benchmark(
            project, selection, options, input_dir, read_limit, cancelled,
        ),
    }
}

/// Returns the toolchain identity the build uses, or an unavailable /
/// `Unverified` marker. Adapters must never guess or report an unverified
/// value as available.
pub(crate) fn runtime_version(project: &Project, cancelled: &AtomicBool) -> Metadata<String> {
    match project.config.project.language {
        Language::Rust => rust::runtime_version(project, cancelled),
    }
}

pub(crate) fn test_day(
    project: &Project,
    year: usize,
    day: usize,
    part: Option<u8>,
    cancelled: &AtomicBool,
    log: Option<&OutputLog>,
) -> io::Result<Option<crate::application::testing::DayTestReport>> {
    match project.config.project.language {
        Language::Rust => rust::test_day(project, year, day, part, cancelled, log),
    }
}
