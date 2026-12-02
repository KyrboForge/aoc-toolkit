use crate::application::benchmark::BenchmarkSummary;
use crate::benchmark::history::{
    BenchmarkRecord, ComparePolicy, EnvironmentMetadata, FailureRecord, HISTORY_SCHEMA_VERSION,
    HistoryFilter, METHODOLOGY_VERSION, Metadata, PartRecord, PhaseRecord, ProjectScope,
    RecordStatus, RecordSummary, RunId, SelectionMetadata, VcsMetadata, compare_scoped,
    select_baseline,
};
use crate::benchmark::{FailureKind, FailurePhase, FailureStage, MAX_SAMPLE_NS, Statistics};
use crate::cli::commands::tui::picker::Puzzle;

use super::{
    BenchmarkDayView, BenchmarkPartOutcomeView, BenchmarkPartView, BenchmarkResultView,
    RecordingStatusView,
};

/// Builds a deterministic, offline, in-memory set of synthetic benchmark records
/// covering successes, improvements, slowdowns, partial failures, cross-environment
/// runs, mixed profiles, constant/zero/huge series, and empty-history puzzles.
pub(crate) fn build_demo_records() -> Vec<BenchmarkRecord> {
    let mut records = day12_demo_records();
    records.extend(extra_demo_records());
    records.sort_by(|lhs, rhs| rhs.cmp_chronological(lhs));
    records
}

fn day12_demo_records() -> Vec<BenchmarkRecord> {
    let mut records = vec![
        day12_measured(
            "20261201T120000000Z-d12a0001",
            "2026-12-01T12:00:00.000Z",
            "release",
            ("linux", "x86_64"),
            ("11111111aaaa", false),
            (24_000, 950_000),
            (31_000, 2_100_000),
        ),
        day12_measured(
            "20261201T180000000Z-d12a0002",
            "2026-12-01T18:00:00.000Z",
            "release",
            ("macos", "aarch64"),
            ("22222222bbbb", false),
            (18_500, 390_000),
            (22_000, 1_050_000),
        ),
        day12_measured(
            "20261202T094500000Z-d12a0005",
            "2026-12-02T09:45:00.000Z",
            "release",
            ("linux", "x86_64"),
            ("44444444dddd", false),
            (21_500, 680_000),
            (26_000, 1_800_000),
        ),
        day12_measured(
            "20261202T103000000Z-d12a0006",
            "2026-12-02T10:30:00.000Z",
            "release",
            ("linux", "x86_64"),
            ("55555555eeee", false),
            (15_200, 420_000),
            (20_400, 1_250_000),
        ),
    ];

    // Mixed profile run (`dev`, linux/x86_64) -> excluded from release trend
    records.push(demo_record(DemoSpec {
        id: "20261201T211500000Z-d12a0003",
        ts: "2026-12-01T21:15:00.000Z",
        profile: "dev",
        os: "linux",
        arch: "x86_64",
        vcs_rev: "22222222bbbb",
        dirty: true,
        iterations: 50,
        warmup: 5,
        year: 2026,
        day: 12,
        parts: vec![
            measured_part(2026, 12, 1, 180_000, 4_200_000, 50),
            measured_part(2026, 12, 2, 210_000, 9_500_000, 50),
        ],
    }));

    // Partial failure (Part 1 improved to 510 us, Part 2 panicked during Execute)
    records.push(demo_record(DemoSpec {
        id: "20261202T090000000Z-d12a0004",
        ts: "2026-12-02T09:00:00.000Z",
        profile: "release",
        os: "linux",
        arch: "x86_64",
        vcs_rev: "33333333cccc",
        dirty: false,
        iterations: 100,
        warmup: 10,
        year: 2026,
        day: 12,
        parts: vec![
            measured_part(2026, 12, 1, 19_000, 510_000, 100),
            failed_execute_part(
                2026,
                12,
                2,
                FailureRecord {
                    stage: FailureStage::Execute,
                    kind: FailureKind::Panic,
                    phase: Some(FailurePhase::Measured),
                    iteration: Some(14),
                    completed_iterations: 13,
                    message: None,
                },
            ),
        ],
    }));

    records
}

fn day12_measured(
    id: &str,
    ts: &str,
    profile: &str,
    (os, arch): (&str, &str),
    (vcs_rev, dirty): (&str, bool),
    (p1_parse, p1_exec): (u64, u64),
    (p2_parse, p2_exec): (u64, u64),
) -> BenchmarkRecord {
    demo_record(DemoSpec {
        id,
        ts,
        profile,
        os,
        arch,
        vcs_rev,
        dirty,
        iterations: 100,
        warmup: 10,
        year: 2026,
        day: 12,
        parts: vec![
            measured_part(2026, 12, 1, p1_parse, p1_exec, 100),
            measured_part(2026, 12, 2, p2_parse, p2_exec, 100),
        ],
    })
}

fn extra_demo_records() -> Vec<BenchmarkRecord> {
    let mut records = vec![
        // 2026 / Day 8: single measurement (< 2 trend points)
        demo_record(DemoSpec {
            id: "20261202T080000000Z-d08a0001",
            ts: "2026-12-02T08:00:00.000Z",
            profile: "release",
            os: "linux",
            arch: "x86_64",
            vcs_rev: "55555555eeee",
            dirty: false,
            iterations: 100,
            warmup: 10,
            year: 2026,
            day: 8,
            parts: vec![
                measured_part(2026, 8, 1, 12_000, 155_000, 100),
                measured_part(2026, 8, 2, 12_500, 340_000, 100),
            ],
        }),
        // 2026 / Day 3: failed run only -> 0 trend points
        demo_record(DemoSpec {
            id: "20261201T090000000Z-d03a0001",
            ts: "2026-12-01T09:00:00.000Z",
            profile: "release",
            os: "linux",
            arch: "x86_64",
            vcs_rev: "11111111aaaa",
            dirty: false,
            iterations: 100,
            warmup: 10,
            year: 2026,
            day: 3,
            parts: vec![failed_execute_part(
                2026,
                3,
                1,
                FailureRecord {
                    stage: FailureStage::Verification,
                    kind: FailureKind::AnswerMismatch,
                    phase: Some(FailurePhase::Warmup),
                    iteration: Some(1),
                    completed_iterations: 0,
                    message: None,
                },
            )],
        }),
    ];

    // 2026 / Day 7: constant timings across 3 runs (zero-variance trend)
    for (id, ts) in [
        ("20261201T100000000Z-d07a0001", "2026-12-01T10:00:00.000Z"),
        ("20261201T110000000Z-d07a0002", "2026-12-01T11:00:00.000Z"),
        ("20261201T120000000Z-d07a0003", "2026-12-01T12:00:00.000Z"),
    ] {
        records.push(demo_record(DemoSpec {
            id,
            ts,
            profile: "release",
            os: "linux",
            arch: "x86_64",
            vcs_rev: "11111111aaaa",
            dirty: false,
            iterations: 100,
            warmup: 10,
            year: 2026,
            day: 7,
            parts: vec![
                measured_part(2026, 7, 1, 500, 25_000, 100),
                measured_part(2026, 7, 2, 500, 25_000, 100),
            ],
        }));
    }

    // Note: 2026 / Day 1 and all 2025 days intentionally have EMPTY benchmark history.
    records
}

/// Synthesizes a deterministic in-memory benchmark result for demo mode.
/// Never touches real storage or spawns any solver process.
pub(crate) fn synthesize_demo_result(
    puzzle: Puzzle,
    part: Option<u8>,
    iterations: u32,
    warmup: u32,
    sequence: u32,
    history: &[BenchmarkRecord],
) -> BenchmarkResultView {
    let year = u16::try_from(puzzle.0).unwrap_or(2026);
    let day = u8::try_from(puzzle.1).unwrap_or(1);
    let selected_parts: Vec<u8> = match part {
        Some(p) => vec![p],
        None => vec![1, 2],
    };

    let mut part_records = Vec::new();
    let mut part_views = Vec::new();

    for &part_num in &selected_parts {
        // Deterministic synthetic timing anchored around typical microsecond ranges.
        let seed = (u64::from(year) * 31 + u64::from(day) * 17 + u64::from(part_num) * 13)
            .saturating_mul(1_000);
        let wobble = u64::from(sequence % 3) * 18_000;
        let parse_median = (12_000 + (seed % 19_000)).min(MAX_SAMPLE_NS);
        let execute_median = (310_000 + (seed % 450_000) + wobble).min(MAX_SAMPLE_NS);

        let parse_stats = synthetic_stats(parse_median, iterations);
        let execute_stats = synthetic_stats(execute_median, iterations);

        part_records.push(PartRecord {
            year,
            day,
            part: part_num,
            parse: PhaseRecord::Measured(parse_stats),
            execute: PhaseRecord::Measured(execute_stats),
        });
        part_views.push(BenchmarkPartView {
            part: part_num,
            outcome: BenchmarkPartOutcomeView::Completed {
                parse: parse_stats,
                execute: execute_stats,
            },
        });
    }

    let synthetic_record = demo_record(DemoSpec {
        id: &format!("20261202T1200{:02}000Z-{:08x}", sequence % 60, sequence + 1),
        ts: &format!("2026-12-02T12:00:{:02}.000Z", sequence % 60),
        profile: "release",
        os: "linux",
        arch: "x86_64",
        vcs_rev: "55555555eeee",
        dirty: false,
        iterations,
        warmup,
        year,
        day,
        parts: part_records,
    });

    let scope = HistoryFilter {
        year: Some(year),
        day: Some(day),
        part,
        ..Default::default()
    };
    let comparison = select_baseline(history.iter(), &synthetic_record, &scope).map(|baseline| {
        compare_scoped(
            baseline,
            &synthetic_record,
            Some(year),
            Some(day),
            part,
            ComparePolicy::default(),
        )
    });

    BenchmarkResultView {
        puzzle,
        iterations,
        warmup,
        days: vec![BenchmarkDayView {
            year,
            day,
            parts: part_views,
            input_failure: None,
        }],
        summary: BenchmarkSummary {
            requested_parts: selected_parts.len(),
            completed_parts: selected_parts.len(),
            failed_parts: 0,
            failed_days: 0,
        },
        recording: RecordingStatusView::DemoNotPersisted,
        comparison,
        diagnostics: String::new(),
    }
}

fn synthetic_stats(median_ns: u64, iterations: u32) -> Statistics {
    let min_ns = median_ns.saturating_sub(median_ns / 10);
    let mean_ns = median_ns.saturating_add(median_ns / 40);
    let max_ns = median_ns.saturating_add(median_ns / 4);
    Statistics {
        samples: usize::try_from(iterations).unwrap_or(usize::MAX),
        min_ns,
        median_ns,
        mean_ns,
        max_ns,
    }
}

struct DemoSpec<'a> {
    id: &'a str,
    ts: &'a str,
    profile: &'a str,
    os: &'a str,
    arch: &'a str,
    vcs_rev: &'a str,
    dirty: bool,
    iterations: u32,
    warmup: u32,
    year: u16,
    day: u8,
    parts: Vec<PartRecord>,
}

fn demo_record(spec: DemoSpec<'_>) -> BenchmarkRecord {
    let parts_ok = spec.parts.iter().filter(|part| part.is_success()).count();
    let parts_failed = spec.parts.iter().filter(|part| part.is_failed()).count();
    let status = if parts_failed == 0 {
        RecordStatus::Success
    } else if parts_ok > 0 {
        RecordStatus::Partial
    } else {
        RecordStatus::Failed
    };
    let part_filter = (spec.parts.len() == 1).then_some(spec.parts[0].part);

    BenchmarkRecord {
        schema_version: HISTORY_SCHEMA_VERSION,
        run_id: RunId::parse(spec.id).expect("valid demo run id"),
        recorded_at: spec.ts.to_owned(),
        toolkit_version: env!("CARGO_PKG_VERSION").to_owned(),
        methodology_version: METHODOLOGY_VERSION,
        project: ProjectScope {
            id: "demo-aoc".to_owned(),
            name: Metadata::Available("demo-aoc".to_owned()),
        },
        language: "rust".to_owned(),
        profile: spec.profile.to_owned(),
        runtime: Metadata::Available("rustc 1.90.0 (demo)".to_owned()),
        environment: EnvironmentMetadata {
            os: spec.os.to_owned(),
            arch: spec.arch.to_owned(),
            hardware: Metadata::Available("8 logical cpus (demo)".to_owned()),
        },
        selection: SelectionMetadata {
            year: Some(spec.year),
            day: Some(spec.day),
            part: part_filter,
            all: false,
            iterations: spec.iterations,
            warmup: spec.warmup,
        },
        vcs: Metadata::Available(VcsMetadata {
            revision: spec.vcs_rev.to_owned(),
            dirty: spec.dirty,
        }),
        input_identity: Metadata::Available(format!("demo-{}-{:02}", spec.year, spec.day)),
        parts: spec.parts,
        summary: RecordSummary {
            parts_total: parts_ok + parts_failed,
            parts_ok,
            parts_failed,
            status,
        },
    }
}

fn measured_part(
    year: u16,
    day: u8,
    part: u8,
    parse_median: u64,
    execute_median: u64,
    iterations: u32,
) -> PartRecord {
    PartRecord {
        year,
        day,
        part,
        parse: PhaseRecord::Measured(synthetic_stats(parse_median, iterations)),
        execute: PhaseRecord::Measured(synthetic_stats(execute_median, iterations)),
    }
}

fn failed_execute_part(year: u16, day: u8, part: u8, failure: FailureRecord) -> PartRecord {
    PartRecord {
        year,
        day,
        part,
        parse: PhaseRecord::Missing,
        execute: PhaseRecord::Failed(failure),
    }
}
