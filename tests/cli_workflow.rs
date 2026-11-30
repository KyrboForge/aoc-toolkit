#![cfg(all(feature = "cli", feature = "runner"))]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use sha2::{Digest, Sha256};
use tempfile::tempdir;

const TEST_SESSION: &str = "test-session";
const TEST_ACCOUNT_ID: u64 = 123;

const TEST_SOLVER: &str = r#"
use aoc_toolkit::core::Day;

#[derive(Default)]
pub struct Solver {
    input: String,
}

impl Day for Solver {
    fn parse(&mut self, data: String) {
        assert!(
            std::env::var_os("SESSION_ID").is_none(),
            "Session token must not be forwarded to the runner"
        );

        self.input = data;
    }

    fn task1(&self) -> String {
        self.input.clone()
    }

    fn task2(&self) -> String {
        "test-part-two".to_owned()
    }
}
"#;

fn aoc(root: &Path, cache: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env("CARGO_NET_OFFLINE", "true")
        .env("SESSION_ID", TEST_SESSION)
        .env("AOC_TOOLKIT_CACHE_DIR", cache)
        .env("HTTP_PROXY", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("http_proxy", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env("NO_PROXY", "")
        .env("no_proxy", "")
        .args(args)
        .output()
        .unwrap()
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn use_local_toolkit(root: &Path) {
    let path = root.join("Cargo.toml");

    let source = fs::read_to_string(&path).unwrap();

    let mut manifest: toml::Value = toml::from_str(&source).unwrap();

    let dependency = manifest["dependencies"]["aoc-toolkit"]
        .as_table_mut()
        .unwrap();

    dependency.remove("version");

    dependency.insert(
        "path".to_owned(),
        toml::Value::String(env!("CARGO_MANIFEST_DIR").to_owned()),
    );

    fs::write(path, toml::to_string(&manifest).unwrap()).unwrap();

    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock"),
        root.join("Cargo.lock"),
    )
    .unwrap();
}

fn prepare_cache(cache: &Path) {
    let sessions = cache.join("sessions");

    fs::create_dir_all(&sessions).unwrap();

    let fingerprint = format!("{:x}", Sha256::digest(TEST_SESSION.as_bytes()));

    fs::write(
        sessions.join(format!("{fingerprint}.txt")),
        TEST_ACCOUNT_ID.to_string(),
    )
    .unwrap();

    let inputs = cache
        .join("inputs")
        .join(TEST_ACCOUNT_ID.to_string())
        .join("2026");

    fs::create_dir_all(&inputs).unwrap();

    fs::write(inputs.join("1.txt"), "test-input").unwrap();
}

#[test]
fn initializes_registers_and_runs_solver() {
    let directory = tempdir().unwrap();

    let root = directory.path().join("project");
    let cache = directory.path().join("global-cache");

    fs::create_dir_all(&root).unwrap();

    prepare_cache(&cache);

    assert_success(&aoc(&root, &cache, &["init", "--name", "test-aoc"]));

    use_local_toolkit(&root);

    assert_success(&aoc(&root, &cache, &["new", "-y", "2026", "-d", "1"]));

    assert_success(&aoc(&root, &cache, &["new", "-y", "2026", "-d", "2"]));

    assert_success(&aoc(&root, &cache, &["new", "-y", "2025", "-d", "1"]));

    fs::write(root.join("src/2026/day1.rs"), TEST_SOLVER).unwrap();

    let output = aoc(&root, &cache, &["run", "-y", "2026", "-d", "1"]);

    assert_success(&output);

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.contains("test-input"));
    assert!(stdout.contains("test-part-two"));

    assert!(
        !root.join("inputs").exists(),
        "Puzzle inputs must remain outside the project"
    );

    assert!(
        !root.join("inputs/2026/1.txt").exists(),
        "Puzzle input must not be stored in the project"
    );
}

#[test]
fn fetches_cached_input_without_project() {
    let directory = tempdir().unwrap();

    let root = directory.path().join("empty");
    let cache = directory.path().join("global-cache");

    fs::create_dir_all(&root).unwrap();

    prepare_cache(&cache);

    let inputs = cache.join("inputs/123/2025");

    fs::create_dir_all(&inputs).unwrap();

    fs::write(inputs.join("1.txt"), "test-input").unwrap();

    let output = aoc(&root, &cache, &["fetch", "-y", "2025", "-d", "1"]);

    assert_success(&output);

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.contains("Cached"));
    assert!(stdout.contains("2025 / Day 01"));

    assert!(!root.join("aoc.toml").exists());
    assert!(!root.join("Cargo.toml").exists());
    assert!(!root.join("inputs").exists());
}
