use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::AtomicBool;

use super::run::{append_selectors, cargo_command};
use crate::adapters::process::{
    BENCHMARK_REPORT_FILE, read_optional_report, wait_with_diagnostics,
};
use crate::application::run::RunOptions;
use crate::benchmark::BenchmarkOptions;
use crate::project::Project;

pub(crate) struct RunnerBenchmark {
    pub status: ExitStatus,
    pub report: io::Result<Option<Vec<u8>>>,
    pub stderr: Vec<u8>,
}

fn benchmark_command(
    project: &Project,
    selection: &RunOptions,
    options: BenchmarkOptions,
    input_dir: &Path,
) -> Command {
    let mut command = cargo_command(project);
    command.arg("bench");
    append_selectors(&mut command, selection);
    command
        .arg("--iterations")
        .arg(options.iterations().to_string())
        .arg("--warmup")
        .arg(options.warmup().to_string())
        .arg("--input-dir")
        .arg(input_dir);
    command
}

pub(crate) fn benchmark(
    project: &Project,
    selection: &RunOptions,
    options: BenchmarkOptions,
    input_dir: &Path,
    read_limit: u64,
    cancelled: &AtomicBool,
) -> io::Result<Option<RunnerBenchmark>> {
    run_with_benchmark_report(
        benchmark_command(project, selection, options, input_dir),
        read_limit,
        cancelled,
    )
}

pub(in crate::adapters) fn run_with_benchmark_report(
    mut command: Command,
    read_limit: u64,
    cancelled: &AtomicBool,
) -> io::Result<Option<RunnerBenchmark>> {
    let directory = tempfile::tempdir()?;
    let report_path = directory.path().join("benchmark.json");
    command
        .env(BENCHMARK_REPORT_FILE, &report_path)
        .stdout(Stdio::null());
    let Some((status, stderr)) = wait_with_diagnostics(command, cancelled)? else {
        return Ok(None);
    };
    // Only the presence of a report matters when an older runner rejects the command.
    let read_limit = if matches!(status.code(), Some(0 | 1)) {
        read_limit
    } else {
        0
    };
    Ok(Some(RunnerBenchmark {
        status,
        report: read_optional_report(&report_path, Some(read_limit)),
        stderr,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn benchmark_uses_the_configured_runner_and_scrubs_inherited_environment() {
        let project = Project {
            root: "synthetic".into(),
            config: toml::from_str(
                r#"
schema_version = 1

[project]
language = "rust"
solutions = "src"

[runner]
manifest = "custom/Cargo.toml"
binary = "local-runner"
profile = "dev"
"#,
            )
            .unwrap(),
        };
        let selection = RunOptions {
            year: Some(2024),
            day: Some(12),
            part: Some(2),
            all: false,
        };
        let command = benchmark_command(
            &project,
            &selection,
            BenchmarkOptions::new(4, 0).unwrap(),
            Path::new("prepared inputs"),
        );
        assert_eq!(command.get_current_dir(), Some(project.root.as_path()));
        assert_eq!(command.get_program(), OsStr::new("cargo"));
        let manifest = project.manifest_path();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [
                OsStr::new("run"),
                OsStr::new("--quiet"),
                OsStr::new("--profile"),
                OsStr::new("dev"),
                OsStr::new("--manifest-path"),
                manifest.as_os_str(),
                OsStr::new("--bin"),
                OsStr::new("local-runner"),
                OsStr::new("--"),
                OsStr::new("bench"),
                OsStr::new("--year"),
                OsStr::new("2024"),
                OsStr::new("--day"),
                OsStr::new("12"),
                OsStr::new("--part"),
                OsStr::new("2"),
                OsStr::new("--iterations"),
                OsStr::new("4"),
                OsStr::new("--warmup"),
                OsStr::new("0"),
                OsStr::new("--input-dir"),
                OsStr::new("prepared inputs"),
            ],
        );
        let env: std::collections::BTreeMap<_, _> = command.get_envs().collect();
        for name in [
            "SESSION_ID",
            "AOC_TOOLKIT_RUNNER_REPORT_FILE",
            "AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE",
            "AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS",
            BENCHMARK_REPORT_FILE,
        ] {
            assert_eq!(env.get(OsStr::new(name)), Some(&None));
        }
    }
}
