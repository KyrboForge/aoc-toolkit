use std::collections::BTreeMap;
use std::fmt;

use super::record::{BenchmarkRecord, Metadata, PartRecord, PhaseKind, PhaseRecord, RunId};

/// Percentage difference threshold (5%) below which timings are classified as
/// [`Change::Similar`].
///
/// This is a simple heuristic noise band rather than a claim of statistical
/// significance or confidence bounds.
pub const NOISE_PERCENT: u32 = 5;

/// [`NOISE_PERCENT`] expressed in basis points (hundredths of a percent).
pub const NOISE_BASIS_POINTS: i128 = 500;

/// Policy controlling how [`compare`] handles incomparable benchmark records.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ComparePolicy {
    /// When `true`, compute raw deltas and percentages across incompatible
    /// environments/profiles with `cross_environment_caveat = true` and omit
    /// `Change` verdicts.
    pub allow_incomparable: bool,
}

/// Deterministic signed percentage change in basis points (`100` = `1.00%`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Percent(i128);

impl Percent {
    /// Zero percent (`0.00%`).
    pub const ZERO: Self = Self(0);

    /// Constructs a percentage from signed basis points (`100` = `1.00%`).
    #[must_use]
    pub const fn from_basis_points(basis_points: i128) -> Self {
        Self(basis_points)
    }

    /// Returns the signed value in basis points (`100` = `1.00%`).
    #[must_use]
    pub const fn basis_points(self) -> i128 {
        self.0
    }

    /// Returns the unsigned magnitude in basis points.
    #[must_use]
    pub const fn abs_basis_points(self) -> i128 {
        self.0.abs()
    }
}

impl fmt::Display for Percent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0 {
            return f.write_str("0.00%");
        }
        let sign = if self.0 < 0 { '-' } else { '+' };
        let abs = self.0.unsigned_abs();
        let whole = abs / 100;
        let frac = abs % 100;
        write!(f, "{sign}{whole}.{frac:02}%")
    }
}

/// Descriptive directional classification of a measured timing delta
/// ("faster/slower in this measurement").
///
/// Never indicates statistical significance or that a code change caused it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Change {
    Faster,
    Slower,
    Similar,
}

impl Change {
    /// Returns a lowercase label for display.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Faster => "faster",
            Self::Slower => "slower",
            Self::Similar => "similar",
        }
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Metadata field referenced by [`Caveat::MissingMetadata`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetadataField {
    Runtime,
    Hardware,
    Vcs,
}

impl MetadataField {
    /// Returns a lowercase field label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::Hardware => "hardware",
            Self::Vcs => "vcs",
        }
    }
}

impl fmt::Display for MetadataField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Conditions that permit comparison while warranting interpretation caveats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Caveat {
    DifferentSolverRevision,
    DirtyWorkingTree,
    MissingMetadata(MetadataField),
    DifferentHardware,
    DifferentRuntimeVersion,
    DifferentIterations,
    DifferentWarmup,
    UnknownInputIdentity,
    HardwareNotIdentified,
}

impl Caveat {
    /// Returns `true` when this caveat means the measurement conditions are
    /// unknown or different enough that no directional verdict may be issued.
    #[must_use]
    pub const fn withholds_verdict(self) -> bool {
        matches!(
            self,
            Self::MissingMetadata(MetadataField::Runtime | MetadataField::Hardware)
                | Self::DifferentHardware
                | Self::DifferentRuntimeVersion
                | Self::UnknownInputIdentity
                | Self::HardwareNotIdentified
        )
    }
}

impl fmt::Display for Caveat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DifferentSolverRevision => f.write_str("different VCS revision"),
            Self::DirtyWorkingTree => f.write_str("dirty working tree"),
            Self::MissingMetadata(field) => write!(f, "missing {field} metadata"),
            Self::DifferentHardware => f.write_str("different hardware metadata"),
            Self::DifferentRuntimeVersion => f.write_str("different runtime version"),
            Self::DifferentIterations => f.write_str("different iteration count"),
            Self::DifferentWarmup => f.write_str("different warmup count"),
            Self::UnknownInputIdentity => f.write_str("input identity unknown"),
            Self::HardwareNotIdentified => f.write_str("hardware not identified"),
        }
    }
}

/// Structural incompatibilities that make a direct performance comparison invalid by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    DifferentProject,
    DifferentLanguage,
    DifferentProfile,
    DifferentOs,
    DifferentArch,
    DifferentMethodology,
    DifferentInputIdentity,
    NoMatchingParts,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DifferentProject => f.write_str("different project scope"),
            Self::DifferentLanguage => f.write_str("different language"),
            Self::DifferentProfile => f.write_str("different build profile"),
            Self::DifferentOs => f.write_str("different operating system"),
            Self::DifferentArch => f.write_str("different CPU architecture"),
            Self::DifferentMethodology => f.write_str("different measurement methodology"),
            Self::DifferentInputIdentity => f.write_str("different input identity"),
            Self::NoMatchingParts => f.write_str("no matching puzzle parts"),
        }
    }
}

/// Overall comparability assessment between baseline and target records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Comparability {
    Comparable,
    WithCaveats(Vec<Caveat>),
    NotValid(Vec<Reason>),
}

impl Comparability {
    /// Returns `true` when the comparison is valid (`Comparable` or `WithCaveats`).
    #[must_use]
    pub const fn is_comparable(&self) -> bool {
        !matches!(self, Self::NotValid(_))
    }

    /// Returns `true` when directional verdicts may be shown.
    ///
    /// Verdicts require known and equal input identity, runtime and hardware
    /// identity plus equal OS, architecture and profile; any caveat from
    /// [`Caveat::withholds_verdict`] or any incomparability withholds them.
    #[must_use]
    pub fn verdicts_allowed(&self) -> bool {
        match self {
            Self::Comparable => true,
            Self::WithCaveats(caveats) => !caveats.iter().any(|caveat| caveat.withholds_verdict()),
            Self::NotValid(_) => false,
        }
    }

    /// Returns any caveats attached to the comparison.
    #[must_use]
    pub fn caveats(&self) -> &[Caveat] {
        match self {
            Self::WithCaveats(caveats) => caveats,
            Self::Comparable | Self::NotValid(_) => &[],
        }
    }

    /// Returns any incomparability reasons when [`Comparability::NotValid`].
    #[must_use]
    pub fn reasons(&self) -> &[Reason] {
        match self {
            Self::NotValid(reasons) => reasons,
            Self::Comparable | Self::WithCaveats(_) => &[],
        }
    }
}

/// Reason a single phase (`parse` or `execute`) was excluded from numeric comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhaseExclusionReason {
    BaselineFailed,
    TargetFailed,
    BothFailed,
    BaselineMissing,
    TargetMissing,
    BothMissing,
    BaselineFailedTargetMissing,
    BaselineMissingTargetFailed,
}

impl fmt::Display for PhaseExclusionReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::BaselineFailed => "baseline failed",
            Self::TargetFailed => "target failed",
            Self::BothFailed => "both baseline and target failed",
            Self::BaselineMissing => "baseline phase missing",
            Self::TargetMissing => "target phase missing",
            Self::BothMissing => "phase missing in both runs",
            Self::BaselineFailedTargetMissing => "baseline failed and target phase missing",
            Self::BaselineMissingTargetFailed => "baseline phase missing and target failed",
        };
        f.write_str(label)
    }
}

/// Comparison result for one phase (`parse` or `execute`) of a matching part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseComparison {
    Measured {
        baseline_median_ns: u64,
        target_median_ns: u64,
        delta_ns: i128,
        percent: Option<Percent>,
        verdict: Option<Change>,
    },
    Excluded {
        reason: PhaseExclusionReason,
    },
}

/// Identifier of an unmatched puzzle part in a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartKey {
    pub year: u16,
    pub day: u8,
    pub part: u8,
}

/// Parse and execute phase comparisons for one matching `(year, day, part)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartComparison {
    pub year: u16,
    pub day: u8,
    pub part: u8,
    pub parse: PhaseComparison,
    pub execute: PhaseComparison,
}

/// Comparison report between a baseline record and a target record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub baseline_run_id: RunId,
    pub target_run_id: RunId,
    pub comparability: Comparability,
    pub cross_environment_caveat: bool,
    pub parts: Vec<PartComparison>,
    pub unmatched_baseline_parts: Vec<PartKey>,
    pub unmatched_target_parts: Vec<PartKey>,
}

/// Compares `baseline` against `target` across all matching `(year, day, part)` entries.
#[must_use]
pub fn compare(
    baseline: &BenchmarkRecord,
    target: &BenchmarkRecord,
    policy: ComparePolicy,
) -> Comparison {
    compare_with_part_predicate(baseline, target, policy, |_| true)
}

/// Compares `baseline` against `target`, restricted to parts matching `year`, `day`, and `part`.
#[must_use]
pub fn compare_scoped(
    baseline: &BenchmarkRecord,
    target: &BenchmarkRecord,
    year: Option<u16>,
    day: Option<u8>,
    part: Option<u8>,
    policy: ComparePolicy,
) -> Comparison {
    compare_with_part_predicate(baseline, target, policy, |entry| {
        year.is_none_or(|y| entry.year == y)
            && day.is_none_or(|d| entry.day == d)
            && part.is_none_or(|p| entry.part == p)
    })
}

fn compare_with_part_predicate(
    baseline: &BenchmarkRecord,
    target: &BenchmarkRecord,
    policy: ComparePolicy,
    predicate: impl Fn(&PartRecord) -> bool,
) -> Comparison {
    let mut baseline_map = BTreeMap::new();
    for entry in baseline.parts.iter().filter(|entry| predicate(entry)) {
        baseline_map.insert(
            PartKey {
                year: entry.year,
                day: entry.day,
                part: entry.part,
            },
            entry,
        );
    }

    let mut target_map = BTreeMap::new();
    for entry in target.parts.iter().filter(|entry| predicate(entry)) {
        target_map.insert(
            PartKey {
                year: entry.year,
                day: entry.day,
                part: entry.part,
            },
            entry,
        );
    }

    let mut matched = Vec::new();
    let mut unmatched_baseline_parts = Vec::new();
    let mut unmatched_target_parts = Vec::new();

    for (&key, &b_part) in &baseline_map {
        if let Some(&t_part) = target_map.get(&key) {
            matched.push((key, b_part, t_part));
        } else {
            unmatched_baseline_parts.push(key);
        }
    }
    for &key in target_map.keys() {
        if !baseline_map.contains_key(&key) {
            unmatched_target_parts.push(key);
        }
    }

    let reasons = collect_reasons(baseline, target, matched.is_empty());
    let caveats = collect_caveats(baseline, target);

    if !reasons.is_empty() {
        let parts = if policy.allow_incomparable {
            matched
                .into_iter()
                .map(|(key, b_part, t_part)| compare_part(key, b_part, t_part, false))
                .collect()
        } else {
            Vec::new()
        };

        return Comparison {
            baseline_run_id: baseline.run_id.clone(),
            target_run_id: target.run_id.clone(),
            comparability: Comparability::NotValid(reasons),
            cross_environment_caveat: policy.allow_incomparable,
            parts,
            unmatched_baseline_parts,
            unmatched_target_parts,
        };
    }

    let comparability = if caveats.is_empty() {
        Comparability::Comparable
    } else {
        Comparability::WithCaveats(caveats)
    };
    let verdicts = comparability.verdicts_allowed();
    let parts = matched
        .into_iter()
        .map(|(key, b_part, t_part)| compare_part(key, b_part, t_part, verdicts))
        .collect();

    Comparison {
        baseline_run_id: baseline.run_id.clone(),
        target_run_id: target.run_id.clone(),
        comparability,
        cross_environment_caveat: false,
        parts,
        unmatched_baseline_parts,
        unmatched_target_parts,
    }
}

pub(super) fn collect_reasons(
    baseline: &BenchmarkRecord,
    target: &BenchmarkRecord,
    no_matching_parts: bool,
) -> Vec<Reason> {
    let mut reasons = Vec::new();
    if baseline.project.id != target.project.id {
        reasons.push(Reason::DifferentProject);
    }
    if baseline.language != target.language {
        reasons.push(Reason::DifferentLanguage);
    }
    if baseline.profile != target.profile {
        reasons.push(Reason::DifferentProfile);
    }
    if baseline.environment.os != target.environment.os {
        reasons.push(Reason::DifferentOs);
    }
    if baseline.environment.arch != target.environment.arch {
        reasons.push(Reason::DifferentArch);
    }
    if baseline.methodology_version != target.methodology_version {
        reasons.push(Reason::DifferentMethodology);
    }
    if let (Metadata::Available(a), Metadata::Available(b)) =
        (&baseline.input_identity, &target.input_identity)
        && a != b
    {
        reasons.push(Reason::DifferentInputIdentity);
    }
    if no_matching_parts {
        reasons.push(Reason::NoMatchingParts);
    }
    reasons
}

fn collect_caveats(baseline: &BenchmarkRecord, target: &BenchmarkRecord) -> Vec<Caveat> {
    let mut caveats = Vec::new();
    match (&baseline.vcs, &target.vcs) {
        (Metadata::Available(a), Metadata::Available(b)) => {
            if a.revision != b.revision {
                caveats.push(Caveat::DifferentSolverRevision);
            }
            if a.dirty || b.dirty {
                caveats.push(Caveat::DirtyWorkingTree);
            }
        }
        _ => caveats.push(Caveat::MissingMetadata(MetadataField::Vcs)),
    }

    match (&baseline.runtime, &target.runtime) {
        (Metadata::Available(a), Metadata::Available(b)) => {
            if a != b {
                caveats.push(Caveat::DifferentRuntimeVersion);
            }
        }
        _ => caveats.push(Caveat::MissingMetadata(MetadataField::Runtime)),
    }

    match (&baseline.environment.hardware, &target.environment.hardware) {
        (Metadata::Available(a), Metadata::Available(b)) => {
            if a != b {
                caveats.push(Caveat::DifferentHardware);
            } else if !hardware_is_identified(a) {
                caveats.push(Caveat::HardwareNotIdentified);
            }
        }
        _ => caveats.push(Caveat::MissingMetadata(MetadataField::Hardware)),
    }

    if baseline.selection.iterations != target.selection.iterations {
        caveats.push(Caveat::DifferentIterations);
    }
    if baseline.selection.warmup != target.selection.warmup {
        caveats.push(Caveat::DifferentWarmup);
    }

    // Known-different identities are a `Reason`; only unknown ones are caveats.
    if !matches!(
        (&baseline.input_identity, &target.input_identity),
        (Metadata::Available(_), Metadata::Available(_))
    ) {
        caveats.push(Caveat::UnknownInputIdentity);
    }

    caveats
}

/// Returns `true` when `hardware` is more than a bare logical CPU count
/// (for example `"8 logical cpus"`), which cannot identify a machine.
fn hardware_is_identified(hardware: &str) -> bool {
    hardware
        .strip_suffix(" logical cpus")
        .is_none_or(|count| count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()))
}

/// Compares both phases of a matched part, using only phases of fully successful parts.
fn compare_part(
    key: PartKey,
    baseline: &PartRecord,
    target: &PartRecord,
    include_verdict: bool,
) -> PartComparison {
    let phase = |kind| {
        compare_phase(
            baseline.usable_phase(kind),
            target.usable_phase(kind),
            include_verdict,
        )
    };
    PartComparison {
        year: key.year,
        day: key.day,
        part: key.part,
        parse: phase(PhaseKind::Parse),
        execute: phase(PhaseKind::Execute),
    }
}

fn compare_phase(
    baseline: &PhaseRecord,
    target: &PhaseRecord,
    include_verdict: bool,
) -> PhaseComparison {
    match (baseline, target) {
        (PhaseRecord::Measured(b), PhaseRecord::Measured(t)) => {
            let delta_ns = i128::from(t.median_ns) - i128::from(b.median_ns);
            let percent = compute_percent(b.median_ns, t.median_ns);
            let verdict = include_verdict.then(|| classify_change(delta_ns, percent));
            PhaseComparison::Measured {
                baseline_median_ns: b.median_ns,
                target_median_ns: t.median_ns,
                delta_ns,
                percent,
                verdict,
            }
        }
        (PhaseRecord::Failed(_), PhaseRecord::Failed(_)) => PhaseComparison::Excluded {
            reason: PhaseExclusionReason::BothFailed,
        },
        (PhaseRecord::Failed(_), PhaseRecord::Missing) => PhaseComparison::Excluded {
            reason: PhaseExclusionReason::BaselineFailedTargetMissing,
        },
        (PhaseRecord::Missing, PhaseRecord::Failed(_)) => PhaseComparison::Excluded {
            reason: PhaseExclusionReason::BaselineMissingTargetFailed,
        },
        (PhaseRecord::Failed(_), _) => PhaseComparison::Excluded {
            reason: PhaseExclusionReason::BaselineFailed,
        },
        (_, PhaseRecord::Failed(_)) => PhaseComparison::Excluded {
            reason: PhaseExclusionReason::TargetFailed,
        },
        (PhaseRecord::Missing, PhaseRecord::Missing) => PhaseComparison::Excluded {
            reason: PhaseExclusionReason::BothMissing,
        },
        (PhaseRecord::Missing, _) => PhaseComparison::Excluded {
            reason: PhaseExclusionReason::BaselineMissing,
        },
        (_, PhaseRecord::Missing) => PhaseComparison::Excluded {
            reason: PhaseExclusionReason::TargetMissing,
        },
    }
}

fn compute_percent(baseline_ns: u64, target_ns: u64) -> Option<Percent> {
    if baseline_ns == 0 {
        return None;
    }
    let b = i128::from(baseline_ns);
    let t = i128::from(target_ns);
    let delta = t - b;
    let abs_bps = (delta.abs() * 10_000 + b / 2) / b;
    let signed_bps = if delta < 0 { -abs_bps } else { abs_bps };
    Some(Percent::from_basis_points(signed_bps))
}

fn classify_change(delta_ns: i128, percent: Option<Percent>) -> Change {
    if delta_ns == 0 {
        return Change::Similar;
    }
    match percent {
        Some(pct) if pct.abs_basis_points() < NOISE_BASIS_POINTS => Change::Similar,
        Some(_) | None => {
            if delta_ns < 0 {
                Change::Faster
            } else {
                Change::Slower
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchmark::history::record::test_support::{stats, valid_record};
    use crate::benchmark::history::record::{
        FailureRecord, MetadataUnavailableReason, RecordStatus, VcsMetadata,
    };
    use crate::benchmark::{FailureKind, FailurePhase, FailureStage, MAX_SAMPLE_NS};

    fn fully_comparable_pair(b_median: u64, t_median: u64) -> (BenchmarkRecord, BenchmarkRecord) {
        let mut baseline = valid_record("20261202T003710123Z-00000001", "2026-12-02T00:37:10Z");
        baseline.input_identity = Metadata::Available("synthetic-input-a".to_owned());
        baseline.environment.hardware = Metadata::Available("synthetic-cpu-model".to_owned());
        baseline.parts[0].parse = PhaseRecord::Measured(stats(100, 100, 100, 100, 100));
        baseline.parts[0].execute =
            PhaseRecord::Measured(stats(b_median, b_median, b_median, b_median, 100));

        let mut target = valid_record("20261202T003810123Z-00000002", "2026-12-02T00:38:10Z");
        target.input_identity = Metadata::Available("synthetic-input-a".to_owned());
        target.environment.hardware = Metadata::Available("synthetic-cpu-model".to_owned());
        target.parts[0].parse = PhaseRecord::Measured(stats(100, 100, 100, 100, 100));
        target.parts[0].execute =
            PhaseRecord::Measured(stats(t_median, t_median, t_median, t_median, 100));
        (baseline, target)
    }

    #[test]
    fn compares_faster_slower_equal_and_noise_band() {
        let (b, t) = fully_comparable_pair(1_000, 800);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(cmp.comparability, Comparability::Comparable);
        assert!(!cmp.cross_environment_caveat);
        assert_eq!(
            cmp.parts[0].parse,
            PhaseComparison::Measured {
                baseline_median_ns: 100,
                target_median_ns: 100,
                delta_ns: 0,
                percent: Some(Percent::ZERO),
                verdict: Some(Change::Similar),
            }
        );
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                baseline_median_ns: 1_000,
                target_median_ns: 800,
                delta_ns: -200,
                percent: Some(Percent::from_basis_points(-2_000)),
                verdict: Some(Change::Faster),
            }
        );
        assert_eq!(Percent::from_basis_points(-2_000).to_string(), "-20.00%");

        let (b, t) = fully_comparable_pair(1_000, 1_250);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                baseline_median_ns: 1_000,
                target_median_ns: 1_250,
                delta_ns: 250,
                percent: Some(Percent::from_basis_points(2_500)),
                verdict: Some(Change::Slower),
            }
        );

        let (b, t) = fully_comparable_pair(1_000, 1_049);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert!(matches!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                verdict: Some(Change::Similar),
                ..
            }
        ));

        let (b, t) = fully_comparable_pair(1_000, 1_050);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert!(matches!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                verdict: Some(Change::Slower),
                ..
            }
        ));
    }

    #[test]
    fn handles_zero_baseline_zero_target_both_zero_and_rounding() {
        let (b, t) = fully_comparable_pair(0, 500);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                baseline_median_ns: 0,
                target_median_ns: 500,
                delta_ns: 500,
                percent: None,
                verdict: Some(Change::Slower),
            }
        );

        let (b, t) = fully_comparable_pair(500, 0);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                baseline_median_ns: 500,
                target_median_ns: 0,
                delta_ns: -500,
                percent: Some(Percent::from_basis_points(-10_000)),
                verdict: Some(Change::Faster),
            }
        );

        let (b, t) = fully_comparable_pair(0, 0);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                baseline_median_ns: 0,
                target_median_ns: 0,
                delta_ns: 0,
                percent: None,
                verdict: Some(Change::Similar),
            }
        );

        // Rounding half away from zero: 1 / 20_000 = 0.005% -> 0.01% (1 bp)
        let (b, t) = fully_comparable_pair(20_000, 20_001);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                baseline_median_ns: 20_000,
                target_median_ns: 20_001,
                delta_ns: 1,
                percent: Some(Percent::from_basis_points(1)),
                verdict: Some(Change::Similar),
            }
        );

        let (b, t) = fully_comparable_pair(3, 5);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                baseline_median_ns: 3,
                target_median_ns: 5,
                delta_ns: 2,
                percent: Some(Percent::from_basis_points(6_667)),
                verdict: Some(Change::Slower),
            }
        );
    }

    #[test]
    fn handles_huge_u64_range_values_without_overflow() {
        let (b, t) = fully_comparable_pair(u64::MAX, 1);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                baseline_median_ns: u64::MAX,
                target_median_ns: 1,
                delta_ns: 1 - i128::from(u64::MAX),
                percent: Some(Percent::from_basis_points(-10_000)),
                verdict: Some(Change::Faster),
            }
        );

        let (b, t) = fully_comparable_pair(MAX_SAMPLE_NS, MAX_SAMPLE_NS / 2);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert!(matches!(
            cmp.parts[0].execute,
            PhaseComparison::Measured {
                verdict: Some(Change::Faster),
                percent: Some(_),
                ..
            }
        ));
    }

    #[test]
    fn compares_parse_and_execute_independently_including_failures_and_missing() {
        let (mut b, mut t) = fully_comparable_pair(1_000, 1_000);
        b.parts[0].parse = PhaseRecord::Measured(stats(100, 100, 100, 100, 100));
        b.parts[0].execute = PhaseRecord::Measured(stats(1_000, 1_000, 1_000, 1_000, 100));
        t.parts[0].parse = PhaseRecord::Missing;
        t.parts[0].execute = PhaseRecord::Failed(FailureRecord {
            stage: FailureStage::Execute,
            kind: FailureKind::Panic,
            phase: Some(FailurePhase::Measured),
            iteration: Some(1),
            completed_iterations: 0,
        });
        t.summary.parts_ok = 0;
        t.summary.parts_failed = 1;
        t.summary.status = RecordStatus::Failed;

        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.parts[0].parse,
            PhaseComparison::Excluded {
                reason: PhaseExclusionReason::TargetMissing,
            }
        );
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Excluded {
                reason: PhaseExclusionReason::TargetFailed,
            }
        );
    }

    #[test]
    fn ignores_measurements_of_failed_or_incomplete_parts() {
        let panic = PhaseRecord::Failed(FailureRecord {
            stage: FailureStage::Execute,
            kind: FailureKind::Panic,
            phase: Some(FailurePhase::Measured),
            iteration: Some(1),
            completed_iterations: 0,
        });
        // Hand-built records that bypass validation: one phase still looks measured.
        let (mut b, t) = fully_comparable_pair(500, 1_000);
        b.parts[0].parse = PhaseRecord::Missing;
        let cmp = compare(&b, &t, ComparePolicy::default());
        for phase in [cmp.parts[0].parse, cmp.parts[0].execute] {
            assert_eq!(
                phase,
                PhaseComparison::Excluded {
                    reason: PhaseExclusionReason::BaselineMissing,
                }
            );
        }

        let (b, mut t) = fully_comparable_pair(500, 1_000);
        t.parts[0].execute = panic;
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.parts[0].parse,
            PhaseComparison::Excluded {
                reason: PhaseExclusionReason::TargetMissing,
            }
        );
        assert_eq!(
            cmp.parts[0].execute,
            PhaseComparison::Excluded {
                reason: PhaseExclusionReason::TargetFailed,
            }
        );

        // The allow-incomparable path uses the same gate.
        t.environment.os = "macos".to_owned();
        let cmp = compare(
            &b,
            &t,
            ComparePolicy {
                allow_incomparable: true,
            },
        );
        assert!(!cmp.comparability.is_comparable());
        assert!(matches!(
            cmp.parts[0].parse,
            PhaseComparison::Excluded { .. }
        ));
    }

    #[test]
    fn handles_part_mismatch_and_partial_overlap() {
        let (mut b, mut t) = fully_comparable_pair(1_000, 1_000);
        t.parts[0].part = 2;
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.comparability,
            Comparability::NotValid(vec![Reason::NoMatchingParts])
        );
        assert_eq!(cmp.parts, []);
        assert_eq!(
            cmp.unmatched_baseline_parts,
            vec![PartKey {
                year: 2024,
                day: 7,
                part: 1
            }]
        );
        assert_eq!(
            cmp.unmatched_target_parts,
            vec![PartKey {
                year: 2024,
                day: 7,
                part: 2
            }]
        );

        // Partial overlap compares shared part while recording unmatched parts.
        b.parts.push(PartRecord {
            year: 2024,
            day: 7,
            part: 2,
            parse: PhaseRecord::Measured(stats(50, 50, 50, 50, 100)),
            execute: PhaseRecord::Measured(stats(200, 200, 200, 200, 100)),
        });
        let partial = compare(&b, &t, ComparePolicy::default());
        assert_eq!(partial.comparability, Comparability::Comparable);
        assert_eq!(partial.parts.len(), 1);
        assert_eq!(partial.parts[0].part, 2);
        assert_eq!(partial.unmatched_baseline_parts.len(), 1);
        assert_eq!(partial.unmatched_target_parts, []);
    }

    #[test]
    fn classifies_incompatibilities_caveats_and_allow_incomparable_policy() {
        let (b, mut t) = fully_comparable_pair(1_000, 500);
        t.project.id = "other-project".to_owned();
        t.language = "python".to_owned();
        t.profile = "dev".to_owned();
        t.environment.os = "macos".to_owned();
        t.environment.arch = "aarch64".to_owned();
        t.methodology_version = 2;

        let rejected = compare(
            &b,
            &t,
            ComparePolicy {
                allow_incomparable: false,
            },
        );
        assert!(!rejected.comparability.is_comparable());
        assert!(!rejected.cross_environment_caveat);
        assert_eq!(rejected.parts, []);
        assert_eq!(
            rejected.comparability.reasons(),
            &[
                Reason::DifferentProject,
                Reason::DifferentLanguage,
                Reason::DifferentProfile,
                Reason::DifferentOs,
                Reason::DifferentArch,
                Reason::DifferentMethodology,
            ]
        );

        let allowed = compare(
            &b,
            &t,
            ComparePolicy {
                allow_incomparable: true,
            },
        );
        assert!(!allowed.comparability.is_comparable());
        assert!(allowed.cross_environment_caveat);
        assert_eq!(allowed.parts.len(), 1);
        assert_eq!(
            allowed.parts[0].execute,
            PhaseComparison::Measured {
                baseline_median_ns: 1_000,
                target_median_ns: 500,
                delta_ns: -500,
                percent: Some(Percent::from_basis_points(-5_000)),
                verdict: None,
            }
        );

        let (b2, mut t2) = fully_comparable_pair(1_000, 800);
        t2.vcs = Metadata::Available(VcsMetadata {
            revision: "fedcba987654".to_owned(),
            dirty: true,
        });
        t2.runtime = Metadata::Unavailable(MetadataUnavailableReason::CommandFailed);
        t2.environment.hardware = Metadata::Available("16 logical cpus".to_owned());
        t2.selection.iterations = 200;
        t2.selection.warmup = 20;
        t2.input_identity = Metadata::Unavailable(MetadataUnavailableReason::NotCollected);

        let caveated = compare(&b2, &t2, ComparePolicy::default());
        assert!(caveated.comparability.is_comparable());
        assert!(!caveated.cross_environment_caveat);
        assert_eq!(
            caveated.comparability.caveats(),
            &[
                Caveat::DifferentSolverRevision,
                Caveat::DirtyWorkingTree,
                Caveat::MissingMetadata(MetadataField::Runtime),
                Caveat::DifferentHardware,
                Caveat::DifferentIterations,
                Caveat::DifferentWarmup,
                Caveat::UnknownInputIdentity,
            ]
        );
        assert!(!caveated.comparability.verdicts_allowed());
        assert!(matches!(
            caveated.parts[0].execute,
            PhaseComparison::Measured {
                verdict: None,
                delta_ns: -200,
                ..
            }
        ));
    }

    fn verdict_of(cmp: &Comparison) -> Option<Change> {
        match cmp.parts[0].execute {
            PhaseComparison::Measured { verdict, .. } => verdict,
            PhaseComparison::Excluded { .. } => panic!("execute phase excluded"),
        }
    }

    #[test]
    fn known_different_input_identity_is_not_valid_with_descriptive_deltas_only() {
        let (b, mut t) = fully_comparable_pair(1_000, 500);
        t.input_identity = Metadata::Available("synthetic-input-b".to_owned());
        let rejected = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            rejected.comparability,
            Comparability::NotValid(vec![Reason::DifferentInputIdentity])
        );
        assert_eq!(rejected.parts, []);

        let allowed = compare(
            &b,
            &t,
            ComparePolicy {
                allow_incomparable: true,
            },
        );
        assert!(allowed.cross_environment_caveat);
        assert_eq!(verdict_of(&allowed), None);
        assert!(matches!(
            allowed.parts[0].execute,
            PhaseComparison::Measured { delta_ns: -500, .. }
        ));
    }

    #[test]
    fn verdict_rule_requires_known_equal_input_runtime_and_hardware() {
        let (b, t) = fully_comparable_pair(1_000, 500);
        let full = compare(&b, &t, ComparePolicy::default());
        assert_eq!(full.comparability, Comparability::Comparable);
        assert_eq!(verdict_of(&full), Some(Change::Faster));

        // Unknown input identity on either side: typed caveat, no verdict.
        for (b_unknown, t_unknown) in [(true, false), (false, true), (true, true)] {
            let (mut b, mut t) = fully_comparable_pair(1_000, 500);
            if b_unknown {
                b.input_identity = Metadata::Unavailable(MetadataUnavailableReason::NotCollected);
            }
            if t_unknown {
                t.input_identity = Metadata::Unavailable(MetadataUnavailableReason::NotCollected);
            }
            let cmp = compare(&b, &t, ComparePolicy::default());
            assert_eq!(cmp.comparability.caveats(), &[Caveat::UnknownInputIdentity]);
            assert_eq!(verdict_of(&cmp), None);
        }

        // Runtime: known difference and unknown value both withhold the verdict.
        let (b, mut t) = fully_comparable_pair(1_000, 500);
        t.runtime = Metadata::Available("rustc 1.93.0 (synthetic)".to_owned());
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.comparability.caveats(),
            &[Caveat::DifferentRuntimeVersion]
        );
        assert_eq!(verdict_of(&cmp), None);
        for reason in [
            MetadataUnavailableReason::CommandFailed,
            MetadataUnavailableReason::Unverified,
        ] {
            t.runtime = Metadata::Unavailable(reason);
            let cmp = compare(&b, &t, ComparePolicy::default());
            assert_eq!(
                cmp.comparability.caveats(),
                &[Caveat::MissingMetadata(MetadataField::Runtime)]
            );
            assert_eq!(verdict_of(&cmp), None);
            // Unverified on both sides is still not "same runtime" evidence.
            let mut b2 = b.clone();
            b2.runtime = Metadata::Unavailable(reason);
            let cmp = compare(&b2, &t, ComparePolicy::default());
            assert_eq!(verdict_of(&cmp), None);
        }

        // Hardware: known difference and unknown value withhold the verdict.
        let (b, mut t) = fully_comparable_pair(1_000, 500);
        t.environment.hardware = Metadata::Available("other-cpu-model".to_owned());
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(cmp.comparability.caveats(), &[Caveat::DifferentHardware]);
        assert_eq!(verdict_of(&cmp), None);
        t.environment.hardware = Metadata::Unavailable(MetadataUnavailableReason::NotAvailable);
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.comparability.caveats(),
            &[Caveat::MissingMetadata(MetadataField::Hardware)]
        );
        assert_eq!(verdict_of(&cmp), None);
    }

    #[test]
    fn logical_cpu_count_alone_is_never_a_hardware_match() {
        let (mut b, mut t) = fully_comparable_pair(1_000, 500);
        b.environment.hardware = Metadata::Available("8 logical cpus".to_owned());
        t.environment.hardware = Metadata::Available("8 logical cpus".to_owned());
        let same_count = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            same_count.comparability.caveats(),
            &[Caveat::HardwareNotIdentified]
        );
        assert_eq!(verdict_of(&same_count), None);

        t.environment.hardware = Metadata::Available("16 logical cpus".to_owned());
        let diff_count = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            diff_count.comparability.caveats(),
            &[Caveat::DifferentHardware]
        );
        assert!(hardware_is_identified("Apple M4 (10 logical cpus)"));
        assert!(!hardware_is_identified("12 logical cpus"));
    }

    #[test]
    fn different_solver_revision_stays_comparable_with_caveat_only() {
        let (b, mut t) = fully_comparable_pair(1_000, 500);
        t.vcs = Metadata::Available(VcsMetadata {
            revision: "fedcba987654".to_owned(),
            dirty: false,
        });
        let cmp = compare(&b, &t, ComparePolicy::default());
        assert_eq!(
            cmp.comparability.caveats(),
            &[Caveat::DifferentSolverRevision]
        );
        assert!(cmp.comparability.verdicts_allowed());
        assert_eq!(verdict_of(&cmp), Some(Change::Faster));
    }
}
