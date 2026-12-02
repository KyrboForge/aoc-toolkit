use std::cmp::Ordering;

use thiserror::Error;

use super::compare::{ComparePolicy, PhaseComparison, compare_scoped};
use super::record::{BenchmarkRecord, PartRecord, is_valid_language_id};

/// Query parameters for filtering benchmark history runs and scoping comparisons.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryFilter {
    pub year: Option<u16>,
    pub day: Option<u8>,
    pub part: Option<u8>,
    pub language: Option<String>,
    pub profile: Option<String>,
    pub limit: Option<usize>,
}

/// Validation errors for [`HistoryFilter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum HistoryQueryError {
    #[error("Year must be between 2015 and 9999")]
    InvalidYear,
    #[error("Day must be between 1 and 25")]
    InvalidDay,
    #[error("Part must be either 1 or 2")]
    InvalidPart,
    #[error("Invalid language identifier")]
    InvalidLanguage,
    #[error("Invalid profile identifier")]
    InvalidProfile,
}

impl HistoryFilter {
    /// Validates selector bounds and identifier safety before querying history.
    ///
    /// # Errors
    ///
    /// Returns [`HistoryQueryError`] if any filter field is out of range or invalid.
    pub fn validate(&self) -> Result<(), HistoryQueryError> {
        if self.year.is_some_and(|year| !(2015..=9999).contains(&year)) {
            return Err(HistoryQueryError::InvalidYear);
        }
        if self.day.is_some_and(|day| !(1..=25).contains(&day)) {
            return Err(HistoryQueryError::InvalidDay);
        }
        if self.part.is_some_and(|part| !(1..=2).contains(&part)) {
            return Err(HistoryQueryError::InvalidPart);
        }
        if let Some(language) = &self.language
            && !is_valid_language_id(language)
        {
            return Err(HistoryQueryError::InvalidLanguage);
        }
        if let Some(profile) = &self.profile
            && (profile.is_empty()
                || profile.len() > 64
                || !profile
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
        {
            return Err(HistoryQueryError::InvalidProfile);
        }
        Ok(())
    }

    /// Returns `true` when `part` matches the year/day/part selector fields.
    #[must_use]
    pub fn matches_part(&self, part: &PartRecord) -> bool {
        self.year.is_none_or(|year| part.year == year)
            && self.day.is_none_or(|day| part.day == day)
            && self.part.is_none_or(|p| part.part == p)
    }

    /// Returns `true` when `record` matches language/profile filters and has
    /// at least one part matching the year/day/part selector fields.
    #[must_use]
    pub fn matches_record(&self, record: &BenchmarkRecord) -> bool {
        let metadata_ok = self
            .language
            .as_deref()
            .is_none_or(|language| record.language == language)
            && self
                .profile
                .as_deref()
                .is_none_or(|profile| record.profile == profile);
        metadata_ok && record.parts.iter().any(|part| self.matches_part(part))
    }
}

/// Filters `records` according to `filter`, sorted newest-first and truncated to `filter.limit`.
#[must_use]
pub fn filter_records<'a>(
    records: impl IntoIterator<Item = &'a BenchmarkRecord>,
    filter: &HistoryFilter,
) -> Vec<&'a BenchmarkRecord> {
    let mut matching: Vec<&'a BenchmarkRecord> = records
        .into_iter()
        .filter(|record| filter.matches_record(record))
        .collect();
    matching.sort_by(|lhs, rhs| rhs.cmp_chronological(lhs));
    if let Some(limit) = filter.limit {
        matching.truncate(limit);
    }
    matching
}

/// Selects the most recent earlier comparable record containing at least one
/// measured matching phase in common with `target` (scoped by `filter`).
#[must_use]
pub fn select_baseline<'a>(
    records: impl IntoIterator<Item = &'a BenchmarkRecord>,
    target: &BenchmarkRecord,
    filter: &HistoryFilter,
) -> Option<&'a BenchmarkRecord> {
    records
        .into_iter()
        .filter(|candidate| candidate.run_id != target.run_id)
        .filter(|candidate| candidate.cmp_chronological(target) == Ordering::Less)
        .filter(|candidate| filter.matches_record(candidate))
        .filter(|candidate| {
            let comparison = compare_scoped(
                candidate,
                target,
                filter.year,
                filter.day,
                filter.part,
                ComparePolicy {
                    allow_incomparable: false,
                },
            );
            comparison.comparability.is_comparable()
                && comparison.parts.iter().any(|part| {
                    matches!(part.parse, PhaseComparison::Measured { .. })
                        || matches!(part.execute, PhaseComparison::Measured { .. })
                })
        })
        .max_by(|lhs, rhs| lhs.cmp_chronological(rhs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchmark::history::record::test_support::{stats, valid_record};
    use crate::benchmark::history::record::{FailureRecord, PartRecord, PhaseRecord, RecordStatus};
    use crate::benchmark::{FailureKind, FailurePhase, FailureStage};

    #[test]
    fn filter_validates_bounds_and_sorts_newest_first_with_limit() {
        assert!(matches!(
            HistoryFilter {
                year: Some(2014),
                ..HistoryFilter::default()
            }
            .validate(),
            Err(HistoryQueryError::InvalidYear)
        ));
        assert!(matches!(
            HistoryFilter {
                day: Some(26),
                ..HistoryFilter::default()
            }
            .validate(),
            Err(HistoryQueryError::InvalidDay)
        ));
        assert!(matches!(
            HistoryFilter {
                part: Some(3),
                ..HistoryFilter::default()
            }
            .validate(),
            Err(HistoryQueryError::InvalidPart)
        ));
        assert!(matches!(
            HistoryFilter {
                language: Some("../bad".to_owned()),
                ..HistoryFilter::default()
            }
            .validate(),
            Err(HistoryQueryError::InvalidLanguage)
        ));

        let old = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z");
        let mid = valid_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02Z");
        let new = valid_record("20261202T000003000Z-00000003", "2026-12-02T00:00:03Z");

        let filtered = filter_records(
            [&old, &new, &mid],
            &HistoryFilter {
                year: Some(2024),
                limit: Some(2),
                ..HistoryFilter::default()
            },
        );
        assert_eq!(filtered, vec![&new, &mid]);
    }

    #[test]
    fn select_baseline_skips_newer_incomparable_failed_and_non_matching_runs() {
        let old_ok = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z");

        let mut mid_wrong_profile =
            valid_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02Z");
        mid_wrong_profile.profile = "dev".to_owned();

        let mut mid_failed = valid_record("20261202T000003000Z-00000003", "2026-12-02T00:00:03Z");
        mid_failed.parts[0].parse = PhaseRecord::Missing;
        mid_failed.parts[0].execute = PhaseRecord::Failed(FailureRecord {
            stage: FailureStage::Execute,
            kind: FailureKind::Panic,
            phase: Some(FailurePhase::Measured),
            iteration: Some(1),
            completed_iterations: 0,
            message: None,
        });
        mid_failed.summary.parts_ok = 0;
        mid_failed.summary.parts_failed = 1;
        mid_failed.summary.status = RecordStatus::Failed;

        let mut mid_other_part =
            valid_record("20261202T000004000Z-00000004", "2026-12-02T00:00:04Z");
        mid_other_part.parts[0].part = 2;

        let target = valid_record("20261202T000005000Z-00000005", "2026-12-02T00:00:05Z");
        let newer = valid_record("20261202T000006000Z-00000006", "2026-12-02T00:00:06Z");

        let pool = [
            &old_ok,
            &mid_wrong_profile,
            &mid_failed,
            &mid_other_part,
            &target,
            &newer,
        ];
        let selected = select_baseline(pool, &target, &HistoryFilter::default()).unwrap();
        assert_eq!(selected.run_id, old_ok.run_id);

        // When target ran both parts and a later run measured part 2, scoping to part 1 still picks `old_ok`.
        let mut target_both = target.clone();
        target_both.parts.push(PartRecord {
            year: 2024,
            day: 7,
            part: 2,
            parse: PhaseRecord::Measured(stats(10, 10, 10, 10, 100)),
            execute: PhaseRecord::Measured(stats(20, 20, 20, 20, 100)),
        });
        let scoped = select_baseline(
            [&old_ok, &mid_other_part],
            &target_both,
            &HistoryFilter {
                part: Some(1),
                ..HistoryFilter::default()
            },
        )
        .unwrap();
        assert_eq!(scoped.run_id, old_ok.run_id);
    }
}
