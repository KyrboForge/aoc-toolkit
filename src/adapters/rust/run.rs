use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::atomic::AtomicBool;

use crate::adapters::RunnerReports;
use crate::adapters::process::{
    output_cancellable, private_tempdir, read_optional_report, scrub_runner_env, wait_cancellable,
    wait_with_diagnostics,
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

pub(crate) fn run_with_report(
    project: &Project,
    options: &RunOptions,
    input_dir: &Path,
    cancelled: Option<&AtomicBool>,
    include_answers: bool,
    capture: bool,
) -> io::Result<Option<RunnerReports>> {
    let directory = private_tempdir()?;
    let progress_path = directory.path().join("progress.json");
    let execution_path = directory.path().join("execution.json");

    let mut command = run_command(project, options, input_dir);
    command
        .env("AOC_TOOLKIT_RUNNER_REPORT_FILE", &progress_path)
        .env("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE", &execution_path);

    if include_answers {
        command.env("AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS", "1");
    }

    let (status, stderr) = match cancelled {
        Some(cancelled) if capture => {
            command.stdout(Stdio::null());
            let Some(result) = wait_with_diagnostics(command, cancelled)? else {
                return Ok(None);
            };
            result
        }
        Some(cancelled) => {
            let Some(status) = wait_cancellable(command, cancelled)? else {
                return Ok(None);
            };
            (status, Vec::new())
        }
        None => (command.status()?, Vec::new()),
    };

    Ok(Some(RunnerReports {
        status,
        progress: read_optional_report(&progress_path, None)?,
        execution: read_optional_report(&execution_path, None)?,
        stderr,
    }))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use super::*;

    // A std-only stand-in for a solver project: no real puzzle, input, or answer.
    const FAKE_RUNNER: &str = r#"
use std::{env, fs, path::PathBuf, process, thread, time::Duration};

fn main() {
    let input = PathBuf::from(env::args_os().last().unwrap());
    let report = PathBuf::from(env::var_os("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE").unwrap());
    fs::write(&report, "synthetic-answer").unwrap();
    let directory = report.parent().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(directory).unwrap().permissions().mode() & 0o777;
        fs::write(input.join("report-mode"), format!("{mode:o}")).unwrap();
    }
    fs::write(input.join("report-dir.tmp"), directory.to_str().unwrap()).unwrap();
    fs::rename(input.join("report-dir.tmp"), input.join("report-dir")).unwrap();
    match fs::read_to_string(input.join("mode")).unwrap().as_str() {
        "abort" => process::abort(),
        "hang" => loop {
            thread::sleep(Duration::from_secs(1));
        },
        _ => {
            eprintln!("synthetic solver diagnostic");
            process::exit(1);
        }
    }
}
"#;

    fn report_directory(input: &Path) -> PathBuf {
        PathBuf::from(fs::read_to_string(input.join("report-dir")).unwrap())
    }

    #[test]
    fn runner_reports_stay_private_and_are_removed_after_failure_and_cancellation() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("project");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"synthetic-runner\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
             [workspace]\n",
        )
        .unwrap();
        fs::write(root.join("src/main.rs"), FAKE_RUNNER).unwrap();
        let project = Project {
            root,
            config: toml::from_str(
                "schema_version = 1\n[project]\nlanguage = \"rust\"\nsolutions = \"src\"\n\
                 [runner]\nmanifest = \"Cargo.toml\"\nprofile = \"dev\"\n",
            )
            .unwrap(),
        };
        let input = temporary.path().join("inputs").join("90123456");
        fs::create_dir_all(&input).unwrap();
        let options = RunOptions {
            year: None,
            day: None,
            part: None,
            all: true,
        };
        let run = |cancelled: &AtomicBool| {
            run_with_report(&project, &options, &input, Some(cancelled), true, true).unwrap()
        };

        fs::write(input.join("mode"), "fail").unwrap();
        let reports = run(&AtomicBool::new(false)).expect("not cancelled");
        let diagnostics = String::from_utf8_lossy(&reports.stderr);
        assert!(!reports.status.success());
        assert!(
            diagnostics.contains("synthetic solver diagnostic"),
            "{diagnostics}"
        );
        assert!(!report_directory(&input).exists());
        #[cfg(unix)]
        assert_eq!(
            fs::read_to_string(input.join("report-mode")).unwrap(),
            "700"
        );

        fs::write(input.join("mode"), "abort").unwrap();
        let reports = run(&AtomicBool::new(false)).expect("not cancelled");
        let diagnostics = String::from_utf8_lossy(&reports.stderr);
        // Nothing echoes the runner's arguments, which include the account cache path.
        assert!(!reports.status.success());
        assert!(!diagnostics.contains("90123456"), "{diagnostics}");
        assert!(!report_directory(&input).exists());

        fs::remove_file(input.join("report-dir")).unwrap();
        fs::write(input.join("mode"), "hang").unwrap();
        let cancelled = AtomicBool::new(false);
        let result = std::thread::scope(|scope| {
            let worker = scope.spawn(|| run(&cancelled));
            let deadline = Instant::now() + Duration::from_secs(120);
            while !input.join("report-dir").exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            cancelled.store(true, Ordering::Relaxed);
            worker.join().unwrap()
        });
        assert!(result.is_none(), "expected a cancelled run");
        assert!(!report_directory(&input).exists());
    }
}
