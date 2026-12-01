use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use process_wrap::std::CommandWrap;

use crate::application::run::RunOptions;
use crate::project::Project;

fn cargo_command(project: &Project) -> Command {
    let mut command = Command::new("cargo");
    command
        .current_dir(&project.root)
        .env_remove("SESSION_ID")
        .env_remove("AOC_TOOLKIT_RUNNER_REPORT_FILE")
        .env_remove("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE")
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

    command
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

fn output_cancellable(mut command: Command, cancelled: &AtomicBool) -> io::Result<Option<Output>> {
    // Capture to a file so the child can write while the parent waits. A pipe
    // would need a concurrent reader and can stay open in a descendant.
    let mut stdout = tempfile::tempfile()?;
    command.stdout(stdout.try_clone()?);
    let Some(status) = wait_cancellable(command, cancelled)? else {
        return Ok(None);
    };
    stdout.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    stdout.read_to_end(&mut bytes)?;
    Ok(Some(Output {
        status,
        stdout: bytes,
        stderr: Vec::new(),
    }))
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
}

pub(crate) fn run_with_report(
    project: &Project,
    options: &RunOptions,
    input_dir: &Path,
    cancelled: Option<&AtomicBool>,
) -> io::Result<Option<RunnerReports>> {
    let directory = tempfile::tempdir()?;
    let progress_path = directory.path().join("progress.json");
    let execution_path = directory.path().join("execution.json");

    let mut command = run_command(project, options, input_dir);
    command
        .env("AOC_TOOLKIT_RUNNER_REPORT_FILE", &progress_path)
        .env("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE", &execution_path);

    let status = if let Some(cancelled) = cancelled {
        let Some(status) = run_cancellable(command, cancelled)? else {
            return Ok(None);
        };
        status
    } else {
        command.status()?
    };

    Ok(Some(RunnerReports {
        status,
        progress: read_optional_report(&progress_path)?,
        execution: read_optional_report(&execution_path)?,
    }))
}

fn run_cancellable(mut command: Command, cancelled: &AtomicBool) -> io::Result<Option<ExitStatus>> {
    command.stdout(Stdio::null());
    wait_cancellable(command, cancelled)
}

fn wait_cancellable(
    mut command: Command,
    cancelled: &AtomicBool,
) -> io::Result<Option<ExitStatus>> {
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }

    command.stdin(Stdio::null()).stderr(Stdio::null());

    let mut command = CommandWrap::from(command);
    #[cfg(unix)]
    command.wrap(process_wrap::std::ProcessGroup::leader());
    #[cfg(windows)]
    command.wrap(process_wrap::std::JobObject);

    let mut child = command.spawn()?;

    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }

        if cancelled.load(Ordering::Relaxed) {
            child.start_kill()?;
            child.wait()?;
            return Ok(None);
        }

        thread::sleep(Duration::from_millis(25));
    }
}

fn read_optional_report(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::io::{self, Read};
    use std::net::{TcpListener, TcpStream};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{output_cancellable, run_cancellable};

    const FIXTURE_ADDRESS: &str = "AOC_TOOLKIT_TEST_PROCESS_TREE_ADDRESS";
    const FIXTURE_LEAF: &str = "AOC_TOOLKIT_TEST_PROCESS_TREE_LEAF";

    #[test]
    fn cancellation_before_spawn_skips_the_command() {
        let command = Command::new("aoc-toolkit-nonexistent-test-command");
        let cancelled = AtomicBool::new(true);

        assert!(run_cancellable(command, &cancelled).unwrap().is_none());
    }

    #[test]
    fn cancellation_stops_a_running_process_and_its_descendant() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();

        let mut command = fixture_command();
        command
            .env(FIXTURE_ADDRESS, listener.local_addr().unwrap().to_string())
            .env_remove(FIXTURE_LEAF);

        let cancelled = AtomicBool::new(false);
        let (result, connection, cancellation_time) = thread::scope(|scope| {
            let worker = scope.spawn(|| output_cancellable(command, &cancelled));
            let connection = accept_fixture(&listener);

            let started = Instant::now();
            cancelled.store(true, Ordering::Relaxed);

            (worker.join().unwrap(), connection, started.elapsed())
        });

        let mut connection = connection.expect("The descendant must connect before cancellation");
        assert!(result.unwrap().is_none(), "Expected a cancelled run");
        assert!(
            cancellation_time < Duration::from_secs(10),
            "Cancellation took {cancellation_time:?}",
        );

        connection
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();

        match connection.read(&mut [0_u8; 1]) {
            Ok(0) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
                ) => {}
            result => panic!("The descendant must disconnect after cancellation: {result:?}"),
        }
    }

    #[test]
    fn captures_planning_stdout_without_inheriting_the_terminal() {
        let mut command = fixture_command();
        command.arg("--list");
        let output = output_cancellable(command, &AtomicBool::new(false))
            .unwrap()
            .unwrap();

        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("process_tree_fixture"));
    }

    fn accept_fixture(listener: &TcpListener) -> io::Result<TcpStream> {
        let deadline = Instant::now() + Duration::from_secs(10);

        loop {
            match listener.accept() {
                Ok((stream, _)) => return Ok(stream),
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(25));
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn fixture_command() -> Command {
        let (_, module) = module_path!().split_once("::").unwrap();
        let test_name = format!("{module}::process_tree_fixture");
        let mut command = Command::new(env::current_exe().unwrap());

        command
            .args(["--ignored", "--exact", &test_name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        command
    }

    #[test]
    #[ignore = "spawned by the process-tree cancellation test"]
    fn process_tree_fixture() {
        let Some(address) = env::var_os(FIXTURE_ADDRESS) else {
            return;
        };

        if env::var_os(FIXTURE_LEAF).is_some() {
            let _connection = TcpStream::connect(address.to_str().unwrap()).unwrap();
            thread::sleep(Duration::from_secs(30));
        } else {
            let mut child = fixture_command().env(FIXTURE_LEAF, "1").spawn().unwrap();
            assert!(child.wait().unwrap().success());
        }
    }
}
