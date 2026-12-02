use std::fmt::Write;

use crate::application::benchmark::{
    BenchmarkDayOutcome, BenchmarkExecution, BenchmarkPartOutcome,
};
use crate::benchmark::{BenchmarkFailure, FailureKind, FailureStage};

pub(crate) fn render(execution: &BenchmarkExecution) -> String {
    let mut output = format!(
        "Benchmark ({} measured, {} warmup iterations per part)\n\
         Timings exclude compilation, runner startup, and input I/O.\n",
        execution.options.iterations(),
        execution.options.warmup(),
    );
    let mut has_table = false;
    for day in &execution.days {
        if let BenchmarkDayOutcome::Measured { parts } = &day.outcome {
            for part in parts {
                let BenchmarkPartOutcome::Completed { parse, execute } = part.outcome else {
                    continue;
                };
                if !has_table {
                    let _ = writeln!(
                        output,
                        "\n{:<4}  {:>3}  {:>4}  {:<7}  {:>7}  {:>13}  {:>13}  {:>13}  {:>13}",
                        "Year", "Day", "Part", "Phase", "Samples", "Min", "Median", "Mean", "Max",
                    );
                    has_table = true;
                }
                for (phase, stats) in [("parse", parse), ("execute", execute)] {
                    let _ = writeln!(
                        output,
                        "{:<4}   {:02}  {:>4}  {phase:<7}  {:>7}  {:>13}  {:>13}  {:>13}  {:>13}",
                        day.year,
                        day.day,
                        part.part,
                        stats.samples,
                        duration(stats.min_ns),
                        duration(stats.median_ns),
                        duration(stats.mean_ns),
                        duration(stats.max_ns),
                    );
                }
            }
        }
    }

    let mut has_failures = false;
    for day in &execution.days {
        match &day.outcome {
            BenchmarkDayOutcome::Measured { parts } => {
                for part in parts {
                    let BenchmarkPartOutcome::Failed(failure) = part.outcome else {
                        continue;
                    };
                    ensure_failures_header(&mut output, &mut has_failures);
                    let _ = write!(
                        output,
                        "{} Day {:02}  part {}  failed: ",
                        day.year, day.day, part.part
                    );
                    write_failure(&mut output, failure);
                    output.push('\n');
                }
            }
            BenchmarkDayOutcome::InputFailed { parts, failure } => {
                ensure_failures_header(&mut output, &mut has_failures);
                let _ = write!(output, "{} Day {:02}  ", day.year, day.day);
                write_part_list(&mut output, parts);
                output.push_str("  failed: ");
                write_failure(&mut output, *failure);
                output.push('\n');
            }
        }
    }

    let summary = execution.summary();
    let part_word = if summary.requested_parts == 1 {
        "part"
    } else {
        "parts"
    };
    if summary.failed_parts == 0 && summary.failed_days == 0 {
        let _ = writeln!(
            output,
            "\nSummary: {} of {} {part_word} completed",
            summary.completed_parts, summary.requested_parts,
        );
    } else {
        let day_word = if summary.failed_days == 1 {
            "day"
        } else {
            "days"
        };
        let _ = writeln!(
            output,
            "\nSummary: {} of {} {part_word} completed, {} failed ({} {day_word} affected)",
            summary.completed_parts,
            summary.requested_parts,
            summary.failed_parts,
            summary.failed_days,
        );
    }
    output
}

fn ensure_failures_header(output: &mut String, has_failures: &mut bool) {
    if !*has_failures {
        output.push_str("\nFailures\n");
        *has_failures = true;
    }
}

fn write_part_list(output: &mut String, parts: &[u8]) {
    match parts {
        [] => output.push_str("no parts"),
        [part] => {
            let _ = write!(output, "part {part}");
        }
        [first, rest @ ..] => {
            let _ = write!(output, "parts {first}");
            for part in rest {
                let _ = write!(output, ", {part}");
            }
        }
    }
}

fn write_failure(output: &mut String, failure: BenchmarkFailure) {
    if failure.stage == FailureStage::Input && failure.kind == FailureKind::InputUnavailable {
        output.push_str("input unavailable");
        return;
    }

    let kind = match failure.kind {
        FailureKind::Panic => "panic",
        FailureKind::AnswerMismatch => "answer mismatch",
        FailureKind::InputUnavailable => "input unavailable",
        FailureKind::Internal => "internal error",
    };
    let _ = write!(output, "{} {kind}", failure.stage);
    match (failure.phase, failure.iteration) {
        (Some(phase), Some(iteration)) => {
            let _ = write!(output, " in {phase} iteration {iteration}");
        }
        (Some(phase), None) => {
            let _ = write!(output, " in {phase}");
        }
        (None, Some(iteration)) => {
            let _ = write!(output, " in iteration {iteration}");
        }
        (None, None) => {}
    }
    if failure.phase.is_some() {
        let iter_word = if failure.completed_iterations == 1 {
            "iteration"
        } else {
            "iterations"
        };
        let _ = write!(
            output,
            " ({} measured {iter_word} completed)",
            failure.completed_iterations
        );
    }
}

// Use whole ns below 1 us. Larger values use the largest applicable unit
// with three fractional digits, truncated so a value never rounds into the next unit.
pub(super) fn duration(ns: u64) -> String {
    duration_u128(u128::from(ns))
}

pub(super) fn duration_u128(ns: u128) -> String {
    let (unit, suffix) = match ns {
        0..=999 => return format!("{ns} ns"),
        1_000..=999_999 => (1_000, "us"),
        1_000_000..=999_999_999 => (1_000_000, "ms"),
        _ => (1_000_000_000, "s"),
    };
    let fraction = (ns % unit) / (unit / 1000);
    format!("{}.{fraction:03} {suffix}", ns / unit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::benchmark::{BenchmarkDayResult, BenchmarkPartResult};
    use crate::benchmark::{BenchmarkOptions, FailurePhase, Statistics};

    #[test]
    fn renders_mixed_part_results_and_day_failures_with_summary() {
        let execution = BenchmarkExecution {
            options: BenchmarkOptions::new(3, 1).unwrap(),
            status: std::process::ExitStatus::default(),
            diagnostics: "unused synthetic stderr".into(),
            days: vec![
                BenchmarkDayResult {
                    year: 2024,
                    day: 7,
                    outcome: BenchmarkDayOutcome::Measured {
                        parts: vec![
                            BenchmarkPartResult {
                                part: 1,
                                outcome: BenchmarkPartOutcome::Completed {
                                    parse: Statistics::from_samples(&[10, 1_200, 2_001]).unwrap(),
                                    execute: Statistics::from_samples(&[
                                        1_001_000,
                                        1_625_000,
                                        1_250_000_000,
                                    ])
                                    .unwrap(),
                                },
                            },
                            BenchmarkPartResult {
                                part: 2,
                                outcome: BenchmarkPartOutcome::Failed(BenchmarkFailure {
                                    stage: FailureStage::Execute,
                                    kind: FailureKind::Panic,
                                    phase: Some(FailurePhase::Measured),
                                    iteration: Some(2),
                                    completed_iterations: 1,
                                }),
                            },
                        ],
                    },
                },
                BenchmarkDayResult {
                    year: 2024,
                    day: 8,
                    outcome: BenchmarkDayOutcome::Measured {
                        parts: vec![BenchmarkPartResult {
                            part: 1,
                            outcome: BenchmarkPartOutcome::Failed(BenchmarkFailure {
                                stage: FailureStage::Verification,
                                kind: FailureKind::AnswerMismatch,
                                phase: Some(FailurePhase::Warmup),
                                iteration: Some(1),
                                completed_iterations: 0,
                            }),
                        }],
                    },
                },
                BenchmarkDayResult {
                    year: 2024,
                    day: 9,
                    outcome: BenchmarkDayOutcome::InputFailed {
                        parts: vec![1, 2],
                        failure: BenchmarkFailure {
                            stage: FailureStage::Input,
                            kind: FailureKind::InputUnavailable,
                            phase: None,
                            iteration: None,
                            completed_iterations: 0,
                        },
                    },
                },
            ],
        };
        let expected = concat!(
            "Benchmark (3 measured, 1 warmup iterations per part)\n",
            "Timings exclude compilation, runner startup, and input I/O.\n",
            "\n",
            "Year  Day  Part  Phase    Samples            Min         Median           Mean            Max\n",
            "2024   07     1  parse          3          10 ns       1.200 us       1.070 us       2.001 us\n",
            "2024   07     1  execute        3       1.001 ms       1.625 ms     417.542 ms        1.250 s\n",
            "\n",
            "Failures\n",
            "2024 Day 07  part 2  failed: execute panic in measured iteration 2 (1 measured iteration completed)\n",
            "2024 Day 08  part 1  failed: verification answer mismatch in warmup iteration 1 (0 measured iterations completed)\n",
            "2024 Day 09  parts 1, 2  failed: input unavailable\n",
            "\n",
            "Summary: 1 of 5 parts completed, 4 failed (3 days affected)\n",
        );
        assert_eq!(render(&execution), expected);
    }

    #[test]
    fn renders_all_successful_execution_with_summary() {
        let execution = BenchmarkExecution {
            options: BenchmarkOptions::new(2, 0).unwrap(),
            status: std::process::ExitStatus::default(),
            diagnostics: String::new(),
            days: vec![BenchmarkDayResult {
                year: 2024,
                day: 1,
                outcome: BenchmarkDayOutcome::Measured {
                    parts: vec![BenchmarkPartResult {
                        part: 1,
                        outcome: BenchmarkPartOutcome::Completed {
                            parse: Statistics::from_samples(&[5, 7]).unwrap(),
                            execute: Statistics::from_samples(&[10, 20]).unwrap(),
                        },
                    }],
                },
            }],
        };
        let expected = concat!(
            "Benchmark (2 measured, 0 warmup iterations per part)\n",
            "Timings exclude compilation, runner startup, and input I/O.\n",
            "\n",
            "Year  Day  Part  Phase    Samples            Min         Median           Mean            Max\n",
            "2024   01     1  parse          2           5 ns           6 ns           6 ns           7 ns\n",
            "2024   01     1  execute        2          10 ns          15 ns          15 ns          20 ns\n",
            "\n",
            "Summary: 1 of 1 part completed\n",
        );
        assert_eq!(render(&execution), expected);
    }

    #[test]
    fn renders_teardown_panic_failure_line() {
        let mut rendered = String::new();
        write_failure(
            &mut rendered,
            BenchmarkFailure {
                stage: FailureStage::Teardown,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Measured),
                iteration: Some(2),
                completed_iterations: 1,
            },
        );
        assert_eq!(
            rendered,
            "teardown panic in measured iteration 2 (1 measured iteration completed)"
        );
    }

    #[test]
    fn duration_units_use_deterministic_thresholds_and_precision() {
        for (ns, expected) in [
            (0, "0 ns"),
            (999, "999 ns"),
            (1_000, "1.000 us"),
            (999_999, "999.999 us"),
            (1_234_999, "1.234 ms"),
            (1_000_000_000, "1.000 s"),
        ] {
            assert_eq!(duration(ns), expected);
        }
    }
}
