#![cfg(any(feature = "cli", feature = "runner"))]

use aoc_toolkit::benchmark::{
    BENCHMARK_REPORT_VERSION, BenchmarkFailure, BenchmarkOptions, BenchmarkReport,
    BenchmarkReportError, DayBenchmark, DayBenchmarkOutcome, ExpectedBenchmark,
    ExpectedBenchmarkDay, FailureKind, FailurePhase, FailureStage, MAX_SAMPLE_NS, PartBenchmark,
    PartBenchmarkOutcome,
};
use aoc_toolkit::core::Part;
use serde_json::{Value, json};

const VALID_REPORT: &str = r#"
{
  "schema_version": 1,
  "iterations": 3,
  "warmup": 1,
  "days": [
    {
      "year": 2025,
      "day": 7,
      "outcome": {
        "status": "measured",
        "parts": [
          {
            "part": 1,
            "outcome": {
              "status": "completed",
              "parse_ns": [4, 2, 6],
              "execute_ns": [18, 19, 17]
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
    },
    {
      "year": 2025,
      "day": 8,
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
    }
  ]
}
"#;

fn expected_two_days() -> ExpectedBenchmark {
    ExpectedBenchmark {
        options: BenchmarkOptions::new(3, 1).unwrap(),
        days: [7, 8]
            .into_iter()
            .map(|day| ExpectedBenchmarkDay {
                year: 2025,
                day,
                parts: vec![Part::One, Part::Two],
            })
            .collect(),
    }
}

fn valid_wire_report() -> Value {
    serde_json::from_str(VALID_REPORT).unwrap()
}

fn validate_wire_report(
    wire_report: Value,
    expected: &ExpectedBenchmark,
) -> Result<(), BenchmarkReportError> {
    let report: BenchmarkReport = serde_json::from_value(wire_report).unwrap();
    report.validate(expected)
}

#[test]
fn validates_hand_written_runner_report_against_the_expected_plan() {
    let expected = expected_two_days();
    let report: BenchmarkReport = serde_json::from_str(VALID_REPORT).unwrap();
    assert_eq!(report.validate(&expected), Ok(()));
    assert!(report.has_failures());

    let serialized = serde_json::to_string(&report).unwrap();
    for forbidden in ["answer", "message", "payload"] {
        assert!(!serialized.contains(forbidden), "{serialized}");
    }
    let DayBenchmarkOutcome::Measured { parts } = &report.days[0].outcome else {
        panic!("expected measured day");
    };
    let PartBenchmarkOutcome::Failed { failure } = &parts[1].outcome else {
        panic!("expected failed part");
    };
    assert_eq!(
        failure.to_string(),
        "panic at execute (measured iteration 2)"
    );
}

#[test]
fn validates_all_completed_and_part1_failed_part2_completed_reports() {
    let expected = expected_two_days();
    let report = BenchmarkReport {
        schema_version: BENCHMARK_REPORT_VERSION,
        iterations: 3,
        warmup: 1,
        days: vec![
            DayBenchmark {
                year: 2025,
                day: 7,
                outcome: DayBenchmarkOutcome::Measured {
                    parts: vec![
                        PartBenchmark {
                            part: 1,
                            outcome: PartBenchmarkOutcome::Completed {
                                parse_ns: vec![1, 2, 3],
                                execute_ns: vec![4, 5, 6],
                            },
                        },
                        PartBenchmark {
                            part: 2,
                            outcome: PartBenchmarkOutcome::Completed {
                                parse_ns: vec![7, 8, 9],
                                execute_ns: vec![10, 11, 12],
                            },
                        },
                    ],
                },
            },
            DayBenchmark {
                year: 2025,
                day: 8,
                outcome: DayBenchmarkOutcome::Measured {
                    parts: vec![
                        PartBenchmark {
                            part: 1,
                            outcome: PartBenchmarkOutcome::Failed {
                                failure: BenchmarkFailure {
                                    stage: FailureStage::Verification,
                                    kind: FailureKind::AnswerMismatch,
                                    phase: Some(FailurePhase::Warmup),
                                    iteration: Some(1),
                                    completed_iterations: 0,
                                },
                            },
                        },
                        PartBenchmark {
                            part: 2,
                            outcome: PartBenchmarkOutcome::Completed {
                                parse_ns: vec![1, 1, 1],
                                execute_ns: vec![2, 2, 2],
                            },
                        },
                    ],
                },
            },
        ],
    };

    let json = serde_json::to_value(&report).unwrap();
    let decoded: BenchmarkReport = serde_json::from_value(json).unwrap();
    assert_eq!(decoded, report);
    assert_eq!(decoded.validate(&expected), Ok(()));
    assert!(decoded.has_failures());
}

#[test]
fn rejects_schema_version_and_sample_constraints() {
    let expected = expected_two_days();

    for (pointer, value, error) in [
        (
            "/schema_version",
            json!(2),
            BenchmarkReportError::UnsupportedSchema { version: 2 },
        ),
        (
            "/days/0/outcome/parts/0/outcome/parse_ns",
            json!([4, 2]),
            BenchmarkReportError::InvalidSampleCount {
                year: 2025,
                day: 7,
                part: 1,
            },
        ),
        (
            "/days/0/outcome/parts/0/outcome/execute_ns",
            json!([18, 19, 17, 20]),
            BenchmarkReportError::InvalidSampleCount {
                year: 2025,
                day: 7,
                part: 1,
            },
        ),
        (
            "/days/0/outcome/parts/0/outcome/parse_ns/0",
            json!(MAX_SAMPLE_NS + 1),
            BenchmarkReportError::SampleTooLarge {
                year: 2025,
                day: 7,
                part: 1,
            },
        ),
        (
            "/days/0/outcome/parts/0/outcome/execute_ns/0",
            json!(9_007_199_254_740_992_u64),
            BenchmarkReportError::SampleTooLarge {
                year: 2025,
                day: 7,
                part: 1,
            },
        ),
    ] {
        let mut wire_report = valid_wire_report();
        *wire_report.pointer_mut(pointer).unwrap() = value;
        assert_eq!(
            validate_wire_report(wire_report, &expected),
            Err(error),
            "{pointer}"
        );
    }
}

#[test]
fn rejects_plan_mismatches_for_days_and_parts() {
    let expected = expected_two_days();

    // Measured day for a day missing from plan / wrong day.
    let mut wrong_day = valid_wire_report();
    wrong_day["days"][0]["day"] = json!(9);
    assert_eq!(
        validate_wire_report(wrong_day, &expected),
        Err(BenchmarkReportError::DaysMismatch)
    );

    // Extra measured day not in plan.
    let mut extra_day = valid_wire_report();
    let extra = extra_day["days"][0].clone();
    extra_day["days"].as_array_mut().unwrap().push(extra);
    extra_day["days"][2]["day"] = json!(9);
    assert_eq!(
        validate_wire_report(extra_day, &expected),
        Err(BenchmarkReportError::DaysMismatch)
    );

    // Missing part.
    let mut missing_part = valid_wire_report();
    missing_part["days"][0]["outcome"]["parts"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert_eq!(
        validate_wire_report(missing_part, &expected),
        Err(BenchmarkReportError::PartsMismatch { year: 2025, day: 7 })
    );

    // Duplicate part.
    let mut duplicate_part = valid_wire_report();
    let part1 = duplicate_part["days"][0]["outcome"]["parts"][0].clone();
    duplicate_part["days"][0]["outcome"]["parts"][1] = part1;
    assert_eq!(
        validate_wire_report(duplicate_part, &expected),
        Err(BenchmarkReportError::PartsMismatch { year: 2025, day: 7 })
    );

    // Part out of plan order.
    let mut reordered_parts = valid_wire_report();
    reordered_parts["days"][0]["outcome"]["parts"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(
        validate_wire_report(reordered_parts, &expected),
        Err(BenchmarkReportError::PartsMismatch { year: 2025, day: 7 })
    );
}

fn part_failure_json(
    stage: &str,
    kind: &str,
    phase: Option<&str>,
    iteration: Option<u32>,
    completed_iterations: u32,
) -> Value {
    json!({
        "stage": stage,
        "kind": kind,
        "phase": phase,
        "iteration": iteration,
        "completed_iterations": completed_iterations
    })
}

fn assert_invalid_part_failures(cases: &[(&str, Value, BenchmarkReportError)]) {
    let expected = expected_two_days();
    let mut baseline = valid_wire_report();
    baseline["days"][0]["outcome"]["parts"][1]["outcome"]["failure"] =
        part_failure_json("execute", "panic", Some("measured"), Some(2), 1);
    assert_eq!(validate_wire_report(baseline, &expected), Ok(()));

    for (label, failure, expected_error) in cases {
        let mut wire_report = valid_wire_report();
        wire_report["days"][0]["outcome"]["parts"][1]["outcome"]["failure"] = failure.clone();
        assert_eq!(
            validate_wire_report(wire_report, &expected),
            Err(*expected_error),
            "{label}"
        );
    }
}

#[test]
fn rejects_invalid_part_failure_phase_and_iteration() {
    assert_invalid_part_failures(&[
        (
            "phase null on a part",
            part_failure_json("execute", "panic", None, Some(1), 0),
            BenchmarkReportError::MissingPartFailurePhase {
                year: 2025,
                day: 7,
                part: 2,
            },
        ),
        (
            "iteration 0 in measured",
            part_failure_json("execute", "panic", Some("measured"), Some(0), 0),
            BenchmarkReportError::InvalidPartFailureIteration {
                year: 2025,
                day: 7,
                part: 2,
                phase: FailurePhase::Measured,
                iteration: 0,
            },
        ),
        (
            "iteration 0 in warmup",
            part_failure_json("execute", "panic", Some("warmup"), Some(0), 0),
            BenchmarkReportError::InvalidPartFailureIteration {
                year: 2025,
                day: 7,
                part: 2,
                phase: FailurePhase::Warmup,
                iteration: 0,
            },
        ),
        (
            "iteration > iterations",
            part_failure_json("execute", "panic", Some("measured"), Some(4), 3),
            BenchmarkReportError::InvalidPartFailureIteration {
                year: 2025,
                day: 7,
                part: 2,
                phase: FailurePhase::Measured,
                iteration: 4,
            },
        ),
        (
            "iteration > warmup",
            part_failure_json("execute", "panic", Some("warmup"), Some(2), 0),
            BenchmarkReportError::InvalidPartFailureIteration {
                year: 2025,
                day: 7,
                part: 2,
                phase: FailurePhase::Warmup,
                iteration: 2,
            },
        ),
        (
            "completed_iterations != iteration - 1 for measured",
            part_failure_json("execute", "panic", Some("measured"), Some(2), 0),
            BenchmarkReportError::InvalidPartCompletedIterations {
                year: 2025,
                day: 7,
                part: 2,
                expected: 1,
                actual: 0,
            },
        ),
        (
            "completed_iterations != 0 for warmup",
            part_failure_json("execute", "panic", Some("warmup"), Some(1), 1),
            BenchmarkReportError::InvalidPartCompletedIterations {
                year: 2025,
                day: 7,
                part: 2,
                expected: 0,
                actual: 1,
            },
        ),
    ]);
}

#[test]
fn accepts_teardown_panic_on_wire_report() {
    let expected = expected_two_days();
    let mut wire_report = valid_wire_report();
    wire_report["days"][0]["outcome"]["parts"][1]["outcome"]["failure"] =
        part_failure_json("teardown", "panic", Some("measured"), Some(2), 1);
    assert_eq!(validate_wire_report(wire_report, &expected), Ok(()));
}

#[test]
fn rejects_invalid_part_failure_stage_and_kind_combinations() {
    assert_invalid_part_failures(&[
        (
            "panic with stage verification",
            json!({
                "stage": "verification",
                "kind": "panic",
                "phase": "measured",
                "iteration": 1,
                "completed_iterations": 0
            }),
            BenchmarkReportError::InvalidPartFailureKind {
                year: 2025,
                day: 7,
                part: 2,
                stage: FailureStage::Verification,
                kind: FailureKind::Panic,
            },
        ),
        (
            "answer_mismatch with stage teardown",
            json!({
                "stage": "teardown",
                "kind": "answer_mismatch",
                "phase": "measured",
                "iteration": 1,
                "completed_iterations": 0
            }),
            BenchmarkReportError::InvalidPartFailureKind {
                year: 2025,
                day: 7,
                part: 2,
                stage: FailureStage::Teardown,
                kind: FailureKind::AnswerMismatch,
            },
        ),
        (
            "internal with stage teardown",
            json!({
                "stage": "teardown",
                "kind": "internal",
                "phase": "measured",
                "iteration": 1,
                "completed_iterations": 0
            }),
            BenchmarkReportError::InvalidPartFailureKind {
                year: 2025,
                day: 7,
                part: 2,
                stage: FailureStage::Teardown,
                kind: FailureKind::Internal,
            },
        ),
        (
            "answer_mismatch with stage execute",
            json!({
                "stage": "execute",
                "kind": "answer_mismatch",
                "phase": "measured",
                "iteration": 1,
                "completed_iterations": 0
            }),
            BenchmarkReportError::InvalidPartFailureKind {
                year: 2025,
                day: 7,
                part: 2,
                stage: FailureStage::Execute,
                kind: FailureKind::AnswerMismatch,
            },
        ),
        (
            "internal in warmup",
            json!({
                "stage": "execute",
                "kind": "internal",
                "phase": "warmup",
                "iteration": 1,
                "completed_iterations": 0
            }),
            BenchmarkReportError::InvalidPartFailurePhase {
                year: 2025,
                day: 7,
                part: 2,
                kind: FailureKind::Internal,
                phase: FailurePhase::Warmup,
            },
        ),
    ]);
}

#[test]
fn rejects_warmup_failure_when_warmup_is_zero() {
    let expected = ExpectedBenchmark {
        options: BenchmarkOptions::new(3, 0).unwrap(),
        days: vec![ExpectedBenchmarkDay {
            year: 2025,
            day: 7,
            parts: vec![Part::One],
        }],
    };
    let wire_report = json!({
        "schema_version": 1,
        "iterations": 3,
        "warmup": 0,
        "days": [
            {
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
                                    "stage": "parse",
                                    "kind": "panic",
                                    "phase": "warmup",
                                    "iteration": 1,
                                    "completed_iterations": 0
                                }
                            }
                        }
                    ]
                }
            }
        ]
    });
    assert_eq!(
        validate_wire_report(wire_report, &expected),
        Err(BenchmarkReportError::InvalidPartFailureIteration {
            year: 2025,
            day: 7,
            part: 1,
            phase: FailurePhase::Warmup,
            iteration: 1,
        })
    );
}

#[test]
fn rejects_invalid_input_failed_metadata() {
    let expected = expected_two_days();
    for (label, failure, expected_error) in [
        (
            "stage != input",
            json!({
                "stage": "parse",
                "kind": "input_unavailable",
                "phase": null,
                "iteration": null,
                "completed_iterations": 0
            }),
            BenchmarkReportError::InvalidInputFailureStage {
                year: 2025,
                day: 8,
                stage: FailureStage::Parse,
            },
        ),
        (
            "completed_iterations > 0",
            json!({
                "stage": "input",
                "kind": "input_unavailable",
                "phase": null,
                "iteration": null,
                "completed_iterations": 1
            }),
            BenchmarkReportError::InvalidInputCompletedIterations {
                year: 2025,
                day: 8,
                completed_iterations: 1,
            },
        ),
        (
            "kind != input_unavailable",
            json!({
                "stage": "input",
                "kind": "panic",
                "phase": null,
                "iteration": null,
                "completed_iterations": 0
            }),
            BenchmarkReportError::InvalidInputFailureKind {
                year: 2025,
                day: 8,
                kind: FailureKind::Panic,
            },
        ),
        (
            "non-null phase",
            json!({
                "stage": "input",
                "kind": "input_unavailable",
                "phase": "warmup",
                "iteration": null,
                "completed_iterations": 0
            }),
            BenchmarkReportError::UnexpectedInputFailurePhase { year: 2025, day: 8 },
        ),
        (
            "non-null iteration",
            json!({
                "stage": "input",
                "kind": "input_unavailable",
                "phase": null,
                "iteration": 1,
                "completed_iterations": 0
            }),
            BenchmarkReportError::UnexpectedInputFailureIteration { year: 2025, day: 8 },
        ),
    ] {
        let mut wire_report = valid_wire_report();
        wire_report["days"][1]["outcome"]["failure"] = failure;
        assert_eq!(
            validate_wire_report(wire_report, &expected),
            Err(expected_error),
            "{label}"
        );
    }
}

#[test]
fn rejects_unknown_fields_and_failed_parts_carrying_samples() {
    for (pointer, field, value) in [
        ("", "unknown", json!(true)),
        ("/days/0", "unknown", json!(true)),
        ("/days/0/outcome", "unknown", json!(true)),
        ("/days/0/outcome/parts/0", "unknown", json!(true)),
        ("/days/0/outcome/parts/0/outcome", "answer", json!("secret")),
        ("/days/0/outcome/parts/0/outcome", "failure", json!(null)),
        (
            "/days/0/outcome/parts/1/outcome",
            "parse_ns",
            json!([1, 2, 3]),
        ),
        (
            "/days/0/outcome/parts/1/outcome",
            "execute_ns",
            json!([1, 2, 3]),
        ),
        (
            "/days/0/outcome/parts/1/outcome/failure",
            "message",
            json!("secret"),
        ),
        ("/days/1/outcome", "unknown", json!(true)),
        ("/days/1/outcome", "parts", json!([])),
        ("/days/1/outcome/failure", "unknown", json!(true)),
    ] {
        let mut wire_report = valid_wire_report();
        wire_report.pointer_mut(pointer).unwrap()[field] = value;
        let error = serde_json::from_value::<BenchmarkReport>(wire_report).unwrap_err();
        assert!(
            error
                .to_string()
                .contains(&format!("unknown field `{field}`")),
            "expected unknown field `{field}` at {pointer}, got: {error}"
        );
    }
}

#[cfg(feature = "cli")]
mod host_protocol {
    use std::env;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Mutex, OnceLock};

    use aoc_toolkit::application::benchmark::{
        BenchmarkDayOutcome, BenchmarkError, BenchmarkPartOutcome, BenchmarkPhase,
        BenchmarkRequest, execute,
    };
    use aoc_toolkit::application::run::RunOptions;
    use aoc_toolkit::benchmark::BenchmarkReportError;
    use aoc_toolkit::project::{Project, ProjectConfig};
    use sha2::{Digest, Sha256};
    use tempfile::tempdir;

    const TEST_SESSION: &str = "synthetic-protocol-session";
    const TEST_ACCOUNT_ID: u64 = 456;

    const FAKE_RUNNER_MAIN: &str = r#"
use std::env;
use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("run") && args.iter().any(|a| a == "--plan") {
        if let Ok(path) = env::var("FAKE_RUNNER_PLAN_ARGS_LOG") {
            fs::write(path, args.join("\n")).unwrap();
        }
        let plan = env::var("FAKE_RUNNER_PLAN").unwrap_or_else(|_| "[[2025,7],[2025,8]]".to_owned());
        println!("{plan}");
        return ExitCode::SUCCESS;
    }

    if let Ok(path) = env::var("FAKE_RUNNER_BENCH_ARGS_LOG") {
        fs::write(path, args.join("\n")).unwrap();
    }
    if let Ok(path) = env::var("FAKE_RUNNER_ENV_LOG") {
        let scrubbed_keys = [
            "SESSION_ID",
            "AOC_TOOLKIT_RUNNER_REPORT_FILE",
            "AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE",
            "AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS",
        ];
        let mut lines = Vec::new();
        for key in scrubbed_keys {
            lines.push(format!("{key}={}", env::var_os(key).is_some()));
        }
        lines.push(format!(
            "REPORT_FILE={}",
            env::var("AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE").unwrap_or_default()
        ));
        fs::write(path, lines.join("\n")).unwrap();
    }
    if let Ok(stderr) = env::var("FAKE_RUNNER_STDERR") {
        eprintln!("{stderr}");
    }
    if env::var("FAKE_RUNNER_WRITE_REPORT").as_deref() != Ok("0")
        && let Ok(report) = env::var("FAKE_RUNNER_REPORT")
    {
        let report_path = env::var("AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE").unwrap();
        fs::write(report_path, report).unwrap();
    }
    let code: u8 = env::var("FAKE_RUNNER_EXIT_CODE")
        .ok()
        .and_then(|s| s.parse().ok())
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
            let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("protocol-fake-runner");
            let src = root.join("src");
            fs::create_dir_all(&src).unwrap();
            let manifest = root.join("Cargo.toml");
            write_if_changed(
                &manifest,
                "[package]\nname = \"protocol-fake-runner\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            );
            write_if_changed(&src.join("main.rs"), FAKE_RUNNER_MAIN);

            let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("protocol-fake-runner-target");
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

    fn prepare_cache(cache: &Path) {
        let sessions = cache.join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let fingerprint = hex::encode(Sha256::digest(TEST_SESSION.as_bytes()));
        fs::write(
            sessions.join(format!("{fingerprint}.txt")),
            TEST_ACCOUNT_ID.to_string(),
        )
        .unwrap();
        let inputs = cache
            .join("inputs")
            .join(TEST_ACCOUNT_ID.to_string())
            .join("2025");
        fs::create_dir_all(&inputs).unwrap();
        fs::write(inputs.join("7.txt"), "synthetic-answer-day-7").unwrap();
        fs::write(inputs.join("8.txt"), "synthetic-answer-day-8").unwrap();
    }

    fn run_child(case: &str, envs: &[(&str, &str)]) {
        static RUN_LOCK: Mutex<()> = Mutex::new(());
        let _guard = RUN_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let manifest = fake_runner_manifest();
        let directory = tempdir().unwrap();
        let cache = directory.path().join("cache");
        prepare_cache(&cache);

        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("protocol-fake-runner-target");
        let mut command = Command::new(env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "host_protocol::host_protocol_child",
                "--nocapture",
            ])
            .env("AOC_PROTOCOL_CASE", case)
            .env("AOC_PROTOCOL_MANIFEST", manifest)
            .env("AOC_TOOLKIT_CACHE_DIR", &cache)
            .env("SESSION_ID", TEST_SESSION)
            .env("AOC_TOOLKIT_RUNNER_REPORT_FILE", "leaked")
            .env("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE", "leaked")
            .env("AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS", "1")
            .env("CARGO_TARGET_DIR", &target)
            .env("CARGO_NET_OFFLINE", "true")
            .env("HTTP_PROXY", "http://127.0.0.1:9")
            .env("HTTPS_PROXY", "http://127.0.0.1:9");
        for (key, value) in envs {
            command.env(key, value);
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "case `{case}` failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }

    fn test_project(root: &Path, manifest: &Path) -> Project {
        let config: ProjectConfig = toml::from_str(&format!(
            "schema_version = 1\n\n[project]\nlanguage = \"rust\"\nsolutions = \"src\"\n\n[runner]\nmanifest = {:?}\nprofile = \"dev\"\n",
            manifest.to_str().unwrap()
        ))
        .unwrap();
        Project {
            root: root.to_path_buf(),
            config,
        }
    }

    fn assert_valid_execution(
        execution: &aoc_toolkit::application::benchmark::BenchmarkExecution,
        phases: &[BenchmarkPhase],
    ) {
        assert!(!execution.is_success());
        assert_eq!(
            phases,
            &[
                BenchmarkPhase::Planning,
                BenchmarkPhase::PreparingInputs,
                BenchmarkPhase::Running {
                    parts: 4,
                    iterations: 3,
                    warmup: 1,
                },
            ]
        );
        assert!(matches!(
            execution.days[0].outcome,
            BenchmarkDayOutcome::Measured { ref parts }
                if matches!(parts[0].outcome, BenchmarkPartOutcome::Completed { .. })
                    && matches!(parts[1].outcome, BenchmarkPartOutcome::Failed(_))
        ));
        assert!(matches!(
            execution.days[1].outcome,
            BenchmarkDayOutcome::InputFailed { .. }
        ));
    }

    #[test]
    fn host_protocol_child() {
        let Ok(case) = env::var("AOC_PROTOCOL_CASE") else {
            return;
        };
        let manifest = PathBuf::from(env::var_os("AOC_PROTOCOL_MANIFEST").unwrap());
        let root = tempdir().unwrap();
        let project = test_project(root.path(), &manifest);
        let request = BenchmarkRequest::new(
            RunOptions {
                year: Some(2025),
                all: true,
                ..RunOptions::default()
            },
            3,
            1,
        )
        .unwrap();
        let cancelled = AtomicBool::new(false);
        let mut phases = Vec::new();
        let result = execute(&project, &request, &cancelled, &mut |phase| {
            phases.push(phase);
        });

        match case.as_str() {
            "exact_protocol_and_valid_execution" => {
                assert_valid_execution(&result.unwrap(), &phases);
            }
            "exit_0_failed_part" | "exit_0_input_failed" => {
                assert!(
                    matches!(
                        result,
                        Err(BenchmarkError::InconsistentExitStatus {
                            exit_code: 0,
                            has_failures: true,
                        })
                    ),
                    "unexpected result: {result:?}"
                );
            }
            "exit_1_all_success" => {
                assert!(matches!(
                    result,
                    Err(BenchmarkError::InconsistentExitStatus {
                        exit_code: 1,
                        has_failures: false,
                    })
                ));
            }
            "missing_report_exit_0" => {
                assert!(matches!(
                    result,
                    Err(BenchmarkError::MissingReport { status, .. }) if status.code() == Some(0)
                ));
            }
            "missing_report_exit_1" => {
                assert!(matches!(
                    result,
                    Err(BenchmarkError::MissingReport { status, .. }) if status.code() == Some(1)
                ));
            }
            "legacy_runner" => {
                assert!(matches!(
                    result,
                    Err(BenchmarkError::RunnerLacksBenchmarkSupport)
                ));
            }
            "non_legacy_exit_2" => {
                assert!(matches!(
                    result,
                    Err(BenchmarkError::RunnerExit { status, .. }) if status.code() == Some(2)
                ));
            }
            "invalid_report_schema" => {
                assert!(
                    matches!(
                        result,
                        Err(BenchmarkError::InvalidReport(
                            BenchmarkReportError::UnsupportedSchema { version: 2 }
                        ))
                    ),
                    "unexpected result: {result:?}"
                );
            }
            other => panic!("unknown protocol case: {other}"),
        }
    }

    #[test]
    fn verifies_exact_runner_protocol_and_valid_execution() {
        let log_dir = tempdir().unwrap();
        let plan_args_log = log_dir.path().join("plan_args.txt");
        let bench_args_log = log_dir.path().join("bench_args.txt");
        let env_log = log_dir.path().join("env.txt");
        run_child(
            "exact_protocol_and_valid_execution",
            &[
                ("FAKE_RUNNER_REPORT", super::VALID_REPORT),
                ("FAKE_RUNNER_EXIT_CODE", "1"),
                ("FAKE_RUNNER_PLAN_ARGS_LOG", plan_args_log.to_str().unwrap()),
                (
                    "FAKE_RUNNER_BENCH_ARGS_LOG",
                    bench_args_log.to_str().unwrap(),
                ),
                ("FAKE_RUNNER_ENV_LOG", env_log.to_str().unwrap()),
            ],
        );

        let plan_args = fs::read_to_string(&plan_args_log).unwrap();
        assert_eq!(
            plan_args.lines().collect::<Vec<_>>(),
            ["run", "--year", "2025", "--all", "--plan"]
        );

        let bench_args = fs::read_to_string(&bench_args_log).unwrap();
        let bench_lines: Vec<_> = bench_args.lines().collect();
        assert_eq!(
            &bench_lines[..bench_lines.len() - 1],
            [
                "bench",
                "--year",
                "2025",
                "--all",
                "--iterations",
                "3",
                "--warmup",
                "1",
                "--input-dir"
            ]
        );
        assert!(bench_lines.last().unwrap().ends_with("456"));

        let env_contents = fs::read_to_string(&env_log).unwrap();
        for expected_line in [
            "SESSION_ID=false",
            "AOC_TOOLKIT_RUNNER_REPORT_FILE=false",
            "AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE=false",
            "AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS=false",
        ] {
            assert!(
                env_contents.lines().any(|line| line == expected_line),
                "{env_contents}"
            );
        }
        assert!(
            env_contents
                .lines()
                .any(|line| line.starts_with("REPORT_FILE=") && line.ends_with("benchmark.json")),
            "{env_contents}"
        );
    }

    #[test]
    fn rejects_exit_zero_with_failed_part() {
        let mut wire = super::valid_wire_report();
        wire["days"][1] = serde_json::json!({
            "year": 2025,
            "day": 8,
            "outcome": {
                "status": "measured",
                "parts": [
                    {
                        "part": 1,
                        "outcome": {
                            "status": "completed",
                            "parse_ns": [1, 2, 3],
                            "execute_ns": [4, 5, 6]
                        }
                    },
                    {
                        "part": 2,
                        "outcome": {
                            "status": "completed",
                            "parse_ns": [1, 2, 3],
                            "execute_ns": [4, 5, 6]
                        }
                    }
                ]
            }
        });
        let report = serde_json::to_string(&wire).unwrap();
        run_child(
            "exit_0_failed_part",
            &[
                ("FAKE_RUNNER_REPORT", &report),
                ("FAKE_RUNNER_EXIT_CODE", "0"),
            ],
        );
    }

    #[test]
    fn rejects_exit_zero_with_input_failed_day() {
        run_child(
            "exit_0_input_failed",
            &[
                ("FAKE_RUNNER_REPORT", super::VALID_REPORT),
                ("FAKE_RUNNER_EXIT_CODE", "0"),
            ],
        );
    }

    #[test]
    fn rejects_exit_one_with_all_success_report() {
        let report = serde_json::json!({
            "schema_version": 1,
            "iterations": 3,
            "warmup": 1,
            "days": [
                {
                    "year": 2025,
                    "day": 7,
                    "outcome": {
                        "status": "measured",
                        "parts": [
                            {
                                "part": 1,
                                "outcome": {
                                    "status": "completed",
                                    "parse_ns": [1, 2, 3],
                                    "execute_ns": [4, 5, 6]
                                }
                            },
                            {
                                "part": 2,
                                "outcome": {
                                    "status": "completed",
                                    "parse_ns": [1, 2, 3],
                                    "execute_ns": [4, 5, 6]
                                }
                            }
                        ]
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
                                    "parse_ns": [1, 2, 3],
                                    "execute_ns": [4, 5, 6]
                                }
                            },
                            {
                                "part": 2,
                                "outcome": {
                                    "status": "completed",
                                    "parse_ns": [1, 2, 3],
                                    "execute_ns": [4, 5, 6]
                                }
                            }
                        ]
                    }
                }
            ]
        })
        .to_string();
        run_child(
            "exit_1_all_success",
            &[
                ("FAKE_RUNNER_REPORT", &report),
                ("FAKE_RUNNER_EXIT_CODE", "1"),
            ],
        );
    }

    #[test]
    fn rejects_missing_report_for_exit_zero_and_one() {
        for (case, code) in [
            ("missing_report_exit_0", "0"),
            ("missing_report_exit_1", "1"),
        ] {
            run_child(
                case,
                &[
                    ("FAKE_RUNNER_WRITE_REPORT", "0"),
                    ("FAKE_RUNNER_EXIT_CODE", code),
                ],
            );
        }
    }

    #[test]
    fn detects_legacy_runner_only_for_exact_clap_diagnostic_without_report() {
        run_child(
            "legacy_runner",
            &[
                ("FAKE_RUNNER_WRITE_REPORT", "0"),
                ("FAKE_RUNNER_EXIT_CODE", "2"),
                (
                    "FAKE_RUNNER_STDERR",
                    "error: unrecognized subcommand 'bench'\n\nUsage: runner <COMMAND>",
                ),
            ],
        );
        run_child(
            "non_legacy_exit_2",
            &[
                ("FAKE_RUNNER_REPORT", super::VALID_REPORT),
                ("FAKE_RUNNER_EXIT_CODE", "2"),
                (
                    "FAKE_RUNNER_STDERR",
                    "error: unrecognized subcommand 'bench'",
                ),
            ],
        );
    }

    #[test]
    fn propagates_typed_invalid_report_error_through_host() {
        let mut wire = super::valid_wire_report();
        wire["schema_version"] = serde_json::json!(2);
        let report = serde_json::to_string(&wire).unwrap();
        run_child(
            "invalid_report_schema",
            &[
                ("FAKE_RUNNER_REPORT", &report),
                ("FAKE_RUNNER_EXIT_CODE", "0"),
            ],
        );
    }
}
