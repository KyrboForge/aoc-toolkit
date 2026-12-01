use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{BenchmarkOptions, MAX_SAMPLE_NS, Statistics, StatisticsError};
use crate::core::Part;

/// Schema version of the benchmark report.
pub const BENCHMARK_REPORT_VERSION: u32 = 1;
/// Maximum UTF-8 byte length of a benchmark failure message.
pub const MAX_FAILURE_MESSAGE_BYTES: usize = 256;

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
    Completed {
        parts: Vec<PartBenchmark>,
    },
    Failed {
        /// Affected part number, if the failure is specific to one part.
        part: Option<u8>,
        kind: BenchmarkFailureKind,
        /// Short diagnostic supplied by the runner. Omit inputs and answers.
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchmarkFailureKind {
    Panic,
    Nondeterministic,
    /// A runner failure such as being unable to read the prepared input.
    Runner,
}

/// Raw parse and execution samples for one completed part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartBenchmark {
    /// Numeric part identifier (1 or 2).
    pub part: u8,
    pub parse_ns: Vec<u64>,
    pub execute_ns: Vec<u64>,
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
    #[error(
        "Benchmark failure message exceeds {MAX_FAILURE_MESSAGE_BYTES} bytes for {year} / Day {day:02}"
    )]
    FailureMessageTooLong { year: u16, day: u8 },
}

impl BenchmarkReport {
    /// Checks the report against the requested options and ordered execution plan.
    ///
    /// # Errors
    ///
    /// Returns an error for an unsupported schema version, an options or plan
    /// mismatch, invalid samples, or an oversized failure message.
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
            day.validate_parts(&planned.parts, self.iterations as usize)?;
        }
        Ok(())
    }
}

impl DayBenchmark {
    fn validate_parts(
        &self,
        planned: &[Part],
        iterations: usize,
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
            DayBenchmarkOutcome::Completed { parts } => {
                if parts
                    .iter()
                    .map(|part| part.part)
                    .ne(planned.iter().map(|part| *part as u8))
                {
                    return Err(mismatch);
                }
                for PartBenchmark {
                    part,
                    parse_ns,
                    execute_ns,
                } in parts
                {
                    let part = *part;
                    if parse_ns.len() != iterations || execute_ns.len() != iterations {
                        return Err(BenchmarkReportError::InvalidSampleCount { year, day, part });
                    }
                    if parse_ns
                        .iter()
                        .chain(execute_ns)
                        .any(|&sample| sample > MAX_SAMPLE_NS)
                    {
                        return Err(BenchmarkReportError::SampleTooLarge { year, day, part });
                    }
                }
            }
            DayBenchmarkOutcome::Failed { part, message, .. } => {
                if part.is_some_and(|number| !planned.iter().any(|part| *part as u8 == number)) {
                    return Err(mismatch);
                }
                if message.len() > MAX_FAILURE_MESSAGE_BYTES {
                    return Err(BenchmarkReportError::FailureMessageTooLong { year, day });
                }
            }
        }
        Ok(())
    }
}

impl PartBenchmark {
    /// Returns the parse and execution timing summaries, in that order.
    ///
    /// # Errors
    ///
    /// Returns an error if either series is empty or contains an oversized
    /// sample. A successfully validated report guarantees both series are valid.
    pub fn statistics(&self) -> Result<(Statistics, Statistics), StatisticsError> {
        Ok((
            Statistics::from_samples(&self.parse_ns)?,
            Statistics::from_samples(&self.execute_ns)?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BENCHMARK_REPORT_VERSION, BenchmarkFailureKind, BenchmarkOptions, BenchmarkReport,
        BenchmarkReportError, DayBenchmark, DayBenchmarkOutcome, ExpectedBenchmark,
        ExpectedBenchmarkDay, MAX_FAILURE_MESSAGE_BYTES, MAX_SAMPLE_NS, Part, PartBenchmark,
    };

    fn fixture() -> (BenchmarkReport, ExpectedBenchmark) {
        let timings = |part| PartBenchmark {
            part,
            parse_ns: vec![0, MAX_SAMPLE_NS],
            execute_ns: vec![1, 2],
        };
        let report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: 2,
            warmup: 1,
            days: vec![
                DayBenchmark {
                    year: 2025,
                    day: 1,
                    outcome: DayBenchmarkOutcome::Completed {
                        parts: vec![timings(1), timings(2)],
                    },
                },
                DayBenchmark {
                    year: 2025,
                    day: 2,
                    outcome: DayBenchmarkOutcome::Failed {
                        part: Some(2),
                        kind: BenchmarkFailureKind::Nondeterministic,
                        message: "Output changed between iterations".to_owned(),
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
                    parts: vec![Part::Two],
                },
            ],
        };
        (report, expected)
    }

    fn completed_parts(report: &mut BenchmarkReport) -> &mut Vec<PartBenchmark> {
        let DayBenchmarkOutcome::Completed { parts } = &mut report.days[0].outcome else {
            panic!("expected completed day");
        };
        parts
    }

    #[test]
    fn round_trips_and_validates_completed_and_failed_days() {
        let (report, expected) = fixture();
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["days"][0]["outcome"]["status"], "completed");
        assert_eq!(json["days"][0]["outcome"]["parts"][0]["part"], 1);
        assert_eq!(json["days"][1]["outcome"]["kind"], "nondeterministic");

        let mut decoded: BenchmarkReport = serde_json::from_value(json).unwrap();
        assert_eq!(decoded, report);
        assert_eq!(decoded.validate(&expected), Ok(()));

        let (parse, execute) = completed_parts(&mut decoded)[0].statistics().unwrap();
        assert_eq!((parse.samples, parse.median_ns), (2, 1 << 52));
        assert_eq!((execute.samples, execute.median_ns), (2, 2));
    }

    #[test]
    fn accepts_a_day_failure_without_a_part_and_the_message_size_limit() {
        let (mut report, expected) = fixture();
        report.days[1].outcome = DayBenchmarkOutcome::Failed {
            part: None,
            kind: BenchmarkFailureKind::Runner,
            message: "x".repeat(MAX_FAILURE_MESSAGE_BYTES),
        };
        assert_eq!(report.validate(&expected), Ok(()));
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
            "/days/1/outcome",
        ] {
            let mut invalid = json.clone();
            invalid.pointer_mut(pointer).unwrap()["unknown"] = serde_json::json!(true);
            assert!(serde_json::from_value::<BenchmarkReport>(invalid).is_err());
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
        let wrong_year = DayBenchmark {
            year: 2024,
            ..first.clone()
        };
        for days in [
            vec![first.clone()],
            vec![first.clone(), second.clone(), second.clone()],
            vec![wrong_year, second.clone()],
            vec![second.clone(), first.clone()],
            vec![first.clone(), first.clone()],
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
        let parts = completed_parts(&mut report).clone();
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
            *completed_parts(&mut report) = invalid_parts;
            assert_eq!(
                report.validate(&expected),
                Err(BenchmarkReportError::PartsMismatch { year: 2025, day: 1 })
            );
        }
    }

    #[test]
    fn rejects_duplicate_day_and_part_even_when_echoed_by_the_plan() {
        let (mut report, mut expected) = fixture();
        report.days.push(report.days[1].clone());
        expected.days.push(expected.days[1].clone());
        assert_eq!(
            report.validate(&expected),
            Err(BenchmarkReportError::DaysMismatch)
        );

        let (mut report, mut expected) = fixture();
        let parts = completed_parts(&mut report);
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
        completed_parts(&mut report)[0].parse_ns.pop();
        let error = BenchmarkReportError::InvalidSampleCount {
            year: 2025,
            day: 1,
            part: 1,
        };
        assert_eq!(report.validate(&expected), Err(error));

        let (mut report, expected) = fixture();
        completed_parts(&mut report)[0].execute_ns.push(0);
        assert_eq!(report.validate(&expected), Err(error));
    }

    #[test]
    fn rejects_oversized_samples_in_either_series() {
        let (mut report, expected) = fixture();
        completed_parts(&mut report)[0].parse_ns[0] = MAX_SAMPLE_NS + 1;
        let error = BenchmarkReportError::SampleTooLarge {
            year: 2025,
            day: 1,
            part: 1,
        };
        assert_eq!(report.validate(&expected), Err(error));

        let (mut report, expected) = fixture();
        completed_parts(&mut report)[0].execute_ns[0] = MAX_SAMPLE_NS + 1;
        assert_eq!(report.validate(&expected), Err(error));
    }

    #[test]
    fn rejects_unplanned_failure_part() {
        let (mut report, expected) = fixture();
        report.days[1].outcome = DayBenchmarkOutcome::Failed {
            part: Some(1),
            kind: BenchmarkFailureKind::Panic,
            message: "Solver panicked".to_owned(),
        };
        assert_eq!(
            report.validate(&expected),
            Err(BenchmarkReportError::PartsMismatch { year: 2025, day: 2 })
        );
    }

    #[test]
    fn rejects_failure_message_over_the_utf8_byte_limit() {
        let (mut report, expected) = fixture();
        report.days[1].outcome = DayBenchmarkOutcome::Failed {
            part: Some(2),
            kind: BenchmarkFailureKind::Panic,
            message: "é".repeat(MAX_FAILURE_MESSAGE_BYTES / 2 + 1),
        };
        assert_eq!(
            report.validate(&expected),
            Err(BenchmarkReportError::FailureMessageTooLong { year: 2025, day: 2 })
        );
    }
}
