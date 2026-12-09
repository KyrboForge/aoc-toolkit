use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::core::PartResult;
use crate::runner::error::DayError;

pub struct DayReport {
    pub year: usize,
    pub day: usize,
    pub completed: Vec<PartResult>,
    pub outcome: Result<(), DayError>,
}

pub struct ExecutionReport {
    pub days: Vec<DayReport>,
}

impl ExecutionReport {
    pub fn total_days(&self) -> usize {
        self.days.len()
    }

    pub fn successful_days(&self) -> usize {
        self.days.iter().filter(|day| day.outcome.is_ok()).count()
    }

    pub fn failed_days(&self) -> usize {
        self.days.iter().filter(|day| day.outcome.is_err()).count()
    }

    pub fn is_success(&self) -> bool {
        self.days.iter().all(|day| day.outcome.is_ok())
    }

    pub fn total_duration(&self) -> Duration {
        self.days
            .iter()
            .flat_map(|day| day.completed.iter())
            .map(|part| part.duration)
            .sum()
    }

    pub(crate) fn write_progress_report(&self, path: &Path) -> io::Result<()> {
        self.write_report(path, ReportKind::Progress)
    }

    pub(crate) fn write_execution_report(
        &self,
        path: &Path,
        include_answers: bool,
    ) -> io::Result<()> {
        self.write_report(path, ReportKind::Execution { include_answers })
    }

    fn write_report(&self, path: &Path, kind: ReportKind) -> io::Result<()> {
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if matches!(
            kind,
            ReportKind::Execution {
                include_answers: true
            }
        ) {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options
            .open(path)?
            .write_all(self.to_json(kind).to_string().as_bytes())
    }

    fn to_json(&self, kind: ReportKind) -> Value {
        let days: Vec<_> = self
            .days
            .iter()
            .map(|day| {
                let mut parts: Vec<_> = day
                    .completed
                    .iter()
                    .map(|result| match kind {
                        ReportKind::Progress => {
                            json!({ "part": result.part as u8, "status": "succeeded" })
                        }
                        ReportKind::Execution { include_answers } => {
                            let mut part = json!({
                            "part": result.part as u8,
                            "status": "succeeded",
                            "duration": {
                                "seconds": result.duration.as_secs(),
                                "nanoseconds": result.duration.subsec_nanos(),
                            },
                            });
                            if include_answers {
                                part["answer"] = json!(result.answer);
                            }
                            part
                        }
                    })
                    .collect();

                let day_error = match &day.outcome {
                    Ok(()) => None,
                    Err(DayError::Input(_)) => Some("input"),
                    Err(DayError::Panic(_)) => Some("panic"),
                    Err(DayError::PartPanic { part, .. }) => {
                        parts.push(json!({ "part": *part as u8, "status": "panicked" }));
                        None
                    }
                };

                json!({
                    "year": day.year,
                    "day": day.day,
                    "parts": parts,
                    "day_error": day_error,
                })
            })
            .collect();

        match kind {
            ReportKind::Progress => json!({ "schema_version": 1, "days": days }),
            ReportKind::Execution { include_answers } => {
                let schema_version = if include_answers { 2 } else { 1 };
                json!({ "kind": "execution", "schema_version": schema_version, "days": days })
            }
        }
    }
}

#[derive(Clone, Copy)]
enum ReportKind {
    Progress,
    Execution { include_answers: bool },
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::{DayReport, ExecutionReport, ReportKind};
    use crate::core::{Part, PartResult};
    use crate::runner::error::DayError;

    #[cfg(unix)]
    #[test]
    fn answer_reports_are_private_in_a_searchable_directory() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().unwrap();
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o755)).unwrap();
        let path = directory.path().join("answers.json");
        let report = ExecutionReport {
            days: vec![DayReport {
                year: 2025,
                day: 3,
                completed: vec![PartResult {
                    part: Part::One,
                    answer: "synthetic answer".to_owned(),
                    duration: Duration::ZERO,
                }],
                outcome: Ok(()),
            }],
        };

        report.write_execution_report(&path, true).unwrap();

        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("synthetic answer")
        );
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
    }

    #[test]
    fn adds_timings_to_execution_reports_and_preserves_progress_schema() {
        let report = ExecutionReport {
            days: vec![DayReport {
                year: 2025,
                day: 3,
                completed: vec![PartResult {
                    part: Part::One,
                    answer: "synthetic answer".to_owned(),
                    duration: Duration::new(1, 42),
                }],
                outcome: Err(DayError::PartPanic {
                    part: Part::Two,
                    message: "synthetic panic".to_owned(),
                }),
            }],
        };

        let progress = report.to_json(ReportKind::Progress);
        assert_eq!(
            progress,
            json!({
                "schema_version": 1,
                "days": [{
                    "year": 2025,
                    "day": 3,
                    "parts": [
                        { "part": 1, "status": "succeeded" },
                        { "part": 2, "status": "panicked" }
                    ],
                    "day_error": null
                }]
            }),
        );

        let mut expected = progress;
        expected["kind"] = json!("execution");
        expected["days"][0]["parts"][0]["duration"] = json!({
            "seconds": 1,
            "nanoseconds": 42,
        });

        assert_eq!(
            report.to_json(ReportKind::Execution {
                include_answers: false
            }),
            expected
        );
        expected["schema_version"] = json!(2);
        expected["days"][0]["parts"][0]["answer"] = json!("synthetic answer");
        assert_eq!(
            report.to_json(ReportKind::Execution {
                include_answers: true
            }),
            expected
        );
    }
}
