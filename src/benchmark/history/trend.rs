use std::fmt;

use super::compare::{Reason, collect_reasons};
use super::record::{BenchmarkRecord, Metadata, PhaseKind, PhaseRecord, RunId};

/// Filters applied before selecting the anchor measurement for [`trend_points`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrendFilter {
    pub profile: Option<String>,
    pub os: Option<String>,
    pub arch: Option<String>,
    pub project_id: Option<String>,
    pub language: Option<String>,
    pub methodology_version: Option<u32>,
}

impl TrendFilter {
    fn matches(&self, record: &BenchmarkRecord) -> bool {
        self.profile
            .as_deref()
            .is_none_or(|profile| record.profile == profile)
            && self
                .os
                .as_deref()
                .is_none_or(|os| record.environment.os == os)
            && self
                .arch
                .as_deref()
                .is_none_or(|arch| record.environment.arch == arch)
            && self
                .project_id
                .as_deref()
                .is_none_or(|project_id| record.project.id == project_id)
            && self
                .language
                .as_deref()
                .is_none_or(|language| record.language == language)
            && self
                .methodology_version
                .is_none_or(|version| record.methodology_version == version)
    }
}

/// One measured median sample point along a single part/phase trend series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrendPoint {
    pub run_id: RunId,
    pub ts: String,
    pub median_ns: u64,
}

/// Measurement condition that differs between a candidate and the trend anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrendExclusion {
    Project,
    Language,
    Profile,
    Os,
    Arch,
    Methodology,
    InputIdentity,
    Runtime,
    Hardware,
}

impl fmt::Display for TrendExclusion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Project => "project scope",
            Self::Language => "language",
            Self::Profile => "build profile",
            Self::Os => "operating system",
            Self::Arch => "CPU architecture",
            Self::Methodology => "measurement methodology",
            Self::InputIdentity => "input identity",
            Self::Runtime => "runtime",
            Self::Hardware => "hardware",
        })
    }
}

/// A measured point left out of a series because its conditions differ from the anchor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcludedTrendPoint {
    pub run_id: RunId,
    pub reasons: Vec<TrendExclusion>,
}

/// Trend points sharing the anchor's conditions plus the points excluded from them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrendSeries {
    pub points: Vec<TrendPoint>,
    pub excluded: Vec<ExcludedTrendPoint>,
}

/// Extracts an oldest-to-newest series of measured median timings for `(year, day, part, phase)`.
///
/// Failed or missing phases are not candidates. Among runs matching `filter`,
/// the newest valid measurement is the anchor. A candidate joins the series
/// only if project scope, language, profile, OS, architecture, methodology,
/// input identity, runtime and hardware all equal the anchor's. Unknown
/// (unavailable) identity never equals a known one; points whose value is
/// unknown on both sides group together. Other candidates are reported in
/// [`TrendSeries::excluded`] with typed reasons, never silently merged.
#[must_use]
pub fn trend_points<'a>(
    records: impl IntoIterator<Item = &'a BenchmarkRecord>,
    year: u16,
    day: u8,
    part: u8,
    phase: PhaseKind,
    filter: &TrendFilter,
) -> TrendSeries {
    let mut candidates: Vec<(&'a BenchmarkRecord, u64)> = records
        .into_iter()
        .filter(|record| filter.matches(record))
        .filter_map(|record| {
            let part_record = record.part(year, day, part)?;
            let PhaseRecord::Measured(stats) = part_record.usable_phase(phase) else {
                return None;
            };
            Some((record, stats.median_ns))
        })
        .collect();

    candidates.sort_by(|(lhs, _), (rhs, _)| lhs.cmp_chronological(rhs));

    let Some(&(anchor, _)) = candidates.last() else {
        return TrendSeries::default();
    };

    let mut series = TrendSeries::default();
    for (record, median_ns) in candidates {
        let reasons = trend_mismatches(anchor, record);
        if reasons.is_empty() {
            series.points.push(TrendPoint {
                run_id: record.run_id.clone(),
                ts: record.recorded_at.clone(),
                median_ns,
            });
        } else {
            series.excluded.push(ExcludedTrendPoint {
                run_id: record.run_id.clone(),
                reasons,
            });
        }
    }
    series
}

fn trend_mismatches(anchor: &BenchmarkRecord, candidate: &BenchmarkRecord) -> Vec<TrendExclusion> {
    let mut reasons: Vec<TrendExclusion> = collect_reasons(anchor, candidate, false)
        .into_iter()
        .filter_map(|reason| match reason {
            Reason::DifferentProject => Some(TrendExclusion::Project),
            Reason::DifferentLanguage => Some(TrendExclusion::Language),
            Reason::DifferentProfile => Some(TrendExclusion::Profile),
            Reason::DifferentOs => Some(TrendExclusion::Os),
            Reason::DifferentArch => Some(TrendExclusion::Arch),
            Reason::DifferentMethodology => Some(TrendExclusion::Methodology),
            // Identity is handled below so unknown-vs-known also mismatches.
            Reason::DifferentInputIdentity | Reason::NoMatchingParts => None,
        })
        .collect();
    for (reason, lhs, rhs) in [
        (
            TrendExclusion::InputIdentity,
            &anchor.input_identity,
            &candidate.input_identity,
        ),
        (TrendExclusion::Runtime, &anchor.runtime, &candidate.runtime),
        (
            TrendExclusion::Hardware,
            &anchor.environment.hardware,
            &candidate.environment.hardware,
        ),
    ] {
        if known(lhs) != known(rhs) {
            reasons.push(reason);
        }
    }
    reasons
}

fn known(value: &Metadata<String>) -> Option<&str> {
    match value {
        Metadata::Available(value) => Some(value),
        Metadata::Unavailable(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchmark::history::record::MetadataUnavailableReason;
    use crate::benchmark::history::record::test_support::{stats, valid_record};
    use crate::benchmark::history::record::{FailureRecord, RecordStatus};
    use crate::benchmark::{FailureKind, FailurePhase, FailureStage, MAX_SAMPLE_NS};

    fn measured_run(id: &str, ts: &str, profile: &str, median_ns: u64) -> BenchmarkRecord {
        let mut record = valid_record(id, ts);
        record.profile = profile.to_owned();
        record.parts[0].execute =
            PhaseRecord::Measured(stats(median_ns, median_ns, median_ns, median_ns, 100));
        record
    }

    #[test]
    fn handles_empty_single_constant_zero_and_huge_values() {
        let empty: Vec<BenchmarkRecord> = Vec::new();
        assert_eq!(
            trend_points(
                &empty,
                2024,
                7,
                1,
                PhaseKind::Execute,
                &TrendFilter::default()
            )
            .points,
            []
        );

        let one = [measured_run(
            "20261202T000001000Z-00000001",
            "2026-12-02T00:00:01Z",
            "release",
            42,
        )];
        let single = trend_points(
            &one,
            2024,
            7,
            1,
            PhaseKind::Execute,
            &TrendFilter::default(),
        )
        .points;
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].median_ns, 42);

        let series = [
            measured_run(
                "20261202T000003000Z-00000003",
                "2026-12-02T00:00:03Z",
                "release",
                MAX_SAMPLE_NS,
            ),
            measured_run(
                "20261202T000001000Z-00000001",
                "2026-12-02T00:00:01Z",
                "release",
                0,
            ),
            measured_run(
                "20261202T000002000Z-00000002",
                "2026-12-02T00:00:02Z",
                "release",
                0,
            ),
        ];
        let points = trend_points(
            &series,
            2024,
            7,
            1,
            PhaseKind::Execute,
            &TrendFilter::default(),
        )
        .points;
        assert_eq!(
            points
                .iter()
                .map(|point| point.median_ns)
                .collect::<Vec<_>>(),
            vec![0, 0, MAX_SAMPLE_NS]
        );
        assert_eq!(points[0].ts, "2026-12-02T00:00:01Z");
        assert_eq!(points[2].ts, "2026-12-02T00:00:03Z");
    }

    #[test]
    fn excludes_failed_missing_and_incompatible_profiles() {
        let ok_old = measured_run(
            "20261202T000001000Z-00000001",
            "2026-12-02T00:00:01Z",
            "release",
            100,
        );
        let dev_mid = measured_run(
            "20261202T000002000Z-00000002",
            "2026-12-02T00:00:02Z",
            "dev",
            9_000,
        );
        let mut failed = measured_run(
            "20261202T000003000Z-00000003",
            "2026-12-02T00:00:03Z",
            "release",
            200,
        );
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

        let mut missing_part = measured_run(
            "20261202T000004000Z-00000004",
            "2026-12-02T00:00:04Z",
            "release",
            300,
        );
        missing_part.parts[0].day = 8;

        let ok_new = measured_run(
            "20261202T000005000Z-00000005",
            "2026-12-02T00:00:05Z",
            "release",
            80,
        );

        let all = [ok_old, dev_mid, failed, missing_part, ok_new];
        let release_trend = trend_points(
            &all,
            2024,
            7,
            1,
            PhaseKind::Execute,
            &TrendFilter::default(),
        )
        .points;
        assert_eq!(
            release_trend
                .iter()
                .map(|point| point.median_ns)
                .collect::<Vec<_>>(),
            vec![100, 80]
        );

        let dev_trend = trend_points(
            &all,
            2024,
            7,
            1,
            PhaseKind::Execute,
            &TrendFilter {
                profile: Some("dev".to_owned()),
                ..TrendFilter::default()
            },
        )
        .points;
        assert_eq!(
            dev_trend
                .iter()
                .map(|point| point.median_ns)
                .collect::<Vec<_>>(),
            vec![9_000]
        );
    }

    fn at(id: &str, ts: &str, median_ns: u64) -> BenchmarkRecord {
        measured_run(id, ts, "release", median_ns)
    }

    #[test]
    fn excludes_and_counts_points_under_materially_different_conditions() {
        let mut other_runtime = at("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z", 10);
        other_runtime.runtime = Metadata::Available("rustc 1.90.0 (synthetic)".to_owned());
        let mut other_hw = at("20261202T000002000Z-00000002", "2026-12-02T00:00:02Z", 20);
        other_hw.environment.hardware = Metadata::Available("other-cpu".to_owned());
        let mut other_input = at("20261202T000003000Z-00000003", "2026-12-02T00:00:03Z", 30);
        other_input.input_identity = Metadata::Available("synthetic-a".to_owned());
        let same = at("20261202T000004000Z-00000004", "2026-12-02T00:00:04Z", 40);
        let anchor = at("20261202T000005000Z-00000005", "2026-12-02T00:00:05Z", 50);

        let series = trend_points(
            [&other_runtime, &other_hw, &other_input, &same, &anchor],
            2024,
            7,
            1,
            PhaseKind::Execute,
            &TrendFilter::default(),
        );
        assert_eq!(
            series
                .points
                .iter()
                .map(|p| p.median_ns)
                .collect::<Vec<_>>(),
            vec![40, 50]
        );
        let reasons: Vec<_> = series
            .excluded
            .iter()
            .map(|e| (e.run_id.to_string(), e.reasons.clone()))
            .collect();
        assert_eq!(
            reasons,
            vec![
                (
                    "20261202T000001000Z-00000001".to_owned(),
                    vec![TrendExclusion::Runtime]
                ),
                (
                    "20261202T000002000Z-00000002".to_owned(),
                    vec![TrendExclusion::Hardware]
                ),
                (
                    "20261202T000003000Z-00000003".to_owned(),
                    vec![TrendExclusion::InputIdentity]
                ),
            ]
        );
    }

    #[test]
    fn unknown_does_not_match_known_but_all_unknown_points_group() {
        let mut unknown_old = at("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z", 10);
        unknown_old.runtime = Metadata::Unavailable(MetadataUnavailableReason::CommandFailed);
        let mut unknown_new = at("20261202T000002000Z-00000002", "2026-12-02T00:00:02Z", 20);
        unknown_new.runtime = Metadata::Unavailable(MetadataUnavailableReason::NotAvailable);
        let known_old = at("20261202T000000000Z-00000000", "2026-12-02T00:00:00Z", 5);

        let series = trend_points(
            [&known_old, &unknown_old, &unknown_new],
            2024,
            7,
            1,
            PhaseKind::Execute,
            &TrendFilter::default(),
        );
        assert_eq!(series.points.len(), 2);
        assert_eq!(series.excluded.len(), 1);
        assert_eq!(series.excluded[0].reasons, vec![TrendExclusion::Runtime]);
    }

    #[test]
    fn ignores_measurements_of_failed_or_incomplete_parts() {
        let ok = measured_run(
            "20261202T000001000Z-00000001",
            "2026-12-02T00:00:01Z",
            "release",
            10,
        );
        // Hand-built records bypassing validation: a Measured phase beside a failure or gap.
        let mut incomplete = measured_run(
            "20261202T000002000Z-00000002",
            "2026-12-02T00:00:02Z",
            "release",
            20,
        );
        incomplete.parts[0].parse = PhaseRecord::Missing;
        let mut failed = measured_run(
            "20261202T000003000Z-00000003",
            "2026-12-02T00:00:03Z",
            "release",
            30,
        );
        failed.parts[0].execute = PhaseRecord::Failed(FailureRecord {
            stage: FailureStage::Execute,
            kind: FailureKind::Panic,
            phase: Some(FailurePhase::Measured),
            iteration: Some(1),
            completed_iterations: 0,
        });
        let records = [ok, incomplete, failed];
        for phase in [PhaseKind::Parse, PhaseKind::Execute] {
            let series = trend_points(&records, 2024, 7, 1, phase, &TrendFilter::default());
            assert_eq!(series.points.len(), 1, "{phase}");
            assert_eq!(series.points[0].run_id, records[0].run_id);
            assert_eq!(series.excluded, Vec::new());
        }
    }
}
