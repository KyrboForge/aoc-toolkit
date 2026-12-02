use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use aoc_toolkit::benchmark::history::{
    BenchmarkRecord, EnvironmentMetadata, FailureRecord, HISTORY_SCHEMA_VERSION, LocalHistoryStore,
    METHODOLOGY_VERSION, Metadata, MetadataUnavailableReason, PartRecord, PhaseRecord,
    ProjectScope, RecordStatus, RecordSummary, RunId, SelectionMetadata, VcsMetadata,
};
use aoc_toolkit::benchmark::{FailureKind, FailurePhase, FailureStage, Statistics};
use serde_json::json;
use tempfile::{TempDir, tempdir};

use super::benchmark::{
    assert_no_secrets_in_output, directory_entries, fake_bench_command, run_fake_bench,
    setup_fake_runner_project,
};
use super::{
    TEST_SESSION, aoc, assert_failure, assert_stdout_contains, assert_stdout_excludes,
    assert_success, prepare_cache,
};

fn runs_dir(root: &Path) -> PathBuf {
    root.join(".aoc-toolkit/benchmarks/rust/runs")
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    if !dir.exists() {
        return Vec::new();
    }
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .collect();
    files.sort();
    files
}

fn synthetic_record(
    run_id: &str,
    recorded_at: &str,
    year: u16,
    day: u8,
    part: u8,
    parse_ns: u64,
    execute_ns: u64,
) -> BenchmarkRecord {
    BenchmarkRecord {
        schema_version: HISTORY_SCHEMA_VERSION,
        run_id: RunId::parse(run_id).unwrap(),
        recorded_at: recorded_at.to_owned(),
        toolkit_version: "0.1.0-alpha.5".to_owned(),
        methodology_version: METHODOLOGY_VERSION,
        project: ProjectScope {
            id: "project".to_owned(),
            name: Metadata::Unavailable(MetadataUnavailableReason::NotAvailable),
        },
        language: "rust".to_owned(),
        profile: "release".to_owned(),
        runtime: Metadata::Available("rustc 1.92.0 (synthetic)".to_owned()),
        environment: EnvironmentMetadata {
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            hardware: Metadata::Available("synthetic-hw-a".to_owned()),
        },
        selection: SelectionMetadata {
            year: Some(year),
            day: Some(day),
            part: Some(part),
            all: false,
            iterations: 3,
            warmup: 1,
        },
        vcs: Metadata::Available(VcsMetadata {
            revision: "0123456789ab".to_owned(),
            dirty: false,
        }),
        input_identity: Metadata::Available("synthetic-input".to_owned()),
        parts: vec![PartRecord {
            year,
            day,
            part,
            parse: PhaseRecord::Measured(
                Statistics::from_samples(&[parse_ns, parse_ns, parse_ns]).unwrap(),
            ),
            execute: PhaseRecord::Measured(
                Statistics::from_samples(&[execute_ns, execute_ns, execute_ns]).unwrap(),
            ),
        }],
        summary: RecordSummary {
            parts_total: 1,
            parts_ok: 1,
            parts_failed: 0,
            status: RecordStatus::Success,
        },
    }
}

fn day7_success_report(
    part1_parse: [u64; 3],
    part1_execute: [u64; 3],
    part2_parse: [u64; 3],
    part2_execute: [u64; 3],
) -> String {
    json!({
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
                            "parse_ns": part1_parse,
                            "execute_ns": part1_execute
                        }
                    },
                    {
                        "part": 2,
                        "outcome": {
                            "status": "completed",
                            "parse_ns": part2_parse,
                            "execute_ns": part2_execute
                        }
                    }
                ]
            }
        }]
    })
    .to_string()
}

fn day7_part2_failed_report() -> String {
    json!({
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
                                "iteration": 1,
                                "completed_iterations": 0
                            }
                        }
                    }
                ]
            }
        }]
    })
    .to_string()
}

fn run_fake_day7_bench(
    root: &Path,
    cache: &Path,
    tmp: &Path,
    report: &str,
    exit_code: &str,
    extra_args: &[&str],
) -> Output {
    let mut cmd = fake_bench_command(root, cache, tmp);
    cmd.env("FAKE_RUNNER_PLAN", "[[2025,7]]")
        .env("FAKE_RUNNER_REPORT", report)
        .env("FAKE_RUNNER_EXIT_CODE", exit_code)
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
        .args(extra_args);
    run_fake_bench(&mut cmd)
}

fn setup_initialized_project(name: &str) -> (TempDir, PathBuf, PathBuf) {
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("cache");
    fs::create_dir(&root).unwrap();
    prepare_cache(&cache);
    assert_success(&aoc(&root, &cache, &["init", "--name", name]));
    (directory, root, cache)
}

fn offline_aoc(root: &Path, cache: &Path, unbuilt_target: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(root)
        .env_remove("SESSION_ID")
        .env("CARGO_TARGET_DIR", unbuilt_target)
        .env("CARGO_NET_OFFLINE", "true")
        .env("AOC_TOOLKIT_CACHE_DIR", cache)
        .args(args)
        .output()
        .unwrap()
}

fn seed_offline_history(
    root: &Path,
) -> (
    BenchmarkRecord,
    BenchmarkRecord,
    BenchmarkRecord,
    PathBuf,
    PathBuf,
) {
    let store = LocalHistoryStore::new(root, "rust").unwrap();
    let r1 = synthetic_record(
        "20261202T000001000Z-00000001",
        "2026-12-02T00:00:01.000Z",
        2024,
        7,
        1,
        100,
        1_000,
    );
    let r2 = synthetic_record(
        "20261202T000002000Z-00000002",
        "2026-12-02T00:00:02.000Z",
        2024,
        8,
        2,
        200,
        2_000,
    );
    let mut r3 = synthetic_record(
        "20261202T000003000Z-00000003",
        "2026-12-02T00:00:03.000Z",
        2024,
        7,
        1,
        100,
        750,
    );
    r3.vcs = Metadata::Available(VcsMetadata {
        revision: "fedcba987654".to_owned(),
        dirty: true,
    });
    store.save(&r1).unwrap();
    store.save(&r2).unwrap();
    store.save(&r3).unwrap();

    let corrupt_path = runs_dir(root).join("20261202T000004000Z-deadbeef.json");
    let unrelated_path = runs_dir(root).join("notes.txt");
    fs::write(&corrupt_path, b"{corrupt").unwrap();
    fs::write(&unrelated_path, b"keep untouched").unwrap();
    (r1, r2, r3, corrupt_path, unrelated_path)
}

fn seed_compare_edge_case_records(
    root: &Path,
) -> (
    BenchmarkRecord,
    BenchmarkRecord,
    BenchmarkRecord,
    BenchmarkRecord,
) {
    let store = LocalHistoryStore::new(root, "rust").unwrap();

    // Zero baseline parse + successful execute on dev profile.
    let mut dev_run = synthetic_record(
        "20261202T000001000Z-00000001",
        "2026-12-02T00:00:01.000Z",
        2024,
        7,
        1,
        0,
        1_000,
    );
    dev_run.profile = "dev".to_owned();
    dev_run.input_identity = Metadata::Available("synthetic-input".to_owned());

    // Zero baseline parse -> 500 ns, execute -> 1500 ns on release profile.
    let mut rel_base = synthetic_record(
        "20261202T000002000Z-00000002",
        "2026-12-02T00:00:02.000Z",
        2024,
        7,
        1,
        0,
        1_000,
    );
    rel_base.input_identity = Metadata::Available("synthetic-input".to_owned());

    let mut rel_target = synthetic_record(
        "20261202T000003000Z-00000003",
        "2026-12-02T00:00:03.000Z",
        2024,
        7,
        1,
        500,
        1_500,
    );
    rel_target.input_identity = Metadata::Available("synthetic-input".to_owned());
    rel_target.parts.push(PartRecord {
        year: 2024,
        day: 7,
        part: 2,
        parse: PhaseRecord::Missing,
        execute: PhaseRecord::Failed(FailureRecord {
            stage: FailureStage::Execute,
            kind: FailureKind::Panic,
            phase: Some(FailurePhase::Measured),
            iteration: Some(1),
            completed_iterations: 0,
        }),
    });
    rel_target.selection.part = None;
    rel_target.summary = RecordSummary {
        parts_total: 2,
        parts_ok: 1,
        parts_failed: 1,
        status: RecordStatus::Partial,
    };

    let mut rel_prev_p2 = synthetic_record(
        "20261202T000004000Z-00000004",
        "2026-12-02T00:00:04.000Z",
        2024,
        7,
        2,
        100,
        500,
    );
    rel_prev_p2.input_identity = Metadata::Available("synthetic-input".to_owned());

    store.save(&dev_run).unwrap();
    store.save(&rel_base).unwrap();
    store.save(&rel_target).unwrap();
    store.save(&rel_prev_p2).unwrap();
    (dev_run, rel_base, rel_target, rel_prev_p2)
}

#[test]
fn bench_no_history_creates_no_store_and_skips_comparison() {
    let (_dir, root, cache, tmp) = setup_fake_runner_project(&[(2025, 7)]);
    let report = day7_success_report(
        [100, 100, 100],
        [1_000, 1_000, 1_000],
        [10, 10, 10],
        [100, 100, 100],
    );

    let skipped = run_fake_day7_bench(&root, &cache, &tmp, &report, "0", &["--no-history"]);
    assert_success(&skipped);
    assert_stdout_contains(&skipped, "History: not recorded (--no-history)");
    assert_stdout_excludes(&skipped, "no baseline:");
    assert_stdout_excludes(&skipped, "Comparison vs ");
    assert!(!root.join(".aoc-toolkit").exists());
    assert_eq!(directory_entries(&tmp), Vec::<PathBuf>::new());
}

#[test]
fn bench_auto_records_one_record_compares_and_protects_privacy() {
    let (_dir, root, cache, tmp) = setup_fake_runner_project(&[(2025, 7)]);

    let first = run_fake_day7_bench(
        &root,
        &cache,
        &tmp,
        &day7_success_report(
            [100, 100, 100],
            [1_000, 1_000, 1_000],
            [10, 10, 10],
            [100, 100, 100],
        ),
        "0",
        &[],
    );
    assert_success(&first);
    assert_stdout_contains(&first, "no baseline: no earlier run recorded this part");
    assert_stdout_contains(&first, "History: saved ");
    let first_files = json_files(&runs_dir(&root));
    assert_eq!(first_files.len(), 1);

    let stored_json = fs::read_to_string(&first_files[0]).unwrap();
    for forbidden in [
        root.to_str().unwrap(),
        cache.to_str().unwrap(),
        TEST_SESSION,
        "synthetic-secret-answer-value",
        "synthetic-secret-panic-payload",
    ] {
        assert!(
            !stored_json.contains(forbidden),
            "Stored history JSON leaked {forbidden:?}:\n{stored_json}"
        );
    }

    let second = run_fake_day7_bench(
        &root,
        &cache,
        &tmp,
        &day7_success_report(
            [100, 100, 100],
            [600, 600, 600],
            [10, 10, 10],
            [100, 100, 100],
        ),
        "0",
        &[],
    );
    assert_success(&second);
    let first_id = first_files[0].file_stem().unwrap().to_str().unwrap();
    assert_stdout_contains(&second, "Comparison vs earlier runs");
    assert_stdout_contains(&second, first_id);
    // Real runs collect neither input identity nor an identified hardware, so no verdict.
    assert_stdout_contains(&second, "input identity unknown");
    assert_stdout_contains(&second, "no verdict");
    assert_stdout_excludes(&second, "▼ faster");
    assert_stdout_contains(&second, "History: saved ");
    assert_eq!(json_files(&runs_dir(&root)).len(), 2);
    assert_no_secrets_in_output(
        &second,
        &[
            TEST_SESSION,
            "synthetic-secret-answer-value",
            "synthetic-secret-panic-payload",
        ],
    );
    assert_eq!(directory_entries(&tmp), Vec::<PathBuf>::new());
}

#[test]
fn bench_history_and_compare_empty_state_work_offline() {
    let (directory, root, cache) = setup_initialized_project("offline-history");
    let unbuilt_target = directory.path().join("unbuilt-target-dir");

    let empty = offline_aoc(&root, &cache, &unbuilt_target, &["bench", "history"]);
    assert_success(&empty);
    assert_eq!(
        String::from_utf8_lossy(&empty.stdout),
        "No benchmark history recorded.\n"
    );
    assert!(!root.join(".aoc-toolkit").exists());

    let empty_cmp = offline_aoc(&root, &cache, &unbuilt_target, &["bench", "compare"]);
    assert_failure(
        &empty_cmp,
        "No recorded benchmark runs match the requested filter",
    );

    // Offline works even with an invalid SESSION_ID env var when not running solvers.
    let invalid_session_history = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(&root)
        .env("SESSION_ID", "invalid;session")
        .env("AOC_TOOLKIT_CACHE_DIR", &cache)
        .args(["bench", "history"])
        .output()
        .unwrap();
    assert_success(&invalid_session_history);
}

#[test]
fn bench_history_lists_newest_first_filters_and_preserves_files_offline() {
    let (directory, root, cache) = setup_initialized_project("offline-history");
    let unbuilt_target = directory.path().join("unbuilt-target-dir");
    let (r1, r2, r3, corrupt_path, unrelated_path) = seed_offline_history(&root);

    let full_history = offline_aoc(&root, &cache, &unbuilt_target, &["bench", "history"]);
    assert_success(&full_history);
    let full_stdout = String::from_utf8_lossy(&full_history.stdout);
    let pos3 = full_stdout.find(r3.run_id.as_str()).unwrap();
    let pos2 = full_stdout.find(r2.run_id.as_str()).unwrap();
    let pos1 = full_stdout.find(r1.run_id.as_str()).unwrap();
    assert!(
        pos3 < pos2 && pos2 < pos1,
        "expected newest-first order:\n{full_stdout}"
    );
    assert_stdout_contains(&full_history, "2026-12-02T00:00:03.000Z");
    assert_stdout_contains(&full_history, "profile=release");
    assert_stdout_contains(&full_history, "iters=3  warmup=1");
    assert_stdout_contains(&full_history, "status=success (1/1 ok)");
    assert_stdout_contains(&full_history, "750 ns");
    assert_stdout_contains(
        &full_history,
        "20261202T000004000Z-deadbeef.json: corrupt JSON",
    );
    assert_eq!(fs::read(&corrupt_path).unwrap(), b"{corrupt");
    assert_eq!(fs::read(&unrelated_path).unwrap(), b"keep untouched");

    let limited = offline_aoc(
        &root,
        &cache,
        &unbuilt_target,
        &["bench", "history", "--limit", "1"],
    );
    assert_success(&limited);
    assert_stdout_contains(&limited, r3.run_id.as_str());
    assert_stdout_excludes(&limited, r2.run_id.as_str());
    assert_stdout_excludes(&limited, r1.run_id.as_str());

    let day7 = offline_aoc(
        &root,
        &cache,
        &unbuilt_target,
        &[
            "bench", "history", "--year", "2024", "--day", "7", "--part", "1",
        ],
    );
    assert_success(&day7);
    assert_stdout_contains(&day7, r3.run_id.as_str());
    assert_stdout_contains(&day7, r1.run_id.as_str());
    assert_stdout_excludes(&day7, r2.run_id.as_str());

    assert_failure(
        &offline_aoc(
            &root,
            &cache,
            &unbuilt_target,
            &["bench", "history", "--limit", "0"],
        ),
        "--limit",
    );
    assert_failure(
        &offline_aoc(
            &root,
            &cache,
            &unbuilt_target,
            &["bench", "history", "--limit", "1001"],
        ),
        "--limit",
    );
}

#[test]
fn bench_compare_auto_selects_and_rejects_invalid_ids_offline() {
    let (directory, root, cache) = setup_initialized_project("offline-history");
    let unbuilt_target = directory.path().join("unbuilt-target-dir");
    let (r1, _r2, r3, _corrupt_path, _unrelated_path) = seed_offline_history(&root);

    // Auto compare selects r3 (newest) vs r1 (skipping r2 which is Day 8).
    let auto_cmp = offline_aoc(&root, &cache, &unbuilt_target, &["bench", "compare"]);
    assert_success(&auto_cmp);
    assert_stdout_contains(&auto_cmp, r1.run_id.as_str());
    assert_stdout_contains(&auto_cmp, r3.run_id.as_str());
    assert_stdout_contains(&auto_cmp, "[Comparable with caveats:");
    assert_stdout_contains(&auto_cmp, "different VCS revision");
    assert_stdout_contains(&auto_cmp, "dirty working tree");
    assert_stdout_contains(&auto_cmp, "= similar (within noise ±5%)");
    assert_stdout_contains(&auto_cmp, "▼ faster");
    assert_stdout_contains(&auto_cmp, "-25.00%");
    assert_stdout_contains(&auto_cmp, "Note: Medians are summary statistics");
    assert!(!String::from_utf8_lossy(&auto_cmp.stdout).contains(root.to_str().unwrap()));

    let no_baseline = offline_aoc(
        &root,
        &cache,
        &unbuilt_target,
        &["bench", "compare", "--year", "2024", "--day", "8"],
    );
    assert_failure(&no_baseline, "No comparable baseline run found");

    let same_id = offline_aoc(
        &root,
        &cache,
        &unbuilt_target,
        &[
            "bench",
            "compare",
            "--baseline",
            r1.run_id.as_str(),
            "--target",
            r1.run_id.as_str(),
        ],
    );
    assert_failure(&same_id, "must be different");

    let missing_id = offline_aoc(
        &root,
        &cache,
        &unbuilt_target,
        &[
            "bench",
            "compare",
            "--baseline",
            "20261202T000009000Z-00000009",
            "--target",
            r3.run_id.as_str(),
        ],
    );
    assert_failure(&missing_id, "was not found");

    let invalid_id = offline_aoc(
        &root,
        &cache,
        &unbuilt_target,
        &["bench", "compare", "--baseline", "not-valid"],
    );
    assert_failure(&invalid_id, "Invalid benchmark history run id");
}

#[test]
fn bench_compare_handles_zero_baseline_and_excluded_phases() {
    let (_directory, root, cache) = setup_initialized_project("compare-edge-cases");
    let (_dev_run, rel_base, rel_target, rel_prev_p2) = seed_compare_edge_case_records(&root);

    let zero_cmp = aoc(
        &root,
        &cache,
        &[
            "bench",
            "compare",
            "--baseline",
            rel_base.run_id.as_str(),
            "--target",
            rel_target.run_id.as_str(),
        ],
    );
    assert_success(&zero_cmp);
    assert_stdout_contains(&zero_cmp, "Comparability: Comparable");
    assert_stdout_contains(&zero_cmp, "n/a");
    assert_stdout_contains(&zero_cmp, "▲ slower");
    assert_stdout_contains(&zero_cmp, "target only: 2024 Day 07 part 2");

    let excluded_cmp = aoc(
        &root,
        &cache,
        &[
            "bench",
            "compare",
            "--baseline",
            rel_prev_p2.run_id.as_str(),
            "--target",
            rel_target.run_id.as_str(),
        ],
    );
    assert_success(&excluded_cmp);
    assert_stdout_contains(&excluded_cmp, "excluded (target phase missing)");
    assert_stdout_contains(&excluded_cmp, "excluded (target failed)");
    assert_stdout_contains(&excluded_cmp, "Excluded phases (not numerically compared):");
}

#[test]
fn bench_compare_handles_cross_environment_allow_incomparable() {
    let (_directory, root, cache) = setup_initialized_project("compare-edge-cases");
    let (dev_run, _rel_base, rel_target, _rel_prev_p2) = seed_compare_edge_case_records(&root);

    let rejected = aoc(
        &root,
        &cache,
        &[
            "bench",
            "compare",
            "--baseline",
            dev_run.run_id.as_str(),
            "--target",
            rel_target.run_id.as_str(),
        ],
    );
    assert_failure(&rejected, "--allow-incomparable");
    assert_failure(&rejected, "different build profile");

    let allowed = aoc(
        &root,
        &cache,
        &[
            "bench",
            "compare",
            "--baseline",
            dev_run.run_id.as_str(),
            "--target",
            rel_target.run_id.as_str(),
            "--allow-incomparable",
        ],
    );
    assert_success(&allowed);
    assert_stdout_contains(&allowed, "Comparability: Not comparable");
    assert_stdout_contains(&allowed, "different build profile");
    assert_stdout_contains(
        &allowed,
        "Caveat: Cross-environment comparison (--allow-incomparable)",
    );
    assert_stdout_excludes(&allowed, "▲ slower");
    assert_stdout_excludes(&allowed, "▼ faster");
    assert_stdout_excludes(&allowed, "= similar");
}

#[test]
fn rejects_conflicting_bench_subcommand_flags() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let cache = directory.path().join("cache");
    prepare_cache(&cache);

    for args in [
        &["bench", "--iterations", "5", "history"][..],
        &["bench", "--no-history", "history"],
        &["bench", "-y", "2024", "history"],
        &["bench", "--iterations", "5", "compare"],
        &["bench", "--all", "--day", "1"],
    ] {
        let output = aoc(root, &cache, args);
        assert!(
            !output.status.success(),
            "Expected conflict error for {args:?}"
        );
    }
}

#[cfg(unix)]
struct DirPermissionGuard {
    path: PathBuf,
    original_mode: u32,
}

#[cfg(unix)]
impl Drop for DirPermissionGuard {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(self.original_mode));
    }
}

#[cfg(unix)]
fn lock_runs_dir(root: &Path) -> DirPermissionGuard {
    use std::os::unix::fs::PermissionsExt;

    let store_runs = runs_dir(root);
    fs::create_dir_all(&store_runs).unwrap();
    let original_mode = fs::metadata(&store_runs).unwrap().permissions().mode();
    fs::set_permissions(&store_runs, fs::Permissions::from_mode(0o555)).unwrap();
    DirPermissionGuard {
        path: store_runs,
        original_mode,
    }
}

#[cfg(unix)]
fn assert_save_failure_warning(stderr: &[u8], root: &Path) {
    let stderr = String::from_utf8_lossy(stderr);
    assert!(
        stderr.contains("Benchmark history was not saved:")
            && stderr.contains("Measured results above are unaffected."),
        "Unexpected stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains(root.to_str().unwrap()),
        "stderr leaked project root:\n{stderr}"
    );
}

#[cfg(unix)]
#[test]
fn save_failure_returns_exit_3_on_measured_success_and_exit_1_on_measured_failure() {
    let (_dir, root, cache, tmp) = setup_fake_runner_project(&[(2025, 7)]);
    let _guard = lock_runs_dir(&root);

    let success_report =
        day7_success_report([10, 20, 30], [100, 200, 300], [40, 50, 60], [400, 500, 600]);
    let exit_3 = run_fake_day7_bench(&root, &cache, &tmp, &success_report, "0", &[]);
    assert_eq!(
        exit_3.status.code(),
        Some(3),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&exit_3.stdout),
        String::from_utf8_lossy(&exit_3.stderr),
    );
    assert_stdout_contains(&exit_3, "Summary: 2 of 2 parts completed");
    assert_save_failure_warning(&exit_3.stderr, &root);

    let exit_1 = run_fake_day7_bench(&root, &cache, &tmp, &day7_part2_failed_report(), "1", &[]);
    assert_eq!(exit_1.status.code(), Some(1));
    assert_stdout_contains(
        &exit_1,
        "Summary: 1 of 2 parts completed, 1 failed (1 day affected)",
    );
    assert_save_failure_warning(&exit_1.stderr, &root);
    assert_eq!(directory_entries(&tmp), Vec::<PathBuf>::new());
}
