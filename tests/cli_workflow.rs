#![cfg(all(feature = "cli", feature = "runner"))]

#[path = "cli_workflow/benchmark.rs"]
mod benchmark;
#[path = "cli_workflow/benchmark_history.rs"]
mod benchmark_history;
#[path = "cli_workflow/watch.rs"]
mod watch;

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

fn aoc_command(root: &Path, cache: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aoc"));

    command
        .current_dir(root)
        // Share compiled dependencies across scenarios and test runs.
        .env(
            "CARGO_TARGET_DIR",
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-workflow-nested-target"),
        )
        .env("CARGO_NET_OFFLINE", "true")
        .env("SESSION_ID", TEST_SESSION)
        .env("AOC_TOOLKIT_CACHE_DIR", cache)
        .env("HTTP_PROXY", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("http_proxy", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env("NO_PROXY", "")
        .env("no_proxy", "");

    command
}

fn aoc(root: &Path, cache: &Path, args: &[&str]) -> Output {
    aoc_command(root, cache).args(args).output().unwrap()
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
    let toolkit = Path::new(env!("CARGO_MANIFEST_DIR"));
    set_toolkit_path(root, toolkit);
    fs::copy(toolkit.join("Cargo.lock"), root.join("Cargo.lock")).unwrap();
}

fn set_toolkit_path(root: &Path, toolkit: &Path) {
    let path = root.join("Cargo.toml");
    let source = fs::read_to_string(&path).unwrap();
    let mut manifest: toml::Value = toml::from_str(&source).unwrap();
    let dependency = manifest["dependencies"]["aoc-toolkit"]
        .as_table_mut()
        .unwrap();

    for field in ["version", "git", "rev"] {
        dependency.remove(field);
    }
    dependency.insert(
        "path".to_owned(),
        toml::Value::String(toolkit.to_str().unwrap().to_owned()),
    );

    fs::write(path, toml::to_string(&manifest).unwrap()).unwrap();
}

fn prepare_cache(cache: &Path) {
    let sessions = cache.join("sessions");

    fs::create_dir_all(&sessions).unwrap();

    let fingerprint = hex::encode(Sha256::digest(TEST_SESSION.as_bytes()));

    fs::write(
        sessions.join(format!("{fingerprint}.txt")),
        TEST_ACCOUNT_ID.to_string(),
    )
    .unwrap();
}

fn cache_input(cache: &Path, year: usize, day: usize, input: &str) {
    let path = cache
        .join("inputs")
        .join(TEST_ACCOUNT_ID.to_string())
        .join(year.to_string());

    fs::create_dir_all(&path).unwrap();

    fs::write(path.join(format!("{day}.txt")), input).unwrap();
}

fn assert_stdout_contains(output: &Output, expected: &str) {
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains(expected),
        "Expected {expected:?} in stdout:\n{stdout}",
    );
}

fn assert_stdout_excludes(output: &Output, unexpected: &str) {
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        !stdout.contains(unexpected),
        "Unexpected {unexpected:?} in stdout:\n{stdout}",
    );
}

fn assert_failure(output: &Output, expected: &str) {
    assert!(!output.status.success(), "Expected command to fail");

    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        stderr.contains(expected),
        "Expected {expected:?} in stderr:\n{stderr}",
    );
}

fn read_failed_runner_report(
    root: &Path,
    cache: &Path,
    report_name: &str,
    use_flag: bool,
) -> serde_json::Value {
    let input_dir = cache.join("inputs").join(TEST_ACCOUNT_ID.to_string());
    let report_path = cache.join(report_name);
    let ignored_path = report_path.with_extension("ignored.json");

    let mut command = runner_command(root);
    command
        .args(["-y", "2025", "-d", "3", "--input-dir"])
        .arg(input_dir);

    if use_flag {
        command
            .env("AOC_TOOLKIT_RUNNER_REPORT_FILE", &ignored_path)
            .arg("--report-file")
            .arg(&report_path);
    } else {
        command.env("AOC_TOOLKIT_RUNNER_REPORT_FILE", &report_path);
    }

    let output = command.output().unwrap();
    assert_failure(&output, "Solver panicked");
    assert!(!ignored_path.exists());

    let report = fs::read(report_path).unwrap();
    serde_json::from_slice(&report).unwrap()
}

fn verify_progress_save_warning(root: &Path, cache: &Path) {
    let path = root.join(".aoc-toolkit/progress/rust.json");
    let original = fs::read(&path).unwrap();
    let invalid = b"invalid progress snapshot";
    fs::write(&path, invalid).unwrap();

    let output = aoc(root, cache, &["run", "-y", "2024", "-d", "1"]);

    assert_success(&output);
    assert_stdout_contains(&output, "synthetic-2024-01");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Warning: Could not save local progress:"),
        "Expected a local progress warning in stderr:\n{stderr}",
    );

    assert_eq!(fs::read(&path).unwrap().as_slice(), invalid);
    fs::write(path, original).unwrap();

    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(gitignore.lines().any(|line| line == "/.aoc-toolkit/"));
}

fn verify_runner_failure_paths(root: &Path, cache: &Path) {
    let output = aoc(root, cache, &["run", "-y", "2025", "-d", "12"]);
    assert_failure(&output, "Day 12 of 2025 is not registered");

    let output = aoc(root, cache, &["run", "-y", "2023"]);
    assert_failure(&output, "Year 2023 has no implemented days");

    assert!(!cache.join("download.lock").exists());

    assert_success(&aoc(root, cache, &["new", "-y", "2025", "-d", "3"]));

    let solver_path = root.join("src/2025/day3.rs");
    let solver = TEST_SOLVER.replace(
        r#""test-part-two".to_owned()"#,
        r#"panic!("synthetic second-part failure")"#,
    );
    fs::write(&solver_path, solver).unwrap();
    cache_input(cache, 2025, 3, "synthetic-part-one-result");

    let output = aoc(root, cache, &["run", "-y", "2025", "-d", "3"]);
    assert_failure(
        &output,
        "Solver panicked in part 2: synthetic second-part failure",
    );
    assert_stdout_contains(&output, "synthetic-part-one-result");
    verify_saved_partial_progress(root);

    let all_output = aoc(root, cache, &["run", "--all"]);
    assert_failure(
        &all_output,
        "Solver panicked in part 2: synthetic second-part failure",
    );

    for expected in [
        "synthetic-part-one-result",
        "synthetic-2024-01",
        "synthetic-2025-01",
        "synthetic-2025-02",
        "Total days  : 4",
        "Successful  : 3",
        "Failed      : 1",
    ] {
        assert_stdout_contains(&all_output, expected);
    }

    let report = read_failed_runner_report(root, cache, "part-panic.json", false);
    assert_eq!(
        report,
        serde_json::json!({
            "schema_version": 1,
            "days": [{
                "year": 2025,
                "day": 3,
                "parts": [
                    { "part": 1, "status": "succeeded" },
                    { "part": 2, "status": "panicked" }
                ],
                "day_error": null
            }]
        }),
    );

    verify_runner_writes_both_report_formats(root, cache, &report);

    let solver = TEST_SOLVER.replace(
        "self.input = data;",
        r#"panic!("synthetic parse failure: {data}");"#,
    );
    fs::write(&solver_path, solver).unwrap();

    let parse_output = aoc(root, cache, &["run", "-y", "2025", "-d", "3"]);
    assert_failure(
        &parse_output,
        "Solver panicked: synthetic parse failure: synthetic-part-one-result",
    );
    assert_stdout_excludes(&parse_output, "synthetic-part-one-result");

    let report = read_failed_runner_report(root, cache, "parse-panic.json", true);
    assert_eq!(
        report,
        serde_json::json!({
            "schema_version": 1,
            "days": [{
                "year": 2025,
                "day": 3,
                "parts": [],
                "day_error": "panic"
            }]
        }),
    );
}

fn verify_runner_writes_both_report_formats(
    root: &Path,
    cache: &Path,
    expected_progress: &serde_json::Value,
) {
    let input_dir = cache.join("inputs").join(TEST_ACCOUNT_ID.to_string());
    let progress_path = cache.join("combined-progress.json");
    let execution_path = cache.join("combined-execution.json");

    let output = runner_command(root)
        .args(["-y", "2025", "-d", "3", "--input-dir"])
        .arg(input_dir)
        .env("AOC_TOOLKIT_RUNNER_REPORT_FILE", &progress_path)
        .env("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE", &execution_path)
        .output()
        .unwrap();

    assert_failure(&output, "Solver panicked in part 2");
    assert_stdout_contains(&output, "synthetic-part-one-result");

    let progress: serde_json::Value =
        serde_json::from_slice(&fs::read(progress_path).unwrap()).unwrap();
    assert_eq!(&progress, expected_progress);

    let mut execution: serde_json::Value =
        serde_json::from_slice(&fs::read(execution_path).unwrap()).unwrap();
    assert_eq!(
        execution.as_object_mut().unwrap().remove("kind"),
        Some("execution".into())
    );

    let duration = execution["days"][0]["parts"][0]
        .as_object_mut()
        .unwrap()
        .remove("duration")
        .unwrap();
    assert!(duration["seconds"].as_u64().is_some());
    assert!(duration["nanoseconds"].as_u64().unwrap() < 1_000_000_000);

    assert_eq!(execution, progress);
}

fn verify_saved_partial_progress(root: &Path) {
    use aoc_toolkit::application::progress::LocalProgress;
    use aoc_toolkit::application::run::PartStatus;

    let path = root.join(".aoc-toolkit/progress/rust.json");
    let bytes = fs::read(path).unwrap();
    let progress = LocalProgress::from_json(&bytes).unwrap();

    assert_eq!(
        progress.part_status(2025, 3, 1),
        Some(PartStatus::Succeeded),
    );
    assert_eq!(progress.part_status(2025, 3, 2), Some(PartStatus::Panicked),);

    let contents = String::from_utf8(bytes).unwrap();
    assert!(!contents.contains("synthetic-part-one-result"));
    assert!(!contents.contains("synthetic second-part failure"));
}

fn local_runner_command(root: &Path) -> Command {
    let mut command = Command::new("cargo");

    command
        .current_dir(root)
        .env(
            "CARGO_TARGET_DIR",
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-workflow-nested-target"),
        )
        .env("CARGO_NET_OFFLINE", "true")
        .env_remove("SESSION_ID")
        .args(["run", "--quiet", "--release", "--"]);

    command
}

fn runner_command(root: &Path) -> Command {
    let mut command = local_runner_command(root);
    command.arg("run");
    command
}

fn verify_runner_registry(root: &Path, expected: &[(usize, usize)]) {
    let output = local_runner_command(root).arg("registry").output().unwrap();

    assert_success(&output);

    let registered: Vec<(usize, usize)> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(registered.as_slice(), expected);
}

fn verify_local_runner_failures(root: &Path) {
    let output = runner_command(root)
        .args(["-y", "2025", "-d", "1"])
        .output()
        .unwrap();

    assert_failure(&output, "--input-dir");

    let empty_inputs = tempdir().unwrap();

    let output = runner_command(root)
        .args(["-y", "2025", "-d", "1", "--input-dir"])
        .arg(empty_inputs.path())
        .output()
        .unwrap();

    assert_failure(&output, "Failed to load puzzle input");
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
    verify_runner_registry(&root, &[]);

    for (year, day, input) in [
        (2024, 1, "synthetic-2024-01"),
        (2025, 1, "synthetic-2025-01"),
        (2025, 2, "synthetic-2025-02"),
    ] {
        assert_success(&aoc(
            &root,
            &cache,
            &[
                "new",
                "--year",
                &year.to_string(),
                "--day",
                &day.to_string(),
            ],
        ));

        let path = root
            .join("src")
            .join(year.to_string())
            .join(format!("day{day}.rs"));

        fs::write(path, TEST_SOLVER).unwrap();

        cache_input(&cache, year, day, input);
    }

    // Explicit puzzle selection.
    let output = aoc(&root, &cache, &["run", "-y", "2024", "-d", "1"]);

    assert_success(&output);
    assert_stdout_contains(&output, "synthetic-2024-01");
    assert_stdout_contains(&output, "test-part-two");

    // Latest registered puzzle.
    let output = aoc(&root, &cache, &["run"]);

    assert_success(&output);
    assert_stdout_contains(&output, "synthetic-2025-02");
    assert_stdout_excludes(&output, "synthetic-2025-01");

    // Individual part.
    let output = aoc(&root, &cache, &["run", "-y", "2025", "-d", "1", "-p", "2"]);

    assert_success(&output);
    assert_stdout_contains(&output, "test-part-two");
    assert_stdout_excludes(&output, "synthetic-2025-01");

    // All registered puzzles in one edition.
    let output = aoc(&root, &cache, &["run", "-y", "2025", "--all"]);

    assert_success(&output);
    assert_stdout_contains(&output, "synthetic-2025-01");
    assert_stdout_contains(&output, "synthetic-2025-02");
    assert_stdout_excludes(&output, "synthetic-2024-01");

    // Broad execution only uses the prepared inputs.
    let incomplete_cache = directory.path().join("incomplete-cache");
    prepare_cache(&incomplete_cache);
    cache_input(&incomplete_cache, 2025, 1, "synthetic-2025-01");
    for command in ["run", "bench"] {
        let output = aoc(
            &root,
            &incomplete_cache,
            &[command, "--year", "2025", "--all"],
        );
        assert_failure(&output, "Missing cached input for 2025 / Day 02");
    }
    assert!(!incomplete_cache.join("download.lock").exists());

    // All registered editions.
    let output = aoc(&root, &cache, &["run", "--all"]);

    assert_success(&output);

    for input in [
        "synthetic-2024-01",
        "synthetic-2025-01",
        "synthetic-2025-02",
    ] {
        assert_stdout_contains(&output, input);
    }

    // Project discovery from a nested directory.
    let output = aoc(
        &root.join("src/2025"),
        &cache,
        &["run", "-y", "2025", "-d", "2"],
    );

    assert_success(&output);
    assert_stdout_contains(&output, "synthetic-2025-02");

    assert!(
        !root.join("inputs").exists(),
        "Puzzle inputs must remain outside the project",
    );

    assert!(
        !cache.join("download.lock").exists(),
        "Cached execution must not acquire a download lock",
    );

    let output = runner_command(&root)
        .args(["--plan", "--all"])
        .output()
        .unwrap();

    assert_success(&output);

    let plan: Vec<(usize, usize)> = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(plan, vec![(2024, 1), (2025, 1), (2025, 2)],);

    verify_runner_failure_paths(&root, &cache);
    verify_local_runner_failures(&root);
    verify_progress_save_warning(&root, &cache);
    verify_runner_registry(&root, &[(2024, 1), (2025, 1), (2025, 2), (2025, 3)]);
}

#[test]
fn existing_project_gets_answers_after_upgrading_the_runner() {
    const INPUT: &str = "synthetic-upgrade-answer";

    // The native CI matrix supplies the last real v1 runner checkout.
    let Some(legacy) = std::env::var_os("AOC_TOOLKIT_LEGACY_RUNNER_PATH") else {
        return;
    };
    let legacy = Path::new(&legacy);
    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = root.join("cache");

    prepare_cache(&cache);
    cache_input(&cache, 2025, 1, INPUT);
    assert_success(&aoc(
        root,
        &cache,
        &["init", "--name", "runner-upgrade-fixture"],
    ));
    set_toolkit_path(root, legacy);
    fs::copy(legacy.join("Cargo.lock"), root.join("Cargo.lock")).unwrap();
    assert_success(&aoc(root, &cache, &["new", "--year", "2025", "--day", "1"]));
    let solver = root.join("src/2025/day1.rs");
    let marked_solver = TEST_SOLVER.replace(
        "self.input = data;",
        r#"std::fs::write("solver-executed", b"yes").unwrap();
        self.input = data;"#,
    );
    fs::write(&solver, &marked_solver).unwrap();
    let marker = root.join("solver-executed");
    let output = aoc(
        root,
        &cache,
        &[
            "bench",
            "--year",
            "2025",
            "--day",
            "1",
            "--part",
            "1",
            "--iterations",
            "3",
            "--warmup",
            "1",
        ],
    );
    assert_failure(&output, "Upgrade this project's runner");
    assert_stdout_excludes(&output, INPUT);
    assert!(!marker.exists(), "Benchmark fell back to solver execution");

    assert_success(&aoc(
        root,
        &cache,
        &["run", "--year", "2025", "--day", "1", "--part", "1"],
    ));
    assert_eq!(fs::read(&marker).unwrap(), b"yes");
    fs::write(&solver, TEST_SOLVER).unwrap();
    let progress = root.join(".aoc-toolkit/progress/rust.json");
    let saved_progress = fs::read(&progress).unwrap();
    let project_config = fs::read(root.join("aoc.toml")).unwrap();

    let old_report = read_answer_report(root, &cache, "legacy.json");
    assert_eq!(old_report["schema_version"], 1);
    let old_part = &old_report["days"][0]["parts"][0];
    assert!(old_part["duration"]["seconds"].is_u64());
    assert!(old_part.get("answer").is_none());

    // Change the dependency source in the existing project and let Cargo
    // reconcile its existing lockfile the same way it does on upgrade.
    set_toolkit_path(root, Path::new(env!("CARGO_MANIFEST_DIR")));
    let new_report = read_answer_report(root, &cache, "upgraded.json");
    assert_eq!(new_report["schema_version"], 2);
    assert_eq!(new_report["days"][0]["parts"][0]["answer"], INPUT);
    assert_eq!(fs::read_to_string(&solver).unwrap(), TEST_SOLVER);
    assert_eq!(fs::read(root.join("aoc.toml")).unwrap(), project_config);
    assert_eq!(fs::read(progress).unwrap(), saved_progress);
    assert!(!String::from_utf8_lossy(&saved_progress).contains(INPUT));
    assert!(!cache.join("download.lock").exists());
}

fn read_answer_report(root: &Path, cache: &Path, filename: &str) -> serde_json::Value {
    let output_file = cache.join(filename);
    let output = runner_command(root)
        .args(["--year", "2025", "--day", "1", "--part", "1", "--input-dir"])
        .arg(cache.join("inputs").join(TEST_ACCOUNT_ID.to_string()))
        .env("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE", &output_file)
        .env("AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS", "1")
        .output()
        .unwrap();
    assert_success(&output);
    serde_json::from_slice(&fs::read(output_file).unwrap()).unwrap()
}

#[test]
fn fetches_cached_input_without_project() {
    let directory = tempdir().unwrap();

    let root = directory.path().join("empty");
    let cache = directory.path().join("global-cache");

    fs::create_dir_all(&root).unwrap();

    prepare_cache(&cache);

    cache_input(&cache, 2025, 1, "test-input");

    let output = aoc(&root, &cache, &["fetch", "-y", "2025", "-d", "1"]);

    assert_success(&output);

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.contains("Cached"));
    assert!(stdout.contains("2025 / Day 01"));

    assert!(!root.join("aoc.toml").exists());
    assert!(!root.join("Cargo.toml").exists());
    assert!(!root.join("inputs").exists());
}

#[test]
fn forced_fetch_does_not_fall_back_to_cached_input_on_download_failure() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = root.join("cache");
    prepare_cache(&cache);
    cache_input(&cache, 2025, 1, "existing-input");

    let output = aoc(root, &cache, &["fetch", "-y", "2025", "-d", "1", "--force"]);

    assert!(!output.status.success());
    assert!(cache.join("download.lock").exists());
    assert_eq!(
        fs::read_to_string(cache.join("inputs/123/2025/1.txt")).unwrap(),
        "existing-input",
    );
    assert_success(&aoc(root, &cache, &["fetch", "-y", "2025", "-d", "1"]));
}

#[test]
fn fetches_complete_cached_edition() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("empty");
    let cache = directory.path().join("global-cache");

    fs::create_dir_all(&root).unwrap();

    prepare_cache(&cache);

    for day in 1..=12 {
        cache_input(&cache, 2025, day, &format!("synthetic-input-{day}"));
    }

    let output = aoc(&root, &cache, &["fetch", "--year", "2025", "--all"]);

    assert_success(&output);

    for day in 1..=12 {
        assert_stdout_contains(&output, &format!("2025 / Day {day:02} — Cached"));
    }

    assert_stdout_contains(&output, "Cached        : 12");

    assert_stdout_contains(&output, "Downloaded    : 0");

    assert_stdout_contains(&output, "Failed        : 0");

    assert_stdout_contains(&output, "Not attempted : 0");

    assert!(!cache.join("download.lock").exists());
    assert!(!root.join("inputs").exists());
    assert!(!root.join("aoc.toml").exists());
}

#[test]
fn rejects_invalid_command_options() {
    let directory = tempdir().unwrap();

    let root = directory.path().join("empty");
    let cache = directory.path().join("global-cache");

    fs::create_dir_all(&root).unwrap();

    for args in [
        &["fetch", "--year", "2014"][..],
        &["fetch", "--year", "2025", "--day", "13"],
        &["fetch", "--all", "--day", "1"],
        &["run", "--part", "3"],
        &["run", "--all", "--day", "1"],
        &["run", "--year", "2025", "--part", "1"],
    ] {
        let output = aoc(&root, &cache, args);

        assert!(
            !output.status.success(),
            "Invalid arguments accepted: {args:?}",
        );
    }

    assert!(
        !cache.exists(),
        "Invalid options must not initialize the cache",
    );
}

#[test]
fn environment_session_overrides_dotenv() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("global-cache");

    fs::create_dir_all(&root).unwrap();

    prepare_cache(&cache);
    cache_input(&cache, 2025, 1, "synthetic-input");

    fs::write(root.join(".env"), "SESSION_ID=\"invalid;session\"\n").unwrap();

    let output = aoc(&root, &cache, &["fetch", "-y", "2025", "-d", "1"]);

    assert_success(&output);
    assert_stdout_contains(&output, "Cached");

    assert!(!cache.join("download.lock").exists());
}

#[test]
fn resolves_session_from_dotenv() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("global-cache");

    fs::create_dir_all(&root).unwrap();

    prepare_cache(&cache);
    cache_input(&cache, 2025, 1, "synthetic-input");

    fs::write(root.join(".env"), format!("SESSION_ID={TEST_SESSION}\n")).unwrap();

    let output = aoc_command(&root, &cache)
        .env_remove("SESSION_ID")
        .args(["fetch", "-y", "2025", "-d", "1"])
        .output()
        .unwrap();

    assert_success(&output);
    assert_stdout_contains(&output, "Cached");

    assert!(!cache.join("download.lock").exists());
}

#[test]
fn rejects_invalid_session_override() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("global-cache");

    fs::create_dir_all(&root).unwrap();

    prepare_cache(&cache);
    cache_input(&cache, 2025, 1, "synthetic-input");

    fs::write(root.join(".env"), format!("SESSION_ID={TEST_SESSION}\n")).unwrap();

    let invalid_session = "invalid;session";

    let output = aoc_command(&root, &cache)
        .env("SESSION_ID", invalid_session)
        .args(["fetch", "-y", "2025", "-d", "1"])
        .output()
        .unwrap();

    assert_failure(&output, "Invalid Advent of Code session token");

    assert_stdout_excludes(&output, invalid_session);

    assert!(!String::from_utf8_lossy(&output.stderr).contains(invalid_session),);

    assert!(!cache.join("download.lock").exists());
}

#[test]
fn reads_cached_progress_without_an_http_request() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = root.join("cache");
    prepare_cache(&cache);

    let account_dir = cache.join("stars").join(TEST_ACCOUNT_ID.to_string());
    fs::create_dir_all(&account_dir).unwrap();
    fs::write(
        account_dir.join("2025.json"),
        br#"{
            "schema_version": 1,
            "year": 2025,
            "synced_at_unix_seconds": 1000,
            "stars_by_day": [2, 0, 1]
        }"#,
    )
    .unwrap();

    let output = aoc(root, &cache, &["progress", "--year", "2025"]);

    assert_success(&output);
    assert_stdout_contains(
        &output,
        "2025: Cached star snapshot (last synced at Unix timestamp 1000)",
    );
    assert_stdout_contains(&output, "Verified stars: 3/24 · Completed days: 1/12");
    assert_stdout_contains(
        &output,
        "01 | Unlocked | Unknown | No run | No run | Earned | Earned",
    );
    assert_stdout_contains(
        &output,
        "02 | Unlocked | Unknown | No run | No run | Missing | Missing",
    );
    assert_stdout_contains(
        &output,
        "04 | Unlocked | Unknown | No run | No run | Unknown | Unknown",
    );
    assert_stdout_excludes(&output, "13 |");
    assert!(!cache.join("download.lock").exists());
    assert!(!account_dir.join("2025.attempt").exists());
}

#[test]
fn selects_current_or_all_progress_editions_without_http() {
    use aoc_toolkit::application::progress::current_edition_year;

    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = root.join("cache");
    prepare_cache(&cache);

    let year = current_edition_year();
    let current = aoc(root, &cache, &["progress"]);
    assert_success(&current);
    assert_stdout_contains(
        &current,
        &format!("{year}: No verified star snapshot available"),
    );

    let all = aoc(root, &cache, &["progress", "--all"]);
    assert_success(&all);

    let stdout = String::from_utf8_lossy(&all.stdout);
    assert!(
        stdout.starts_with(&format!("{year}: No verified star snapshot available")),
        "{stdout}",
    );
    assert_stdout_contains(&all, "2015: No verified star snapshot available");

    for args in [
        &["progress", "--all", "--year", "2025"][..],
        &["progress", "--all", "--sync"][..],
    ] {
        let rejected = aoc(root, &cache, args);
        assert_failure(&rejected, "cannot be used with");
    }

    assert!(!cache.join("download.lock").exists());
}

#[test]
fn previews_readme_progress_without_writing_the_readme() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = root.join("cache");
    prepare_cache(&cache);

    let readme_path = root.join("README.md");
    let original = b"# My Advent of Code project\n\nHandwritten content.\n";
    fs::write(&readme_path, original).unwrap();

    let output = aoc(
        root,
        &cache,
        &["progress", "--year", "2025", "--readme", "--dry-run"],
    );

    assert_success(&output);
    let markdown = String::from_utf8_lossy(&output.stdout);
    assert!(markdown.starts_with("### Advent of Code progress\n"));
    assert_stdout_contains(&output, "No puzzle activity yet.");
    assert_stdout_excludes(&output, "No verified star snapshot available");
    assert_eq!(fs::read(readme_path).unwrap().as_slice(), original);
    assert!(!cache.join("download.lock").exists());
}

#[test]
fn writes_readme_progress_only_when_enabled() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = root.join("cache");
    prepare_cache(&cache);

    assert_success(&aoc(root, &cache, &["init", "--name", "readme-test"]));
    use_local_toolkit(root);

    let readme_path = root.join("README.md");
    let original = concat!(
        "# My project\n\n",
        "<!-- aoc-toolkit:progress:start -->\n",
        "Old progress\n",
        "<!-- aoc-toolkit:progress:end -->\n\n",
        "Manual notes.\n",
    );
    fs::write(&readme_path, original).unwrap();

    let args = ["progress", "--year", "2025", "--readme"];
    let rejected = aoc(root, &cache, &args);
    assert_failure(&rejected, "README progress updates are disabled");
    assert_eq!(fs::read_to_string(&readme_path).unwrap(), original);

    let config_path = root.join("aoc.toml");
    let config = fs::read_to_string(&config_path).unwrap();
    fs::write(
        config_path,
        format!("{config}\n[progress.readme]\nenabled = true\n"),
    )
    .unwrap();

    let first = aoc(root, &cache, &args);
    assert_success(&first);
    assert_stdout_contains(&first, "Updated README progress section");

    let updated = fs::read_to_string(&readme_path).unwrap();
    assert!(updated.starts_with("# My project\n\n<!-- aoc-toolkit:progress:start -->\n"));
    assert!(updated.contains("No puzzle activity yet."));
    assert!(updated.ends_with("<!-- aoc-toolkit:progress:end -->\n\nManual notes.\n"));

    let second = aoc(root, &cache, &args);
    assert_success(&second);
    assert_stdout_contains(&second, "README progress section is already up to date");
    assert_eq!(fs::read_to_string(&readme_path).unwrap(), updated);
    assert!(!cache.join("download.lock").exists());

    verify_automatic_readme_update(root, &cache, &readme_path, &updated);
}

fn verify_automatic_readme_update(root: &Path, cache: &Path, readme: &Path, previous: &str) {
    assert_success(&aoc(root, cache, &["new", "--year", "2025", "--day", "1"]));
    fs::write(root.join("src/2025/day1.rs"), TEST_SOLVER).unwrap();
    cache_input(cache, 2025, 1, "synthetic-readme-input");

    let args = ["run", "--year", "2025", "--day", "1"];
    assert_success(&aoc(root, cache, &args));
    assert_eq!(fs::read_to_string(readme).unwrap(), previous);

    let account_dir = cache.join("stars").join(TEST_ACCOUNT_ID.to_string());
    fs::create_dir_all(&account_dir).unwrap();
    fs::write(
        account_dir.join("2025.json"),
        br#"{
            "schema_version": 1,
            "year": 2025,
            "synced_at_unix_seconds": 1000,
            "stars_by_day": [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        }"#,
    )
    .unwrap();

    let config_path = root.join("aoc.toml");
    let config = fs::read_to_string(&config_path).unwrap();
    fs::write(config_path, format!("{config}\nupdate_on_run = true\n")).unwrap();

    assert_success(&aoc(root, cache, &args));

    let updated = fs::read_to_string(readme).unwrap();
    assert!(updated.contains("⭐ 2/24 | 8%"));
    assert!(!updated.contains("https://adventofcode.com/2024"));
    assert!(updated.ends_with("<!-- aoc-toolkit:progress:end -->\n\nManual notes.\n"));
    assert!(!cache.join("download.lock").exists());
    assert!(!account_dir.join("2025.attempt").exists());
}

#[test]
fn sync_refreshes_all_readme_editions_from_cache_and_respects_opt_out() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = root.join("cache");
    prepare_cache(&cache);
    assert_success(&aoc(root, &cache, &["init", "--name", "sync-readme-test"]));
    use_local_toolkit(root);

    let config_path = root.join("aoc.toml");
    let config = fs::read_to_string(&config_path).unwrap();
    fs::write(
        &config_path,
        format!("{config}\n[progress.readme]\nenabled = true\n"),
    )
    .unwrap();

    let readme_path = root.join("README.md");
    let original = "# Existing project\n\nManual notes.\n";
    fs::write(&readme_path, original).unwrap();
    let account_dir = cache.join("stars").join(TEST_ACCOUNT_ID.to_string());
    fs::create_dir_all(&account_dir).unwrap();
    fs::write(
        account_dir.join("2025.json"),
        br#"{
            "schema_version": 1,
            "year": 2025,
            "synced_at_unix_seconds": 1000,
            "stars_by_day": [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        }"#,
    )
    .unwrap();
    fs::write(
        account_dir.join("2023.json"),
        br#"{
            "schema_version": 1,
            "year": 2023,
            "synced_at_unix_seconds": 1000,
            "stars_by_day": [1]
        }"#,
    )
    .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::write(account_dir.join("2025.attempt"), now.to_string()).unwrap();

    let args = ["progress", "--year", "2025", "--sync"];
    assert_success(&aoc(root, &cache, &args));
    let updated = fs::read_to_string(&readme_path).unwrap();
    assert!(updated.starts_with(original));
    assert!(updated.contains("⭐ 2/24 | 8%"));
    assert!(updated.contains("[⭐☆](https://adventofcode.com/2023/day/1)"));
    assert!(updated.contains("| Year | Stars | Completion |"));
    assert!(updated.contains("| Year | 01 |"));
    assert!(!updated.contains("https://adventofcode.com/2024"));
    assert!(!updated.contains("https://adventofcode.com/2025/day/2)"));
    assert!(!cache.join("download.lock").exists());

    let output = aoc(root, &cache, &args);
    assert_success(&output);
    assert_stdout_contains(&output, "README progress section is already up to date");
    assert_eq!(fs::read_to_string(&readme_path).unwrap(), updated);

    fs::write(&readme_path, original).unwrap();
    fs::write(
        &config_path,
        format!("{config}\n[progress.readme]\nenabled = true\nupdate_on_sync = false\n"),
    )
    .unwrap();
    assert_success(&aoc(root, &cache, &args));
    assert_eq!(fs::read_to_string(&readme_path).unwrap(), original);

    let output = aoc(
        root,
        &cache,
        &["progress", "--year", "2025", "--sync", "--readme"],
    );
    assert_success(&output);
    assert_eq!(fs::read_to_string(&readme_path).unwrap(), updated);
    assert!(!cache.join("download.lock").exists());
}

#[cfg(unix)]
#[test]
fn unreadable_submission_history_preserves_progress_and_readme() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = root.join("cache");
    let home = root.join("home");
    let data = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        home.join(".local/share")
    };
    fs::create_dir(&home).unwrap();
    let command = |args: &[&str]| {
        aoc_command(root, &cache)
            .env("HOME", &home)
            .env("XDG_DATA_HOME", &data)
            .args(args)
            .output()
            .unwrap()
    };
    let config = r#"
schema_version = 1
[project]
language = "rust"
solutions = "src"
[runner]
manifest = "Cargo.toml"
profile = "release"
[progress.readme]
enabled = true
"#;
    fs::write(root.join("aoc.toml"), config).unwrap();
    let readme = root.join("README.md");
    let original = "# Synthetic project\n";
    fs::write(&readme, original).unwrap();
    prepare_cache(&cache);
    let calendar = cache.join(format!("stars/{TEST_ACCOUNT_ID}/2025.json"));
    fs::create_dir_all(calendar.parent().unwrap()).unwrap();
    fs::write(
        &calendar,
        r#"{"schema_version":1,"year":2025,"synced_at_unix_seconds":100,"stars_by_day":[1]}"#,
    )
    .unwrap();

    let args = ["progress", "--year", "2025"];
    let never_submitted = command(&args);
    assert_success(&never_submitted);
    assert_eq!(never_submitted.stderr, [0u8; 0]);
    assert_stdout_contains(&never_submitted, "Earned | Missing");

    let submissions = data.join("kyrboforge/aoc-toolkit/submissions");
    fs::create_dir_all(&submissions).unwrap();
    fs::write(
        submissions.join(format!("{TEST_ACCOUNT_ID}.json")),
        "invalid synthetic state",
    )
    .unwrap();

    let report = command(&args);
    assert_success(&report);
    assert_stdout_contains(&report, "Earned | Unknown");
    assert_stdout_excludes(&report, "Missing");
    let warning = String::from_utf8_lossy(&report.stderr);
    assert_eq!(
        warning.trim(),
        "Warning: Local submission confirmations could not be read. Run `aoc submit history --year 2025` for details."
    );

    for flags in [&["--readme"][..], &["--readme", "--dry-run"][..]] {
        let export = command(&[args.as_slice(), flags].concat());
        assert_failure(&export, "Cannot export README progress");
        assert_eq!(export.stdout, [0u8; 0]);
        assert_eq!(fs::read_to_string(&readme).unwrap(), original);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::write(calendar.with_extension("attempt"), now.to_string()).unwrap();
    let sync = command(&[args.as_slice(), &["--sync"]].concat());
    assert_success(&sync);
    assert!(String::from_utf8_lossy(&sync.stderr).contains("Could not update README"));
    assert_eq!(fs::read_to_string(&readme).unwrap(), original);
    assert!(!cache.join("download.lock").exists());

    fs::remove_file(calendar).unwrap();
    let report = command(&args);
    assert_success(&report);
    assert_eq!(String::from_utf8_lossy(&report.stderr), warning);
}

#[test]
fn bulk_fetch_lists_missing_inputs_and_refuses_a_non_terminal() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = root.join("cache");
    prepare_cache(&cache);
    cache_input(&cache, 2025, 2, "cached-input");

    let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
    let output = aoc_command(root, &cache)
        .env("HTTPS_PROXY", &proxy_url)
        .env("https_proxy", &proxy_url)
        .args(["fetch", "--year", "2025", "--all"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert_stdout_contains(&output, "Missing inputs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("2025 / Day 01"));
    assert!(stdout.contains("2025 / Day 03"));
    assert!(!stdout.contains("2025 / Day 02"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("interactive terminal"), "{stderr}");
    assert_eq!(
        proxy.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert!(!cache.join("download.lock").exists());

    let unverified_cache = root.join("unverified-cache");
    let output = aoc_command(root, &unverified_cache)
        .env("HTTPS_PROXY", &proxy_url)
        .env("https_proxy", &proxy_url)
        .args(["fetch", "--year", "2025", "--all"])
        .output()
        .unwrap();
    assert_failure(&output, "aoc auth status --verify");
    assert_eq!(
        proxy.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert!(!unverified_cache.join("download.lock").exists());
}

fn bulk_fetch_without_requests(cache: &Path, cached_days: &[usize]) -> Output {
    let directory = tempdir().unwrap();
    prepare_cache(cache);
    for &day in cached_days {
        cache_input(cache, 2025, day, "cached-input");
    }
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
    let output = aoc_command(directory.path(), cache)
        .env("HTTPS_PROXY", &proxy_url)
        .env("https_proxy", &proxy_url)
        .args(["fetch", "--year", "2025", "--all"])
        .output()
        .unwrap();
    assert_eq!(
        proxy.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    output
}

#[test]
fn bulk_fetch_cold_cache_lists_every_missing_day_and_fails_without_requests() {
    let directory = tempdir().unwrap();
    let output = bulk_fetch_without_requests(&directory.path().join("cache"), &[]);

    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    for day in 1..=12 {
        assert!(stdout.contains(&format!("2025 / Day {day:02}")), "{stdout}");
    }
    assert_failure(&output, "interactive terminal");
}

#[test]
fn bulk_fetch_partial_cache_lists_only_missing_days_and_fails_without_requests() {
    let directory = tempdir().unwrap();
    let output = bulk_fetch_without_requests(&directory.path().join("cache"), &[1, 2]);

    assert!(!output.status.success());
    assert_stdout_contains(&output, "Missing inputs");
    assert_stdout_contains(&output, "2025 / Day 03");
    assert_stdout_excludes(&output, "2025 / Day 01");
    assert_stdout_excludes(&output, "2025 / Day 02");
    assert_failure(&output, "interactive terminal");
}

#[test]
fn bulk_fetch_with_everything_cached_needs_no_confirmation_or_requests() {
    let directory = tempdir().unwrap();
    let all: Vec<usize> = (1..=12).collect();
    let output = bulk_fetch_without_requests(&directory.path().join("cache"), &all);

    assert_success(&output);
    assert_stdout_contains(&output, "Cached        : 12");
    assert_stdout_contains(&output, "Not attempted : 0");
    assert_stdout_excludes(&output, "Missing inputs");
}
