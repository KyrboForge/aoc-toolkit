use std::borrow::Cow;
use std::fmt::Write;

use crate::benchmark::history::{
    BenchmarkRecord, Change, Comparability, Comparison, Metadata, NOISE_PERCENT,
    PartBaselineOutcome, PartBaselineResult, PartKey, PhaseComparison, PhaseExclusionReason,
    VcsMetadata,
};

use super::benchmark::{duration, duration_u128};

const MEDIANS_NOISE_NOTE: &str = "Note: Medians are summary statistics with no statistical significance claims; small changes (within ±5%) can be noise. Differences are descriptive (faster/slower in this measurement) and not attributable to a code change.";

const NO_VERDICT_NOTE: &str = "No verdict: input identity, runtime and hardware must all be known and equal (OS, architecture and profile equal) before a direction is shown; deltas are descriptive only.";

pub(crate) fn render(
    comparison: &Comparison,
    baseline: &BenchmarkRecord,
    target: &BenchmarkRecord,
) -> String {
    let mut output = String::from("Benchmark comparison\n");
    write_run_identity(&mut output, "Baseline", baseline);
    write_run_identity(&mut output, "Target  ", target);

    output.push('\n');
    write_comparability(&mut output, comparison);

    if !comparison.parts.is_empty() {
        let _ = writeln!(
            output,
            "\n{:<4}  {:>3}  {:>4}  {:<7}  {:>13}  {:>13}  {:>13}  {:>8}  Verdict",
            "Year", "Day", "Part", "Phase", "Baseline", "Target", "Delta", "Change",
        );
        let mut excluded = Vec::new();
        for part in &comparison.parts {
            for (phase_name, phase) in [("parse", &part.parse), ("execute", &part.execute)] {
                match phase {
                    PhaseComparison::Measured {
                        baseline_median_ns,
                        target_median_ns,
                        delta_ns,
                        percent,
                        verdict,
                    } => {
                        let base_text = duration(*baseline_median_ns);
                        let target_text = duration(*target_median_ns);
                        let delta_text = signed_duration(*delta_ns);
                        let pct_text = percent.map_or_else(|| "n/a".to_owned(), |p| p.to_string());
                        let verdict_text = verdict_label(*verdict);
                        let _ = writeln!(
                            output,
                            "{:<4}   {:02}  {:>4}  {phase_name:<7}  {base_text:>13}  {target_text:>13}  {delta_text:>13}  {pct_text:>8}  {verdict_text}",
                            part.year, part.day, part.part,
                        );
                    }
                    PhaseComparison::Excluded { reason } => {
                        let _ = writeln!(
                            output,
                            "{:<4}   {:02}  {:>4}  {phase_name:<7}  {:>13}  {:>13}  {:>13}  {:>8}  excluded ({reason})",
                            part.year, part.day, part.part, "-", "-", "-", "-",
                        );
                        excluded.push((part.year, part.day, part.part, phase_name, *reason));
                    }
                }
            }
        }

        if !excluded.is_empty() {
            output.push_str("\nExcluded phases (not numerically compared):\n");
            for (year, day, part, phase_name, reason) in excluded {
                let _ = writeln!(
                    output,
                    "  {year} Day {day:02}  part {part}  {phase_name}: {reason}"
                );
            }
        }
    }

    write_unmatched_parts(
        &mut output,
        &comparison.unmatched_baseline_parts,
        &comparison.unmatched_target_parts,
    );

    if !comparison.parts.is_empty() {
        let _ = writeln!(output, "\n{MEDIANS_NOISE_NOTE}");
    }

    output
}

pub(crate) fn render_post_run(parts: Option<&[PartBaselineResult]>) -> String {
    let Some(parts) = parts.filter(|parts| !parts.is_empty()) else {
        return "\nNo successful benchmark part to compare against earlier runs.\n".to_owned();
    };
    let mut output = String::from("\nComparison vs earlier runs (baseline chosen per part):\n");
    write_part_results(&mut output, parts);
    output
}

pub(crate) fn render_automatic(target: &BenchmarkRecord, parts: &[PartBaselineResult]) -> String {
    let mut output = String::from("Benchmark comparison (baseline chosen per part)\n");
    write_run_identity(&mut output, "Target  ", target);
    output.push('\n');
    write_part_results(&mut output, parts);
    output
}

fn write_part_results(output: &mut String, parts: &[PartBaselineResult]) {
    let mut has_measured = false;
    let mut withheld = false;
    for result in parts {
        let key = result.key;
        match &result.outcome {
            PartBaselineOutcome::NoBaseline(reason) => {
                let _ = writeln!(
                    output,
                    "  {} Day {:02}  part {}  no baseline: {reason}",
                    key.year, key.day, key.part
                );
            }
            PartBaselineOutcome::Baseline(baseline) => {
                let comparison = &baseline.comparison;
                let _ = writeln!(
                    output,
                    "  {} Day {:02}  part {}  vs {} ({}) [{}]",
                    key.year,
                    key.day,
                    key.part,
                    baseline.baseline_run_id,
                    baseline.baseline_recorded_at,
                    comparability_summary(&comparison.comparability),
                );
                withheld |= !comparison.comparability.verdicts_allowed();
                for part in &comparison.parts {
                    for (phase_name, phase) in [("parse", &part.parse), ("execute", &part.execute)]
                    {
                        has_measured |= write_phase_line(output, phase_name, phase);
                    }
                }
            }
        }
    }
    if withheld {
        let _ = writeln!(output, "{NO_VERDICT_NOTE}");
    }
    if has_measured {
        let _ = writeln!(output, "{MEDIANS_NOISE_NOTE}");
    }
}

fn write_phase_line(output: &mut String, phase_name: &str, phase: &PhaseComparison) -> bool {
    match phase {
        PhaseComparison::Measured {
            baseline_median_ns,
            target_median_ns,
            delta_ns,
            percent,
            verdict,
        } => {
            let base_text = duration(*baseline_median_ns);
            let target_text = duration(*target_median_ns);
            let delta_text = signed_duration(*delta_ns);
            let pct_text = percent.map_or_else(|| "n/a".to_owned(), |p| p.to_string());
            let verdict_text = verdict_label(*verdict);
            let _ = writeln!(
                output,
                "    {phase_name:<7}  {base_text} -> {target_text} ({delta_text}, {pct_text}, {verdict_text})"
            );
            true
        }
        PhaseComparison::Excluded { reason } => {
            let _ = writeln!(output, "    {phase_name:<7}  excluded ({reason})");
            false
        }
    }
}

fn comparability_summary(comparability: &Comparability) -> String {
    let join = |items: Vec<String>| items.join(", ");
    match comparability {
        Comparability::Comparable => "Comparable".to_owned(),
        Comparability::WithCaveats(caveats) => format!(
            "Comparable with caveats: {}",
            join(caveats.iter().map(ToString::to_string).collect())
        ),
        Comparability::NotValid(reasons) => format!(
            "Not comparable: {}",
            join(reasons.iter().map(ToString::to_string).collect())
        ),
    }
}

fn write_run_identity(output: &mut String, label: &str, record: &BenchmarkRecord) {
    let rev = format_vcs(&record.vcs);
    let runtime = format_metadata(&record.runtime);
    let hardware = format_metadata(&record.environment.hardware);
    let _ = writeln!(
        output,
        "  {label}: {}  {}  rev={rev}",
        record.run_id, record.recorded_at
    );
    let _ = writeln!(
        output,
        "            language={}  profile={}  os={}  arch={}  runtime={runtime}  hardware={hardware}  iters={}  warmup={}",
        record.language,
        record.profile,
        record.environment.os,
        record.environment.arch,
        record.selection.iterations,
        record.selection.warmup,
    );
}

fn write_comparability(output: &mut String, comparison: &Comparison) {
    match &comparison.comparability {
        Comparability::Comparable => {
            output.push_str("Comparability: Comparable\n");
        }
        Comparability::WithCaveats(caveats) => {
            output.push_str("Comparability: Comparable with caveats\nCaveats:\n");
            for caveat in caveats {
                let _ = writeln!(output, "  - {caveat}");
            }
            if !comparison.comparability.verdicts_allowed() {
                let _ = writeln!(output, "{NO_VERDICT_NOTE}");
            }
        }
        Comparability::NotValid(reasons) => {
            output.push_str("Comparability: Not comparable\nReasons:\n");
            for reason in reasons {
                let _ = writeln!(output, "  - {reason}");
            }
            if comparison.cross_environment_caveat {
                output.push_str(
                    "Caveat: Cross-environment comparison (--allow-incomparable): environments or build profiles differ, so directional verdicts are omitted and raw deltas should not be treated as direct regressions or improvements.\n",
                );
            }
        }
    }
}

fn write_unmatched_parts(output: &mut String, baseline_only: &[PartKey], target_only: &[PartKey]) {
    if baseline_only.is_empty() && target_only.is_empty() {
        return;
    }
    output.push_str("\nUnmatched parts (not compared):\n");
    if !baseline_only.is_empty() {
        let _ = writeln!(
            output,
            "  baseline only: {}",
            format_part_keys(baseline_only)
        );
    }
    if !target_only.is_empty() {
        let _ = writeln!(output, "  target only: {}", format_part_keys(target_only));
    }
}

fn format_part_keys(keys: &[PartKey]) -> String {
    keys.iter()
        .map(|key| format!("{} Day {:02} part {}", key.year, key.day, key.part))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_vcs(vcs: &Metadata<VcsMetadata>) -> String {
    match vcs {
        Metadata::Available(vcs) if vcs.dirty => format!("{} (dirty)", vcs.revision),
        Metadata::Available(vcs) => vcs.revision.clone(),
        Metadata::Unavailable(reason) => format!("unavailable ({reason})"),
    }
}

fn format_metadata(meta: &Metadata<String>) -> Cow<'_, str> {
    match meta {
        Metadata::Available(value) => Cow::Borrowed(value.as_str()),
        Metadata::Unavailable(reason) => Cow::Owned(format!("unavailable ({reason})")),
    }
}

fn signed_duration(delta_ns: i128) -> String {
    if delta_ns == 0 {
        return "0 ns".to_owned();
    }
    let sign = if delta_ns < 0 { '-' } else { '+' };
    let magnitude = duration_u128(delta_ns.unsigned_abs());
    format!("{sign}{magnitude}")
}

fn verdict_label(verdict: Option<Change>) -> String {
    match verdict {
        Some(Change::Slower) => "▲ slower".to_owned(),
        Some(Change::Faster) => "▼ faster".to_owned(),
        Some(Change::Similar) => format!("= similar (within noise ±{NOISE_PERCENT}%)"),
        None => "no verdict".to_owned(),
    }
}

#[allow(dead_code)]
const fn _assert_exclusion_reason_display_used(_: PhaseExclusionReason) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchmark::history::{
        ComparePolicy, EnvironmentMetadata, FailureRecord, HISTORY_SCHEMA_VERSION,
        METHODOLOGY_VERSION, MetadataUnavailableReason, PartRecord, PhaseRecord, ProjectScope,
        RecordStatus, RecordSummary, RunId, SelectionMetadata, compare, select_baselines,
    };
    use crate::benchmark::{FailureKind, FailurePhase, FailureStage, Statistics};

    fn fixture_record(run_id: &str, recorded_at: &str) -> BenchmarkRecord {
        BenchmarkRecord {
            schema_version: HISTORY_SCHEMA_VERSION,
            run_id: RunId::parse(run_id).unwrap(),
            recorded_at: recorded_at.to_owned(),
            toolkit_version: "0.1.0-alpha.5".to_owned(),
            methodology_version: METHODOLOGY_VERSION,
            project: ProjectScope {
                id: "synthetic-project".to_owned(),
                name: Metadata::Unavailable(MetadataUnavailableReason::NotAvailable),
            },
            language: "rust".to_owned(),
            profile: "release".to_owned(),
            runtime: Metadata::Available("rustc 1.92.0 (synthetic)".to_owned()),
            environment: EnvironmentMetadata {
                os: "linux".to_owned(),
                arch: "x86_64".to_owned(),
                hardware: Metadata::Available("synthetic-hw-a".to_owned()),
            },
            selection: SelectionMetadata {
                year: Some(2024),
                day: Some(7),
                part: None,
                all: false,
                iterations: 100,
                warmup: 10,
            },
            vcs: Metadata::Available(VcsMetadata {
                revision: "0123456789ab".to_owned(),
                dirty: false,
            }),
            input_identity: Metadata::Available("synthetic-input-a".to_owned()),
            parts: vec![PartRecord {
                year: 2024,
                day: 7,
                part: 1,
                parse: PhaseRecord::Measured(Statistics::from_samples(&[100, 100, 100]).unwrap()),
                execute: PhaseRecord::Measured(
                    Statistics::from_samples(&[1_000, 1_000, 1_000]).unwrap(),
                ),
            }],
            summary: RecordSummary {
                parts_total: 1,
                parts_ok: 1,
                parts_failed: 0,
                status: RecordStatus::Success,
            },
        }
    }

    #[test]
    fn renders_comparable_with_caveats_zero_baseline_and_excluded_phases() {
        let mut baseline =
            fixture_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01.000Z");
        baseline.parts[0].parse =
            PhaseRecord::Measured(Statistics::from_samples(&[0, 0, 0]).unwrap());
        baseline.parts.push(PartRecord {
            year: 2024,
            day: 7,
            part: 2,
            parse: PhaseRecord::Measured(Statistics::from_samples(&[1_000, 1_000, 1_000]).unwrap()),
            execute: PhaseRecord::Measured(
                Statistics::from_samples(&[1_000, 1_000, 1_000]).unwrap(),
            ),
        });
        baseline.summary.parts_total = 2;
        baseline.summary.parts_ok = 2;

        let mut target = fixture_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02.000Z");
        target.vcs = Metadata::Available(VcsMetadata {
            revision: "fedcba987654".to_owned(),
            dirty: true,
        });
        target.parts[0].parse =
            PhaseRecord::Measured(Statistics::from_samples(&[500, 500, 500]).unwrap());
        target.parts[0].execute =
            PhaseRecord::Measured(Statistics::from_samples(&[800, 800, 800]).unwrap());
        target.parts.push(PartRecord {
            year: 2024,
            day: 7,
            part: 2,
            parse: PhaseRecord::Missing,
            execute: PhaseRecord::Failed(FailureRecord {
                stage: FailureStage::Execute,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Measured),
                iteration: Some(2),
                completed_iterations: 1,
            }),
        });
        target.parts.push(PartRecord {
            year: 2024,
            day: 8,
            part: 1,
            parse: PhaseRecord::Measured(Statistics::from_samples(&[50, 50, 50]).unwrap()),
            execute: PhaseRecord::Measured(Statistics::from_samples(&[200, 200, 200]).unwrap()),
        });
        target.selection.day = None;
        target.selection.all = true;
        target.summary = RecordSummary {
            parts_total: 3,
            parts_ok: 2,
            parts_failed: 1,
            status: RecordStatus::Partial,
        };

        let cmp = compare(&baseline, &target, ComparePolicy::default());
        let rendered = render(&cmp, &baseline, &target);

        let expected = concat!(
            "Benchmark comparison\n",
            "  Baseline: 20261202T000001000Z-00000001  2026-12-02T00:00:01.000Z  rev=0123456789ab\n",
            "            language=rust  profile=release  os=linux  arch=x86_64  runtime=rustc 1.92.0 (synthetic)  hardware=synthetic-hw-a  iters=100  warmup=10\n",
            "  Target  : 20261202T000002000Z-00000002  2026-12-02T00:00:02.000Z  rev=fedcba987654 (dirty)\n",
            "            language=rust  profile=release  os=linux  arch=x86_64  runtime=rustc 1.92.0 (synthetic)  hardware=synthetic-hw-a  iters=100  warmup=10\n",
            "\n",
            "Comparability: Comparable with caveats\n",
            "Caveats:\n",
            "  - different VCS revision\n",
            "  - dirty working tree\n",
            "\n",
            "Year  Day  Part  Phase         Baseline         Target          Delta    Change  Verdict\n",
            "2024   07     1  parse             0 ns         500 ns        +500 ns       n/a  ▲ slower\n",
            "2024   07     1  execute       1.000 us         800 ns        -200 ns   -20.00%  ▼ faster\n",
            "2024   07     2  parse                -              -              -         -  excluded (target phase missing)\n",
            "2024   07     2  execute              -              -              -         -  excluded (target failed)\n",
            "\n",
            "Excluded phases (not numerically compared):\n",
            "  2024 Day 07  part 2  parse: target phase missing\n",
            "  2024 Day 07  part 2  execute: target failed\n",
            "\n",
            "Unmatched parts (not compared):\n",
            "  target only: 2024 Day 08 part 1\n",
            "\n",
        );
        assert_eq!(rendered, format!("{expected}{MEDIANS_NOISE_NOTE}\n"));
    }

    #[test]
    fn renders_cross_environment_comparison_with_prominent_caveat_and_no_verdict() {
        let mut baseline =
            fixture_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01.000Z");
        baseline.profile = "dev".to_owned();
        baseline.vcs = Metadata::Unavailable(MetadataUnavailableReason::NotAvailable);

        let mut target = fixture_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02.000Z");
        target.environment.os = "macos".to_owned();
        target.environment.arch = "aarch64".to_owned();
        target.parts[0].execute =
            PhaseRecord::Measured(Statistics::from_samples(&[500, 500, 500]).unwrap());

        let cmp = compare(
            &baseline,
            &target,
            ComparePolicy {
                allow_incomparable: true,
            },
        );
        let rendered = render(&cmp, &baseline, &target);

        assert!(rendered.contains("Comparability: Not comparable"));
        assert!(rendered.contains("  - different build profile"));
        assert!(rendered.contains("  - different operating system"));
        assert!(rendered.contains("  - different CPU architecture"));
        assert!(rendered.contains("Caveat: Cross-environment comparison (--allow-incomparable)"));
        assert!(!rendered.contains("▲ slower"));
        assert!(!rendered.contains("▼ faster"));
        assert!(!rendered.contains("= similar"));
        assert!(rendered.contains("  -50.00%  no verdict\n"));
        assert!(rendered.contains(MEDIANS_NOISE_NOTE));
    }

    #[test]
    fn renders_post_run_comparison_and_empty_state() {
        assert_eq!(
            render_post_run(None),
            "\nNo successful benchmark part to compare against earlier runs.\n"
        );

        let baseline = fixture_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01.000Z");
        let mut target = fixture_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02.000Z");
        target.parts[0].execute =
            PhaseRecord::Measured(Statistics::from_samples(&[1_500, 1_500, 1_500]).unwrap());

        let parts = post_run_parts(&[&baseline], &target);
        let rendered = render_post_run(Some(&parts));
        assert!(rendered.contains("20261202T000001000Z-00000001"));
        assert!(rendered.contains("[Comparable]"));
        assert!(rendered.contains("= similar (within noise ±5%)"));
        assert!(rendered.contains("1.000 us -> 1.500 us (+500 ns, +50.00%, ▲ slower)"));
        assert!(rendered.contains(MEDIANS_NOISE_NOTE));
    }

    fn post_run_parts(
        history: &[&BenchmarkRecord],
        target: &BenchmarkRecord,
    ) -> Vec<PartBaselineResult> {
        select_baselines(
            history.iter().copied(),
            target,
            &crate::benchmark::history::HistoryFilter::default(),
        )
    }

    #[test]
    fn post_run_explains_missing_baseline_per_part() {
        let mut target = fixture_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02.000Z");
        target.parts[0].part = 2;
        let baseline = fixture_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01.000Z");
        let rendered = render_post_run(Some(&post_run_parts(&[&baseline], &target)));
        assert!(rendered.contains("part 2"));
        assert!(rendered.contains("no baseline"));
        assert!(rendered.contains("no earlier run recorded this part"));
    }

    #[test]
    fn unidentified_hardware_withholds_verdict_with_caveat_and_note() {
        let mut baseline =
            fixture_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01.000Z");
        baseline.environment.hardware = Metadata::Available("8 logical cpus".to_owned());
        let mut target = fixture_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02.000Z");
        target.environment.hardware = Metadata::Available("8 logical cpus".to_owned());
        target.parts[0].execute =
            PhaseRecord::Measured(Statistics::from_samples(&[2_000, 2_000, 2_000]).unwrap());
        let cmp = compare(&baseline, &target, ComparePolicy::default());
        let rendered = render(&cmp, &baseline, &target);
        assert!(rendered.contains("hardware not identified"));
        assert!(!rendered.contains("▲ slower"));
        assert!(rendered.contains("no verdict"));
        assert!(rendered.contains(NO_VERDICT_NOTE));
    }

    #[test]
    fn unknown_input_identity_is_a_caveat_without_verdict() {
        let mut baseline =
            fixture_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01.000Z");
        baseline.input_identity = Metadata::Unavailable(MetadataUnavailableReason::NotAvailable);
        let target = fixture_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02.000Z");
        let cmp = compare(&baseline, &target, ComparePolicy::default());
        let rendered = render(&cmp, &baseline, &target);
        assert!(rendered.contains("input identity unknown"));
        assert!(rendered.contains("no verdict"));
    }

    #[test]
    fn renders_clean_comparable_and_missing_phase_exclusions() {
        let mut baseline =
            fixture_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01.000Z");
        baseline.parts[0].parse = PhaseRecord::Missing;
        baseline.parts[0].execute = PhaseRecord::Failed(FailureRecord {
            stage: FailureStage::Execute,
            kind: FailureKind::Panic,
            phase: Some(FailurePhase::Measured),
            iteration: Some(1),
            completed_iterations: 0,
        });
        let target = fixture_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02.000Z");

        let cmp = compare(&baseline, &target, ComparePolicy::default());
        let rendered = render(&cmp, &baseline, &target);

        assert!(rendered.contains("Comparability: Comparable\n"));
        assert!(rendered.contains("excluded (baseline phase missing)"));
        assert!(rendered.contains("2024 Day 07  part 1  parse: baseline phase missing"));
        assert!(rendered.contains("2024 Day 07  part 1  execute: baseline failed"));
        assert!(rendered.contains(MEDIANS_NOISE_NOTE));
    }
}
