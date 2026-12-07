use std::io;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::AtomicBool;

use crate::adapters::process::{
    BENCHMARK_REPORT_FILE, private_tempdir, read_optional_report, scrub_runner_env,
    wait_with_diagnostics,
};

pub(crate) struct RunnerBenchmark {
    pub status: ExitStatus,
    pub report: io::Result<Option<Vec<u8>>>,
    pub stderr: Vec<u8>,
}

pub(crate) fn run_with_benchmark_report(
    mut command: Command,
    read_limit: u64,
    cancelled: &AtomicBool,
) -> io::Result<Option<RunnerBenchmark>> {
    scrub_runner_env(&mut command);
    let directory = private_tempdir()?;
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
    use std::io::{self, BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::run_with_benchmark_report;
    use crate::adapters::process::tests::{
        FIXTURE_ADDRESS, FIXTURE_LEAF, accept_fixture, fixture_command,
    };

    #[test]
    fn benchmark_cancellation_stops_process_tree_and_removes_report_directory() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut command = fixture_command();
        command
            .env(FIXTURE_ADDRESS, listener.local_addr().unwrap().to_string())
            .env("SESSION_ID", "synthetic-session-only")
            .env_remove(FIXTURE_LEAF);
        let cancelled = AtomicBool::new(false);

        let (result, fixture, cancellation_time) = thread::scope(|scope| {
            let worker = scope.spawn(|| run_with_benchmark_report(command, 1024, &cancelled));
            let fixture = accept_fixture(&listener).and_then(|connection| {
                connection.set_read_timeout(Some(Duration::from_secs(3)))?;
                let mut connection = BufReader::new(connection);
                let mut path = String::new();
                connection.read_line(&mut path)?;
                let exists_before_cancel = Path::new(path.trim_end()).is_file();
                Ok((connection, path, exists_before_cancel))
            });
            let started = Instant::now();
            cancelled.store(true, Ordering::Relaxed);
            (worker.join().unwrap(), fixture, started.elapsed())
        });

        let (mut connection, path, exists_before_cancel) =
            fixture.expect("The descendant must send the report path before cancellation");
        assert!(
            exists_before_cancel,
            "The fixture must write a report before cancellation"
        );
        assert!(result.unwrap().is_none(), "Expected a cancelled run");
        assert!(
            cancellation_time < Duration::from_secs(10),
            "Cancellation took {cancellation_time:?}",
        );
        assert!(!Path::new(path.trim_end()).parent().unwrap().exists());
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
}
