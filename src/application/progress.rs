use std::collections::BTreeMap;

use super::run::{PartStatus, ProgressReport};

/// Latest local execution outcomes for one project and language.
#[derive(Debug, Default)]
pub struct LocalProgress {
    parts: BTreeMap<(usize, usize, u8), PartStatus>,
}

impl LocalProgress {
    /// Records only the parts that ran in this execution.
    pub fn record(&mut self, report: &ProgressReport) {
        for day in &report.days {
            for part in &day.parts {
                self.parts
                    .insert((day.year, day.day, part.part), part.status);
            }
        }
    }

    /// Returns the last recorded outcome for a part, if it has run.
    #[must_use]
    pub fn part_status(&self, year: usize, day: usize, part: u8) -> Option<PartStatus> {
        self.parts.get(&(year, day, part)).copied()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{LocalProgress, PartStatus, ProgressReport};

    fn report(parts: &Value, day_error: &Value) -> ProgressReport {
        serde_json::from_value(json!({
            "schema_version": 1,
            "days": [{
                "year": 2025,
                "day": 3,
                "parts": parts,
                "day_error": day_error,
            }],
        }))
        .unwrap()
    }

    #[test]
    fn updates_only_the_part_that_ran() {
        let mut progress = LocalProgress::default();

        progress.record(&report(
            &json!([
                { "part": 1, "status": "succeeded" },
                { "part": 2, "status": "succeeded" }
            ]),
            &Value::Null,
        ));
        progress.record(&report(
            &json!([{ "part": 2, "status": "panicked" }]),
            &Value::Null,
        ));

        assert_eq!(
            progress.part_status(2025, 3, 1),
            Some(PartStatus::Succeeded)
        );
        assert_eq!(progress.part_status(2025, 3, 2), Some(PartStatus::Panicked));
        assert_eq!(progress.part_status(2025, 4, 1), None);
    }

    #[test]
    fn day_level_failure_preserves_previous_part_outcomes() {
        let mut progress = LocalProgress::default();

        progress.record(&report(
            &json!([{ "part": 1, "status": "succeeded" }]),
            &Value::Null,
        ));
        progress.record(&report(&json!([]), &json!("panic")));

        assert_eq!(
            progress.part_status(2025, 3, 1),
            Some(PartStatus::Succeeded)
        );
        assert_eq!(progress.part_status(2025, 3, 2), None);
    }
}
