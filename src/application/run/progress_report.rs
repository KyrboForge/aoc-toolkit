use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressReport {
    pub schema_version: u32,
    pub days: Vec<DayProgress>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DayProgress {
    pub year: usize,
    pub day: usize,
    pub parts: Vec<PartProgress>,
    pub day_error: Option<DayFailure>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartProgress {
    pub part: u8,
    pub status: PartStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PartStatus {
    Succeeded,
    Panicked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DayFailure {
    Input,
    Panic,
}

#[derive(Debug, thiserror::Error)]
pub enum ProgressReportError {
    #[error("Cannot decode runner progress report: {0}")]
    Decode(#[from] serde_json::Error),

    #[error("Unsupported runner progress report schema version: {0}")]
    UnsupportedVersion(u32),

    #[error("Runner progress report days do not match the execution plan")]
    UnexpectedDays,

    #[error("Invalid part outcomes for {year} / Day {day:02}")]
    InvalidParts { year: usize, day: usize },
}

impl ProgressReport {
    pub(super) fn decode(
        bytes: &[u8],
        planned_days: &[(usize, usize)],
        selected_part: Option<u8>,
    ) -> Result<Self, ProgressReportError> {
        #[derive(Deserialize)]
        struct Header {
            schema_version: u32,
        }

        let header: Header = serde_json::from_slice(bytes)?;
        if header.schema_version != 1 {
            return Err(ProgressReportError::UnsupportedVersion(
                header.schema_version,
            ));
        }

        let report: Self = serde_json::from_slice(bytes)?;
        if report
            .days
            .iter()
            .map(|day| (day.year, day.day))
            .ne(planned_days.iter().copied())
        {
            return Err(ProgressReportError::UnexpectedDays);
        }

        let expected = selected_part
            .as_ref()
            .map_or(&[1, 2][..], std::slice::from_ref);
        for day in &report.days {
            if !day.has_valid_parts(expected) {
                return Err(ProgressReportError::InvalidParts {
                    year: day.year,
                    day: day.day,
                });
            }
        }

        Ok(report)
    }
}

impl DayProgress {
    fn has_valid_parts(&self, expected: &[u8]) -> bool {
        if self.parts.len() > expected.len()
            || self
                .parts
                .iter()
                .zip(expected)
                .any(|(actual, expected)| actual.part != *expected)
        {
            return false;
        }

        let panicked = self
            .parts
            .last()
            .is_some_and(|part| part.status == PartStatus::Panicked);
        let earlier_parts = &self.parts[..self.parts.len().saturating_sub(1)];
        if earlier_parts
            .iter()
            .any(|part| part.status == PartStatus::Panicked)
        {
            return false;
        }

        match self.day_error {
            Some(DayFailure::Input) => self.parts.is_empty(),
            Some(DayFailure::Panic) => {
                !panicked && (self.parts.is_empty() || self.parts.len() == expected.len())
            }
            None => panicked || self.parts.len() == expected.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{ProgressReport, ProgressReportError};

    #[test]
    fn validates_report_against_plan_and_part_selection() {
        let planned_days = [(2025, 3)];
        let valid = json!({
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
        });

        let bytes = valid.to_string();
        assert!(ProgressReport::decode(bytes.as_bytes(), &planned_days, None).is_ok());
        assert!(matches!(
            ProgressReport::decode(bytes.as_bytes(), &planned_days, Some(2)),
            Err(ProgressReportError::InvalidParts { .. }),
        ));
        assert!(matches!(
            ProgressReport::decode(bytes.as_bytes(), &[(2025, 4)], None),
            Err(ProgressReportError::UnexpectedDays),
        ));

        let mut invalid = valid.clone();
        invalid["days"][0]["parts"][1]["part"] = json!(1);
        assert!(matches!(
            ProgressReport::decode(invalid.to_string().as_bytes(), &planned_days, None),
            Err(ProgressReportError::InvalidParts { .. }),
        ));

        let mut parse_panic = valid;
        parse_panic["days"][0]["parts"] = json!([]);
        parse_panic["days"][0]["day_error"] = json!("panic");
        assert!(
            ProgressReport::decode(parse_panic.to_string().as_bytes(), &planned_days, None).is_ok(),
        );
    }

    #[test]
    fn rejects_an_unknown_schema_before_decoding_its_payload() {
        assert!(matches!(
            ProgressReport::decode(br#"{"schema_version":2,"results":[]}"#, &[], None),
            Err(ProgressReportError::UnsupportedVersion(2)),
        ));
    }
}
