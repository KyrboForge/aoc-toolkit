use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::{BenchmarkOptions, MAX_SAMPLE_NS, Statistics, StatisticsError};
use crate::core::Part;

/// Schema version of the benchmark report.
pub const BENCHMARK_REPORT_VERSION: u32 = 1;

/// Benchmark outcomes in plan order, with raw samples from measured iterations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkReport {
    pub schema_version: u32,
    pub iterations: u32,
    pub warmup: u32,
    pub days: Vec<DayBenchmark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DayBenchmark {
    pub year: u16,
    pub day: u8,
    pub outcome: DayBenchmarkOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum DayBenchmarkOutcome {
    Measured { parts: Vec<PartBenchmark> },
    InputFailed { failure: BenchmarkFailure },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartBenchmark {
    /// Numeric part identifier (1 or 2).
    pub part: u8,
    pub outcome: PartBenchmarkOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum PartBenchmarkOutcome {
    Completed {
        parse_ns: Vec<u64>,
        execute_ns: Vec<u64>,
    },
    Failed {
        failure: BenchmarkFailure,
    },
}

/// Structured, language-neutral diagnostic for a day-level or part-level failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkFailure {
    pub stage: FailureStage,
    pub kind: FailureKind,
    pub phase: Option<FailurePhase>,
    pub iteration: Option<u32>,
    /// Measured iterations that finished cleanly before the failing one.
    pub completed_iterations: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureStage {
    Input,
    Construction,
    Parse,
    Execute,
    Teardown,
    Verification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    Panic,
    AnswerMismatch,
    InputUnavailable,
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailurePhase {
    Warmup,
    Measured,
}

impl FailureStage {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Construction => "construction",
            Self::Parse => "parse",
            Self::Execute => "execute",
            Self::Teardown => "teardown",
            Self::Verification => "verification",
        }
    }
}

impl fmt::Display for FailureStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FailureKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Panic => "panic",
            Self::AnswerMismatch => "answer_mismatch",
            Self::InputUnavailable => "input_unavailable",
            Self::Internal => "internal",
        }
    }
}

impl fmt::Display for FailureKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FailurePhase {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Warmup => "warmup",
            Self::Measured => "measured",
        }
    }
}

impl fmt::Display for FailurePhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Display for BenchmarkFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.phase, self.iteration) {
            (Some(phase), Some(iteration)) => write!(
                f,
                "{} at {} ({} iteration {})",
                self.kind, self.stage, phase, iteration
            ),
            (Some(phase), None) => write!(f, "{} at {} ({})", self.kind, self.stage, phase),
            (None, Some(iteration)) => {
                write!(
                    f,
                    "{} at {} (iteration {})",
                    self.kind, self.stage, iteration
                )
            }
            (None, None) => write!(f, "{} at {}", self.kind, self.stage),
        }
    }
}

/// Benchmark options and ordered day/part selections from the execution plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedBenchmark {
    pub options: BenchmarkOptions,
    pub days: Vec<ExpectedBenchmarkDay>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedBenchmarkDay {
    pub year: u16,
    pub day: u8,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BenchmarkReportError {
    #[error("Unsupported benchmark report schema version {version}")]
    UnsupportedSchema { version: u32 },
    #[error("Benchmark report options do not match the requested options")]
    OptionsMismatch,
    #[error("Benchmark report days do not match the plan")]
    DaysMismatch,
    #[error("Benchmark report parts do not match the plan for {year} / Day {day:02}")]
    PartsMismatch { year: u16, day: u8 },
    #[error("Unexpected benchmark sample count for {year} / Day {day:02} / Part {part}")]
    InvalidSampleCount { year: u16, day: u8, part: u8 },
    #[error("Benchmark sample exceeds {MAX_SAMPLE_NS} ns for {year} / Day {day:02} / Part {part}")]
    SampleTooLarge { year: u16, day: u8, part: u8 },
    #[error("Invalid input failure stage `{stage}` for {year} / Day {day:02}")]
    InvalidInputFailureStage {
        year: u16,
        day: u8,
        stage: FailureStage,
    },
    #[error("Invalid input failure kind `{kind}` for {year} / Day {day:02}")]
    InvalidInputFailureKind {
        year: u16,
        day: u8,
        kind: FailureKind,
    },
    #[error("Unexpected phase on input failure for {year} / Day {day:02}")]
    UnexpectedInputFailurePhase { year: u16, day: u8 },
    #[error("Unexpected iteration on input failure for {year} / Day {day:02}")]
    UnexpectedInputFailureIteration { year: u16, day: u8 },
    #[error(
        "Invalid completed iteration count {completed_iterations} (expected 0) for {year} / Day {day:02}"
    )]
    InvalidInputCompletedIterations {
        year: u16,
        day: u8,
        completed_iterations: u32,
    },
    #[error("Invalid part failure stage `{stage}` for {year} / Day {day:02} / Part {part}")]
    InvalidPartFailureStage {
        year: u16,
        day: u8,
        part: u8,
        stage: FailureStage,
    },
    #[error(
        "Invalid failure kind `{kind}` for stage `{stage}` on {year} / Day {day:02} / Part {part}"
    )]
    InvalidPartFailureKind {
        year: u16,
        day: u8,
        part: u8,
        stage: FailureStage,
        kind: FailureKind,
    },
    #[error("Missing failure phase for {year} / Day {day:02} / Part {part}")]
    MissingPartFailurePhase { year: u16, day: u8, part: u8 },
    #[error("Missing failure iteration for {year} / Day {day:02} / Part {part}")]
    MissingPartFailureIteration { year: u16, day: u8, part: u8 },
    #[error(
        "Invalid failure phase `{phase}` for kind `{kind}` on {year} / Day {day:02} / Part {part}"
    )]
    InvalidPartFailurePhase {
        year: u16,
        day: u8,
        part: u8,
        kind: FailureKind,
        phase: FailurePhase,
    },
    #[error(
        "Invalid failure iteration {iteration} in phase `{phase}` for {year} / Day {day:02} / Part {part}"
    )]
    InvalidPartFailureIteration {
        year: u16,
        day: u8,
        part: u8,
        phase: FailurePhase,
        iteration: u32,
    },
    #[error(
        "Invalid completed iteration count {actual} (expected {expected}) for {year} / Day {day:02} / Part {part}"
    )]
    InvalidPartCompletedIterations {
        year: u16,
        day: u8,
        part: u8,
        expected: u32,
        actual: u32,
    },
}

impl BenchmarkReport {
    /// Returns `true` if any day failed input preparation or any part failed.
    #[must_use]
    pub fn has_failures(&self) -> bool {
        self.days.iter().any(|day| match &day.outcome {
            DayBenchmarkOutcome::InputFailed { .. } => true,
            DayBenchmarkOutcome::Measured { parts } => parts
                .iter()
                .any(|part| matches!(part.outcome, PartBenchmarkOutcome::Failed { .. })),
        })
    }

    /// Checks the report against the requested options and ordered execution plan.
    ///
    /// # Errors
    ///
    /// Returns an error for an unsupported schema version, an options or plan
    /// mismatch, invalid samples, or an invalid failure record.
    pub fn validate(&self, expected: &ExpectedBenchmark) -> Result<(), BenchmarkReportError> {
        if self.schema_version != BENCHMARK_REPORT_VERSION {
            return Err(BenchmarkReportError::UnsupportedSchema {
                version: self.schema_version,
            });
        }
        if (self.iterations, self.warmup)
            != (expected.options.iterations(), expected.options.warmup())
        {
            return Err(BenchmarkReportError::OptionsMismatch);
        }
        if self.days.len() != expected.days.len() {
            return Err(BenchmarkReportError::DaysMismatch);
        }

        let mut seen = HashSet::new();
        for (day, planned) in self.days.iter().zip(&expected.days) {
            let key = (day.year, day.day);
            if key != (planned.year, planned.day) || !seen.insert(key) {
                return Err(BenchmarkReportError::DaysMismatch);
            }
            day.validate(&planned.parts, self.iterations, self.warmup)?;
        }
        Ok(())
    }
}

impl DayBenchmark {
    fn validate(
        &self,
        planned: &[Part],
        iterations: u32,
        warmup: u32,
    ) -> Result<(), BenchmarkReportError> {
        let (year, day) = (self.year, self.day);
        let mismatch = BenchmarkReportError::PartsMismatch { year, day };
        if planned
            .iter()
            .enumerate()
            .any(|(index, part)| planned[..index].contains(part))
        {
            return Err(mismatch);
        }

        match &self.outcome {
            DayBenchmarkOutcome::Measured { parts } => {
                if parts
                    .iter()
                    .map(|part| part.part)
                    .ne(planned.iter().map(|part| *part as u8))
                {
                    return Err(mismatch);
                }
                for part in parts {
                    part.validate(year, day, iterations, warmup)?;
                }
            }
            DayBenchmarkOutcome::InputFailed { failure } => {
                validate_input_failure(year, day, *failure)?;
            }
        }
        Ok(())
    }
}

impl PartBenchmark {
    fn validate(
        &self,
        year: u16,
        day: u8,
        iterations: u32,
        warmup: u32,
    ) -> Result<(), BenchmarkReportError> {
        let part = self.part;
        match &self.outcome {
            PartBenchmarkOutcome::Completed {
                parse_ns,
                execute_ns,
            } => {
                let expected_samples = iterations as usize;
                if parse_ns.len() != expected_samples || execute_ns.len() != expected_samples {
                    return Err(BenchmarkReportError::InvalidSampleCount { year, day, part });
                }
                if parse_ns
                    .iter()
                    .chain(execute_ns)
                    .any(|&sample| sample > MAX_SAMPLE_NS)
                {
                    return Err(BenchmarkReportError::SampleTooLarge { year, day, part });
                }
                Ok(())
            }
            PartBenchmarkOutcome::Failed { failure } => {
                validate_part_failure(year, day, part, *failure, iterations, warmup)
            }
        }
    }

    /// Returns the parse and execution timing summaries for a completed part.
    ///
    /// Returns `None` if this part failed, or `Some(Err(..))` if either sample
    /// series is empty or contains a sample exceeding [`MAX_SAMPLE_NS`].
    #[must_use]
    pub fn statistics(&self) -> Option<Result<(Statistics, Statistics), StatisticsError>> {
        self.outcome.statistics()
    }
}

impl PartBenchmarkOutcome {
    /// Returns the parse and execution timing summaries for a completed outcome.
    ///
    /// Returns `None` if this outcome is [`PartBenchmarkOutcome::Failed`], or
    /// `Some(Err(..))` if either sample series is empty or contains a sample
    /// exceeding [`MAX_SAMPLE_NS`].
    #[must_use]
    pub fn statistics(&self) -> Option<Result<(Statistics, Statistics), StatisticsError>> {
        match self {
            Self::Completed {
                parse_ns,
                execute_ns,
            } => Some(
                Statistics::from_samples(parse_ns)
                    .and_then(|parse| Ok((parse, Statistics::from_samples(execute_ns)?))),
            ),
            Self::Failed { .. } => None,
        }
    }
}

fn validate_input_failure(
    year: u16,
    day: u8,
    failure: BenchmarkFailure,
) -> Result<(), BenchmarkReportError> {
    if failure.stage != FailureStage::Input {
        return Err(BenchmarkReportError::InvalidInputFailureStage {
            year,
            day,
            stage: failure.stage,
        });
    }
    if failure.kind != FailureKind::InputUnavailable {
        return Err(BenchmarkReportError::InvalidInputFailureKind {
            year,
            day,
            kind: failure.kind,
        });
    }
    if failure.phase.is_some() {
        return Err(BenchmarkReportError::UnexpectedInputFailurePhase { year, day });
    }
    if failure.iteration.is_some() {
        return Err(BenchmarkReportError::UnexpectedInputFailureIteration { year, day });
    }
    if failure.completed_iterations != 0 {
        return Err(BenchmarkReportError::InvalidInputCompletedIterations {
            year,
            day,
            completed_iterations: failure.completed_iterations,
        });
    }
    Ok(())
}

fn validate_part_failure(
    year: u16,
    day: u8,
    part: u8,
    failure: BenchmarkFailure,
    iterations: u32,
    warmup: u32,
) -> Result<(), BenchmarkReportError> {
    if failure.stage == FailureStage::Input {
        return Err(BenchmarkReportError::InvalidPartFailureStage {
            year,
            day,
            part,
            stage: failure.stage,
        });
    }
    let valid_kind = match failure.kind {
        FailureKind::Panic => matches!(
            failure.stage,
            FailureStage::Construction
                | FailureStage::Parse
                | FailureStage::Execute
                | FailureStage::Teardown
        ),
        FailureKind::AnswerMismatch => failure.stage == FailureStage::Verification,
        FailureKind::Internal => {
            matches!(failure.stage, FailureStage::Parse | FailureStage::Execute)
        }
        FailureKind::InputUnavailable => false,
    };
    if !valid_kind {
        return Err(BenchmarkReportError::InvalidPartFailureKind {
            year,
            day,
            part,
            stage: failure.stage,
            kind: failure.kind,
        });
    }
    let Some(phase) = failure.phase else {
        return Err(BenchmarkReportError::MissingPartFailurePhase { year, day, part });
    };
    if failure.kind == FailureKind::Internal && phase != FailurePhase::Measured {
        return Err(BenchmarkReportError::InvalidPartFailurePhase {
            year,
            day,
            part,
            kind: failure.kind,
            phase,
        });
    }
    let Some(iteration) = failure.iteration else {
        return Err(BenchmarkReportError::MissingPartFailureIteration { year, day, part });
    };
    let valid_iteration = match phase {
        FailurePhase::Warmup => warmup > 0 && (1..=warmup).contains(&iteration),
        FailurePhase::Measured => (1..=iterations).contains(&iteration),
    };
    if !valid_iteration {
        return Err(BenchmarkReportError::InvalidPartFailureIteration {
            year,
            day,
            part,
            phase,
            iteration,
        });
    }
    let expected_completed = match phase {
        FailurePhase::Warmup => 0,
        FailurePhase::Measured => iteration - 1,
    };
    if failure.completed_iterations != expected_completed {
        return Err(BenchmarkReportError::InvalidPartCompletedIterations {
            year,
            day,
            part,
            expected: expected_completed,
            actual: failure.completed_iterations,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        BENCHMARK_REPORT_VERSION, BenchmarkFailure, BenchmarkOptions, BenchmarkReport,
        BenchmarkReportError, DayBenchmark, DayBenchmarkOutcome, ExpectedBenchmark,
        ExpectedBenchmarkDay, FailureKind, FailurePhase, FailureStage, MAX_SAMPLE_NS, Part,
        PartBenchmark, PartBenchmarkOutcome, StatisticsError,
    };

    fn completed_part(part: u8) -> PartBenchmark {
        PartBenchmark {
            part,
            outcome: PartBenchmarkOutcome::Completed {
                parse_ns: vec![0, MAX_SAMPLE_NS],
                execute_ns: vec![1, 2],
            },
        }
    }

    fn failed_part(part: u8, failure: BenchmarkFailure) -> PartBenchmark {
        PartBenchmark {
            part,
            outcome: PartBenchmarkOutcome::Failed { failure },
        }
    }

    fn input_failure() -> BenchmarkFailure {
        BenchmarkFailure {
            stage: FailureStage::Input,
            kind: FailureKind::InputUnavailable,
            phase: None,
            iteration: None,
            completed_iterations: 0,
        }
    }

    fn fixture() -> (BenchmarkReport, ExpectedBenchmark) {
        let report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 1,
            days: vec![
                DayBenchmark {
                    year: 2025,
                    day: 1,
                    outcome: DayBenchmarkOutcome::Measured {
                        parts: vec![completed_part(1), completed_part(2)],
                    },
                },
                DayBenchmark {
                    year: 2025,
                    day: 2,
                    outcome: DayBenchmarkOutcome::Measured {
                        parts: vec![
                            completed_part(1),
                            failed_part(
                                2,
                                BenchmarkFailure {
                                    stage: FailureStage::Verification,
                                    kind: FailureKind::AnswerMismatch,
                                    phase: Some(FailurePhase::Measured),
                                    iteration: Some(2),
                                    completed_iterations: 1,
                                },
                            ),
                        ],
                    },
                },
                DayBenchmark {
                    year: 2025,
                    day: 3,
                    outcome: DayBenchmarkOutcome::InputFailed {
                        failure: input_failure(),
                    },
                },
            ],
        };
        let expected = ExpectedBenchmark {
            options: BenchmarkOptions::new(2, 1).unwrap(),
            days: vec![
                ExpectedBenchmarkDay {
                    year: 2025,
                    day: 1,
                    parts: vec![Part::One, Part::Two],
                },
                ExpectedBenchmarkDay {
                    year: 2025,
                    day: 2,
                    parts: vec![Part::One, Part::Two],
                },
                ExpectedBenchmarkDay {
                    year: 2025,
                    day: 3,
                    parts: vec![Part::Two],
                },
            ],
        };
        (report, expected)
    }

    fn measured_parts(report: &mut BenchmarkReport, day_index: usize) -> &mut Vec<PartBenchmark> {
        let DayBenchmarkOutcome::Measured { parts } = &mut report.days[day_index].outcome else {
            panic!("expected measured day");
        };
        parts
    }

    fn completed_samples(part: &mut PartBenchmark) -> (&mut Vec<u64>, &mut Vec<u64>) {
        let PartBenchmarkOutcome::Completed {
            parse_ns,
            execute_ns,
        } = &mut part.outcome
        else {
            panic!("expected completed part");
        };
        (parse_ns, execute_ns)
    }

    #[test]
    fn round_trips_and_validates_measured_and_input_failed_days() {
        let (report, expected) = fixture();
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["days"][0]["outcome"]["status"], "measured");
        assert_eq!(json["days"][0]["outcome"]["parts"][0]["part"], 1);
        assert_eq!(
            json["days"][0]["outcome"]["parts"][0]["outcome"]["status"],
            "completed"
        );
        assert_eq!(
            json["days"][1]["outcome"]["parts"][1]["outcome"]["status"],
            "failed"
        );
        assert_eq!(
            json["days"][1]["outcome"]["parts"][1]["outcome"]["failure"]["stage"],
            "verification"
        );
        assert_eq!(
            json["days"][1]["outcome"]["parts"][1]["outcome"]["failure"]["kind"],
            "answer_mismatch"
        );
        assert_eq!(
            json["days"][1]["outcome"]["parts"][1]["outcome"]["failure"]["phase"],
            "measured"
        );
        assert_eq!(json["days"][2]["outcome"]["status"], "input_failed");
        assert_eq!(json["days"][2]["outcome"]["failure"]["stage"], "input");
        assert_eq!(
            json["days"][2]["outcome"]["failure"]["kind"],
            "input_unavailable"
        );

        let decoded: BenchmarkReport = serde_json::from_value(json).unwrap();
        assert_eq!(decoded, report);
        assert_eq!(decoded.validate(&expected), Ok(()));
        assert!(decoded.has_failures());

        let DayBenchmarkOutcome::Measured { parts } = &decoded.days[0].outcome else {
            panic!("expected measured day");
        };
        let (parse, execute) = parts[0].statistics().unwrap().unwrap();
        assert_eq!((parse.samples, parse.median_ns), (2, 1 << 52));
        assert_eq!((execute.samples, execute.median_ns), (2, 2));

        let DayBenchmarkOutcome::Measured { parts } = &decoded.days[1].outcome else {
            panic!("expected measured day");
        };
        assert!(parts[1].statistics().is_none());
    }

    #[test]
    fn statistics_returns_error_for_invalid_completed_samples() {
        let empty = PartBenchmark {
            part: 1,
            outcome: PartBenchmarkOutcome::Completed {
                parse_ns: vec![],
                execute_ns: vec![1],
            },
        };
        assert_eq!(empty.statistics(), Some(Err(StatisticsError::EmptySamples)));

        let oversized = PartBenchmark {
            part: 1,
            outcome: PartBenchmarkOutcome::Completed {
                parse_ns: vec![1],
                execute_ns: vec![MAX_SAMPLE_NS + 1],
            },
        };
        assert_eq!(
            oversized.statistics(),
            Some(Err(StatisticsError::SampleTooLarge))
        );
    }

    #[test]
    fn has_failures_tracks_input_and_part_failures() {
        let mut all_ok = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 1,
            days: vec![DayBenchmark {
                year: 2025,
                day: 1,
                outcome: DayBenchmarkOutcome::Measured {
                    parts: vec![completed_part(1), completed_part(2)],
                },
            }],
        };
        assert!(!all_ok.has_failures());

        all_ok.days[0].outcome = DayBenchmarkOutcome::Measured {
            parts: vec![
                failed_part(
                    1,
                    BenchmarkFailure {
                        stage: FailureStage::Execute,
                        kind: FailureKind::Panic,
                        phase: Some(FailurePhase::Warmup),
                        iteration: Some(1),
                        completed_iterations: 0,
                    },
                ),
                completed_part(2),
            ],
        };
        assert!(all_ok.has_failures());

        all_ok.days[0].outcome = DayBenchmarkOutcome::InputFailed {
            failure: input_failure(),
        };
        assert!(all_ok.has_failures());
    }

    #[test]
    fn validates_mixed_part_outcomes_in_both_orders() {
        let panic_failure = BenchmarkFailure {
            stage: FailureStage::Execute,
            kind: FailureKind::Panic,
            phase: Some(FailurePhase::Measured),
            iteration: Some(2),
            completed_iterations: 1,
        };
        let expected = ExpectedBenchmark {
            options: BenchmarkOptions::new(2, 1).unwrap(),
            days: vec![
                ExpectedBenchmarkDay {
                    year: 2025,
                    day: 1,
                    parts: vec![Part::One, Part::Two],
                },
                ExpectedBenchmarkDay {
                    year: 2025,
                    day: 2,
                    parts: vec![Part::One, Part::Two],
                },
            ],
        };
        let report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 1,
            days: vec![
                DayBenchmark {
                    year: 2025,
                    day: 1,
                    outcome: DayBenchmarkOutcome::Measured {
                        parts: vec![completed_part(1), failed_part(2, panic_failure)],
                    },
                },
                DayBenchmark {
                    year: 2025,
                    day: 2,
                    outcome: DayBenchmarkOutcome::Measured {
                        parts: vec![failed_part(1, panic_failure), completed_part(2)],
                    },
                },
            ],
        };
        let json = serde_json::to_value(&report).unwrap();
        let decoded: BenchmarkReport = serde_json::from_value(json).unwrap();
        assert_eq!(decoded, report);
        assert_eq!(decoded.validate(&expected), Ok(()));
    }

    #[test]
    fn rejects_unknown_fields_at_each_report_level() {
        let (report, _) = fixture();
        let json = serde_json::to_value(&report).unwrap();
        for pointer in [
            "",
            "/days/0",
            "/days/0/outcome",
            "/days/0/outcome/parts/0",
            "/days/0/outcome/parts/0/outcome",
            "/days/1/outcome/parts/1/outcome",
            "/days/1/outcome/parts/1/outcome/failure",
            "/days/2/outcome",
            "/days/2/outcome/failure",
        ] {
            let mut invalid = json.clone();
            invalid.pointer_mut(pointer).unwrap()["unknown"] = serde_json::json!(true);
            assert!(
                serde_json::from_value::<BenchmarkReport>(invalid).is_err(),
                "expected unknown field rejection at {pointer}"
            );
        }
    }

    #[test]
    fn rejects_unknown_schema_and_mismatched_options() {
        let (mut report, expected) = fixture();
        report.schema_version = 2;
        assert_eq!(
            report.validate(&expected),
            Err(BenchmarkReportError::UnsupportedSchema { version: 2 })
        );
        report.schema_version = BENCHMARK_REPORT_VERSION;
        report.iterations = 3;
        assert_eq!(
            report.validate(&expected),
            Err(BenchmarkReportError::OptionsMismatch)
        );
        report.iterations = 2;
        report.warmup = 0;
        assert_eq!(
            report.validate(&expected),
            Err(BenchmarkReportError::OptionsMismatch)
        );
    }

    #[test]
    fn rejects_missing_extra_wrong_reordered_or_duplicate_days() {
        let (report, expected) = fixture();
        let first = &report.days[0];
        let second = &report.days[1];
        let third = &report.days[2];
        let wrong_year = DayBenchmark {
            year: 2024,
            ..first.clone()
        };
        for days in [
            vec![first.clone(), second.clone()],
            vec![first.clone(), second.clone(), third.clone(), third.clone()],
            vec![wrong_year, second.clone(), third.clone()],
            vec![second.clone(), first.clone(), third.clone()],
            vec![first.clone(), first.clone(), third.clone()],
        ] {
            let invalid = BenchmarkReport {
                days,
                ..report.clone()
            };
            assert_eq!(
                invalid.validate(&expected),
                Err(BenchmarkReportError::DaysMismatch)
            );
        }
    }

    #[test]
    fn rejects_missing_extra_wrong_reordered_or_duplicate_parts() {
        let (mut report, expected) = fixture();
        let parts = measured_parts(&mut report, 0).clone();
        let first = &parts[0];
        let second = &parts[1];
        let invalid_number = PartBenchmark {
            part: 0,
            ..first.clone()
        };
        for invalid_parts in [
            vec![first.clone()],
            vec![first.clone(), second.clone(), second.clone()],
            vec![invalid_number, second.clone()],
            vec![second.clone(), first.clone()],
            vec![first.clone(), first.clone()],
        ] {
            *measured_parts(&mut report, 0) = invalid_parts;
            assert_eq!(
                report.validate(&expected),
                Err(BenchmarkReportError::PartsMismatch { year: 2025, day: 1 })
            );
        }
    }

    #[test]
    fn rejects_duplicate_day_and_part_even_when_echoed_by_the_plan() {
        let (mut report, mut expected) = fixture();
        report.days.push(report.days[2].clone());
        expected.days.push(expected.days[2].clone());
        assert_eq!(
            report.validate(&expected),
            Err(BenchmarkReportError::DaysMismatch)
        );

        let (mut report, mut expected) = fixture();
        let parts = measured_parts(&mut report, 0);
        parts[1] = parts[0].clone();
        expected.days[0].parts[1] = Part::One;
        assert_eq!(
            report.validate(&expected),
            Err(BenchmarkReportError::PartsMismatch { year: 2025, day: 1 })
        );
    }

    #[test]
    fn rejects_wrong_count_for_either_sample_series() {
        let (mut report, expected) = fixture();
        completed_samples(&mut measured_parts(&mut report, 0)[0])
            .0
            .pop();
        let error = BenchmarkReportError::InvalidSampleCount {
            year: 2025,
            day: 1,
            part: 1,
        };
        assert_eq!(report.validate(&expected), Err(error));

        let (mut report, expected) = fixture();
        completed_samples(&mut measured_parts(&mut report, 0)[0])
            .1
            .push(0);
        assert_eq!(report.validate(&expected), Err(error));
    }

    #[test]
    fn rejects_oversized_samples_in_either_series() {
        let (mut report, expected) = fixture();
        completed_samples(&mut measured_parts(&mut report, 0)[0]).0[0] = MAX_SAMPLE_NS + 1;
        let error = BenchmarkReportError::SampleTooLarge {
            year: 2025,
            day: 1,
            part: 1,
        };
        assert_eq!(report.validate(&expected), Err(error));

        let (mut report, expected) = fixture();
        completed_samples(&mut measured_parts(&mut report, 0)[0]).1[0] = MAX_SAMPLE_NS + 1;
        assert_eq!(report.validate(&expected), Err(error));
    }

    #[test]
    fn rejects_invalid_input_failure_fields() {
        for (mutate, expected_error) in [
            (
                Box::new(|failure: &mut BenchmarkFailure| failure.stage = FailureStage::Parse)
                    as Box<dyn FnOnce(&mut BenchmarkFailure)>,
                BenchmarkReportError::InvalidInputFailureStage {
                    year: 2025,
                    day: 3,
                    stage: FailureStage::Parse,
                },
            ),
            (
                Box::new(|failure: &mut BenchmarkFailure| failure.kind = FailureKind::Panic),
                BenchmarkReportError::InvalidInputFailureKind {
                    year: 2025,
                    day: 3,
                    kind: FailureKind::Panic,
                },
            ),
            (
                Box::new(|failure: &mut BenchmarkFailure| {
                    failure.phase = Some(FailurePhase::Warmup);
                }),
                BenchmarkReportError::UnexpectedInputFailurePhase { year: 2025, day: 3 },
            ),
            (
                Box::new(|failure: &mut BenchmarkFailure| failure.iteration = Some(1)),
                BenchmarkReportError::UnexpectedInputFailureIteration { year: 2025, day: 3 },
            ),
            (
                Box::new(|failure: &mut BenchmarkFailure| failure.completed_iterations = 1),
                BenchmarkReportError::InvalidInputCompletedIterations {
                    year: 2025,
                    day: 3,
                    completed_iterations: 1,
                },
            ),
        ] {
            let (mut report, expected) = fixture();
            let mut failure = input_failure();
            mutate(&mut failure);
            report.days[2].outcome = DayBenchmarkOutcome::InputFailed { failure };
            assert_eq!(report.validate(&expected), Err(expected_error));
        }
    }

    #[test]
    fn accepts_every_valid_part_failure_combination() {
        let expected = ExpectedBenchmark {
            options: BenchmarkOptions::new(3, 2).unwrap(),
            days: vec![ExpectedBenchmarkDay {
                year: 2025,
                day: 1,
                parts: vec![Part::One],
            }],
        };

        let valid_failures = [
            BenchmarkFailure {
                stage: FailureStage::Construction,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Warmup),
                iteration: Some(1),
                completed_iterations: 0,
            },
            BenchmarkFailure {
                stage: FailureStage::Parse,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Warmup),
                iteration: Some(2),
                completed_iterations: 0,
            },
            BenchmarkFailure {
                stage: FailureStage::Execute,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Measured),
                iteration: Some(3),
                completed_iterations: 2,
            },
            BenchmarkFailure {
                stage: FailureStage::Teardown,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Warmup),
                iteration: Some(1),
                completed_iterations: 0,
            },
            BenchmarkFailure {
                stage: FailureStage::Teardown,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Measured),
                iteration: Some(3),
                completed_iterations: 2,
            },
            BenchmarkFailure {
                stage: FailureStage::Verification,
                kind: FailureKind::AnswerMismatch,
                phase: Some(FailurePhase::Warmup),
                iteration: Some(2),
                completed_iterations: 0,
            },
            BenchmarkFailure {
                stage: FailureStage::Verification,
                kind: FailureKind::AnswerMismatch,
                phase: Some(FailurePhase::Measured),
                iteration: Some(1),
                completed_iterations: 0,
            },
            BenchmarkFailure {
                stage: FailureStage::Parse,
                kind: FailureKind::Internal,
                phase: Some(FailurePhase::Measured),
                iteration: Some(2),
                completed_iterations: 1,
            },
            BenchmarkFailure {
                stage: FailureStage::Execute,
                kind: FailureKind::Internal,
                phase: Some(FailurePhase::Measured),
                iteration: Some(3),
                completed_iterations: 2,
            },
        ];

        for failure in valid_failures {
            let report = BenchmarkReport {
                schema_version: BENCHMARK_REPORT_VERSION,
                iterations: 3,
                warmup: 2,
                days: vec![DayBenchmark {
                    year: 2025,
                    day: 1,
                    outcome: DayBenchmarkOutcome::Measured {
                        parts: vec![failed_part(1, failure)],
                    },
                }],
            };
            assert_eq!(report.validate(&expected), Ok(()), "{failure:?}");
        }
    }

    #[test]
    fn rejects_invalid_part_failure_stages_and_kinds() {
        let (mut report, expected) = fixture();
        let mut assert_part_failure = |failure, expected_error| {
            measured_parts(&mut report, 1)[1] = failed_part(2, failure);
            assert_eq!(report.validate(&expected), Err(expected_error));
        };

        assert_part_failure(
            input_failure(),
            BenchmarkReportError::InvalidPartFailureStage {
                year: 2025,
                day: 2,
                part: 2,
                stage: FailureStage::Input,
            },
        );

        for (stage, kind) in [
            (FailureStage::Construction, FailureKind::InputUnavailable),
            (FailureStage::Verification, FailureKind::Panic),
            (FailureStage::Construction, FailureKind::AnswerMismatch),
            (FailureStage::Parse, FailureKind::AnswerMismatch),
            (FailureStage::Execute, FailureKind::AnswerMismatch),
            (FailureStage::Teardown, FailureKind::AnswerMismatch),
            (FailureStage::Construction, FailureKind::Internal),
            (FailureStage::Teardown, FailureKind::Internal),
            (FailureStage::Verification, FailureKind::Internal),
        ] {
            assert_part_failure(
                BenchmarkFailure {
                    stage,
                    kind,
                    phase: Some(FailurePhase::Measured),
                    iteration: Some(1),
                    completed_iterations: 0,
                },
                BenchmarkReportError::InvalidPartFailureKind {
                    year: 2025,
                    day: 2,
                    part: 2,
                    stage,
                    kind,
                },
            );
        }
    }

    fn assert_part_failure_error(failure: BenchmarkFailure, expected_error: BenchmarkReportError) {
        let (mut report, expected) = fixture();
        measured_parts(&mut report, 1)[1] = failed_part(2, failure);
        assert_eq!(report.validate(&expected), Err(expected_error));
    }

    #[test]
    fn rejects_missing_or_invalid_part_failure_phase() {
        assert_part_failure_error(
            BenchmarkFailure {
                stage: FailureStage::Execute,
                kind: FailureKind::Panic,
                phase: None,
                iteration: Some(1),
                completed_iterations: 0,
            },
            BenchmarkReportError::MissingPartFailurePhase {
                year: 2025,
                day: 2,
                part: 2,
            },
        );

        assert_part_failure_error(
            BenchmarkFailure {
                stage: FailureStage::Execute,
                kind: FailureKind::Internal,
                phase: Some(FailurePhase::Warmup),
                iteration: Some(1),
                completed_iterations: 0,
            },
            BenchmarkReportError::InvalidPartFailurePhase {
                year: 2025,
                day: 2,
                part: 2,
                kind: FailureKind::Internal,
                phase: FailurePhase::Warmup,
            },
        );
    }

    #[test]
    fn rejects_missing_or_invalid_part_failure_iteration() {
        assert_part_failure_error(
            BenchmarkFailure {
                stage: FailureStage::Execute,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Measured),
                iteration: None,
                completed_iterations: 0,
            },
            BenchmarkReportError::MissingPartFailureIteration {
                year: 2025,
                day: 2,
                part: 2,
            },
        );

        for (phase, iteration) in [
            (FailurePhase::Warmup, 0),
            (FailurePhase::Warmup, 2),
            (FailurePhase::Measured, 0),
            (FailurePhase::Measured, 3),
        ] {
            assert_part_failure_error(
                BenchmarkFailure {
                    stage: FailureStage::Execute,
                    kind: FailureKind::Panic,
                    phase: Some(phase),
                    iteration: Some(iteration),
                    completed_iterations: 0,
                },
                BenchmarkReportError::InvalidPartFailureIteration {
                    year: 2025,
                    day: 2,
                    part: 2,
                    phase,
                    iteration,
                },
            );
        }
    }

    #[test]
    fn rejects_invalid_part_completed_iterations() {
        assert_part_failure_error(
            BenchmarkFailure {
                stage: FailureStage::Execute,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Warmup),
                iteration: Some(1),
                completed_iterations: 1,
            },
            BenchmarkReportError::InvalidPartCompletedIterations {
                year: 2025,
                day: 2,
                part: 2,
                expected: 0,
                actual: 1,
            },
        );

        assert_part_failure_error(
            BenchmarkFailure {
                stage: FailureStage::Execute,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Measured),
                iteration: Some(2),
                completed_iterations: 0,
            },
            BenchmarkReportError::InvalidPartCompletedIterations {
                year: 2025,
                day: 2,
                part: 2,
                expected: 1,
                actual: 0,
            },
        );
    }

    #[test]
    fn rejects_warmup_part_failure_when_warmup_is_zero() {
        let expected = ExpectedBenchmark {
            options: BenchmarkOptions::new(2, 0).unwrap(),
            days: vec![ExpectedBenchmarkDay {
                year: 2025,
                day: 1,
                parts: vec![Part::One],
            }],
        };
        let report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 0,
            days: vec![DayBenchmark {
                year: 2025,
                day: 1,
                outcome: DayBenchmarkOutcome::Measured {
                    parts: vec![failed_part(
                        1,
                        BenchmarkFailure {
                            stage: FailureStage::Parse,
                            kind: FailureKind::Panic,
                            phase: Some(FailurePhase::Warmup),
                            iteration: Some(1),
                            completed_iterations: 0,
                        },
                    )],
                },
            }],
        };
        assert_eq!(
            report.validate(&expected),
            Err(BenchmarkReportError::InvalidPartFailureIteration {
                year: 2025,
                day: 1,
                part: 1,
                phase: FailurePhase::Warmup,
                iteration: 1,
            })
        );
    }
}
