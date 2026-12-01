use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use clap::Parser;

use super::cli::Cli;
use super::commands::{Command, CommandResult};
use super::context::CommandContext;
use crate::benchmark::{
    BenchmarkFailure, BenchmarkOptions, BenchmarkReport, DayBenchmarkOutcome, ExpectedBenchmark,
    ExpectedBenchmarkDay, FailureKind, FailurePhase, FailureStage, PartBenchmarkOutcome,
};
use crate::core::{Day, Part, RegisteredDay, Registry};

const ANSWER: &str = "synthetic-benchmark-answer";
const PANIC_PAYLOAD: &str = "synthetic-sensitive-panic";

struct SyntheticSolver {
    input: String,
    part1_calls: &'static AtomicU32,
    part2_calls: &'static AtomicU32,
}

impl SyntheticSolver {
    fn new(
        constructions: &'static AtomicU32,
        part1_calls: &'static AtomicU32,
        part2_calls: &'static AtomicU32,
    ) -> Self {
        constructions.fetch_add(1, Ordering::Relaxed);
        Self {
            input: String::new(),
            part1_calls,
            part2_calls,
        }
    }

    fn answer(&self, calls: &AtomicU32) -> String {
        assert!(!self.input.is_empty(), "task requires parsed input");
        let call_index = calls.fetch_add(1, Ordering::Relaxed) + 1;
        if self.input == "alternating" {
            return format!("{ANSWER}-{call_index}");
        }
        ANSWER.to_owned()
    }
}

fn prepare_input(dir: &Path, day: u8, input: &str) {
    let year_dir = dir.join("2025");
    fs::create_dir_all(&year_dir).unwrap();
    fs::write(year_dir.join(format!("{day}.txt")), input).unwrap();
}

fn execute_bench(registry: &'static Registry, dir: &Path, args: &[&str]) -> CommandResult {
    let report = dir.join("report.json");
    Cli::try_parse_from(
        [
            "runner",
            "bench",
            "--input-dir",
            dir.to_str().unwrap(),
            "--report-file",
            report.to_str().unwrap(),
        ]
        .into_iter()
        .chain(args.iter().copied()),
    )
    .unwrap()
    .command
    .execute(&CommandContext { registry })
}

fn read_report(dir: &Path) -> BenchmarkReport {
    let json = fs::read_to_string(dir.join("report.json")).unwrap();
    assert!(!json.contains(ANSWER));
    assert!(!json.contains(PANIC_PAYLOAD));
    serde_json::from_str(&json).unwrap()
}

fn validate_report(
    report: &BenchmarkReport,
    iterations: u32,
    warmup: u32,
    days: &[u8],
    parts: &[Part],
) {
    report
        .validate(&ExpectedBenchmark {
            options: BenchmarkOptions::new(iterations, warmup).unwrap(),
            days: days
                .iter()
                .map(|&day| ExpectedBenchmarkDay {
                    year: 2025,
                    day,
                    parts: parts.to_vec(),
                })
                .collect(),
        })
        .unwrap();
}

fn assert_failure_text_safe(failure: &BenchmarkFailure) {
    let rendered = failure.to_string();
    assert!(!rendered.contains(ANSWER));
    assert!(!rendered.contains(PANIC_PAYLOAD));
}

#[test]
fn bench_parses_each_part_on_a_fresh_solver_and_excludes_warmup_samples() {
    static CONSTRUCTIONS: AtomicU32 = AtomicU32::new(0);
    static PART1_CALLS: AtomicU32 = AtomicU32::new(0);
    static PART2_CALLS: AtomicU32 = AtomicU32::new(0);

    struct TestSolver(SyntheticSolver);
    impl Default for TestSolver {
        fn default() -> Self {
            Self(SyntheticSolver::new(
                &CONSTRUCTIONS,
                &PART1_CALLS,
                &PART2_CALLS,
            ))
        }
    }
    impl Day for TestSolver {
        fn parse(&mut self, data: String) {
            assert!(
                self.0.input.is_empty(),
                "each parse requires a fresh solver"
            );
            self.0.input = data;
        }
        fn task1(&self) -> String {
            self.0.answer(self.0.part1_calls)
        }
        fn task2(&self) -> String {
            self.0.answer(self.0.part2_calls)
        }
    }

    static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<TestSolver>(2025, 1)];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "stable");
    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["-d", "1", "--iterations", "3", "--warmup", "2"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(result.is_success());
    let report = read_report(dir.path());
    assert!(!report.has_failures());
    validate_report(&report, 3, 2, &[1], &[Part::One, Part::Two]);
    assert_eq!(CONSTRUCTIONS.load(Ordering::Relaxed), 10);
    assert_eq!(PART1_CALLS.load(Ordering::Relaxed), 5);
    assert_eq!(PART2_CALLS.load(Ordering::Relaxed), 5);
}

#[test]
fn bench_can_measure_only_part_two_without_warmup() {
    static CONSTRUCTIONS: AtomicU32 = AtomicU32::new(0);
    static PART1_CALLS: AtomicU32 = AtomicU32::new(0);
    static PART2_CALLS: AtomicU32 = AtomicU32::new(0);

    struct TestSolver(SyntheticSolver);
    impl Default for TestSolver {
        fn default() -> Self {
            Self(SyntheticSolver::new(
                &CONSTRUCTIONS,
                &PART1_CALLS,
                &PART2_CALLS,
            ))
        }
    }
    impl Day for TestSolver {
        fn parse(&mut self, data: String) {
            self.0.input = data;
        }
        fn task1(&self) -> String {
            self.0.answer(self.0.part1_calls)
        }
        fn task2(&self) -> String {
            self.0.answer(self.0.part2_calls)
        }
    }

    static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<TestSolver>(2025, 5)];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 5, "stable");
    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["-p", "2", "--iterations", "2", "--warmup", "0"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(result.is_success());
    let report = read_report(dir.path());
    validate_report(&report, 2, 0, &[5], &[Part::Two]);
    assert_eq!(CONSTRUCTIONS.load(Ordering::Relaxed), 2);
    assert_eq!(PART1_CALLS.load(Ordering::Relaxed), 0);
    assert_eq!(PART2_CALLS.load(Ordering::Relaxed), 2);
}

#[test]
fn bench_part1_ok_part2_panics_in_execute_preserves_part1_samples() {
    static CONSTRUCTIONS: AtomicU32 = AtomicU32::new(0);
    static PART1_CALLS: AtomicU32 = AtomicU32::new(0);
    static PART2_CALLS: AtomicU32 = AtomicU32::new(0);

    struct TestSolver(SyntheticSolver);
    impl Default for TestSolver {
        fn default() -> Self {
            Self(SyntheticSolver::new(
                &CONSTRUCTIONS,
                &PART1_CALLS,
                &PART2_CALLS,
            ))
        }
    }
    impl Day for TestSolver {
        fn parse(&mut self, data: String) {
            self.0.input = data;
        }
        fn task1(&self) -> String {
            self.0.answer(self.0.part1_calls)
        }
        fn task2(&self) -> String {
            let call = PART2_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
            // Warmup = 1, Measured = 3 -> panic on measured iteration 2 (call 3).
            assert_ne!(call, 3, "{PANIC_PAYLOAD}");
            ANSWER.to_owned()
        }
    }

    static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<TestSolver>(2025, 1)];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "stable");
    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["-d", "1", "--iterations", "3", "--warmup", "1"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());

    let report = read_report(dir.path());
    validate_report(&report, 3, 1, &[1], &[Part::One, Part::Two]);
    assert!(report.has_failures());

    let DayBenchmarkOutcome::Measured { parts } = &report.days[0].outcome else {
        panic!("expected measured day");
    };
    assert!(matches!(
        &parts[0].outcome,
        PartBenchmarkOutcome::Completed {
            parse_ns,
            execute_ns,
        } if parse_ns.len() == 3 && execute_ns.len() == 3
    ));
    let expected_failure = BenchmarkFailure {
        stage: FailureStage::Execute,
        kind: FailureKind::Panic,
        phase: Some(FailurePhase::Measured),
        iteration: Some(2),
        completed_iterations: 1,
    };
    assert_eq!(
        parts[1].outcome,
        PartBenchmarkOutcome::Failed {
            failure: expected_failure,
        }
    );
    assert_failure_text_safe(&expected_failure);
}

#[test]
fn bench_part1_panics_still_measures_part2() {
    static CONSTRUCTIONS: AtomicU32 = AtomicU32::new(0);
    static PART1_CALLS: AtomicU32 = AtomicU32::new(0);
    static PART2_CALLS: AtomicU32 = AtomicU32::new(0);

    struct TestSolver(SyntheticSolver);
    impl Default for TestSolver {
        fn default() -> Self {
            Self(SyntheticSolver::new(
                &CONSTRUCTIONS,
                &PART1_CALLS,
                &PART2_CALLS,
            ))
        }
    }
    impl Day for TestSolver {
        fn parse(&mut self, data: String) {
            self.0.input = data;
        }
        fn task1(&self) -> String {
            PART1_CALLS.fetch_add(1, Ordering::Relaxed);
            panic!("{PANIC_PAYLOAD}");
        }
        fn task2(&self) -> String {
            self.0.answer(self.0.part2_calls)
        }
    }

    static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<TestSolver>(2025, 1)];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "stable");
    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["-d", "1", "--iterations", "2", "--warmup", "1"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());

    let report = read_report(dir.path());
    validate_report(&report, 2, 1, &[1], &[Part::One, Part::Two]);

    let DayBenchmarkOutcome::Measured { parts } = &report.days[0].outcome else {
        panic!("expected measured day");
    };
    assert_eq!(
        parts[0].outcome,
        PartBenchmarkOutcome::Failed {
            failure: BenchmarkFailure {
                stage: FailureStage::Execute,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Warmup),
                iteration: Some(1),
                completed_iterations: 0,
            },
        }
    );
    assert!(matches!(
        &parts[1].outcome,
        PartBenchmarkOutcome::Completed {
            parse_ns,
            execute_ns,
        } if parse_ns.len() == 2 && execute_ns.len() == 2
    ));
    assert_eq!(PART1_CALLS.load(Ordering::Relaxed), 1);
    assert_eq!(PART2_CALLS.load(Ordering::Relaxed), 3);
}

fn failed_part_outcome(
    stage: FailureStage,
    kind: FailureKind,
    phase: FailurePhase,
    iteration: u32,
    completed_iterations: u32,
) -> PartBenchmarkOutcome {
    PartBenchmarkOutcome::Failed {
        failure: BenchmarkFailure {
            stage,
            kind,
            phase: Some(phase),
            iteration: Some(iteration),
            completed_iterations,
        },
    }
}

#[test]
fn bench_records_construction_and_parse_panics_with_phase_and_iteration() {
    static CONSTRUCTIONS: AtomicU32 = AtomicU32::new(0);
    static PART2_PARSES: AtomicU32 = AtomicU32::new(0);

    struct ConstructionPanicSolver;
    impl Default for ConstructionPanicSolver {
        fn default() -> Self {
            let count = CONSTRUCTIONS.fetch_add(1, Ordering::Relaxed) + 1;
            // Part 1: warmup=2, measured=3 -> panic at measured iteration 2 (call 4).
            // Part 2: panics immediately on first construction (call 5).
            assert!(count != 4 && count != 5, "{PANIC_PAYLOAD}");
            Self
        }
    }
    impl Day for ConstructionPanicSolver {
        fn parse(&mut self, _data: String) {}
        fn task1(&self) -> String {
            ANSWER.to_owned()
        }
        fn task2(&self) -> String {
            ANSWER.to_owned()
        }
    }

    struct ParsePanicSolver;
    impl Default for ParsePanicSolver {
        fn default() -> Self {
            Self
        }
    }
    impl Day for ParsePanicSolver {
        fn parse(&mut self, _data: String) {
            let count = PART2_PARSES.fetch_add(1, Ordering::Relaxed) + 1;
            // Warmup=2 -> part 1 panics on warmup iteration 2 (call 2);
            // part 2 runs with warmup=2, measured=3 -> panics on measured iteration 3 (call 7).
            assert!(count != 2 && count != 7, "{PANIC_PAYLOAD}");
        }
        fn task1(&self) -> String {
            ANSWER.to_owned()
        }
        fn task2(&self) -> String {
            ANSWER.to_owned()
        }
    }

    static DAYS: &[RegisteredDay] = &[
        RegisteredDay::new::<ConstructionPanicSolver>(2025, 1),
        RegisteredDay::new::<ParsePanicSolver>(2025, 2),
    ];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "stable");
    prepare_input(dir.path(), 2, "stable");
    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["--all", "--iterations", "3", "--warmup", "2"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());

    let report = read_report(dir.path());
    validate_report(&report, 3, 2, &[1, 2], &[Part::One, Part::Two]);

    let DayBenchmarkOutcome::Measured { parts: day1_parts } = &report.days[0].outcome else {
        panic!("expected measured day 1");
    };
    assert_eq!(
        day1_parts[0].outcome,
        failed_part_outcome(
            FailureStage::Construction,
            FailureKind::Panic,
            FailurePhase::Measured,
            2,
            1,
        )
    );
    assert_eq!(
        day1_parts[1].outcome,
        failed_part_outcome(
            FailureStage::Construction,
            FailureKind::Panic,
            FailurePhase::Warmup,
            1,
            0,
        )
    );

    let DayBenchmarkOutcome::Measured { parts: day2_parts } = &report.days[1].outcome else {
        panic!("expected measured day 2");
    };
    assert_eq!(
        day2_parts[0].outcome,
        failed_part_outcome(
            FailureStage::Parse,
            FailureKind::Panic,
            FailurePhase::Warmup,
            2,
            0,
        )
    );
    assert_eq!(
        day2_parts[1].outcome,
        failed_part_outcome(
            FailureStage::Parse,
            FailureKind::Panic,
            FailurePhase::Measured,
            3,
            2,
        )
    );
}

#[test]
fn bench_detects_answer_mismatch_in_warmup_and_measured() {
    static PART1_CALLS: AtomicU32 = AtomicU32::new(0);
    static PART2_CALLS: AtomicU32 = AtomicU32::new(0);

    struct MismatchSolver;
    impl Default for MismatchSolver {
        fn default() -> Self {
            Self
        }
    }
    impl Day for MismatchSolver {
        fn parse(&mut self, _data: String) {}
        fn task1(&self) -> String {
            let call = PART1_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
            // Warmup = 2 -> changes on warmup iteration 2.
            if call == 2 {
                format!("{ANSWER}-drift")
            } else {
                ANSWER.to_owned()
            }
        }
        fn task2(&self) -> String {
            let call = PART2_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
            // Warmup = 2, measured = 3 -> changes on measured iteration 2 (call 4).
            if call == 4 {
                format!("{ANSWER}-drift")
            } else {
                ANSWER.to_owned()
            }
        }
    }

    static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<MismatchSolver>(2025, 1)];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "stable");
    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["-d", "1", "--iterations", "3", "--warmup", "2"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());

    let report = read_report(dir.path());
    validate_report(&report, 3, 2, &[1], &[Part::One, Part::Two]);

    let DayBenchmarkOutcome::Measured { parts } = &report.days[0].outcome else {
        panic!("expected measured day");
    };
    assert_eq!(
        parts[0].outcome,
        PartBenchmarkOutcome::Failed {
            failure: BenchmarkFailure {
                stage: FailureStage::Verification,
                kind: FailureKind::AnswerMismatch,
                phase: Some(FailurePhase::Warmup),
                iteration: Some(2),
                completed_iterations: 0,
            },
        }
    );
    assert_eq!(
        parts[1].outcome,
        PartBenchmarkOutcome::Failed {
            failure: BenchmarkFailure {
                stage: FailureStage::Verification,
                kind: FailureKind::AnswerMismatch,
                phase: Some(FailurePhase::Measured),
                iteration: Some(2),
                completed_iterations: 1,
            },
        }
    );
}

#[test]
fn bench_compares_the_first_measured_answer_to_the_warmup_answer() {
    static CONSTRUCTIONS: AtomicU32 = AtomicU32::new(0);
    static PART1_CALLS: AtomicU32 = AtomicU32::new(0);
    static PART2_CALLS: AtomicU32 = AtomicU32::new(0);

    struct TestSolver(SyntheticSolver);
    impl Default for TestSolver {
        fn default() -> Self {
            Self(SyntheticSolver::new(
                &CONSTRUCTIONS,
                &PART1_CALLS,
                &PART2_CALLS,
            ))
        }
    }
    impl Day for TestSolver {
        fn parse(&mut self, data: String) {
            self.0.input = data;
        }
        fn task1(&self) -> String {
            self.0.answer(self.0.part1_calls)
        }
        fn task2(&self) -> String {
            self.0.answer(self.0.part2_calls)
        }
    }

    static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<TestSolver>(2025, 1)];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "alternating");
    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["-d", "1", "-p", "2", "--iterations", "1", "--warmup", "1"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());
    let report = read_report(dir.path());
    validate_report(&report, 1, 1, &[1], &[Part::Two]);

    let DayBenchmarkOutcome::Measured { parts } = &report.days[0].outcome else {
        panic!("expected measured day");
    };
    assert_eq!(
        parts[0].outcome,
        PartBenchmarkOutcome::Failed {
            failure: BenchmarkFailure {
                stage: FailureStage::Verification,
                kind: FailureKind::AnswerMismatch,
                phase: Some(FailurePhase::Measured),
                iteration: Some(1),
                completed_iterations: 0,
            },
        }
    );
}

#[test]
fn bench_missing_or_empty_input_records_input_failed_and_continues_to_next_day() {
    static CONSTRUCTIONS: AtomicU32 = AtomicU32::new(0);
    static PART1_CALLS: AtomicU32 = AtomicU32::new(0);
    static PART2_CALLS: AtomicU32 = AtomicU32::new(0);

    struct TestSolver(SyntheticSolver);
    impl Default for TestSolver {
        fn default() -> Self {
            Self(SyntheticSolver::new(
                &CONSTRUCTIONS,
                &PART1_CALLS,
                &PART2_CALLS,
            ))
        }
    }
    impl Day for TestSolver {
        fn parse(&mut self, data: String) {
            self.0.input = data;
        }
        fn task1(&self) -> String {
            self.0.answer(self.0.part1_calls)
        }
        fn task2(&self) -> String {
            self.0.answer(self.0.part2_calls)
        }
    }

    static DAYS: &[RegisteredDay] = &[
        RegisteredDay::new::<TestSolver>(2025, 3),
        RegisteredDay::new::<TestSolver>(2025, 2),
        RegisteredDay::new::<TestSolver>(2025, 1),
    ];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, " \n");
    // Day 2 intentionally has no input file.
    prepare_input(dir.path(), 3, "stable");

    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["--all", "--iterations", "2", "--warmup", "1"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());

    let report = read_report(dir.path());
    validate_report(&report, 2, 1, &[1, 2, 3], &[Part::One, Part::Two]);

    let expected_input_failure = BenchmarkFailure {
        stage: FailureStage::Input,
        kind: FailureKind::InputUnavailable,
        phase: None,
        iteration: None,
        completed_iterations: 0,
    };
    assert_failure_text_safe(&expected_input_failure);

    for index in [0, 1] {
        assert_eq!(
            report.days[index].outcome,
            DayBenchmarkOutcome::InputFailed {
                failure: expected_input_failure,
            }
        );
    }
    let DayBenchmarkOutcome::Measured { parts } = &report.days[2].outcome else {
        panic!("expected measured day 3");
    };
    assert!(
        parts
            .iter()
            .all(|part| matches!(part.outcome, PartBenchmarkOutcome::Completed { .. }))
    );
}

#[test]
fn bench_rejects_out_of_range_options_before_constructing_a_solver() {
    static CONSTRUCTIONS: AtomicU32 = AtomicU32::new(0);
    static PART1_CALLS: AtomicU32 = AtomicU32::new(0);
    static PART2_CALLS: AtomicU32 = AtomicU32::new(0);

    struct TestSolver(SyntheticSolver);
    impl Default for TestSolver {
        fn default() -> Self {
            Self(SyntheticSolver::new(
                &CONSTRUCTIONS,
                &PART1_CALLS,
                &PART2_CALLS,
            ))
        }
    }
    impl Day for TestSolver {
        fn parse(&mut self, data: String) {
            self.0.input = data;
        }
        fn task1(&self) -> String {
            self.0.answer(self.0.part1_calls)
        }
        fn task2(&self) -> String {
            self.0.answer(self.0.part2_calls)
        }
    }

    static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<TestSolver>(2025, 5)];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 5, "stable");
    for (flag, value, range_end) in [
        ("--iterations", "0", "100000"),
        ("--iterations", "100001", "100000"),
        ("--warmup", "10001", "10000"),
    ] {
        let Err(error) = execute_bench(&REGISTRY, dir.path(), &[flag, value]) else {
            panic!("accepted {flag} {value}");
        };
        let message = error.to_string();
        assert!(message.contains(flag), "{message}");
        assert!(message.contains(range_end), "{message}");
    }
    assert_eq!(CONSTRUCTIONS.load(Ordering::Relaxed), 0);
    assert!(!dir.path().join("report.json").exists());
}

#[test]
fn bench_preserves_an_existing_report() {
    struct TestSolver;
    impl Default for TestSolver {
        fn default() -> Self {
            Self
        }
    }
    impl Day for TestSolver {
        fn parse(&mut self, _data: String) {}
        fn task1(&self) -> String {
            ANSWER.to_owned()
        }
        fn task2(&self) -> String {
            ANSWER.to_owned()
        }
    }

    static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<TestSolver>(2025, 5)];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 5, "stable");
    let path = dir.path().join("report.json");
    fs::write(&path, "preexisting report").unwrap();
    assert!(
        execute_bench(
            &REGISTRY,
            dir.path(),
            &["--iterations", "1", "--warmup", "0"]
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "preexisting report");
}

#[test]
fn bench_drop_panic_in_measured_phase_is_reported_as_teardown_and_isolated() {
    static PART2_CALLS: AtomicU32 = AtomicU32::new(0);

    #[derive(Default)]
    struct DropPanicSolver {
        panic_on_drop: Cell<bool>,
    }
    impl Drop for DropPanicSolver {
        fn drop(&mut self) {
            assert!(
                !self.panic_on_drop.get() || std::thread::panicking(),
                "{PANIC_PAYLOAD}"
            );
        }
    }
    impl Day for DropPanicSolver {
        fn parse(&mut self, _data: String) {}
        fn task1(&self) -> String {
            ANSWER.to_owned()
        }
        fn task2(&self) -> String {
            let call = PART2_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
            // Warmup = 1, measured = 3 -> panic on drop in measured iteration 2 (call 3).
            if call == 3 {
                self.panic_on_drop.set(true);
            }
            ANSWER.to_owned()
        }
    }

    #[derive(Default)]
    struct HealthySolver;
    impl Day for HealthySolver {
        fn parse(&mut self, _data: String) {}
        fn task1(&self) -> String {
            ANSWER.to_owned()
        }
        fn task2(&self) -> String {
            ANSWER.to_owned()
        }
    }

    static DAYS: &[RegisteredDay] = &[
        RegisteredDay::new::<DropPanicSolver>(2025, 1),
        RegisteredDay::new::<HealthySolver>(2025, 2),
    ];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "stable");
    prepare_input(dir.path(), 2, "stable");
    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["--all", "--iterations", "3", "--warmup", "1"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());

    let report = read_report(dir.path());
    validate_report(&report, 3, 1, &[1, 2], &[Part::One, Part::Two]);
    assert!(report.has_failures());

    let DayBenchmarkOutcome::Measured { parts: day1_parts } = &report.days[0].outcome else {
        panic!("expected measured day 1");
    };
    assert!(matches!(
        &day1_parts[0].outcome,
        PartBenchmarkOutcome::Completed {
            parse_ns,
            execute_ns,
        } if parse_ns.len() == 3 && execute_ns.len() == 3
    ));
    let expected_failure = BenchmarkFailure {
        stage: FailureStage::Teardown,
        kind: FailureKind::Panic,
        phase: Some(FailurePhase::Measured),
        iteration: Some(2),
        completed_iterations: 1,
    };
    assert_eq!(
        day1_parts[1].outcome,
        PartBenchmarkOutcome::Failed {
            failure: expected_failure,
        }
    );
    assert_failure_text_safe(&expected_failure);

    let DayBenchmarkOutcome::Measured { parts: day2_parts } = &report.days[1].outcome else {
        panic!("expected measured day 2");
    };
    for part in day2_parts {
        assert!(matches!(
            &part.outcome,
            PartBenchmarkOutcome::Completed {
                parse_ns,
                execute_ns,
            } if parse_ns.len() == 3 && execute_ns.len() == 3
        ));
    }
}

#[test]
fn bench_drop_panic_in_warmup_phase_is_reported_as_teardown() {
    #[derive(Default)]
    struct WarmupDropPanicSolver {
        panic_on_drop: Cell<bool>,
    }
    impl Drop for WarmupDropPanicSolver {
        fn drop(&mut self) {
            assert!(
                !self.panic_on_drop.get() || std::thread::panicking(),
                "{PANIC_PAYLOAD}"
            );
        }
    }
    impl Day for WarmupDropPanicSolver {
        fn parse(&mut self, _data: String) {}
        fn task1(&self) -> String {
            self.panic_on_drop.set(true);
            ANSWER.to_owned()
        }
        fn task2(&self) -> String {
            ANSWER.to_owned()
        }
    }

    static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<WarmupDropPanicSolver>(2025, 1)];
    static REGISTRY: Registry = Registry::new(&[DAYS]);

    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "stable");
    let result = execute_bench(
        &REGISTRY,
        dir.path(),
        &["-d", "1", "--iterations", "2", "--warmup", "1"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());

    let report = read_report(dir.path());
    validate_report(&report, 2, 1, &[1], &[Part::One, Part::Two]);

    let DayBenchmarkOutcome::Measured { parts } = &report.days[0].outcome else {
        panic!("expected measured day");
    };
    assert_eq!(
        parts[0].outcome,
        failed_part_outcome(
            FailureStage::Teardown,
            FailureKind::Panic,
            FailurePhase::Warmup,
            1,
            0,
        )
    );
    assert!(matches!(
        &parts[1].outcome,
        PartBenchmarkOutcome::Completed {
            parse_ns,
            execute_ns,
        } if parse_ns.len() == 2 && execute_ns.len() == 2
    ));
}
