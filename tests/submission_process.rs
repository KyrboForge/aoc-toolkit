#![cfg(feature = "cli")]

use std::io::ErrorKind;
use std::net::TcpListener;
use std::process::{Command, Output};

use tempfile::{TempDir, tempdir};

const SELECT: [&str; 6] = ["--year", "2025", "--day", "1", "--part", "1"];
const SESSION: &str = "synthetic-process-session";
const ANSWER: &str = "synthetic-process-answer";

struct Sandbox {
    directory: TempDir,
    proxy: TcpListener,
}

impl Sandbox {
    fn new() -> Self {
        let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        proxy.set_nonblocking(true).unwrap();
        Self {
            directory: tempdir().unwrap(),
            proxy,
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let root = self.directory.path();
        let proxy = format!("http://{}", self.proxy.local_addr().unwrap());
        let mut command = Command::new(env!("CARGO_BIN_EXE_aoc"));
        command
            .current_dir(root)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_CACHE_HOME", root.join("xdg-cache"))
            .env("AOC_TOOLKIT_CACHE_DIR", root.join("cache"))
            .env("SESSION_ID", SESSION)
            .env("NO_PROXY", "")
            .env("no_proxy", "")
            .args(args);
        for variable in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
        ] {
            command.env(variable, &proxy);
        }
        command
    }

    fn assert_no_requests(&self) {
        assert_eq!(
            self.proxy.accept().unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
    }
}

fn assert_exit(output: &Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Release builds (every official distribution) include live submission and require
/// a terminal; debug builds are closed. Neither may send anything here.
#[test]
fn non_interactive_submission_exits_one_without_a_request() {
    let expected: &[&str] = if cfg!(debug_assertions) {
        &[
            "Live submission is unavailable",
            "https://adventofcode.com/2025/day/1",
        ]
    } else {
        &["interactive stdin and stdout"]
    };
    let sandbox = Sandbox::new();
    for lead in [
        &["submit", "--answer", ANSWER][..],
        &["submit", "--prompt"],
        &["run", "--submit"],
    ] {
        let output = sandbox.command(lead).args(SELECT).output().unwrap();
        assert_exit(&output, 1);
        assert_eq!(output.stdout, [0u8; 0]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            expected.iter().all(|text| stderr.contains(text)),
            "{stderr}"
        );
        assert!(
            !stderr.contains(ANSWER) && !stderr.contains(SESSION),
            "{stderr}"
        );
    }
    assert!(!sandbox.directory.path().join("cache").exists());
    sandbox.assert_no_requests();
}

#[test]
fn submit_rejects_force_bulk_queue_and_background_flags() {
    let sandbox = Sandbox::new();
    for flag in ["--force", "--all", "--bulk", "--queue", "--background"] {
        let output = sandbox
            .command(&["submit", "--answer", ANSWER])
            .args(SELECT)
            .arg(flag)
            .output()
            .unwrap();
        assert_exit(&output, 2);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(&format!("unexpected argument '{flag}'")),
            "{stderr}"
        );
        assert!(
            !stderr.contains(ANSWER) && !stderr.contains(SESSION),
            "{stderr}"
        );
    }
    sandbox.assert_no_requests();
}

#[cfg(all(unix, feature = "runner"))]
mod workflow {
    use std::fs;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    use sha2::{Digest, Sha256};

    use super::*;

    const SOLVER: &str = r#"
use aoc_toolkit::core::Day;

#[derive(Default)]
pub struct Solver;

impl Day for Solver {
    fn parse(&mut self, data: String) {
        assert_eq!(data.trim(), "synthetic-process-input");
        assert!(std::env::var_os("SESSION_ID").is_none());
    }

    fn task1(&self) -> String {
        "synthetic-process-answer".to_owned()
    }

    fn task2(&self) -> String {
        "synthetic-process-other-answer".to_owned()
    }
}

#[test]
fn synthetic_test() {
    assert_eq!(2 + 2, 4);
}
"#;

    fn prepare_project(sandbox: &Sandbox) {
        let root = sandbox.directory.path();
        assert_exit(
            &sandbox
                .command(&["init", "--name", "submission-process-fixture"])
                .output()
                .unwrap(),
            0,
        );
        assert_exit(
            &sandbox
                .command(&["new", "--year", "2025", "--day", "1"])
                .output()
                .unwrap(),
            0,
        );
        let toolkit = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = root.join("Cargo.toml");
        let mut config: toml::Value =
            toml::from_str(&fs::read_to_string(&manifest).unwrap()).unwrap();
        let dependency = config["dependencies"]["aoc-toolkit"]
            .as_table_mut()
            .unwrap();
        for field in ["git", "tag", "branch", "rev", "version"] {
            dependency.remove(field);
        }
        dependency.insert("path".into(), toolkit.to_str().unwrap().into());
        fs::write(manifest, toml::to_string(&config).unwrap()).unwrap();
        fs::copy(toolkit.join("Cargo.lock"), root.join("Cargo.lock")).unwrap();
        fs::write(root.join("src/2025/day1.rs"), SOLVER).unwrap();

        let sessions = root.join("cache/sessions");
        fs::create_dir_all(&sessions).unwrap();
        let fingerprint = hex::encode(Sha256::digest(SESSION.as_bytes()));
        fs::write(sessions.join(format!("{fingerprint}.txt")), "1").unwrap();
        let inputs = root.join("cache/inputs/1/2025");
        fs::create_dir_all(&inputs).unwrap();
        fs::write(inputs.join("1.txt"), "synthetic-process-input").unwrap();
    }

    #[test]
    fn run_test_watch_and_bench_complete_without_submitting() {
        let sandbox = Sandbox::new();
        prepare_project(&sandbox);
        let offline = |args: &[&str]| {
            let cargo_home = dirs::home_dir().unwrap();
            let mut command = sandbox.command(args);
            for (variable, directory) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
                if std::env::var_os(variable).is_none() {
                    command.env(variable, cargo_home.join(directory));
                }
            }
            command
                .env("CARGO_NET_OFFLINE", "true")
                .env(
                    "CARGO_TARGET_DIR",
                    concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-workflow-nested-target"),
                )
                .args(&SELECT[..4]);
            command
        };

        for (args, expected) in [
            (&["run"][..], ANSWER),
            (&["test"], "1/1 days passed"),
            (
                &[
                    "bench",
                    "--warmup",
                    "0",
                    "--iterations",
                    "1",
                    "--no-history",
                ],
                "Summary: 2 of 2 parts completed",
            ),
        ] {
            let output = offline(args).output().unwrap();
            assert_exit(&output, 0);
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(stdout.contains(expected), "{stdout}");
        }

        // Capture both streams in files outside the watched source tree.
        let stdout = tempfile::NamedTempFile::new().unwrap();
        let stderr = tempfile::NamedTempFile::new().unwrap();
        let mut watch = offline(&["watch"])
            .stdin(Stdio::null())
            .stdout(stdout.reopen().unwrap())
            .stderr(stderr.reopen().unwrap())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let observed = loop {
            let output = fs::read_to_string(stdout.path()).unwrap();
            if output.contains("Waiting for changes")
                || Instant::now() >= deadline
                || watch.try_wait().unwrap().is_some()
            {
                break output;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let _ = watch.kill();
        watch.wait().unwrap();
        assert!(
            observed.contains(ANSWER) && observed.contains("Waiting for changes"),
            "{observed}\n{}",
            fs::read_to_string(stderr.path()).unwrap()
        );
        let output = sandbox
            .command(&["submit", "history", "--year", "2025"])
            .output()
            .unwrap();
        assert_exit(&output, 0);
        let history = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            history.lines().last(),
            Some("Timestamp (Unix seconds) | Day | Part | Outcome"),
            "{history}"
        );
        sandbox.assert_no_requests();
    }
}
