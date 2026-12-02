use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, OnceLock};

use aoc_toolkit::benchmark::{MAX_ITERATIONS, MAX_WARMUP};
use serde_json::json;
use tempfile::tempdir;

use super::{
    TEST_SOLVER, aoc, aoc_command, assert_failure, assert_stdout_contains, assert_success,
    cache_input, prepare_cache, use_local_toolkit,
};

const INPUT: &str = "synthetic-benchmark-answer";
const EDITIONS: [(u16, u8); 3] = [(2024, 1), (2024, 2), (2025, 1)];
const SYNTHETIC_SECRET_ANSWER: &str = "synthetic-secret-answer-value";
const SYNTHETIC_SECRET_PANIC: &str = "synthetic-secret-panic-payload";

const FAKE_RUNNER_MAIN: &str = r#"
use std::env;
use std::fs;
use std::process::{Command, ExitCode};

#[cfg(unix)]
fn hold_with_sleep_child(pid_file: &str) -> ExitCode {
    let mut child = Command::new("sleep").arg("60").spawn().unwrap();
    let payload = format!("{}\n{}\n", std::process::id(), child.id());
    let tmp = format!("{pid_file}.tmp");
    fs::write(&tmp, payload).unwrap();
    fs::rename(&tmp, pid_file).unwrap();
    let _ = child.wait();
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    assert!(
        env::var_os("SESSION_ID").is_none(),
        "SESSION_ID must not be forwarded to the runner"
    );

    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("run") && args.iter().any(|arg| arg == "--plan") {
        #[cfg(unix)]
        if let Ok(pid_file) = env::var("FAKE_RUNNER_PLAN_PID_FILE") {
            return hold_with_sleep_child(&pid_file);
        }
        let plan = env::var("FAKE_RUNNER_PLAN").unwrap_or_else(|_| "[[2025,7]]".to_owned());
        println!("{plan}");
        return ExitCode::SUCCESS;
    }

    // Touch the prepared input directory without echoing secrets.
    if let Some(pos) = args.iter().position(|arg| arg == "--input-dir")
        && let Some(input_dir) = args.get(pos + 1)
    {
        let _ = fs::read_dir(input_dir);
    }

    let report_path = env::var("AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE").unwrap();

    #[cfg(unix)]
    if let Ok(pid_file) = env::var("FAKE_RUNNER_BENCH_PID_FILE") {
        fs::write(&report_path, b"synthetic partial report").unwrap();
        return hold_with_sleep_child(&pid_file);
    }

    let _unused_secret = "synthetic-secret-panic-payload";
    if let Ok(report) = env::var("FAKE_RUNNER_REPORT") {
        fs::write(&report_path, report).unwrap();
    }
    let code: u8 = env::var("FAKE_RUNNER_EXIT_CODE")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    ExitCode::from(code)
}
"#;

fn write_if_changed(path: &Path, contents: &str) {
    if fs::read_to_string(path).ok().as_deref() != Some(contents) {
        fs::write(path, contents).unwrap();
    }
}

fn fake_runner_manifest() -> &'static PathBuf {
    static MANIFEST: OnceLock<PathBuf> = OnceLock::new();
    MANIFEST.get_or_init(|| {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-workflow-fake-runner");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        let manifest = root.join("Cargo.toml");
        write_if_changed(
            &manifest,
            "[package]\nname = \"cli-workflow-fake-runner\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_if_changed(&src.join("main.rs"), FAKE_RUNNER_MAIN);

        let target = fake_runner_target_dir();
        let status = Command::new("cargo")
            .current_dir(&root)
            .args([
                "build",
                "--quiet",
                "--profile",
                "dev",
                "--manifest-path",
                manifest.to_str().unwrap(),
            ])
            .env("CARGO_TARGET_DIR", &target)
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TERM_COLOR", "never")
            .status()
            .unwrap();
        assert!(status.success(), "failed to prebuild fake runner");
        manifest
    })
}

fn fake_runner_target_dir() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-workflow-fake-runner-target")
}

pub(super) fn setup_fake_runner_project(
    days: &[(usize, usize)],
) -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let manifest = fake_runner_manifest();
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("cache");
    let temporary_files = directory.path().join("tmp");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&temporary_files).unwrap();
    prepare_cache(&cache);
    for &(year, day) in days {
        cache_input(&cache, year, day, SYNTHETIC_SECRET_ANSWER);
    }

    fs::write(
        root.join("aoc.toml"),
        format!(
            "schema_version = 1\n\n[project]\nlanguage = \"rust\"\nsolutions = \"src\"\n\n[runner]\nmanifest = {:?}\nprofile = \"dev\"\n",
            manifest.to_str().unwrap()
        ),
    )
    .unwrap();

    (directory, root, cache, temporary_files)
}

pub(super) fn fake_bench_command(root: &Path, cache: &Path, tmp: &Path) -> Command {
    let mut command = aoc_command(root, cache);
    command
        .env("CARGO_TARGET_DIR", fake_runner_target_dir())
        .env("TMPDIR", tmp)
        .env("TMP", tmp)
        .env("TEMP", tmp);
    command
}

static FAKE_RUN_LOCK: Mutex<()> = Mutex::new(());

pub(super) fn run_fake_bench(command: &mut Command) -> Output {
    let _guard = FAKE_RUN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    command.output().unwrap()
}

pub(super) fn assert_no_secrets_in_output(output: &Output, secrets: &[&str]) {
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        for secret in secrets {
            assert!(
                !text.contains(secret),
                "Benchmark output leaked `{secret}`:\n{text}"
            );
        }
    }
}

fn prepare_solver_benchmark_fixture(root: &Path, cache: &Path) {
    assert_success(&aoc(root, cache, &["init", "--name", "benchmark-fixture"]));
    use_local_toolkit(root);

    let panic_solver = TEST_SOLVER.replace("self.input.clone()", r#"panic!("synthetic panic")"#);
    let changing_solver = TEST_SOLVER.replace(
        "self.input.clone()",
        r#"use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        format!("synthetic-changing-answer-{}", SEQUENCE.fetch_add(1, Ordering::Relaxed))"#,
    );
    for ((year, day), solver) in
        EDITIONS
            .into_iter()
            .zip([panic_solver.as_str(), changing_solver.as_str(), TEST_SOLVER])
    {
        assert_success(&aoc(
            root,
            cache,
            &[
                "new",
                "--year",
                &year.to_string(),
                "--day",
                &day.to_string(),
            ],
        ));
        fs::write(root.join(format!("src/{year}/day{day}.rs")), solver).unwrap();
        cache_input(cache, year.into(), day.into(), INPUT);
    }

    assert_success(&aoc(
        root,
        cache,
        &["run", "--year", "2025", "--day", "1", "--part", "1"],
    ));
}

#[test]
fn benchmarks_selected_parts_and_continues_after_solver_failures() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("cache");
    let temporary_files = directory.path().join("tmp");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&temporary_files).unwrap();
    prepare_cache(&cache);
    prepare_solver_benchmark_fixture(&root, &cache);
    let progress = root.join(".aoc-toolkit/progress/rust.json");
    let readme = root.join("README.md");
    let readme_before = b"# Benchmark fixture\n<!-- aoc-toolkit:progress:start -->\nManual entry.\n<!-- aoc-toolkit:progress:end -->\n";
    fs::write(&readme, readme_before).unwrap();
    let progress_before = fs::read(&progress).unwrap();
    let project_paths = directory_entries(&root);
    let cache_paths = directory_entries(&cache);

    let bench = |args: &[&str]| {
        aoc_command(&root, &cache)
            .env("TMPDIR", &temporary_files)
            .env("TMP", &temporary_files)
            .env("TEMP", &temporary_files)
            .args(["bench", "--iterations", "3"])
            .args(args)
            .output()
            .unwrap()
    };

    let selected = bench(&[
        "--year", "2025", "--day", "1", "--part", "2", "--warmup", "1",
    ]);
    assert_success(&selected);
    assert_stdout_contains(&selected, "3 measured, 1 warmup");
    assert_stdout_contains(
        &selected,
        "Timings exclude compilation, runner startup, and input I/O.",
    );
    assert_benchmark_rows(&selected, &[(2025, 1, 2)], "3");
    assert_stdout_contains(&selected, "Summary: 1 of 1 part completed");
    assert_stdout_contains(
        &selected,
        "No previous comparable benchmark to compare against.",
    );
    assert_stdout_contains(&selected, "History: saved ");

    let year = bench(&["--year", "2025", "--all", "--warmup", "0"]);
    assert_success(&year);
    assert_stdout_contains(&year, "3 measured, 0 warmup");
    assert_benchmark_rows(&year, &[(2025, 1, 1), (2025, 1, 2)], "3");
    assert_stdout_contains(&year, "Summary: 2 of 2 parts completed");
    assert_stdout_contains(&year, "Comparison vs ");
    assert_stdout_contains(&year, "History: saved ");

    let batch = bench(&["--all", "--warmup", "1"]);
    assert_eq!(
        batch.status.code(),
        Some(1),
        "Batch with solver failures should exit 1"
    );
    assert_benchmark_rows(
        &batch,
        &[(2024, 1, 2), (2024, 2, 2), (2025, 1, 1), (2025, 1, 2)],
        "3",
    );
    assert_stdout_contains(&batch, "\nFailures\n");
    assert_stdout_contains(
        &batch,
        "2024 Day 01  part 1  failed: execute panic in warmup iteration 1 (0 measured iterations completed)",
    );
    assert_stdout_contains(
        &batch,
        "2024 Day 02  part 1  failed: verification answer mismatch in measured iteration 1 (0 measured iterations completed)",
    );
    assert_stdout_contains(
        &batch,
        "Summary: 4 of 6 parts completed, 2 failed (2 days affected)",
    );
    assert_stdout_contains(&batch, "Comparison vs ");
    assert_stdout_contains(&batch, "History: saved ");

    for output in [selected, year, batch] {
        assert_no_secrets_in_output(
            &output,
            &[
                INPUT,
                "test-part-two",
                "synthetic-changing-answer",
                "synthetic panic",
            ],
        );
    }
    assert_eq!(fs::read(progress).unwrap(), progress_before);
    assert_eq!(fs::read(readme).unwrap(), readme_before);
    let benchmarks_prefix = root.join(".aoc-toolkit/benchmarks");
    let non_benchmark_entries: Vec<_> = directory_entries(&root)
        .into_iter()
        .filter(|path| !path.starts_with(&benchmarks_prefix))
        .collect();
    assert_eq!(non_benchmark_entries, project_paths);
    let run_files: Vec<_> = fs::read_dir(benchmarks_prefix.join("rust/runs"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(run_files.len(), 3);
    assert_eq!(directory_entries(&cache), cache_paths);
    assert_eq!(directory_entries(&temporary_files), Vec::<PathBuf>::new());
}

#[test]
fn fake_runner_part1_succeeds_part2_fails_shows_part1_stats_and_exits_1() {
    let (_dir, root, cache, tmp) = setup_fake_runner_project(&[(2025, 7)]);
    let report = json!({
        "schema_version": 1,
        "iterations": 3,
        "warmup": 1,
        "days": [{
            "year": 2025,
            "day": 7,
            "outcome": {
                "status": "measured",
                "parts": [
                    {
                        "part": 1,
                        "outcome": {
                            "status": "completed",
                            "parse_ns": [10, 20, 30],
                            "execute_ns": [100, 200, 300]
                        }
                    },
                    {
                        "part": 2,
                        "outcome": {
                            "status": "failed",
                            "failure": {
                                "stage": "execute",
                                "kind": "panic",
                                "phase": "measured",
                                "iteration": 2,
                                "completed_iterations": 1
                            }
                        }
                    }
                ]
            }
        }]
    })
    .to_string();

    let output = run_fake_bench(
        fake_bench_command(&root, &cache, &tmp)
            .env("FAKE_RUNNER_PLAN", "[[2025,7]]")
            .env("FAKE_RUNNER_REPORT", &report)
            .env("FAKE_RUNNER_EXIT_CODE", "1")
            .args([
                "bench",
                "--year",
                "2025",
                "--day",
                "7",
                "--iterations",
                "3",
                "--warmup",
                "1",
            ]),
    );

    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_benchmark_rows(&output, &[(2025, 7, 1)], "3");
    assert_stdout_contains(&output, "\nFailures\n");
    assert_stdout_contains(
        &output,
        "2025 Day 07  part 2  failed: execute panic in measured iteration 2 (1 measured iteration completed)",
    );
    assert_stdout_contains(
        &output,
        "Summary: 1 of 2 parts completed, 1 failed (1 day affected)",
    );
    assert_no_secrets_in_output(&output, &[SYNTHETIC_SECRET_ANSWER, SYNTHETIC_SECRET_PANIC]);
    assert_eq!(directory_entries(&tmp), Vec::<PathBuf>::new());
}

#[test]
fn fake_runner_part1_fails_part2_succeeds_shows_part2_stats_and_exits_1() {
    let (_dir, root, cache, tmp) = setup_fake_runner_project(&[(2025, 7)]);
    let report = json!({
        "schema_version": 1,
        "iterations": 3,
        "warmup": 1,
        "days": [{
            "year": 2025,
            "day": 7,
            "outcome": {
                "status": "measured",
                "parts": [
                    {
                        "part": 1,
                        "outcome": {
                            "status": "failed",
                            "failure": {
                                "stage": "verification",
                                "kind": "answer_mismatch",
                                "phase": "warmup",
                                "iteration": 1,
                                "completed_iterations": 0
                            }
                        }
                    },
                    {
                        "part": 2,
                        "outcome": {
                            "status": "completed",
                            "parse_ns": [15, 25, 35],
                            "execute_ns": [150, 250, 350]
                        }
                    }
                ]
            }
        }]
    })
    .to_string();

    let output = run_fake_bench(
        fake_bench_command(&root, &cache, &tmp)
            .env("FAKE_RUNNER_PLAN", "[[2025,7]]")
            .env("FAKE_RUNNER_REPORT", &report)
            .env("FAKE_RUNNER_EXIT_CODE", "1")
            .args([
                "bench",
                "--year",
                "2025",
                "--day",
                "7",
                "--iterations",
                "3",
                "--warmup",
                "1",
            ]),
    );

    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_benchmark_rows(&output, &[(2025, 7, 2)], "3");
    assert_stdout_contains(
        &output,
        "2025 Day 07  part 1  failed: verification answer mismatch in warmup iteration 1 (0 measured iterations completed)",
    );
    assert_stdout_contains(
        &output,
        "Summary: 1 of 2 parts completed, 1 failed (1 day affected)",
    );
    assert_no_secrets_in_output(&output, &[SYNTHETIC_SECRET_ANSWER, SYNTHETIC_SECRET_PANIC]);
    assert_eq!(directory_entries(&tmp), Vec::<PathBuf>::new());
}

#[test]
fn fake_runner_day_input_failed_and_measured_day_accounts_both_and_exits_1() {
    let (_dir, root, cache, tmp) = setup_fake_runner_project(&[(2025, 7), (2025, 8)]);
    let report = json!({
        "schema_version": 1,
        "iterations": 3,
        "warmup": 1,
        "days": [
            {
                "year": 2025,
                "day": 7,
                "outcome": {
                    "status": "input_failed",
                    "failure": {
                        "stage": "input",
                        "kind": "input_unavailable",
                        "phase": null,
                        "iteration": null,
                        "completed_iterations": 0
                    }
                }
            },
            {
                "year": 2025,
                "day": 8,
                "outcome": {
                    "status": "measured",
                    "parts": [
                        {
                            "part": 1,
                            "outcome": {
                                "status": "completed",
                                "parse_ns": [10, 20, 30],
                                "execute_ns": [100, 200, 300]
                            }
                        },
                        {
                            "part": 2,
                            "outcome": {
                                "status": "completed",
                                "parse_ns": [40, 50, 60],
                                "execute_ns": [400, 500, 600]
                            }
                        }
                    ]
                }
            }
        ]
    })
    .to_string();

    let output = run_fake_bench(
        fake_bench_command(&root, &cache, &tmp)
            .env("FAKE_RUNNER_PLAN", "[[2025,7],[2025,8]]")
            .env("FAKE_RUNNER_REPORT", &report)
            .env("FAKE_RUNNER_EXIT_CODE", "1")
            .args(["bench", "--all", "--iterations", "3", "--warmup", "1"]),
    );

    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_benchmark_rows(&output, &[(2025, 8, 1), (2025, 8, 2)], "3");
    assert_stdout_contains(
        &output,
        "2025 Day 07  parts 1, 2  failed: input unavailable",
    );
    assert_stdout_contains(
        &output,
        "Summary: 2 of 4 parts completed, 2 failed (1 day affected)",
    );
    assert_no_secrets_in_output(&output, &[SYNTHETIC_SECRET_ANSWER, SYNTHETIC_SECRET_PANIC]);
    assert_eq!(directory_entries(&tmp), Vec::<PathBuf>::new());
}

#[test]
fn fake_runner_all_succeed_exits_0_with_summary() {
    let (_dir, root, cache, tmp) = setup_fake_runner_project(&[(2025, 7)]);
    let report = json!({
        "schema_version": 1,
        "iterations": 3,
        "warmup": 1,
        "days": [{
            "year": 2025,
            "day": 7,
            "outcome": {
                "status": "measured",
                "parts": [
                    {
                        "part": 1,
                        "outcome": {
                            "status": "completed",
                            "parse_ns": [10, 20, 30],
                            "execute_ns": [100, 200, 300]
                        }
                    },
                    {
                        "part": 2,
                        "outcome": {
                            "status": "completed",
                            "parse_ns": [40, 50, 60],
                            "execute_ns": [400, 500, 600]
                        }
                    }
                ]
            }
        }]
    })
    .to_string();

    let output = run_fake_bench(
        fake_bench_command(&root, &cache, &tmp)
            .env("FAKE_RUNNER_PLAN", "[[2025,7]]")
            .env("FAKE_RUNNER_REPORT", &report)
            .env("FAKE_RUNNER_EXIT_CODE", "0")
            .args([
                "bench",
                "--year",
                "2025",
                "--day",
                "7",
                "--iterations",
                "3",
                "--warmup",
                "1",
            ]),
    );

    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_benchmark_rows(&output, &[(2025, 7, 1), (2025, 7, 2)], "3");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("Failures"));
    assert_stdout_contains(&output, "Summary: 2 of 2 parts completed");
    assert_no_secrets_in_output(&output, &[SYNTHETIC_SECRET_ANSWER, SYNTHETIC_SECRET_PANIC]);
    assert_eq!(directory_entries(&tmp), Vec::<PathBuf>::new());
}

#[cfg(unix)]
mod unix_cancellation {
    use std::fs;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{FAKE_RUN_LOCK, directory_entries, fake_bench_command, setup_fake_runner_project};

    struct PidGuard(Vec<u32>);

    impl Drop for PidGuard {
        fn drop(&mut self) {
            for pid in &self.0 {
                let _ = Command::new("kill")
                    .args(["-KILL", &pid.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
    }

    fn wait_for_pid_file(path: &Path, timeout: Duration) -> Vec<u32> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Ok(contents) = fs::read_to_string(path) {
                let pids: Vec<u32> = contents
                    .lines()
                    .filter(|line| !line.trim().is_empty())
                    .map(|line| line.trim().parse::<u32>().unwrap())
                    .collect();
                if !pids.is_empty() {
                    return pids;
                }
            }
            thread::sleep(Duration::from_millis(25));
        }
        panic!("Timed out waiting for PID file {}", path.display());
    }

    fn assert_processes_gone(pids: &[u32], timeout: Duration) {
        let deadline = Instant::now() + timeout;
        for &pid in pids {
            loop {
                let status = Command::new("kill")
                    .args(["-0", &pid.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .unwrap();
                if !status.success() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "Process {pid} remained alive after cancellation"
                );
                thread::sleep(Duration::from_millis(25));
            }
        }
    }

    #[test]
    fn cancels_running_benchmark_on_sigint_and_cleans_up_process_tree_and_tmpdir() {
        let _run_guard = FAKE_RUN_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (dir, root, cache, tmp) = setup_fake_runner_project(&[(2025, 7)]);
        let pid_file = dir.path().join("bench.pids");

        let child = fake_bench_command(&root, &cache, &tmp)
            .env("FAKE_RUNNER_PLAN", "[[2025,7]]")
            .env("FAKE_RUNNER_BENCH_PID_FILE", &pid_file)
            .args([
                "bench",
                "--year",
                "2025",
                "--day",
                "7",
                "--iterations",
                "3",
                "--warmup",
                "1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        let aoc_pid = child.id();
        let pids = wait_for_pid_file(&pid_file, Duration::from_secs(30));
        let _guard = PidGuard(pids.clone());

        let kill_status = Command::new("kill")
            .args(["-INT", &aoc_pid.to_string()])
            .status()
            .unwrap();
        assert!(kill_status.success(), "kill -INT {aoc_pid} failed");

        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(130));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("Benchmark cancelled"),
            "Expected cancellation message in stderr:\n{stderr}"
        );

        assert_processes_gone(&pids, Duration::from_secs(10));
        assert!(!root.join(".aoc-toolkit").exists());
        assert_eq!(directory_entries(&tmp), Vec::<std::path::PathBuf>::new());
    }

    #[test]
    fn cancels_planning_step_on_sigint_and_cleans_up_process_tree_and_tmpdir() {
        let _run_guard = FAKE_RUN_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (dir, root, cache, tmp) = setup_fake_runner_project(&[(2025, 7)]);
        let pid_file = dir.path().join("plan.pids");

        let child = fake_bench_command(&root, &cache, &tmp)
            .env_remove("SESSION_ID")
            .env("FAKE_RUNNER_PLAN_PID_FILE", &pid_file)
            .args([
                "bench",
                "--year",
                "2025",
                "--day",
                "7",
                "--iterations",
                "3",
                "--warmup",
                "1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        let aoc_pid = child.id();
        let pids = wait_for_pid_file(&pid_file, Duration::from_secs(30));
        let _guard = PidGuard(pids.clone());

        let kill_status = Command::new("kill")
            .args(["-INT", &aoc_pid.to_string()])
            .status()
            .unwrap();
        assert!(kill_status.success(), "kill -INT {aoc_pid} failed");

        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(130));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("Benchmark cancelled"),
            "Expected cancellation message in stderr:\n{stderr}"
        );

        assert_processes_gone(&pids, Duration::from_secs(10));
        assert!(!root.join(".aoc-toolkit").exists());
        assert_eq!(directory_entries(&tmp), Vec::<std::path::PathBuf>::new());
    }
}

#[test]
fn rejects_invalid_benchmark_counts_before_compiling_or_preparing_inputs() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("cache");
    let target = directory.path().join("nested-target");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&cache).unwrap();
    assert_success(&aoc(
        &root,
        &cache,
        &["init", "--name", "benchmark-options"],
    ));
    use_local_toolkit(&root);
    assert_success(&aoc(
        &root,
        &cache,
        &["new", "--year", "2025", "--day", "1"],
    ));

    for (flag, value) in [
        ("--iterations", 0),
        ("--iterations", MAX_ITERATIONS + 1),
        ("--warmup", MAX_WARMUP + 1),
    ] {
        let output = aoc_command(&root, &cache)
            .env("CARGO_TARGET_DIR", &target)
            .args([
                "bench",
                "--year",
                "2025",
                "--day",
                "1",
                flag,
                &value.to_string(),
            ])
            .output()
            .unwrap();
        assert_failure(&output, flag);
        assert!(!target.exists(), "Invalid {flag} spawned Cargo");
        assert!(
            directory_entries(&cache).is_empty(),
            "Invalid {flag} touched the cache"
        );
    }
}

fn assert_benchmark_rows(output: &Output, expected: &[(u16, u8, u8)], expected_samples: &str) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let header = [
        "Year", "Day", "Part", "Phase", "Samples", "Min", "Median", "Mean", "Max",
    ];
    assert!(
        stdout
            .lines()
            .any(|line| line.split_whitespace().eq(header)),
        "Missing benchmark table header:\n{stdout}",
    );
    let mut keys = Vec::new();
    for line in stdout.lines() {
        let columns: Vec<_> = line.split_whitespace().collect();
        if columns
            .first()
            .is_none_or(|year| year.parse::<u16>().is_err())
            || columns.get(1).is_none_or(|day| day.parse::<u8>().is_err())
        {
            continue;
        }
        assert_eq!(columns.len(), 13, "Malformed benchmark row: {line}");
        let key = (
            columns[0].parse::<u16>().unwrap(),
            columns[1].parse::<u8>().unwrap(),
            columns[2].parse::<u8>().unwrap(),
        );
        keys.push((key, columns[3]));
        assert_eq!(
            columns[4], expected_samples,
            "Unexpected sample count: {line}"
        );
        let min = nanos(columns[5], columns[6]);
        let median = nanos(columns[7], columns[8]);
        let max = nanos(columns[11], columns[12]);
        assert!(min <= median && median <= max, "{line}");
    }
    let expected: Vec<_> = expected
        .iter()
        .flat_map(|&key| [(key, "parse"), (key, "execute")])
        .collect();
    assert_eq!(keys, expected, "Unexpected benchmark rows:\n{stdout}");
}

fn nanos(value: &str, unit: &str) -> f64 {
    let scale = match unit {
        "ns" => 1.0,
        "us" => 1_000.0,
        "ms" => 1_000_000.0,
        "s" => 1_000_000_000.0,
        _ => panic!("Unknown duration unit: {unit}"),
    };
    value.parse::<f64>().unwrap() * scale
}

pub(super) fn directory_entries(directory: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut directories = vec![directory.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                directories.push(path.clone());
            }
            paths.push(path);
        }
    }
    paths.sort_unstable();
    paths
}
