use std::fs;
use std::io::{ErrorKind, Read};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::{TempDir, tempdir};

use super::{
    TEST_ACCOUNT_ID, TEST_SOLVER, aoc, aoc_command, assert_success, cache_input, prepare_cache,
    use_local_toolkit,
};

const TIMEOUT: Duration = Duration::from_secs(300);
const WAITING: &str = "Waiting for changes";

/// A running `aoc watch`, killed on drop so a failed assertion leaves nothing.
struct Watcher {
    child: Child,
    output: Arc<Mutex<String>>,
    seen: usize,
}

impl Watcher {
    fn start(mut command: Command) -> Self {
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let output = Arc::new(Mutex::new(String::new()));
        collect(child.stdout.take().unwrap(), Arc::clone(&output));
        collect(child.stderr.take().unwrap(), Arc::clone(&output));
        Self {
            child,
            output,
            seen: 0,
        }
    }

    /// Waits until every needle was printed since the previous call.
    fn expect(&mut self, needles: &[&str]) -> String {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let output = self.output.lock().unwrap().clone();
            let new = &output[self.seen..];
            if needles.iter().all(|needle| new.contains(needle)) {
                self.seen = output.len();
                return new.to_owned();
            }
            assert!(
                Instant::now() < deadline && self.child.try_wait().unwrap().is_none(),
                "missing {needles:?} in:\n{output}"
            );
            thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn collect(mut stream: impl Read + Send + 'static, output: Arc<Mutex<String>>) {
    thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(read @ 1..) = stream.read(&mut buffer) {
            output
                .lock()
                .unwrap()
                .push_str(&String::from_utf8_lossy(&buffer[..read]));
        }
    });
}

/// An initialized project with one synthetic puzzle. The name must be unique:
/// same-named packages would reuse each other's binaries in the shared target.
fn project(name: &str) -> (TempDir, PathBuf, PathBuf) {
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("global-cache");
    fs::create_dir_all(&root).unwrap();
    prepare_cache(&cache);
    assert_success(&aoc(&root, &cache, &["init", "--name", name]));
    use_local_toolkit(&root);
    assert_success(&aoc(&root, &cache, &["new", "-y", "2025", "-d", "1"]));
    cache_input(&cache, 2025, 1, "synthetic-watch-input");
    (directory, root, cache)
}

/// A solver that connects to the test and then never answers.
fn hanging_solver(listener: &TcpListener) -> String {
    let address = listener.local_addr().unwrap();
    TEST_SOLVER.replace(
        "self.input.clone()",
        &format!(
            "let mut open = std::net::TcpStream::connect(\"{address}\").unwrap();\n\
             let _ = std::io::Read::read(&mut open, &mut [0]);\n\
             String::new()"
        ),
    )
}

fn accept(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(TIMEOUT / 10)).unwrap();
                return stream;
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => panic!("{error}"),
        }
        assert!(Instant::now() < deadline, "the solver never connected");
        thread::sleep(Duration::from_millis(20));
    }
}

/// The connection closes only when the solver process is gone.
fn assert_process_gone(mut stream: TcpStream) {
    match stream.read(&mut [0]) {
        Ok(0) => {}
        Err(error) if error.kind() == ErrorKind::ConnectionReset => {}
        other => panic!("the solver is still alive: {other:?}"),
    }
}

#[cfg(unix)]
fn interrupt(watcher: &mut Watcher) -> ExitStatus {
    let pid = watcher.child.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-INT", &pid])
            .status()
            .unwrap()
            .success()
    );
    let deadline = Instant::now() + TIMEOUT / 10;
    loop {
        if let Some(status) = watcher.child.try_wait().unwrap() {
            return status;
        }
        assert!(Instant::now() < deadline, "watch ignored the interrupt");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn watch_recovers_from_failures_and_cancels_stale_runs() {
    let (_directory, root, cache) = project("watch-run-aoc");
    let solver = root.join("src/2025/day1.rs");
    fs::write(&solver, "compile error").unwrap();

    // The latest puzzle cannot be resolved yet, so it is pinned later.
    let mut command = aoc_command(&root, &cache);
    command.arg("watch");
    let mut watcher = Watcher::start(command);
    watcher.expect(&["puzzle not resolved yet", "error", WAITING]);

    fs::write(&solver, TEST_SOLVER).unwrap();
    watcher.expect(&["synthetic-watch-input", WAITING]);
    assert!(root.join(".aoc-toolkit").is_dir(), "progress was not saved");

    fs::write(
        &solver,
        TEST_SOLVER.replace("self.input.clone()", "panic!(\"synthetic-panic\")"),
    )
    .unwrap();
    watcher.expect(&["synthetic-panic", WAITING]);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    fs::write(&solver, hanging_solver(&listener)).unwrap();
    let stale = accept(&listener);
    fs::write(&solver, TEST_SOLVER).unwrap();
    assert_process_gone(stale);
    watcher.expect(&["Run cancelled", "synthetic-watch-input", WAITING]);

    #[cfg(unix)]
    {
        fs::write(&solver, hanging_solver(&listener)).unwrap();
        let active = accept(&listener);
        assert_eq!(interrupt(&mut watcher).code(), Some(130));
        assert_process_gone(active);
        watcher.expect(&["Watch cancelled"]);
    }
}

#[test]
fn watch_uses_the_captured_account_after_startup_plan_failure() {
    let (_directory, root, cache) = project("watch-cache-aoc");
    let solver = root.join("src/2025/day1.rs");
    fs::write(&solver, "compile error").unwrap();
    let account = TEST_ACCOUNT_ID.to_string();
    fs::remove_file(cache.join("inputs").join(&account).join("2025/1.txt")).unwrap();
    let stars = cache.join("stars").join(&account);
    fs::create_dir_all(&stars).unwrap();
    fs::write(
        stars.join("2025.json"),
        br#"{
          "schema_version": 1,
          "year": 2025,
          "synced_at_unix_seconds": 1000,
          "stars_by_day": [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        }"#,
    )
    .unwrap();
    let config = root.join("aoc.toml");
    let settings = fs::read_to_string(&config).unwrap();
    fs::write(
        config,
        format!("{settings}\n[progress.readme]\nenabled = true\nupdate_on_run = true\n"),
    )
    .unwrap();
    let readme = root.join("README.md");
    fs::write(&readme, "# Synthetic project\n").unwrap();

    let mut command = aoc_command(&root, &cache);
    command.arg("watch");
    let mut watcher = Watcher::start(command);
    watcher.expect(&["puzzle not resolved yet", "error", WAITING]);
    fs::remove_dir_all(cache.join("sessions")).unwrap();

    fs::write(&solver, TEST_SOLVER).unwrap();
    watcher.expect(&["No cached input", "aoc fetch -y 2025 -d 1", WAITING]);
    assert!(!cache.join("download.lock").exists());
    cache_input(&cache, 2025, 1, "synthetic-watch-input");
    // The failed cache lookup pinned day 1. Registering a newer day wakes
    // the watcher, but the next run still uses the original selection.
    assert_success(&aoc(&root, &cache, &["new", "-y", "2025", "-d", "2"]));
    watcher.expect(&["synthetic-watch-input", WAITING]);

    let updated = fs::read_to_string(readme).unwrap();
    assert!(updated.starts_with("# Synthetic project\n"));
    assert!(updated.contains("⭐ 2/24 | 8%"));
    assert!(root.join(".aoc-toolkit/progress/rust.json").is_file());
    assert!(!cache.join("sessions").exists());
    assert!(!cache.join("download.lock").exists());
    assert!(!stars.join("2025.attempt").exists());
}

#[test]
fn watch_tests_without_session_or_input_and_keeps_watching_failures() {
    let (_directory, root, cache) = project("watch-test-aoc");
    let solver = root.join("src/2025/day1.rs");
    let with_test = |expected: u8| {
        format!(
            "{TEST_SOLVER}\n#[cfg(test)]\nmod tests {{\n    #[test]\n    \
             fn synthetic() {{\n        assert_eq!(1 + 1, {expected});\n    }}\n}}\n"
        )
    };
    fs::write(&solver, with_test(3)).unwrap();
    let empty_cache = cache.with_file_name("empty-cache");

    let mut command = aoc_command(&root, &empty_cache);
    command
        .args(["watch", "--test", "-y", "2025", "-d", "1"])
        .env_remove("SESSION_ID");
    let mut watcher = Watcher::start(command);
    watcher.expect(&["0/1 days passed", WAITING]);

    fs::write(&solver, with_test(2)).unwrap();
    watcher.expect(&["1/1 days passed", WAITING]);
    assert!(!empty_cache.join("inputs").exists());
}
