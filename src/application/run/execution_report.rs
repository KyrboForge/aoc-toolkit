use serde::Deserialize;

use super::{DayFailure, PartStatus, ProgressReport};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerExecutionReport {
    kind: String,
    schema_version: u32,
    pub days: Vec<ExecutionDay>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionDay {
    pub year: usize,
    pub day: usize,
    pub parts: Vec<ExecutionPart>,
    pub day_error: Option<DayFailure>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionPart {
    pub part: u8,
    pub status: PartStatus,
    pub duration: Option<ExecutionDuration>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionDuration {
    pub seconds: u64,
    pub nanoseconds: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum ExecutionReportError {
    #[error("Cannot decode runner execution report: {0}")]
    Decode(#[from] serde_json::Error),

    #[error("Unsupported runner execution report kind or schema version")]
    UnsupportedSchema,

    #[error("Runner execution report does not match the validated progress report")]
    OutcomeMismatch,

    #[error("Invalid duration for {year} / Day {day:02} / Part {part}")]
    InvalidDuration { year: usize, day: usize, part: u8 },
}

impl RunnerExecutionReport {
    pub(super) fn decode(
        bytes: &[u8],
        progress: Option<&ProgressReport>,
    ) -> Result<Self, ExecutionReportError> {
        let report: Self = serde_json::from_slice(bytes)?;
        if report.kind != "execution" || report.schema_version != 1 {
            return Err(ExecutionReportError::UnsupportedSchema);
        }

        let progress = progress.ok_or(ExecutionReportError::OutcomeMismatch)?;
        if report.days.len() != progress.days.len() {
            return Err(ExecutionReportError::OutcomeMismatch);
        }

        for (day, expected) in report.days.iter().zip(&progress.days) {
            if (day.year, day.day, day.day_error)
                != (expected.year, expected.day, expected.day_error)
                || day
                    .parts
                    .iter()
                    .map(|part| (part.part, part.status))
                    .ne(expected.parts.iter().map(|part| (part.part, part.status)))
            {
                return Err(ExecutionReportError::OutcomeMismatch);
            }

            for part in &day.parts {
                let valid = match (part.status, &part.duration) {
                    (PartStatus::Succeeded, Some(duration)) => duration.nanoseconds < 1_000_000_000,
                    (PartStatus::Panicked, None) => true,
                    _ => false,
                };

                if !valid {
                    return Err(ExecutionReportError::InvalidDuration {
                        year: day.year,
                        day: day.day,
                        part: part.part,
                    });
                }
            }
        }

        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{ExecutionReportError, RunnerExecutionReport};
    use crate::application::run::ProgressReport;

    #[test]
    fn validates_timings_and_outcomes_against_progress() {
        let progress = ProgressReport::decode(
            br#"{
                "schema_version": 1,
                "days": [{
                    "year": 2025,
                    "day": 3,
                    "parts": [
                        {"part": 1, "status": "succeeded"},
                        {"part": 2, "status": "panicked"}
                    ],
                    "day_error": null
                }]
            }"#,
            &[(2025, 3)],
            None,
        )
        .unwrap();

        let mut execution = json!({
            "kind": "execution",
            "schema_version": 1,
            "days": [{
                "year": 2025,
                "day": 3,
                "parts": [
                    {
                        "part": 1,
                        "status": "succeeded",
                        "duration": {"seconds": 1, "nanoseconds": 42}
                    },
                    {"part": 2, "status": "panicked"}
                ],
                "day_error": null
            }]
        });

        let bytes = serde_json::to_vec(&execution).unwrap();
        let report = RunnerExecutionReport::decode(&bytes, Some(&progress)).unwrap();
        let duration = report.days[0].parts[0].duration.as_ref().unwrap();
        assert_eq!((duration.seconds, duration.nanoseconds), (1, 42));

        assert!(matches!(
            RunnerExecutionReport::decode(&bytes, None),
            Err(ExecutionReportError::OutcomeMismatch),
        ));

        execution["days"][0]["parts"][0]["duration"]["nanoseconds"] = json!(1_000_000_000);
        let invalid = serde_json::to_vec(&execution).unwrap();
        assert!(matches!(
            RunnerExecutionReport::decode(&invalid, Some(&progress)),
            Err(ExecutionReportError::InvalidDuration { part: 1, .. }),
        ));

        execution["days"][0]["day"] = json!(4);
        let wrong_day = serde_json::to_vec(&execution).unwrap();
        assert!(matches!(
            RunnerExecutionReport::decode(&wrong_day, Some(&progress)),
            Err(ExecutionReportError::OutcomeMismatch),
        ));
    }
}
