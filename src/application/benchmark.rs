use std::collections::HashSet;
use std::io;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};

use super::run::{RunError, RunOptions, RunOptionsError, decode_plan, prepare_inputs};
use crate::benchmark::{
    BenchmarkFailureKind, BenchmarkOptions, BenchmarkOptionsError, BenchmarkReport,
    BenchmarkReportError, DayBenchmark, DayBenchmarkOutcome, ExpectedBenchmark,
    ExpectedBenchmarkDay, Statistics, StatisticsError,
};
use crate::core::Part;
use crate::project::{Language, Project};
use crate::{ClientError, adapters};

/// A validated benchmark selection and iteration counts.
#[derive(Debug, Default, Clone, Copy)]
pub struct BenchmarkRequest {
    selection: RunOptions,
    options: BenchmarkOptions,
}

impl BenchmarkRequest {
    /// Validates a benchmark request before project discovery or execution.
    ///
    /// # Errors
    ///
    /// Returns an error if the selectors conflict or the counts are outside their bounds.
    pub fn new(
        selection: RunOptions,
        iterations: u32,
        warmup: u32,
    ) -> Result<Self, BenchmarkError> {
        selection.validate()?;
        let options = BenchmarkOptions::new(iterations, warmup)?;
        Ok(Self { selection, options })
    }
}

/// Validated benchmark results in plan order.
#[derive(Debug)]
pub struct BenchmarkExecution {
    pub options: BenchmarkOptions,
    pub status: ExitStatus,
    pub days: Vec<BenchmarkDayResult>,
    pub diagnostics: String,
}

impl BenchmarkExecution {
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status.success()
            && self
                .days
                .iter()
                .all(|day| matches!(day.outcome, BenchmarkOutcome::Completed { .. }))
    }
}

#[derive(Debug)]
pub struct BenchmarkDayResult {
    pub year: u16,
    pub day: u8,
    pub outcome: BenchmarkOutcome,
}

#[derive(Debug)]
pub enum BenchmarkOutcome {
    Completed {
        parts: Vec<BenchmarkPartResult>,
    },
    Failed {
        part: Option<u8>,
        kind: BenchmarkFailureKind,
        message: String,
    },
}

#[derive(Debug)]
pub struct BenchmarkPartResult {
    pub part: u8,
    pub parse: Statistics,
    pub execute: Statistics,
}

#[derive(Debug, thiserror::Error)]
pub enum BenchmarkError {
    #[error(transparent)]
    InvalidSelection(#[from] RunOptionsError),
    #[error(transparent)]
    InvalidOptions(#[from] BenchmarkOptionsError),
    #[error("Failed to execute benchmark planning: {0}")]
    PlanProcess(#[source] io::Error),
    #[error(transparent)]
    InvalidPlan(RunError),
    #[error("Benchmark planning exited with {status}\n{diagnostics}")]
    PlanExit {
        status: ExitStatus,
        diagnostics: String,
    },
    #[error(transparent)]
    Inputs(#[from] ClientError),
    #[error("Failed to execute benchmark runner: {0}")]
    RunnerProcess(#[source] io::Error),
    #[error("Benchmark was cancelled")]
    Cancelled,
    #[error(
        "Upgrade this project's runner or aoc-toolkit dependency to a version that supports aoc bench. \
         Benchmarking does not fall back to repeated aoc run executions."
    )]
    RunnerLacksBenchmarkSupport,
    #[error("Benchmark runner wrote no report ({status})\n{diagnostics}")]
    MissingReport {
        status: ExitStatus,
        diagnostics: String,
    },
    #[error("Cannot read benchmark runner report: {0}")]
    ReadReport(#[source] io::Error),
    #[error("Benchmark runner report exceeds {limit} bytes")]
    ReportTooLarge { limit: u64 },
    #[error("Cannot decode benchmark runner report: {0}")]
    DecodeReport(#[source] serde_json::Error),
    #[error(transparent)]
    InvalidReport(#[from] BenchmarkReportError),
    #[error("Cannot summarize benchmark timings: {0}")]
    InvalidStatistics(#[from] StatisticsError),
    #[error("Benchmark runner exited with {status}\n{diagnostics}")]
    RunnerExit {
        status: ExitStatus,
        diagnostics: String,
    },
}

/// Plans a benchmark, prepares its inputs, and summarizes the local runner's report.
///
/// A pending input request completes before cancellation takes effect.
///
/// # Errors
///
/// Returns an error if planning, input preparation, or execution fails, if the
/// runner report is missing or invalid, or if cancellation is observed.
pub fn execute(
    project: &Project,
    request: &BenchmarkRequest,
    cancelled: &AtomicBool,
) -> Result<BenchmarkExecution, BenchmarkError> {
    let output = match project.config.project.language {
        Language::Rust => adapters::rust::plan_cancellable(project, &request.selection, cancelled),
    }
    .map_err(BenchmarkError::PlanProcess)?
    .ok_or(BenchmarkError::Cancelled)?;
    if cancelled.load(Ordering::Relaxed) {
        return Err(BenchmarkError::Cancelled);
    }
    if !output.status.success() {
        return Err(BenchmarkError::PlanExit {
            status: output.status,
            diagnostics: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    let days = decode_plan(&output.stdout).map_err(BenchmarkError::InvalidPlan)?;
    let expected = expected_benchmark(&days, request).map_err(BenchmarkError::InvalidPlan)?;
    let inputs = prepare_inputs(&days, Some(cancelled))?.ok_or(BenchmarkError::Cancelled)?;

    let limit = report_limit(&expected);
    let output = match project.config.project.language {
        Language::Rust => adapters::rust::benchmark(
            project,
            &request.selection,
            request.options,
            inputs.account_root(),
            limit,
            cancelled,
        ),
    }
    .map_err(BenchmarkError::RunnerProcess)?
    .ok_or(BenchmarkError::Cancelled)?;
    if cancelled.load(Ordering::Relaxed) {
        return Err(BenchmarkError::Cancelled);
    }
    decode_execution(
        output.status,
        output.report,
        String::from_utf8_lossy(&output.stderr).into_owned(),
        &expected,
        limit,
    )
}

fn expected_benchmark(
    days: &[(usize, usize)],
    request: &BenchmarkRequest,
) -> Result<ExpectedBenchmark, RunError> {
    let parts = match request.selection.part {
        Some(part) => vec![Part::try_from(part).map_err(|_| RunOptionsError::InvalidPart)?],
        None => vec![Part::One, Part::Two],
    };
    let mut seen = HashSet::new();
    let days = days
        .iter()
        .map(|&(year, day)| {
            if !seen.insert((year, day)) {
                return Err(RunError::InvalidPlanDays);
            }
            Ok(ExpectedBenchmarkDay {
                year: u16::try_from(year).map_err(|_| RunError::InvalidPlanDays)?,
                day: u8::try_from(day).map_err(|_| RunError::InvalidPlanDays)?,
                parts: parts.clone(),
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(ExpectedBenchmark {
        options: request.options,
        days,
    })
}

fn report_limit(expected: &ExpectedBenchmark) -> u64 {
    // Budget the schema header, day/part fields, and escaped failure messages.
    // Each sample has at most 16 digits. Allow a comma and indentation as well.
    let samples_per_part = 2 * u64::from(expected.options.iterations());
    256 + expected
        .days
        .iter()
        .map(|day| 2048 + 32 * samples_per_part * day.parts.len() as u64)
        .sum::<u64>()
}

fn decode_execution(
    status: ExitStatus,
    report: io::Result<Option<Vec<u8>>>,
    diagnostics: String,
    expected: &ExpectedBenchmark,
    limit: u64,
) -> Result<BenchmarkExecution, BenchmarkError> {
    if !matches!(status.code(), Some(0 | 1)) {
        if status.code() == Some(2)
            && matches!(report, Ok(None))
            && diagnostics
                .lines()
                .any(|line| line.trim() == "error: unrecognized subcommand 'bench'")
        {
            return Err(BenchmarkError::RunnerLacksBenchmarkSupport);
        }
        return Err(BenchmarkError::RunnerExit {
            status,
            diagnostics,
        });
    }
    let bytes = match report {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            return Err(BenchmarkError::MissingReport {
                status,
                diagnostics,
            });
        }
        Err(error) if error.kind() == io::ErrorKind::FileTooLarge => {
            return Err(BenchmarkError::ReportTooLarge { limit });
        }
        Err(error) => return Err(BenchmarkError::ReadReport(error)),
    };
    let report: BenchmarkReport =
        serde_json::from_slice(&bytes).map_err(BenchmarkError::DecodeReport)?;
    report.validate(expected)?;
    let days = report
        .days
        .into_iter()
        .map(summarize_day)
        .collect::<Result<_, _>>()?;
    Ok(BenchmarkExecution {
        options: expected.options,
        status,
        days,
        diagnostics,
    })
}

fn summarize_day(day: DayBenchmark) -> Result<BenchmarkDayResult, StatisticsError> {
    let outcome = match day.outcome {
        DayBenchmarkOutcome::Completed { parts } => BenchmarkOutcome::Completed {
            parts: parts
                .into_iter()
                .map(|part| {
                    let (parse, execute) = part.statistics()?;
                    Ok(BenchmarkPartResult {
                        part: part.part,
                        parse,
                        execute,
                    })
                })
                .collect::<Result<_, _>>()?,
        },
        DayBenchmarkOutcome::Failed {
            part,
            kind,
            message,
        } => BenchmarkOutcome::Failed {
            part,
            kind,
            message,
        },
    };
    Ok(BenchmarkDayResult {
        year: day.year,
        day: day.day,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchmark::{BENCHMARK_REPORT_VERSION, PartBenchmark};

    fn status(code: u8) -> ExitStatus {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            ExitStatus::from_raw(i32::from(code) << 8)
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::ExitStatusExt;
            ExitStatus::from_raw(u32::from(code))
        }
    }

    fn selected_part() -> BenchmarkRequest {
        BenchmarkRequest::new(
            RunOptions {
                part: Some(2),
                ..RunOptions::default()
            },
            2,
            1,
        )
        .unwrap()
    }

    #[test]
    fn benchmark_expectations_preserve_plan_order_and_part_selection() {
        let days = decode_plan(b"[[2024,12],[2023,1]]").unwrap();
        let request = selected_part();
        let expected = expected_benchmark(&days, &request).unwrap();
        assert_eq!(
            expected.days,
            vec![
                ExpectedBenchmarkDay {
                    year: 2024,
                    day: 12,
                    parts: vec![Part::Two],
                },
                ExpectedBenchmarkDay {
                    year: 2023,
                    day: 1,
                    parts: vec![Part::Two],
                },
            ]
        );
        let both = expected_benchmark(&days, &BenchmarkRequest::default()).unwrap();
        assert_eq!(both.days[0].parts, vec![Part::One, Part::Two]);
        assert!(matches!(
            expected_benchmark(&[(2024, 12), (2024, 12)], &request),
            Err(RunError::InvalidPlanDays)
        ));
    }

    #[test]
    fn legacy_detection_requires_clap_diagnostic_exit_two_and_no_report() {
        let expected = expected_benchmark(&[(2024, 12)], &selected_part()).unwrap();
        let diagnostic = "error: unrecognized subcommand 'bench'\n\nUsage: runner <COMMAND>";
        let decode = |code, report, diagnostics: &str| {
            decode_execution(status(code), report, diagnostics.into(), &expected, 1000)
        };
        let legacy = decode(2, Ok(None), diagnostic).unwrap_err();
        assert!(matches!(
            legacy,
            BenchmarkError::RunnerLacksBenchmarkSupport
        ));
        assert!(legacy.to_string().contains("Upgrade this project's runner"));
        assert!(legacy.to_string().contains("does not fall back"));
        for (code, report, diagnostics) in [
            (2, Ok(Some(Vec::new())), diagnostic),
            (2, Ok(None), "error: unrecognized subcommand 'other'"),
            (3, Ok(None), diagnostic),
        ] {
            assert!(matches!(
                decode(code, report, diagnostics),
                Err(BenchmarkError::RunnerExit { .. })
            ));
        }
        assert!(matches!(
            decode(1, Ok(None), diagnostic),
            Err(BenchmarkError::MissingReport { .. })
        ));
    }

    #[test]
    fn report_validation_errors_keep_the_typed_cause() {
        let expected = expected_benchmark(&[(2024, 12)], &selected_part()).unwrap();
        let report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 3,
            warmup: 1,
            days: vec![],
        };
        assert!(matches!(
            decode_execution(
                status(0),
                Ok(Some(serde_json::to_vec(&report).unwrap())),
                String::new(),
                &expected,
                report_limit(&expected),
            ),
            Err(BenchmarkError::InvalidReport(
                BenchmarkReportError::OptionsMismatch
            ))
        ));
    }

    #[test]
    fn valid_mixed_report_aggregates_raw_samples_and_preserves_day_failures() {
        let expected = expected_benchmark(&[(2024, 12), (2024, 14)], &selected_part()).unwrap();
        let report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 1,
            days: vec![
                DayBenchmark {
                    year: 2024,
                    day: 12,
                    outcome: DayBenchmarkOutcome::Completed {
                        parts: vec![PartBenchmark {
                            part: 2,
                            parse_ns: vec![8, 1],
                            execute_ns: vec![20, 42],
                        }],
                    },
                },
                DayBenchmark {
                    year: 2024,
                    day: 14,
                    outcome: DayBenchmarkOutcome::Failed {
                        part: Some(2),
                        kind: BenchmarkFailureKind::Nondeterministic,
                        message: "Synthetic result changed".into(),
                    },
                },
            ],
        };
        let execution = decode_execution(
            status(1),
            Ok(Some(serde_json::to_vec(&report).unwrap())),
            "synthetic diagnostics".into(),
            &expected,
            report_limit(&expected),
        )
        .unwrap();
        assert!(!execution.is_success());
        assert_eq!(execution.diagnostics, "synthetic diagnostics");
        let BenchmarkOutcome::Completed { parts } = &execution.days[0].outcome else {
            panic!("expected a completed day");
        };
        assert_eq!(parts[0].part, 2);
        assert_eq!(
            parts[0].parse,
            Statistics {
                samples: 2,
                min_ns: 1,
                median_ns: 5,
                mean_ns: 5,
                max_ns: 8,
            },
        );
        assert_eq!(parts[0].execute.mean_ns, 31);
        assert!(matches!(
            &execution.days[1].outcome,
            BenchmarkOutcome::Failed {
                part: Some(2),
                kind: BenchmarkFailureKind::Nondeterministic,
                message,
            } if message == "Synthetic result changed"
        ));
    }
}
