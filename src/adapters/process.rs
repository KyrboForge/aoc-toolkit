use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use process_wrap::std::CommandWrap;

pub(super) const BENCHMARK_REPORT_FILE: &str = "AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE";

pub(crate) fn scrub_runner_env(command: &mut Command) {
    for name in [
        "SESSION_ID",
        "AOC_TOOLKIT_RUNNER_REPORT_FILE",
        "AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE",
        "AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS",
        BENCHMARK_REPORT_FILE,
    ] {
        command.env_remove(name);
    }
}

// Reports can carry answers, and a shared temporary directory is visible to other accounts.
#[cfg(unix)]
pub(crate) fn private_tempdir() -> io::Result<tempfile::TempDir> {
    use std::os::unix::fs::PermissionsExt;
    tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
}

#[cfg(not(unix))]
pub(crate) use tempfile::tempdir as private_tempdir;

pub(super) fn output_cancellable(
    mut command: Command,
    cancelled: &AtomicBool,
) -> io::Result<Option<Output>> {
    // Capture to a file so the child can write while the parent waits. A pipe
    // would need a concurrent reader and can stay open in a descendant.
    let mut stdout = tempfile::tempfile()?;
    command.stdout(stdout.try_clone()?);
    let Some((status, stderr)) = wait_with_diagnostics(command, cancelled)? else {
        return Ok(None);
    };
    stdout.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    stdout.read_to_end(&mut bytes)?;
    Ok(Some(Output {
        status,
        stdout: bytes,
        stderr,
    }))
}

pub(super) fn wait_with_diagnostics(
    mut command: Command,
    cancelled: &AtomicBool,
) -> io::Result<Option<(ExitStatus, Vec<u8>)>> {
    const DIAGNOSTIC_LIMIT: u64 = 32 * 1024;
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }

    let mut stderr = tempfile::tempfile()?;
    command
        .env("CARGO_TERM_COLOR", "never")
        .stderr(stderr.try_clone()?);
    let Some(status) = wait_cancellable(command, cancelled)? else {
        return Ok(None);
    };
    let mut diagnostics = Vec::new();
    if !status.success() {
        let start = stderr.metadata()?.len().saturating_sub(DIAGNOSTIC_LIMIT);
        stderr.seek(SeekFrom::Start(start))?;
        if start > 0 {
            diagnostics.extend_from_slice(b"[Earlier diagnostics omitted]\n");
        }
        stderr
            .take(DIAGNOSTIC_LIMIT)
            .read_to_end(&mut diagnostics)?;
    }
    Ok(Some((status, diagnostics)))
}

pub(super) fn wait_cancellable(
    command: Command,
    cancelled: &AtomicBool,
) -> io::Result<Option<ExitStatus>> {
    Ok(match wait_until(command, cancelled, None)? {
        Wait::Exited(status) => Some(status),
        Wait::Cancelled | Wait::TimedOut => None,
    })
}

enum Wait {
    Exited(ExitStatus),
    Cancelled,
    TimedOut,
}

/// Runs `command` in its own process group (job object on Windows) and kills
/// and reaps the whole group on cancellation or when `deadline` passes.
fn wait_until(
    mut command: Command,
    cancelled: &AtomicBool,
    deadline: Option<Instant>,
) -> io::Result<Wait> {
    if cancelled.load(Ordering::Relaxed) {
        return Ok(Wait::Cancelled);
    }

    command.stdin(Stdio::null());

    let mut command = CommandWrap::from(command);
    #[cfg(unix)]
    command.wrap(process_wrap::std::ProcessGroup::leader());
    #[cfg(windows)]
    command.wrap(process_wrap::std::JobObject);

    let mut child = command.spawn()?;

    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Wait::Exited(status));
        }

        let outcome = if cancelled.load(Ordering::Relaxed) {
            Wait::Cancelled
        } else if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            Wait::TimedOut
        } else {
            thread::sleep(Duration::from_millis(25));
            continue;
        };
        child.start_kill()?;
        child.wait()?;
        return Ok(outcome);
    }
}

pub(super) enum BoundedStdout {
    Completed {
        status: ExitStatus,
        stdout: Vec<u8>,
        /// More than `max_bytes` were written; `stdout` holds the first `max_bytes`.
        truncated: bool,
    },
    TimedOut,
    Cancelled,
}

/// Captures at most `max_bytes` of stdout (stderr discarded) within `timeout`.
pub(super) fn bounded_stdout(
    mut command: Command,
    cancelled: &AtomicBool,
    timeout: Duration,
    max_bytes: u64,
) -> io::Result<BoundedStdout> {
    let mut stdout = tempfile::tempfile()?;
    command.stdout(stdout.try_clone()?).stderr(Stdio::null());
    match wait_until(command, cancelled, Some(Instant::now() + timeout))? {
        Wait::Cancelled => Ok(BoundedStdout::Cancelled),
        Wait::TimedOut => Ok(BoundedStdout::TimedOut),
        Wait::Exited(status) => {
            let truncated = stdout.metadata()?.len() > max_bytes;
            stdout.seek(SeekFrom::Start(0))?;
            let mut bytes = Vec::new();
            stdout.take(max_bytes).read_to_end(&mut bytes)?;
            Ok(BoundedStdout::Completed {
                status,
                stdout: bytes,
                truncated,
            })
        }
    }
}

pub(super) fn read_optional_report(
    path: &Path,
    max_bytes: Option<u64>,
) -> io::Result<Option<Vec<u8>>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    if let Some(max_bytes) = max_bytes {
        if file.metadata()?.len() > max_bytes {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        file.take(max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > max_bytes {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
    } else {
        (&file).read_to_end(&mut bytes)?;
    }
    Ok(Some(bytes))
}

#[cfg(test)]
pub(super) mod tests {
    use std::env;
    use std::io::{self, Write};
    use std::net::{TcpListener, TcpStream};
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::sync::atomic::AtomicBool;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{
        BENCHMARK_REPORT_FILE, output_cancellable, read_optional_report, wait_with_diagnostics,
    };

    pub(in crate::adapters) const FIXTURE_ADDRESS: &str = "AOC_TOOLKIT_TEST_PROCESS_TREE_ADDRESS";
    pub(in crate::adapters) const FIXTURE_LEAF: &str = "AOC_TOOLKIT_TEST_PROCESS_TREE_LEAF";

    #[test]
    fn cancellation_before_spawn_skips_the_command() {
        let command = Command::new("aoc-toolkit-nonexistent-test-command");
        let cancelled = AtomicBool::new(true);

        assert!(
            wait_with_diagnostics(command, &cancelled)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn report_read_enforces_byte_limit() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("report.json");
        assert!(read_optional_report(&path, Some(4)).unwrap().is_none());
        std::fs::write(&path, b"12345").unwrap();
        assert_eq!(
            read_optional_report(&path, Some(4)).unwrap_err().kind(),
            io::ErrorKind::FileTooLarge,
        );
        assert_eq!(
            read_optional_report(&path, Some(5)).unwrap().unwrap(),
            b"12345",
        );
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

    #[test]
    fn captures_failed_background_command_diagnostics() {
        let mut command = fixture_command();
        command.arg("--synthetic-unsupported-option");
        let (status, diagnostics) = wait_with_diagnostics(command, &AtomicBool::new(false))
            .unwrap()
            .unwrap();

        assert!(!status.success());
        assert!(String::from_utf8_lossy(&diagnostics).contains("synthetic-unsupported-option"));
    }

    pub(in crate::adapters) fn accept_fixture(listener: &TcpListener) -> io::Result<TcpStream> {
        let deadline = Instant::now() + Duration::from_secs(10);

        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    // BSD/macOS accepted sockets inherit the listener's non-blocking mode.
                    stream.set_nonblocking(false)?;
                    return Ok(stream);
                }
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(25));
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub(in crate::adapters) fn fixture_command() -> Command {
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
            assert!(std::env::var_os("SESSION_ID").is_none());
            let path = std::env::var_os(BENCHMARK_REPORT_FILE).unwrap();
            std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)
                .unwrap()
                .write_all(b"synthetic partial report")
                .unwrap();
            let mut stream = TcpStream::connect(address.to_str().unwrap()).unwrap();
            writeln!(stream, "{}", Path::new(&path).display()).unwrap();
            thread::sleep(Duration::from_secs(30));
        } else {
            let mut child = fixture_command().env(FIXTURE_LEAF, "1").spawn().unwrap();
            assert!(child.wait().unwrap().success());
        }
    }
}
