use std::cmp::Ordering;
use std::fmt;

use thiserror::Error;

use super::compare::{ComparePolicy, Comparison, PartKey, compare_scoped};
use super::record::{BenchmarkRecord, PartRecord, RunId, is_valid_language_id};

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

/// Why no automatic baseline exists for one part of a target run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoBaselineReason {
    /// No strictly older record contains this part.
    NoEarlierResult,
    /// Older records contain the part, but none measured both phases successfully.
    NoSuccessfulEarlierResult,
    /// Older successful results exist, but none is comparable under the policy.
    NoComparableEarlierResult,
    /// The search stopped at the scan cap after inspecting this many records.
    NotFoundWithinScanLimit(usize),
}

impl fmt::Display for NoBaselineReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoEarlierResult => "no earlier run recorded this part",
            Self::NoSuccessfulEarlierResult => "no earlier run measured this part successfully",
            Self::NoComparableEarlierResult => {
                "no earlier successful result is comparable (project, language, profile, \
                 OS, architecture, methodology or input identity differ)"
            }
            Self::NotFoundWithinScanLimit(scanned) => {
                return write!(
                    f,
                    "no baseline found within the last {scanned} records scanned"
                );
            }
        })
    }
}

/// Baseline chosen for one part, with its comparison scoped to that part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartBaseline {
    pub baseline_run_id: RunId,
    pub baseline_recorded_at: String,
    pub comparison: Comparison,
}

/// Outcome of baseline selection for one part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartBaselineOutcome {
    Baseline(Box<PartBaseline>),
    NoBaseline(NoBaselineReason),
}

/// Typed per-part baseline selection result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartBaselineResult {
    pub key: PartKey,
    pub outcome: PartBaselineOutcome,
}

/// Selects, independently for every successful part of `target`, the most
/// recent strictly older record that measured the same part successfully and
/// is comparable (or comparable with caveats) under the default policy.
///
/// Failed or incomplete parts are never targets or baselines. Parts are
/// returned in `(year, day, part)` order; a part without a baseline carries a
/// typed [`NoBaselineReason`] and does not stop other parts being compared.
#[must_use]
pub fn select_baselines<'a>(
    records: impl IntoIterator<Item = &'a BenchmarkRecord>,
    target: &BenchmarkRecord,
    filter: &HistoryFilter,
) -> Vec<PartBaselineResult> {
    let mut search = BaselineSearch::new(target, filter);
    for candidate in records {
        search.observe(candidate);
    }
    search.finish(None)
}

struct PartSearch {
    key: PartKey,
    with_part: bool,
    successful: bool,
    chosen: Option<(Option<u128>, RunId, PartBaseline)>,
}

/// Incremental form of [`select_baselines`] for streaming candidates in any order.
///
/// Feed candidates with [`observe`](Self::observe) (newest first lets
/// [`is_complete`](Self::is_complete) stop the scan early), then call
/// [`finish`](Self::finish).
pub struct BaselineSearch<'t> {
    target: &'t BenchmarkRecord,
    filter: &'t HistoryFilter,
    parts: Vec<PartSearch>,
}

impl<'t> BaselineSearch<'t> {
    #[must_use]
    pub fn new(target: &'t BenchmarkRecord, filter: &'t HistoryFilter) -> Self {
        let mut targets: Vec<&PartRecord> = target
            .parts
            .iter()
            .filter(|part| part.is_success() && filter.matches_part(part))
            .collect();
        targets.sort_by_key(|part| (part.year, part.day, part.part));
        let parts = targets
            .into_iter()
            .map(|part| PartSearch {
                key: PartKey {
                    year: part.year,
                    day: part.day,
                    part: part.part,
                },
                with_part: false,
                successful: false,
                chosen: None,
            })
            .collect();
        Self {
            target,
            filter,
            parts,
        }
    }

    /// Considers one candidate; records that are not strictly older or do not match are ignored.
    pub fn observe(&mut self, candidate: &BenchmarkRecord) {
        let target = self.target;
        if candidate.run_id == target.run_id
            || candidate.cmp_chronological(target) != Ordering::Less
            || self
                .filter
                .language
                .as_deref()
                .is_some_and(|l| candidate.language != l)
            || self
                .filter
                .profile
                .as_deref()
                .is_some_and(|p| candidate.profile != p)
        {
            return;
        }
        for state in &mut self.parts {
            let key = state.key;
            let Some(part) = candidate.part(key.year, key.day, key.part) else {
                continue;
            };
            state.with_part = true;
            if !part.is_success() {
                continue;
            }
            state.successful = true;
            let comparison = compare_scoped(
                candidate,
                target,
                Some(key.year),
                Some(key.day),
                Some(key.part),
                ComparePolicy::default(),
            );
            if !comparison.comparability.is_comparable() || comparison.parts.is_empty() {
                continue;
            }
            let order = (
                candidate.recorded_at_epoch_nanos(),
                candidate.run_id.clone(),
            );
            if state
                .chosen
                .as_ref()
                .is_some_and(|(nanos, id, _)| (*nanos, id) >= (order.0, &order.1))
            {
                continue;
            }
            state.chosen = Some((
                order.0,
                order.1,
                PartBaseline {
                    baseline_run_id: candidate.run_id.clone(),
                    baseline_recorded_at: candidate.recorded_at.clone(),
                    comparison,
                },
            ));
        }
    }

    /// True once every target part has a baseline, so scanning older records is pointless.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.parts.iter().all(|state| state.chosen.is_some())
    }

    /// Produces per-part results. `scan_stopped_after` is `Some(n)` when the search
    /// ended at the scan cap after `n` records, which is reported distinctly from
    /// "no earlier result" for parts still without a baseline.
    #[must_use]
    pub fn finish(self, scan_stopped_after: Option<usize>) -> Vec<PartBaselineResult> {
        self.parts
            .into_iter()
            .map(|state| {
                let outcome = match (state.chosen, scan_stopped_after) {
                    (Some((_, _, baseline)), _) => {
                        PartBaselineOutcome::Baseline(Box::new(baseline))
                    }
                    (None, Some(scanned)) => PartBaselineOutcome::NoBaseline(
                        NoBaselineReason::NotFoundWithinScanLimit(scanned),
                    ),
                    (None, None) if !state.with_part => {
                        PartBaselineOutcome::NoBaseline(NoBaselineReason::NoEarlierResult)
                    }
                    (None, None) if !state.successful => {
                        PartBaselineOutcome::NoBaseline(NoBaselineReason::NoSuccessfulEarlierResult)
                    }
                    (None, None) => {
                        PartBaselineOutcome::NoBaseline(NoBaselineReason::NoComparableEarlierResult)
                    }
                };
                PartBaselineResult {
                    key: state.key,
                    outcome,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchmark::history::record::test_support::{stats, valid_record};
    use crate::benchmark::history::record::{
        FailureRecord, Metadata, PartRecord, PhaseRecord, RecordStatus,
    };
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

    fn two_part_record(id: &str, ts: &str, part2: bool) -> BenchmarkRecord {
        let mut record = valid_record(id, ts);
        if part2 {
            record.parts.push(PartRecord {
                year: 2024,
                day: 7,
                part: 2,
                parse: PhaseRecord::Measured(stats(10, 10, 10, 10, 100)),
                execute: PhaseRecord::Measured(stats(20, 20, 20, 20, 100)),
            });
        }
        record
    }

    fn outcome(results: &[PartBaselineResult], part: u8) -> &PartBaselineOutcome {
        &results.iter().find(|r| r.key.part == part).unwrap().outcome
    }

    #[test]
    fn parts_get_baselines_from_different_runs_and_gaps_are_typed() {
        // Y (oldest) has parts 1+2, X (newer) lacks part 2 entirely.
        let y = two_part_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z", true);
        let x = two_part_record(
            "20261202T000002000Z-00000002",
            "2026-12-02T00:00:02Z",
            false,
        );
        let target = two_part_record("20261202T000003000Z-00000003", "2026-12-02T00:00:03Z", true);

        let results = select_baselines([&y, &x, &target], &target, &HistoryFilter::default());
        assert_eq!(results.len(), 2);
        let PartBaselineOutcome::Baseline(p1) = outcome(&results, 1) else {
            panic!("part 1 needs a baseline");
        };
        assert_eq!(p1.baseline_run_id, x.run_id);
        assert_eq!(p1.baseline_recorded_at, "2026-12-02T00:00:02Z");
        let PartBaselineOutcome::Baseline(p2) = outcome(&results, 2) else {
            panic!("part 2 needs a baseline");
        };
        assert_eq!(p2.baseline_run_id, y.run_id);
        assert_eq!(p2.comparison.parts.len(), 1);
        assert_eq!(p2.comparison.parts[0].part, 2);

        // Only the first run: nothing earlier for either part.
        let first = select_baselines([&y], &y, &HistoryFilter::default());
        assert!(first.iter().all(
            |r| r.outcome == PartBaselineOutcome::NoBaseline(NoBaselineReason::NoEarlierResult)
        ));

        // Part 2 has no earlier result at all while part 1 is still compared.
        let results = select_baselines([&x, &target], &target, &HistoryFilter::default());
        assert!(matches!(
            outcome(&results, 1),
            PartBaselineOutcome::Baseline(_)
        ));
        assert_eq!(
            outcome(&results, 2),
            &PartBaselineOutcome::NoBaseline(NoBaselineReason::NoEarlierResult)
        );
    }

    #[test]
    fn failed_incomplete_newer_and_incomparable_results_are_never_baselines() {
        let old_ok = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z");

        let mut wrong_profile =
            valid_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02Z");
        wrong_profile.profile = "dev".to_owned();

        let mut failed = valid_record("20261202T000003000Z-00000003", "2026-12-02T00:00:03Z");
        failed.parts[0].parse = PhaseRecord::Missing;
        failed.parts[0].execute = PhaseRecord::Failed(FailureRecord {
            stage: FailureStage::Execute,
            kind: FailureKind::Panic,
            phase: Some(FailurePhase::Measured),
            iteration: Some(1),
            completed_iterations: 0,
        });
        failed.summary.parts_ok = 0;
        failed.summary.parts_failed = 1;
        failed.summary.status = RecordStatus::Failed;

        let mut incomplete = valid_record("20261202T000004000Z-00000004", "2026-12-02T00:00:04Z");
        incomplete.parts[0].parse = PhaseRecord::Missing;

        let target = valid_record("20261202T000005000Z-00000005", "2026-12-02T00:00:05Z");
        let newer = valid_record("20261202T000006000Z-00000006", "2026-12-02T00:00:06Z");

        let pool = [
            &old_ok,
            &wrong_profile,
            &failed,
            &incomplete,
            &target,
            &newer,
        ];
        let results = select_baselines(pool, &target, &HistoryFilter::default());
        let PartBaselineOutcome::Baseline(found) = outcome(&results, 1) else {
            panic!("expected baseline");
        };
        assert_eq!(found.baseline_run_id, old_ok.run_id);

        // Only failed/incomplete/incomparable history: typed reasons, never used.
        let results = select_baselines([&failed, &incomplete], &target, &HistoryFilter::default());
        assert_eq!(
            outcome(&results, 1),
            &PartBaselineOutcome::NoBaseline(NoBaselineReason::NoSuccessfulEarlierResult)
        );
        let results = select_baselines([&wrong_profile], &target, &HistoryFilter::default());
        assert_eq!(
            outcome(&results, 1),
            &PartBaselineOutcome::NoBaseline(NoBaselineReason::NoComparableEarlierResult)
        );

        // A known-different input identity is not comparable and never selected.
        let mut other_input = valid_record("20261202T000007000Z-00000007", "2026-12-02T00:00:07Z");
        other_input.input_identity = Metadata::Available("synthetic-a".to_owned());
        let mut target_input = valid_record("20261202T000008000Z-00000008", "2026-12-02T00:00:08Z");
        target_input.input_identity = Metadata::Available("synthetic-b".to_owned());
        let results = select_baselines([&other_input], &target_input, &HistoryFilter::default());
        assert_eq!(
            outcome(&results, 1),
            &PartBaselineOutcome::NoBaseline(NoBaselineReason::NoComparableEarlierResult)
        );

        // A failed target part is not a target at all.
        let results = select_baselines([&old_ok], &failed, &HistoryFilter::default());
        assert_eq!(results, Vec::new());
    }

    #[test]
    fn same_timestamp_ties_break_by_run_id_and_part_scope_filters_targets() {
        let a = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z");
        let b = valid_record("20261202T000001000Z-00000002", "2026-12-02T00:00:01Z");
        let target = two_part_record("20261202T000002000Z-00000003", "2026-12-02T00:00:02Z", true);
        let results = select_baselines([&a, &b], &target, &HistoryFilter::default());
        let PartBaselineOutcome::Baseline(found) = outcome(&results, 1) else {
            panic!("expected baseline");
        };
        assert_eq!(found.baseline_run_id, b.run_id);

        let scoped = select_baselines(
            [&a, &b],
            &target,
            &HistoryFilter {
                part: Some(2),
                ..HistoryFilter::default()
            },
        );
        assert_eq!(scoped.len(), 1);
        assert_eq!(scoped[0].key.part, 2);
    }
}
