#![cfg(all(feature = "cli", feature = "runner"))]

use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use sha2::{Digest, Sha256};
use tempfile::{TempDir, tempdir};

const SOLVER: &str = r"
use aoc_toolkit::core::Day;

#[derive(Default)]
pub struct Solver(String);

impl Day for Solver {
    fn parse(&mut self, data: String) {
        self.0 = data;
    }

    fn task1(&self) -> String {
        self.0.clone()
    }

    fn task2(&self) -> String {
        String::new()
    }
}
";

fn aoc(sandbox: &TempDir, args: &[&str]) -> Output {
    let root = sandbox.path();
    let home = root.join("home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_aoc"));

    // Keep the installed toolchain and its offline registry available under the temp home.
    let original_home = dirs::home_dir().unwrap();
    for (variable, directory) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
        if env::var_os(variable).is_none() {
            command.env(variable, original_home.join(directory));
        }
    }

    command
        .current_dir(root.join("project"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("AOC_TOOLKIT_CACHE_DIR", root.join("cache"))
        .env_remove("SESSION_ID")
        .env(
            "CARGO_TARGET_DIR",
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-workflow-nested-target"),
        )
        .env("CARGO_NET_OFFLINE", "true");
    for variable in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
        command.env(variable, "http://127.0.0.1:9");
    }
    command.env("NO_PROXY", "").env("no_proxy", "");
    command.args(args).output().unwrap()
}

fn assert_exit(output: &Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn project(name: &str) -> TempDir {
    let sandbox = tempdir().unwrap();
    let project = sandbox.path().join("project");
    fs::create_dir(sandbox.path().join("home")).unwrap();
    fs::create_dir(&project).unwrap();
    assert_exit(&aoc(&sandbox, &["init", "--name", name]), 0);
    assert_exit(&aoc(&sandbox, &["new", "-y", "2025", "-d", "1"]), 0);

    let toolkit = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = project.join("Cargo.toml");
    let mut config: toml::Value = toml::from_str(&fs::read_to_string(&manifest).unwrap()).unwrap();
    let dependency = config["dependencies"]["aoc-toolkit"]
        .as_table_mut()
        .unwrap();
    for field in ["version", "git", "rev"] {
        dependency.remove(field);
    }
    dependency.insert(
        "path".into(),
        toml::Value::String(toolkit.to_str().unwrap().into()),
    );
    fs::write(manifest, toml::to_string(&config).unwrap()).unwrap();
    fs::copy(toolkit.join("Cargo.lock"), project.join("Cargo.lock")).unwrap();
    sandbox
}

#[test]
fn direct_test_reports_native_test_outcomes_without_input() {
    let sandbox = project("release-smoke-test");
    let root = sandbox.path().join("project");
    // Fail closed if a regression makes `aoc test` try to resolve a session.
    fs::write(root.join(".env"), "SESSION_ID=\"synthetic;invalid\"\n").unwrap();
    let solver = root.join("src/2025/day1.rs");

    for (expected, exit, summary) in [(3, 1, "0/1 days passed"), (2, 0, "1/1 days passed")] {
        fs::write(
            &solver,
            format!(
                "{SOLVER}\n#[test]\nfn synthetic_test() {{ assert_eq!(1 + 1, {expected}); }}\n"
            ),
        )
        .unwrap();
        let output = aoc(&sandbox, &["test", "-y", "2025", "-d", "1"]);
        assert_exit(&output, exit);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains(summary) && stdout.contains("synthetic_test"),
            "{stdout}"
        );
    }

    assert!(!sandbox.path().join("cache/inputs").exists());
}

#[test]
fn direct_run_succeeds_after_fixing_a_failed_solver() {
    const SESSION: &str = "release-smoke-synthetic-session";
    const INPUT: &str = "release-smoke-invented-input";

    let sandbox = project("release-smoke-rerun");
    let root = sandbox.path().join("project");
    fs::write(root.join(".env"), format!("SESSION_ID={SESSION}\n")).unwrap();
    let cache = sandbox.path().join("cache");
    let sessions = cache.join("sessions");
    fs::create_dir_all(&sessions).unwrap();
    let fingerprint = hex::encode(Sha256::digest(SESSION.as_bytes()));
    fs::write(sessions.join(format!("{fingerprint}.txt")), "123").unwrap();
    let inputs = cache.join("inputs/123/2025");
    fs::create_dir_all(&inputs).unwrap();
    fs::write(inputs.join("1.txt"), INPUT).unwrap();

    let solver = root.join("src/2025/day1.rs");
    fs::write(
        &solver,
        SOLVER.replace("self.0.clone()", r#"panic!("synthetic run failure")"#),
    )
    .unwrap();
    let args = ["run", "-y", "2025", "-d", "1", "-p", "1"];
    let failed = aoc(&sandbox, &args);
    assert_exit(&failed, 1);
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(stderr.contains("synthetic run failure"), "{stderr}");

    fs::write(solver, SOLVER).unwrap();
    let rerun = aoc(&sandbox, &args);
    assert_exit(&rerun, 0);
    let stdout = String::from_utf8_lossy(&rerun.stdout);
    assert!(stdout.contains(INPUT), "{stdout}");
    assert!(!cache.join("download.lock").exists());
}
