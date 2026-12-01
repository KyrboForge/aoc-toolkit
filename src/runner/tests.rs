use std::cell::Cell;
use std::fs;
use std::path::Path;

use clap::Parser;

use super::cli::Cli;
use super::commands::{Command, CommandResult};
use super::context::CommandContext;
use crate::benchmark::{
    BenchmarkFailureKind, BenchmarkOptions, BenchmarkReport, DayBenchmarkOutcome,
    ExpectedBenchmark, ExpectedBenchmarkDay,
};
use crate::core::{Day, Part, RegisteredDay, Registry};

const ANSWER: &str = "synthetic-benchmark-answer";
const PANIC_PAYLOAD: &str = "synthetic-sensitive-panic";
static DAYS: &[RegisteredDay] = &[
    RegisteredDay::new::<SyntheticSolver>(2025, 5),
    RegisteredDay::new::<SyntheticSolver>(2025, 4),
    RegisteredDay::new::<SyntheticSolver>(2025, 3),
    RegisteredDay::new::<SyntheticSolver>(2025, 2),
    RegisteredDay::new::<SyntheticSolver>(2025, 1),
];
static REGISTRY: Registry = Registry::new(&[DAYS]);

thread_local! {
    static CONSTRUCTIONS: Cell<u32> = const { Cell::new(0) };
    static CALLS: Cell<[u32; 2]> = const { Cell::new([0, 0]) };
}

struct SyntheticSolver(String);

impl Default for SyntheticSolver {
    fn default() -> Self {
        CONSTRUCTIONS.with(|count| count.set(count.get() + 1));
        Self(String::new())
    }
}

impl SyntheticSolver {
    fn answer(&self, part: usize) -> String {
        assert!(!self.0.is_empty(), "task requires parsed input");
        let calls = CALLS.with(|count| {
            let mut calls = count.get();
            calls[part - 1] += 1;
            count.set(calls);
            calls[part - 1]
        });
        if self.0 == "alternating" {
            return format!("{ANSWER}-{calls}");
        }
        ANSWER.to_owned()
    }
}

impl Day for SyntheticSolver {
    fn parse(&mut self, data: String) {
        assert!(self.0.is_empty(), "each parse requires a fresh solver");
        assert_ne!(data, "panic in parse", "{PANIC_PAYLOAD}");
        self.0 = data;
    }

    fn task1(&self) -> String {
        self.answer(1)
    }

    fn task2(&self) -> String {
        assert_ne!(self.0, "panic in task", "{PANIC_PAYLOAD}");
        self.answer(2)
    }
}

fn prepare_input(dir: &Path, day: u8, input: &str) {
    let year_dir = dir.join("2025");
    fs::create_dir_all(&year_dir).unwrap();
    fs::write(year_dir.join(format!("{day}.txt")), input).unwrap();
}

fn execute_bench(dir: &Path, args: &[&str]) -> CommandResult {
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
    .execute(&CommandContext {
        registry: &REGISTRY,
    })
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

#[test]
fn bench_parses_each_part_on_a_fresh_solver_and_excludes_warmup_samples() {
    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "stable");
    let result = execute_bench(
        dir.path(),
        &["-d", "1", "--iterations", "3", "--warmup", "2"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(result.is_success());
    let report = read_report(dir.path());
    validate_report(&report, 3, 2, &[1], &[Part::One, Part::Two]);
    assert_eq!(CONSTRUCTIONS.with(Cell::get), 10);
    assert_eq!(CALLS.with(Cell::get), [5, 5]);
}

#[test]
fn bench_can_measure_only_part_two_without_warmup() {
    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 5, "stable");
    let result = execute_bench(
        dir.path(),
        &["-p", "2", "--iterations", "2", "--warmup", "0"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(result.is_success());
    let report = read_report(dir.path());
    validate_report(&report, 2, 0, &[5], &[Part::Two]);
    assert_eq!(CONSTRUCTIONS.with(Cell::get), 2);
    assert_eq!(CALLS.with(Cell::get), [0, 2]);
}

#[test]
fn bench_reports_failures_in_plan_order_and_continues() {
    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "panic in parse");
    prepare_input(dir.path(), 2, "panic in task");
    prepare_input(dir.path(), 3, " \n");
    prepare_input(dir.path(), 5, "stable");
    let result = execute_bench(dir.path(), &["--all", "--iterations", "2", "--warmup", "1"])
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());
    let report = read_report(dir.path());
    validate_report(&report, 2, 1, &[1, 2, 3, 4, 5], &[Part::One, Part::Two]);

    for (day, failure) in report.days.iter().zip([
        (Some(1), BenchmarkFailureKind::Panic),
        (Some(2), BenchmarkFailureKind::Panic),
        (None, BenchmarkFailureKind::Runner),
        (None, BenchmarkFailureKind::Runner),
    ]) {
        assert!(matches!(
            day.outcome,
            DayBenchmarkOutcome::Failed { part, kind, .. } if (part, kind) == failure
        ));
    }
    assert!(matches!(
        report.days[4].outcome,
        DayBenchmarkOutcome::Completed { .. }
    ));
}

#[test]
fn bench_compares_the_first_measured_answer_to_the_warmup_answer() {
    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 1, "alternating");
    let result = execute_bench(
        dir.path(),
        &["-d", "1", "-p", "2", "--iterations", "1", "--warmup", "1"],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!result.is_success());
    let report = read_report(dir.path());
    validate_report(&report, 1, 1, &[1], &[Part::Two]);
    assert!(matches!(
        report.days[0].outcome,
        DayBenchmarkOutcome::Failed {
            part: Some(2),
            kind: BenchmarkFailureKind::Nondeterministic,
            ..
        }
    ));
}

#[test]
fn bench_rejects_out_of_range_options_before_constructing_a_solver() {
    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 5, "stable");
    for (flag, value, range_end) in [
        ("--iterations", "0", "100000"),
        ("--iterations", "100001", "100000"),
        ("--warmup", "10001", "10000"),
    ] {
        let Err(error) = execute_bench(dir.path(), &[flag, value]) else {
            panic!("accepted {flag} {value}");
        };
        let message = error.to_string();
        assert!(message.contains(flag), "{message}");
        assert!(message.contains(range_end), "{message}");
    }
    assert_eq!(CONSTRUCTIONS.with(Cell::get), 0);
    assert!(!dir.path().join("report.json").exists());
}

#[test]
fn bench_preserves_an_existing_report() {
    let dir = tempfile::tempdir().unwrap();
    prepare_input(dir.path(), 5, "stable");
    let path = dir.path().join("report.json");
    fs::write(&path, "preexisting report").unwrap();
    assert!(execute_bench(dir.path(), &["--iterations", "1", "--warmup", "0"]).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "preexisting report");
}
