use std::fmt::Write;

use crate::application::benchmark::{BenchmarkExecution, BenchmarkOutcome};
use crate::benchmark::BenchmarkFailureKind;

pub(crate) fn render(execution: &BenchmarkExecution) -> String {
    let mut output = format!(
        "Benchmark ({} measured, {} warmup iterations per part)\n\
         Timings exclude compilation, runner startup, and input I/O.\n",
        execution.options.iterations(),
        execution.options.warmup(),
    );
    let mut has_table = false;
    for day in &execution.days {
        if let BenchmarkOutcome::Completed { parts } = &day.outcome {
            if !has_table {
                let _ = writeln!(
                    output,
                    "\n{:<4}  {:>3}  {:>4}  {:<7}  {:>7}  {:>13}  {:>13}  {:>13}  {:>13}",
                    "Year", "Day", "Part", "Phase", "Samples", "Min", "Median", "Mean", "Max",
                );
                has_table = true;
            }
            for part in parts {
                for (phase, stats) in [("parse", part.parse), ("execute", part.execute)] {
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
        if let BenchmarkOutcome::Failed {
            part,
            kind,
            message,
        } = &day.outcome
        {
            if !has_failures {
                output.push_str("\nFailed days\n");
                has_failures = true;
            }
            let _ = write!(output, "{} Day {:02}", day.year, day.day);
            if let Some(part) = part {
                let _ = write!(output, " Part {part}");
            }
            let kind = match kind {
                BenchmarkFailureKind::Panic => "panic",
                BenchmarkFailureKind::Nondeterministic => "nondeterministic",
                BenchmarkFailureKind::Runner => "runner",
            };
            let _ = write!(output, " [{kind}] ");
            for character in message.chars() {
                if character.is_control() {
                    output.extend(character.escape_debug());
                } else {
                    output.push(character);
                }
            }
            output.push('\n');
        }
    }
    output
}

// Use whole ns below 1 us. Larger values use the largest applicable unit
// with three fractional digits, truncated so a value never rounds into the next unit.
fn duration(ns: u64) -> String {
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
    use crate::benchmark::{BenchmarkOptions, Statistics};

    #[test]
    fn renders_a_plain_text_table_and_lists_failed_days_separately() {
        let execution = BenchmarkExecution {
            options: BenchmarkOptions::new(3, 0).unwrap(),
            status: std::process::ExitStatus::default(),
            diagnostics: "unused synthetic stderr".into(),
            days: vec![
                BenchmarkDayResult {
                    year: 2024,
                    day: 7,
                    outcome: BenchmarkOutcome::Completed {
                        parts: vec![BenchmarkPartResult {
                            part: 2,
                            parse: Statistics::from_samples(&[10, 1_200, 2_001]).unwrap(),
                            execute: Statistics::from_samples(&[
                                1_001_000,
                                1_625_000,
                                1_250_000_000,
                            ])
                            .unwrap(),
                        }],
                    },
                },
                BenchmarkDayResult {
                    year: 2024,
                    day: 8,
                    outcome: BenchmarkOutcome::Failed {
                        part: Some(2),
                        kind: BenchmarkFailureKind::Panic,
                        message: "Synthetic panic\nnext line".into(),
                    },
                },
                BenchmarkDayResult {
                    year: 2024,
                    day: 9,
                    outcome: BenchmarkOutcome::Failed {
                        part: None,
                        kind: BenchmarkFailureKind::Runner,
                        message: "Synthetic missing input".into(),
                    },
                },
            ],
        };
        let expected = concat!(
            "Benchmark (3 measured, 0 warmup iterations per part)\n",
            "Timings exclude compilation, runner startup, and input I/O.\n",
            "\n",
            "Year  Day  Part  Phase    Samples            Min         Median           Mean            Max\n",
            "2024   07     2  parse          3          10 ns       1.200 us       1.070 us       2.001 us\n",
            "2024   07     2  execute        3       1.001 ms       1.625 ms     417.542 ms        1.250 s\n",
            "\n",
            "Failed days\n",
            "2024 Day 08 Part 2 [panic] Synthetic panic\\nnext line\n",
            "2024 Day 09 [runner] Synthetic missing input\n",
        );
        assert_eq!(render(&execution), expected);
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
