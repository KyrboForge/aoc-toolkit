use super::record::{BenchmarkRecord, PhaseKind, PhaseRecord, RunId};

/// Filters applied before selecting the newest comparable baseline for [`trend_points`].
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

/// Extracts an oldest-to-newest series of measured median timings for `(year, day, part, phase)`.
///
/// Failed or missing phases are excluded. Among runs matching `filter`, the
/// newest valid measurement acts as the comparability anchor: only runs sharing
/// its project scope, language, profile, OS, architecture, and methodology
/// version are returned.
#[must_use]
pub fn trend_points<'a>(
    records: impl IntoIterator<Item = &'a BenchmarkRecord>,
    year: u16,
    day: u8,
    part: u8,
    phase: PhaseKind,
    filter: &TrendFilter,
) -> Vec<TrendPoint> {
    let mut candidates: Vec<(&'a BenchmarkRecord, u64)> = records
        .into_iter()
        .filter(|record| filter.matches(record))
        .filter_map(|record| {
            let part_record = record.part(year, day, part)?;
            let PhaseRecord::Measured(stats) = part_record.phase(phase) else {
                return None;
            };
            Some((record, stats.median_ns))
        })
        .collect();

    candidates.sort_by(|(lhs, _), (rhs, _)| lhs.cmp_chronological(rhs));

    let Some(&(anchor, _)) = candidates.last() else {
        return Vec::new();
    };

    candidates
        .into_iter()
        .filter(|(record, _)| is_trend_compatible(anchor, record))
        .map(|(record, median_ns)| TrendPoint {
            run_id: record.run_id.clone(),
            ts: record.recorded_at.clone(),
            median_ns,
        })
        .collect()
}

fn is_trend_compatible(anchor: &BenchmarkRecord, candidate: &BenchmarkRecord) -> bool {
    anchor.project.id == candidate.project.id
        && anchor.language == candidate.language
        && anchor.profile == candidate.profile
        && anchor.environment.os == candidate.environment.os
        && anchor.environment.arch == candidate.environment.arch
        && anchor.methodology_version == candidate.methodology_version
}

#[cfg(test)]
mod tests {
    use super::*;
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
            ),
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
        );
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
        );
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
            message: None,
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
        );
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
        );
        assert_eq!(
            dev_trend
                .iter()
                .map(|point| point.median_ns)
                .collect::<Vec<_>>(),
            vec![9_000]
        );
    }
}
