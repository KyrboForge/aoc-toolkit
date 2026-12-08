use std::collections::VecDeque;
use std::io::{self, Read, Seek, SeekFrom};
#[cfg(unix)]
use std::os::fd::AsFd;
use std::path::Path;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use process_wrap::std::{ChildWrapper, CommandWrap};

use crate::application::output::{OutputLog, OutputStream};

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

const DIAGNOSTIC_LIMIT: usize = 32 * 1024;
const DIAGNOSTIC_OMISSION: &[u8] = b"[Earlier diagnostics omitted]\n";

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
        let start = stderr
            .metadata()?
            .len()
            .saturating_sub(DIAGNOSTIC_LIMIT as u64);
        stderr.seek(SeekFrom::Start(start))?;
        if start > 0 {
            diagnostics.extend_from_slice(DIAGNOSTIC_OMISSION);
        }
        stderr
            .take(DIAGNOSTIC_LIMIT as u64)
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
    command: Command,
    cancelled: &AtomicBool,
    deadline: Option<Instant>,
) -> io::Result<Wait> {
    if cancelled.load(Ordering::Relaxed) {
        return Ok(Wait::Cancelled);
    }

    wait_child(
        spawn_group(command)?.as_mut(),
        cancelled,
        deadline,
        ChildWrapper::try_wait,
    )
}

fn spawn_group(mut command: Command) -> io::Result<Box<dyn ChildWrapper>> {
    command.stdin(Stdio::null());

    let mut command = CommandWrap::from(command);
    #[cfg(unix)]
    command.wrap(process_wrap::std::ProcessGroup::leader());
    #[cfg(windows)]
    command.wrap(process_wrap::std::JobObject);

    command.spawn()
}

fn wait_child(
    child: &mut dyn ChildWrapper,
    cancelled: &AtomicBool,
    deadline: Option<Instant>,
    try_exit: impl Fn(&mut dyn ChildWrapper) -> io::Result<Option<ExitStatus>>,
) -> io::Result<Wait> {
    loop {
        if let Some(status) = try_exit(child)? {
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

#[derive(Clone, Copy)]
pub(super) enum LiveStdout {
    Machine,
    Human,
}

pub(super) fn live_output(
    command: Command,
    cancelled: &AtomicBool,
    log: &OutputLog,
    stdout: LiveStdout,
) -> io::Result<Option<Output>> {
    Ok(
        live_output_observing(command, cancelled, log, stdout, |(): &mut (), _| {})?
            .map(|(output, ())| output),
    )
}

pub(super) fn live_output_observing<T: Default + Send + 'static>(
    mut command: Command,
    cancelled: &AtomicBool,
    log: &OutputLog,
    stdout_mode: LiveStdout,
    observe_stdout: fn(&mut T, &[u8]),
) -> io::Result<Option<(Output, T)>> {
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    command
        .env("CARGO_TERM_COLOR", "never")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = spawn_group(command)?;
    let stdout_log = match stdout_mode {
        LiveStdout::Machine => None,
        LiveStdout::Human => Some((log.clone(), OutputStream::Stdout)),
    };
    let stdout = PipeReader::spawn(child.stdout().take().unwrap(), stdout_log, observe_stdout);
    let stderr = PipeReader::spawn(
        child.stderr().take().unwrap(),
        Some((log.clone(), OutputStream::Stderr)),
        |(): &mut (), _| {},
    );

    let outcome = wait_child(child.as_mut(), cancelled, None, |child| {
        // The Windows wrapper waits for the entire job to empty. A live phase
        // starts its pipe grace period at leader exit. Keep the job for cancellation.
        #[cfg(windows)]
        return child.inner_mut().try_wait();
        #[cfg(not(windows))]
        child.try_wait()
    });
    let readers_finished = || stdout.thread.is_finished() && stderr.thread.is_finished();
    let exited = matches!(outcome, Ok(Wait::Exited(_)));
    drain_pipes_until(|| readers_finished() || (exited && cancelled.load(Ordering::Relaxed)));
    let mut interrupted = cancelled.load(Ordering::Relaxed);
    if exited && (interrupted || !readers_finished()) {
        // The group may already be empty by the time the readers finish.
        let _ = child.start_kill();
        drain_pipes_until(readers_finished);
        interrupted |= cancelled.load(Ordering::Relaxed);
    }
    let stdout = stdout.take();
    let stderr = stderr.take();
    if matches!(stdout_mode, LiveStdout::Human) {
        log.end_stream(OutputStream::Stdout);
    }
    log.end_stream(OutputStream::Stderr);

    let Wait::Exited(status) = outcome? else {
        return Ok(None);
    };
    if interrupted {
        return Ok(None);
    }
    let (stdout, observer) = stdout.into_output()?;
    let stderr = if status.success() {
        Vec::new()
    } else {
        stderr.into_output()?.0
    };
    Ok(Some((
        Output {
            status,
            stdout,
            stderr,
        },
        observer,
    )))
}

fn drain_pipes_until(done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_millis(500);
    while !done() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
}

const MACHINE_STDOUT_LIMIT: usize = 4 * 1024 * 1024;

struct PipeReader<T> {
    thread: thread::JoinHandle<()>,
    capture: Arc<Mutex<Option<PipeCapture<T>>>>,
}

impl<T: Default + Send + 'static> PipeReader<T> {
    fn spawn(
        #[cfg(unix)] mut pipe: impl Read + AsFd + Send + 'static,
        #[cfg(not(unix))] mut pipe: impl Read + Send + 'static,
        log: Option<(OutputLog, OutputStream)>,
        observe: fn(&mut T, &[u8]),
    ) -> Self {
        let capture = Arc::new(Mutex::new(Some(PipeCapture {
            machine: log.is_none(),
            log,
            bytes: VecDeque::new(),
            truncated: false,
            error: None,
            observer: T::default(),
        })));
        let reader = Arc::clone(&capture);
        let thread = thread::spawn(move || {
            let mut chunk = [0; 8192];
            loop {
                #[cfg(unix)]
                let ready = {
                    use rustix::event::{PollFd, PollFlags, Timespec, poll};

                    // This thread owns the read end. Polling bounds the wait even
                    // when a descendant leaves the process group with a write end.
                    poll(
                        &mut [PollFd::new(&pipe, PollFlags::IN)],
                        Some(&Timespec {
                            tv_sec: 0,
                            tv_nsec: 25_000_000,
                        }),
                    )
                };
                #[cfg(not(unix))]
                let read = pipe.read(&mut chunk);
                let mut guard = reader.lock().unwrap();
                let Some(capture) = guard.as_mut() else { break };
                #[cfg(unix)]
                let read = match ready {
                    Ok(0) | Err(rustix::io::Errno::INTR) => continue,
                    Ok(_) => pipe.read(&mut chunk),
                    Err(error) => Err(error.into()),
                };
                let bytes = match read {
                    Ok(0) => break,
                    Ok(size) => &chunk[..size],
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => {
                        capture.error = Some(error);
                        break;
                    }
                };
                if let Some((log, stream)) = &capture.log
                    && !log.push(*stream, bytes)
                {
                    break;
                }
                capture.append(bytes);
                observe(&mut capture.observer, bytes);
            }
        });
        Self { thread, capture }
    }

    fn take(self) -> PipeCapture<T> {
        let capture = self.capture.lock().unwrap().take().unwrap();
        // Unix readers see the revocation within one poll interval. A Windows read
        // returns once every write end closes, which terminating the job does.
        // shortcut: a Windows reader still blocked here is left detached, cancel its
        // read if a process outside the job is ever seen holding the pipe.
        if cfg!(unix) || self.thread.is_finished() {
            self.thread.join().unwrap();
        }
        capture
    }
}

struct PipeCapture<T> {
    machine: bool,
    log: Option<(OutputLog, OutputStream)>,
    bytes: VecDeque<u8>,
    truncated: bool,
    error: Option<io::Error>,
    observer: T,
}

impl<T> PipeCapture<T> {
    fn append(&mut self, bytes: &[u8]) {
        if self.machine {
            let keep = bytes.len().min(MACHINE_STDOUT_LIMIT - self.bytes.len());
            self.bytes.extend(&bytes[..keep]);
            self.truncated |= keep < bytes.len();
        } else {
            let omit = (self.bytes.len() + bytes.len()).saturating_sub(DIAGNOSTIC_LIMIT);
            self.bytes.drain(..omit);
            self.truncated |= omit > 0;
            self.bytes.extend(bytes);
        }
    }

    fn into_output(self) -> io::Result<(Vec<u8>, T)> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let mut bytes = Vec::new();
        if self.machine {
            if self.truncated {
                return Err(io::Error::new(
                    io::ErrorKind::FileTooLarge,
                    "machine output exceeds 4 MiB",
                ));
            }
        } else if self.truncated {
            bytes.extend_from_slice(DIAGNOSTIC_OMISSION);
        }
        bytes.extend(self.bytes);
        Ok((bytes, self.observer))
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
    use std::io::{self, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{
        BENCHMARK_REPORT_FILE, DIAGNOSTIC_LIMIT, DIAGNOSTIC_OMISSION, LiveStdout, live_output,
        output_cancellable, read_optional_report, scrub_runner_env, wait_with_diagnostics,
    };
    use crate::application::output::{OutputLog, OutputStatus, OutputStream};

    const LIVE_MODE: &str = "AOC_TOOLKIT_TEST_LIVE_MODE";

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

    #[test]
    fn streams_both_pipes_before_exit_and_retains_output_on_cancellation() {
        for cancel in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let mut command = fixture_command();
            command
                .arg("--nocapture")
                .env(LIVE_MODE, "wait")
                .env(FIXTURE_ADDRESS, listener.local_addr().unwrap().to_string());
            command.env("SESSION_ID", "synthetic-token");
            command.env(
                "AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE",
                "synthetic-report",
            );
            scrub_runner_env(&mut command);
            let log = OutputLog::new();
            let cancelled = AtomicBool::new(false);
            thread::scope(|scope| {
                let worker =
                    scope.spawn(|| live_output(command, &cancelled, &log, LiveStdout::Human));
                let mut connection = accept_fixture(&listener).unwrap();
                // The socket keeps the child blocked even after both writes were flushed.
                let visible = wait_for_output(&log);
                if cancel {
                    cancelled.store(true, Ordering::Relaxed);
                } else {
                    connection.write_all(b"1").unwrap();
                }
                let output = worker.join().unwrap().unwrap();
                assert!(visible);
                if cancel {
                    assert!(output.is_none());
                    log.finish(OutputStatus::Cancelled);
                    log.read(|view| {
                        assert_eq!(view.status, OutputStatus::Cancelled);
                        assert!(view.lines.iter().any(|line| line.text == "live stdout"));
                    });
                } else {
                    let output = output.unwrap();
                    assert!(output.status.success());
                    assert_eq!(output.stderr.as_slice(), b"");
                }
            });
        }
    }

    fn wait_for_output(log: &OutputLog) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let visible = log.read(|view| {
                view.status == OutputStatus::Running
                    && view.lines.iter().any(|line| {
                        line.stream == OutputStream::Stdout && line.text == "live stdout"
                    })
                    && view.lines.iter().any(|line| {
                        line.stream == OutputStream::Stderr && line.text == "live stderr"
                    })
            });
            if visible || Instant::now() >= deadline {
                return visible;
            }
            thread::yield_now();
        }
    }

    #[test]
    fn drains_high_volume_and_preserves_only_the_stderr_diagnostic_tail() {
        let mut command = fixture_command();
        command.arg("--nocapture").env(LIVE_MODE, "volume");
        let log = OutputLog::new();
        let output = live_output(command, &AtomicBool::new(false), &log, LiveStdout::Human)
            .unwrap()
            .unwrap();
        assert!(!output.status.success());
        assert_eq!(
            output.stderr.len(),
            DIAGNOSTIC_LIMIT + DIAGNOSTIC_OMISSION.len()
        );
        assert!(output.stderr.starts_with(DIAGNOSTIC_OMISSION));
        assert!(output.stderr.ends_with(b"diagnostic tail\n"));
        assert!(
            !output
                .stderr
                .windows(11)
                .any(|window| window == b"stdout only")
        );
        log.read(|view| {
            assert!(view.omitted_lines > 0);
            assert!(view.lines.len() <= 2000);
            assert!(view.lines.iter().map(|line| line.text.len()).sum::<usize>() <= 256 * 1024);
        });
    }

    fn descendant_attempt(
        during_drain: impl FnOnce(&AtomicBool, &mut TcpStream),
    ) -> (Option<std::process::Output>, bool) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut command = fixture_command();
        command
            .arg("--nocapture")
            .env(LIVE_MODE, "descendant")
            .env(FIXTURE_ADDRESS, listener.local_addr().unwrap().to_string());
        let log = OutputLog::new();
        let cancelled = AtomicBool::new(false);
        let (send, receive) = mpsc::channel();
        thread::scope(|scope| {
            let cancelled = &cancelled;
            scope.spawn(move || {
                send.send(live_output(command, cancelled, &log, LiveStdout::Machine))
                    .unwrap();
            });
            let mut leader = accept_fixture(&listener).unwrap();
            let mut connection = accept_fixture(&listener).unwrap();
            leader
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            leader.write_all(b"1").unwrap();
            assert!(closed(&mut leader), "leader still running");
            during_drain(cancelled, &mut connection);
            let result = receive.recv_timeout(Duration::from_secs(5));
            let disconnected = closed(&mut connection);
            // Release the descendant if cleanup failed.
            let _ = connection.write_all(b"1");
            (result.unwrap().unwrap(), disconnected)
        })
    }

    // An exiting or killed process closes its socket; Windows may reset it instead.
    fn closed(socket: &mut TcpStream) -> bool {
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        match socket.read(&mut [0]) {
            Ok(read) => read == 0,
            Err(error) => error.kind() == io::ErrorKind::ConnectionReset,
        }
    }

    #[test]
    #[cfg(unix)]
    fn escaped_descendants_lose_both_pipe_readers_after_each_attempt() {
        // Isolate the pipes from concurrent tests' fork/exec windows.
        let output = fixture_command()
            .arg("--nocapture")
            .env(LIVE_MODE, "check escaped pipes")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg(unix)]
    fn check_escaped_pipes() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        for mode in ["escaped", "escaped writing", "escaped"] {
            let mut command = fixture_command();
            command
                .arg("--nocapture")
                .env(LIVE_MODE, mode)
                .env(FIXTURE_ADDRESS, listener.local_addr().unwrap().to_string());
            let started = Instant::now();
            let output = live_output(
                command,
                &AtomicBool::new(false),
                &OutputLog::new(),
                LiveStdout::Machine,
            )
            .unwrap()
            .unwrap();
            let elapsed = started.elapsed();
            let mut descendant = accept_fixture(&listener).unwrap();
            descendant
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            descendant.write_all(b"1").unwrap();
            let mut broken = [0; 2];
            descendant.read_exact(&mut broken).unwrap();
            assert!(closed(&mut descendant));
            assert!(output.status.success());
            assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
            assert_eq!(broken, [1, 1], "the escaped writer still has a reader");
        }
    }

    #[test]
    #[cfg(windows)]
    fn job_object_prevents_or_cleans_up_descendant_breakaway() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut command = fixture_command();
        command
            .arg("--nocapture")
            .env(LIVE_MODE, "breakaway")
            .env(FIXTURE_ADDRESS, listener.local_addr().unwrap().to_string());
        let started = Instant::now();
        let output = live_output(
            command,
            &AtomicBool::new(false),
            &OutputLog::new(),
            LiveStdout::Machine,
        )
        .unwrap()
        .unwrap();
        assert!(output.status.success());
        assert!(started.elapsed() < Duration::from_secs(5));
        if !output.stdout.ends_with(b"breakaway denied\n") {
            let mut descendant = accept_fixture(&listener).unwrap();
            assert!(closed(&mut descendant));
        }
    }

    #[test]
    fn kills_lingering_descendant_and_preserves_success() {
        let (output, disconnected) = descendant_attempt(|_, _| {});
        assert!(output.unwrap().status.success());
        assert!(disconnected, "descendant still running");
    }

    #[test]
    fn cancels_during_post_exit_drain() {
        let (output, disconnected) = descendant_attempt(|cancelled, _| {
            thread::sleep(Duration::from_millis(100));
            cancelled.store(true, Ordering::Relaxed);
        });
        assert!(output.is_none());
        assert!(disconnected, "descendant still running");
    }

    #[test]
    fn captures_delayed_machine_stdout_after_leader_exit() {
        let (output, disconnected) = descendant_attempt(|_, connection| {
            thread::sleep(Duration::from_millis(100));
            connection.write_all(b"1").unwrap();
        });
        let output = output.unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).lines().last(),
            Some("late descendant output: test")
        );
        assert!(disconnected, "descendant still running");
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
        if let Ok(mode) = env::var(LIVE_MODE) {
            live_fixture(&mode);
            return;
        }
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
    fn live_fixture(mode: &str) {
        match mode {
            "volume" => {
                let chunk = [b'e'; 4096];
                for _ in 0..128 {
                    io::stdout().write_all(b"stdout only\n").unwrap();
                    io::stdout().write_all(&chunk).unwrap();
                    io::stderr().write_all(&chunk).unwrap();
                }
                eprintln!("diagnostic tail");
                std::process::exit(1);
            }
            #[cfg(unix)]
            "check escaped pipes" => check_escaped_pipes(),
            #[cfg(unix)]
            "escaped" | "escaped writing" => {
                use std::os::unix::process::CommandExt;

                let leaf_mode = if mode == "escaped" {
                    "probe pipes"
                } else {
                    "probe busy pipe"
                };
                let _ = fixture_command()
                    .arg("--nocapture")
                    .env(LIVE_MODE, leaf_mode)
                    .stdout(Stdio::inherit())
                    .stderr(Stdio::inherit())
                    .process_group(0)
                    .spawn()
                    .unwrap();
                std::process::exit(0);
            }
            #[cfg(unix)]
            "probe pipes" | "probe busy pipe" => probe_pipes(mode == "probe busy pipe"),
            #[cfg(windows)]
            "breakaway" => {
                use std::os::windows::process::CommandExt;

                const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
                match fixture_command()
                    .arg("--nocapture")
                    .env(LIVE_MODE, "inherited")
                    .stdout(Stdio::inherit())
                    .stderr(Stdio::inherit())
                    .creation_flags(CREATE_BREAKAWAY_FROM_JOB)
                    .spawn()
                {
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                        println!("breakaway denied");
                    }
                    Err(error) => panic!("unexpected breakaway error: {error}"),
                }
                std::process::exit(0);
            }
            "descendant" => {
                let mut leader = TcpStream::connect(env::var(FIXTURE_ADDRESS).unwrap()).unwrap();
                leader
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let _ = fixture_command()
                    .arg("--nocapture")
                    .env(LIVE_MODE, "inherited")
                    .stdout(Stdio::inherit())
                    .stderr(Stdio::inherit())
                    .spawn()
                    .unwrap();
                leader.read_exact(&mut [0]).unwrap();
                std::process::exit(0);
            }
            "wait" | "inherited" => {
                if mode == "wait" {
                    assert!(env::var_os("SESSION_ID").is_none());
                    assert!(env::var_os("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE").is_none());
                    assert_eq!(env::var("CARGO_TERM_COLOR").unwrap(), "never");
                    assert_eq!(io::stdin().read(&mut [0]).unwrap(), 0);
                    print!("live stdout");
                    io::stdout().flush().unwrap();
                    eprint!("live stderr");
                    io::stderr().flush().unwrap();
                    // Separate subsequent libtest output from the partial line checked by the parent.
                }
                let mut socket = TcpStream::connect(env::var(FIXTURE_ADDRESS).unwrap()).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let released = socket.read(&mut [0]);
                if mode == "inherited" && released.is_ok_and(|size| size == 1) {
                    println!("late descendant output: test");
                    std::process::exit(0);
                }
            }
            _ => panic!("unexpected fixture mode"),
        }
    }

    #[cfg(unix)]
    fn probe_pipes(write_continuously: bool) -> ! {
        let mut socket = TcpStream::connect(env::var(FIXTURE_ADDRESS).unwrap()).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        if write_continuously {
            thread::spawn(|| {
                while io::stdout().write_all(b"descendant output\n").is_ok() {
                    thread::sleep(Duration::from_millis(10));
                }
            });
        }
        if socket.read_exact(&mut [0]).is_ok() {
            let stdout = io::stdout().write_all(b"late stdout\n");
            let stderr = io::stderr().write_all(b"late stderr\n");
            let broken = [stdout, stderr].map(|result| {
                u8::from(result.is_err_and(|error| error.kind() == io::ErrorKind::BrokenPipe))
            });
            socket.write_all(&broken).unwrap();
        }
        std::process::exit(0);
    }
}
