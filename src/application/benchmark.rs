use std::collections::HashSet;
use std::io;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};

use super::run::{RunError, RunOptions, RunOptionsError, decode_plan, prepare_inputs};
use crate::benchmark::{
    BenchmarkFailure, BenchmarkOptions, BenchmarkOptionsError, BenchmarkReport,
    BenchmarkReportError, DayBenchmark, DayBenchmarkOutcome, ExpectedBenchmark,
    ExpectedBenchmarkDay, PartBenchmark, PartBenchmarkOutcome, Statistics, StatisticsError,
};
use crate::core::Part;
use crate::project::Project;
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

    /// Returns the validated puzzle selection for this request.
    #[must_use]
    pub const fn selection(&self) -> RunOptions {
        self.selection
    }

    /// Returns the validated iteration and warmup counts for this request.
    #[must_use]
    pub const fn options(&self) -> BenchmarkOptions {
        self.options
    }
}

/// Host-side execution stages reported before long operations start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchmarkPhase {
    Planning,
    PreparingInputs,
    Running {
        parts: usize,
        iterations: u32,
        warmup: u32,
    },
    Recording,
}

/// Validated benchmark results in plan order.
#[derive(Debug)]
pub struct BenchmarkExecution {
    pub options: BenchmarkOptions,
    pub status: ExitStatus,
    pub days: Vec<BenchmarkDayResult>,
    pub diagnostics: String,
}

/// Aggregate part and day counts derived from [`BenchmarkExecution`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchmarkSummary {
    pub requested_parts: usize,
    pub completed_parts: usize,
    pub failed_parts: usize,
    pub failed_days: usize,
}

impl BenchmarkExecution {
    /// Summarizes requested, completed, and failed counts across all planned days.
    #[must_use]
    pub fn summary(&self) -> BenchmarkSummary {
        let mut requested_parts = 0;
        let mut completed_parts = 0;
        let mut failed_parts = 0;
        let mut failed_days = 0;

        for day in &self.days {
            match &day.outcome {
                BenchmarkDayOutcome::Measured { parts } => {
                    requested_parts += parts.len();
                    let completed = parts
                        .iter()
                        .filter(|part| {
                            matches!(part.outcome, BenchmarkPartOutcome::Completed { .. })
                        })
                        .count();
                    let failed = parts.len() - completed;
                    completed_parts += completed;
                    failed_parts += failed;
                    if failed > 0 {
                        failed_days += 1;
                    }
                }
                BenchmarkDayOutcome::InputFailed { parts, .. } => {
                    requested_parts += parts.len();
                    failed_parts += parts.len();
                    failed_days += 1;
                }
            }
        }

        BenchmarkSummary {
            requested_parts,
            completed_parts,
            failed_parts,
            failed_days,
        }
    }

    /// Returns `true` when every planned day and part completed without failure.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.days.iter().all(|day| match &day.outcome {
            BenchmarkDayOutcome::Measured { parts } => parts
                .iter()
                .all(|part| matches!(part.outcome, BenchmarkPartOutcome::Completed { .. })),
            BenchmarkDayOutcome::InputFailed { .. } => false,
        })
    }
}

#[derive(Debug)]
pub struct BenchmarkDayResult {
    pub year: u16,
    pub day: u8,
    pub outcome: BenchmarkDayOutcome,
}

#[derive(Debug)]
pub enum BenchmarkDayOutcome {
    Measured {
        parts: Vec<BenchmarkPartResult>,
    },
    InputFailed {
        parts: Vec<u8>,
        failure: BenchmarkFailure,
    },
}

#[derive(Debug)]
pub struct BenchmarkPartResult {
    pub part: u8,
    pub outcome: BenchmarkPartOutcome,
}

#[derive(Debug)]
pub enum BenchmarkPartOutcome {
    Completed {
        parse: Statistics,
        execute: Statistics,
    },
    Failed(BenchmarkFailure),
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
    #[error(
        "Benchmark runner exited with {exit_code} while report {}",
        if *has_failures { "reported failures" } else { "reported no failures" }
    )]
    InconsistentExitStatus { exit_code: i32, has_failures: bool },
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
    on_phase: &mut dyn FnMut(BenchmarkPhase),
) -> Result<BenchmarkExecution, BenchmarkError> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(BenchmarkError::Cancelled);
    }

    on_phase(BenchmarkPhase::Planning);
    let output = adapters::plan_cancellable(project, &request.selection, cancelled)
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

    if cancelled.load(Ordering::Relaxed) {
        return Err(BenchmarkError::Cancelled);
    }
    on_phase(BenchmarkPhase::PreparingInputs);
    let inputs = prepare_inputs(&days, Some(cancelled))?.ok_or(BenchmarkError::Cancelled)?;

    if cancelled.load(Ordering::Relaxed) {
        return Err(BenchmarkError::Cancelled);
    }
    let total_parts = expected.days.iter().map(|day| day.parts.len()).sum();
    on_phase(BenchmarkPhase::Running {
        parts: total_parts,
        iterations: request.options.iterations(),
        warmup: request.options.warmup(),
    });
    let limit = report_limit(&expected);
    let output = adapters::benchmark(
        project,
        &request.selection,
        request.options,
        inputs.account_root(),
        limit,
        cancelled,
    )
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
    // Budget the schema header, day/part fields, and typed failure records.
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

    let exit_code = status.code().expect("checked exit code 0 or 1");
    let has_failures = report.has_failures();
    if (exit_code == 0) == has_failures {
        return Err(BenchmarkError::InconsistentExitStatus {
            exit_code,
            has_failures,
        });
    }

    let days = report
        .days
        .iter()
        .zip(&expected.days)
        .map(|(day, planned)| summarize_day(day, planned))
        .collect::<Result<_, _>>()?;
    Ok(BenchmarkExecution {
        options: expected.options,
        status,
        days,
        diagnostics,
    })
}

fn summarize_day(
    day: &DayBenchmark,
    planned: &ExpectedBenchmarkDay,
) -> Result<BenchmarkDayResult, BenchmarkError> {
    let year = day.year;
    let day_number = day.day;
    let outcome = match &day.outcome {
        DayBenchmarkOutcome::Measured { parts } => BenchmarkDayOutcome::Measured {
            parts: parts
                .iter()
                .map(|part| summarize_part(year, day_number, part))
                .collect::<Result<_, _>>()?,
        },
        DayBenchmarkOutcome::InputFailed { failure } => BenchmarkDayOutcome::InputFailed {
            parts: planned.parts.iter().map(|&part| part as u8).collect(),
            failure: *failure,
        },
    };
    Ok(BenchmarkDayResult {
        year,
        day: day_number,
        outcome,
    })
}

fn summarize_part(
    year: u16,
    day: u8,
    part: &PartBenchmark,
) -> Result<BenchmarkPartResult, BenchmarkError> {
    let part_number = part.part;
    let outcome = if let Some(result) = part.statistics() {
        let (parse, execute) = result.map_err(|error| {
            BenchmarkError::InvalidReport(match error {
                StatisticsError::EmptySamples => BenchmarkReportError::InvalidSampleCount {
                    year,
                    day,
                    part: part_number,
                },
                StatisticsError::SampleTooLarge => BenchmarkReportError::SampleTooLarge {
                    year,
                    day,
                    part: part_number,
                },
            })
        })?;
        BenchmarkPartOutcome::Completed { parse, execute }
    } else {
        let PartBenchmarkOutcome::Failed { failure } = part.outcome else {
            unreachable!("statistics() only returns None for failed part outcomes");
        };
        BenchmarkPartOutcome::Failed(failure)
    };
    Ok(BenchmarkPartResult {
        part: part_number,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchmark::{
        BENCHMARK_REPORT_VERSION, FailureKind, FailurePhase, FailureStage, MAX_SAMPLE_NS,
    };
    use crate::project::ProjectConfig;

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

    fn both_parts() -> BenchmarkRequest {
        BenchmarkRequest::new(RunOptions::default(), 2, 1).unwrap()
    }

    fn completed_part(part: u8, parse_ns: Vec<u64>, execute_ns: Vec<u64>) -> PartBenchmark {
        PartBenchmark {
            part,
            outcome: PartBenchmarkOutcome::Completed {
                parse_ns,
                execute_ns,
            },
        }
    }

    fn failed_part(part: u8, failure: BenchmarkFailure) -> PartBenchmark {
        PartBenchmark {
            part,
            outcome: PartBenchmarkOutcome::Failed { failure },
        }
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

    fn failure(
        stage: FailureStage,
        kind: FailureKind,
        phase: FailurePhase,
        iteration: u32,
        completed_iterations: u32,
    ) -> BenchmarkFailure {
        BenchmarkFailure {
            stage,
            kind,
            phase: Some(phase),
            iteration: Some(iteration),
            completed_iterations,
        }
    }

    #[test]
    fn mixed_part_outcomes_preserve_order_in_both_directions_and_account_all_parts() {
        let expected = expected_benchmark(&[(2024, 12), (2024, 13)], &both_parts()).unwrap();
        let panic_failure = failure(
            FailureStage::Execute,
            FailureKind::Panic,
            FailurePhase::Measured,
            2,
            1,
        );
        let mismatch_failure = failure(
            FailureStage::Verification,
            FailureKind::AnswerMismatch,
            FailurePhase::Warmup,
            1,
            0,
        );
        let report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 1,
            days: vec![
                DayBenchmark {
                    year: 2024,
                    day: 12,
                    outcome: DayBenchmarkOutcome::Measured {
                        parts: vec![
                            completed_part(1, vec![8, 1], vec![20, 42]),
                            failed_part(2, panic_failure),
                        ],
                    },
                },
                DayBenchmark {
                    year: 2024,
                    day: 13,
                    outcome: DayBenchmarkOutcome::Measured {
                        parts: vec![
                            failed_part(1, mismatch_failure),
                            completed_part(2, vec![4, 6], vec![10, 14]),
                        ],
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
        let summary = execution.summary();
        assert_eq!(
            summary,
            BenchmarkSummary {
                requested_parts: 4,
                completed_parts: 2,
                failed_parts: 2,
                failed_days: 2,
            }
        );
        assert_eq!(
            summary.completed_parts + summary.failed_parts,
            summary.requested_parts
        );

        let BenchmarkDayOutcome::Measured { parts: day1 } = &execution.days[0].outcome else {
            panic!("expected measured day 12");
        };
        let expected_parse = Statistics::from_samples(&[8, 1]).unwrap();
        let expected_execute = Statistics::from_samples(&[20, 42]).unwrap();
        assert_eq!(day1[0].part, 1);
        assert!(matches!(
            day1[0].outcome,
            BenchmarkPartOutcome::Completed { parse, execute }
                if parse == expected_parse && execute == expected_execute
        ));
        assert_eq!(day1[1].part, 2);
        assert!(matches!(day1[1].outcome, BenchmarkPartOutcome::Failed(f) if f == panic_failure));

        let BenchmarkDayOutcome::Measured { parts: day2 } = &execution.days[1].outcome else {
            panic!("expected measured day 13");
        };
        assert_eq!(day2[0].part, 1);
        assert!(
            matches!(day2[0].outcome, BenchmarkPartOutcome::Failed(f) if f == mismatch_failure)
        );
        assert_eq!(day2[1].part, 2);
        assert!(matches!(
            day2[1].outcome,
            BenchmarkPartOutcome::Completed { .. }
        ));
    }

    #[test]
    fn day_level_input_failed_accounts_for_all_planned_parts_and_summary() {
        let request = both_parts();
        let expected = expected_benchmark(&[(2024, 12), (2024, 14)], &request).unwrap();
        let input_failure = BenchmarkFailure {
            stage: FailureStage::Input,
            kind: FailureKind::InputUnavailable,
            phase: None,
            iteration: None,
            completed_iterations: 0,
        };
        let report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 1,
            days: vec![
                DayBenchmark {
                    year: 2024,
                    day: 12,
                    outcome: DayBenchmarkOutcome::Measured {
                        parts: vec![
                            completed_part(1, vec![2, 4], vec![10, 20]),
                            completed_part(2, vec![3, 5], vec![15, 25]),
                        ],
                    },
                },
                DayBenchmark {
                    year: 2024,
                    day: 14,
                    outcome: DayBenchmarkOutcome::InputFailed {
                        failure: input_failure,
                    },
                },
            ],
        };

        let execution = decode_execution(
            status(1),
            Ok(Some(serde_json::to_vec(&report).unwrap())),
            String::new(),
            &expected,
            report_limit(&expected),
        )
        .unwrap();

        assert!(!execution.is_success());
        let summary = execution.summary();
        assert_eq!(
            summary,
            BenchmarkSummary {
                requested_parts: 4,
                completed_parts: 2,
                failed_parts: 2,
                failed_days: 1,
            }
        );
        assert_eq!(
            summary.completed_parts + summary.failed_parts,
            summary.requested_parts
        );
        assert!(matches!(
            &execution.days[1].outcome,
            BenchmarkDayOutcome::InputFailed { parts, failure }
                if parts == &[1, 2] && *failure == input_failure
        ));
    }

    #[test]
    fn inconsistent_exit_status_is_rejected_in_both_directions() {
        let expected = expected_benchmark(&[(2024, 12)], &selected_part()).unwrap();
        let success_report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 1,
            days: vec![DayBenchmark {
                year: 2024,
                day: 12,
                outcome: DayBenchmarkOutcome::Measured {
                    parts: vec![completed_part(2, vec![1, 2], vec![3, 4])],
                },
            }],
        };
        assert!(matches!(
            decode_execution(
                status(1),
                Ok(Some(serde_json::to_vec(&success_report).unwrap())),
                String::new(),
                &expected,
                report_limit(&expected),
            ),
            Err(BenchmarkError::InconsistentExitStatus {
                exit_code: 1,
                has_failures: false,
            })
        ));

        let failed_report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 1,
            days: vec![DayBenchmark {
                year: 2024,
                day: 12,
                outcome: DayBenchmarkOutcome::InputFailed {
                    failure: BenchmarkFailure {
                        stage: FailureStage::Input,
                        kind: FailureKind::InputUnavailable,
                        phase: None,
                        iteration: None,
                        completed_iterations: 0,
                    },
                },
            }],
        };
        assert!(matches!(
            decode_execution(
                status(0),
                Ok(Some(serde_json::to_vec(&failed_report).unwrap())),
                String::new(),
                &expected,
                report_limit(&expected),
            ),
            Err(BenchmarkError::InconsistentExitStatus {
                exit_code: 0,
                has_failures: true,
            })
        ));
    }

    #[test]
    fn statistics_error_maps_to_invalid_report_not_part_failure() {
        assert!(matches!(
            summarize_part(2024, 12, &completed_part(1, vec![], vec![1])),
            Err(BenchmarkError::InvalidReport(
                BenchmarkReportError::InvalidSampleCount {
                    year: 2024,
                    day: 12,
                    part: 1,
                }
            ))
        ));
        assert!(matches!(
            summarize_part(
                2024,
                12,
                &completed_part(2, vec![1], vec![MAX_SAMPLE_NS + 1])
            ),
            Err(BenchmarkError::InvalidReport(
                BenchmarkReportError::SampleTooLarge {
                    year: 2024,
                    day: 12,
                    part: 2,
                }
            ))
        ));
    }

    #[test]
    fn pre_cancelled_benchmark_skips_planning_and_observer() {
        let directory = tempfile::tempdir().unwrap();
        let config: ProjectConfig = toml::from_str(
            r#"
schema_version = 1

[project]
language = "rust"
solutions = "src"

[runner]
manifest = "Cargo.toml"
profile = "release"
"#,
        )
        .unwrap();
        let project = Project {
            root: directory.path().join("nonexistent-project"),
            config,
        };
        let cancelled = AtomicBool::new(true);
        let mut phases = Vec::new();

        let result = execute(
            &project,
            &BenchmarkRequest::default(),
            &cancelled,
            &mut |phase| {
                phases.push(phase);
            },
        );
        assert!(matches!(result, Err(BenchmarkError::Cancelled)));
        assert_eq!(phases, []);
    }
}
