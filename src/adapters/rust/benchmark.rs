use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use super::run::{append_selectors, cargo_command};
use crate::adapters::benchmark::{RunnerBenchmark, run_with_benchmark_report};
use crate::adapters::scrub_runner_env;
use crate::application::run::RunOptions;
use crate::benchmark::BenchmarkOptions;
use crate::benchmark::history::{Metadata, MetadataUnavailableReason};
use crate::project::Project;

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

/// Captures the active `rustc --version` string outside measured regions.
pub(crate) fn runtime_version(project: &Project) -> Metadata<String> {
    const TIMEOUT: Duration = Duration::from_secs(5);
    const MAX_BYTES: u64 = 256;

    let mut command = Command::new("rustc");
    scrub_runner_env(&mut command);
    command.arg("--version");
    if project.root.is_dir() {
        command.current_dir(&project.root);
    }
    command.stdin(Stdio::null()).stderr(Stdio::null());

    let Ok(mut stdout) = tempfile::tempfile() else {
        return Metadata::Unavailable(MetadataUnavailableReason::NotAvailable);
    };
    let Ok(writer) = stdout.try_clone() else {
        return Metadata::Unavailable(MetadataUnavailableReason::NotAvailable);
    };
    command.stdout(writer);

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Metadata::Unavailable(MetadataUnavailableReason::NotAvailable);
        }
        Err(_) => return Metadata::Unavailable(MetadataUnavailableReason::CommandFailed),
    };

    let deadline = Instant::now() + TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Metadata::Unavailable(MetadataUnavailableReason::TimedOut);
            }
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Metadata::Unavailable(MetadataUnavailableReason::CommandFailed);
            }
        }
    };

    if !status.success() {
        return Metadata::Unavailable(MetadataUnavailableReason::CommandFailed);
    }
    if stdout.seek(SeekFrom::Start(0)).is_err() {
        return Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput);
    }
    let mut bytes = Vec::new();
    if stdout.take(MAX_BYTES).read_to_end(&mut bytes).is_err() {
        return Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput);
    }
    parse_rustc_version_output(&bytes)
}

fn parse_rustc_version_output(bytes: &[u8]) -> Metadata<String> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput);
    };
    let Some(line) = text.lines().map(str::trim).find(|line| !line.is_empty()) else {
        return Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput);
    };
    if line.len() > 128
        || line.chars().any(char::is_control)
        || line.starts_with('/')
        || line.starts_with('\\')
    {
        return Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput);
    }
    Metadata::Available(line.to_owned())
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
            "AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE",
        ] {
            assert_eq!(env.get(OsStr::new(name)), Some(&None));
        }
    }

    #[test]
    fn runtime_version_parses_and_rejects_unsafe_outputs() {
        assert_eq!(
            parse_rustc_version_output(b"rustc 1.100.0 (0ef1bc386 2026-11-09)\n"),
            Metadata::Available("rustc 1.100.0 (0ef1bc386 2026-11-09)".to_owned())
        );
        assert_eq!(
            parse_rustc_version_output(b""),
            Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput)
        );
        assert_eq!(
            parse_rustc_version_output(b"/Users/secret/bin/rustc 1.100.0\n"),
            Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput)
        );
        assert_eq!(
            parse_rustc_version_output(b"rustc\x07 1.100.0\n"),
            Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput)
        );
    }

    #[test]
    fn runtime_version_hook_captures_installed_rustc_or_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project {
            root: dir.path().to_path_buf(),
            config: toml::from_str(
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
            .unwrap(),
        };
        let version = runtime_version(&project);
        if let Metadata::Available(text) = version {
            assert!(text.starts_with("rustc "));
        }
    }
}
