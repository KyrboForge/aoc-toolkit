use std::fmt::Write;

use crate::benchmark::history::{
    BenchmarkRecord, HistoryFilter, HistoryPage, Metadata, PhaseRecord, RecordStatus,
    SelectionMetadata,
};

use super::benchmark::duration;

pub(crate) fn render(listing: &HistoryPage, filter: &HistoryFilter) -> String {
    let mut output = String::new();

    if listing.records.is_empty() {
        output.push_str("No benchmark history recorded.\n");
    } else {
        let run_word = if listing.records.len() == 1 {
            "run"
        } else {
            "runs"
        };
        let _ = writeln!(
            output,
            "Benchmark history ({} {run_word})",
            listing.records.len()
        );

        for stored in &listing.records {
            output.push('\n');
            write_record(&mut output, &stored.record, filter);
        }
    }

    let shown = listing.records.len();
    if let Some(truncated) = listing.truncated {
        let _ = writeln!(
            output,
            "\nShowing {shown} runs; more may exist ({truncated}). Narrow the filters to reach older runs."
        );
    } else if listing.next.is_some() {
        let _ = writeln!(
            output,
            "\nShowing {shown} of at least {} runs (truncated by --limit); use a larger --limit to see more.",
            shown + 1
        );
    }

    if !listing.warnings.is_empty() {
        let entry_word = if listing.warnings.len() == 1 {
            "entry"
        } else {
            "entries"
        };
        let _ = writeln!(
            output,
            "\nWarnings ({} skipped {entry_word}; files were left untouched):",
            listing.warnings.len()
        );
        for warning in &listing.warnings {
            let _ = writeln!(output, "  {}: {}", warning.file, warning.reason);
        }
        if listing.suppressed_warnings > 0 {
            let _ = writeln!(
                output,
                "  ... and {} more warnings not shown",
                listing.suppressed_warnings
            );
        }
    }

    output
}

fn write_record(output: &mut String, record: &BenchmarkRecord, filter: &HistoryFilter) {
    let status = format_status(record);
    let selection = format_selection(&record.selection);
    let rev = match &record.vcs {
        Metadata::Available(vcs) if vcs.dirty => format!("  rev={} (dirty)", vcs.revision),
        Metadata::Available(vcs) => format!("  rev={}", vcs.revision),
        Metadata::Unavailable(_) => String::new(),
    };

    let _ = writeln!(
        output,
        "{}  {}  {}  profile={}  iters={}  warmup={}  status={status}  selection={selection}{rev}",
        record.run_id,
        record.recorded_at,
        record.language,
        record.profile,
        record.selection.iterations,
        record.selection.warmup,
    );

    for part in &record.parts {
        if !filter.matches_part(part) {
            continue;
        }
        let parse = format_phase(&part.parse);
        let execute = format_phase(&part.execute);
        let _ = writeln!(
            output,
            "  {} Day {:02}  part {}  parse: {parse}  execute: {execute}",
            part.year, part.day, part.part
        );
    }
}

fn format_status(record: &BenchmarkRecord) -> String {
    let summary = &record.summary;
    match summary.status {
        RecordStatus::Success => format!(
            "{} ({}/{} ok)",
            summary.status, summary.parts_ok, summary.parts_total
        ),
        RecordStatus::Partial | RecordStatus::Failed => format!(
            "{} ({}/{} ok, {} failed)",
            summary.status, summary.parts_ok, summary.parts_total, summary.parts_failed
        ),
    }
}

fn format_selection(selection: &SelectionMetadata) -> String {
    if selection.all {
        return match selection.year {
            Some(year) => format!("{year} --all"),
            None => "all".to_owned(),
        };
    }
    match (selection.year, selection.day, selection.part) {
        (Some(year), Some(day), Some(part)) => format!("{year} Day {day:02} Part {part}"),
        (Some(year), Some(day), None) => format!("{year} Day {day:02}"),
        (Some(year), None, None) => format!("{year} (latest day)"),
        (Some(year), None, Some(part)) => format!("{year} Part {part}"),
        (None, Some(day), Some(part)) => format!("Day {day:02} Part {part}"),
        (None, Some(day), None) => format!("Day {day:02}"),
        (None, None, Some(part)) => format!("latest Part {part}"),
        (None, None, None) => "latest".to_owned(),
    }
}

fn format_phase(phase: &PhaseRecord) -> String {
    match phase {
        PhaseRecord::Measured(stats) => format!("{:>10}", duration(stats.median_ns)),
        PhaseRecord::Failed(failure) => format!("failed ({failure})"),
        PhaseRecord::Missing => "missing".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::benchmark::history::{
        EnvironmentMetadata, FailureRecord, HISTORY_SCHEMA_VERSION, HistoryWarning,
        HistoryWarningReason, METHODOLOGY_VERSION, MetadataUnavailableReason, PartRecord,
        ProjectScope, RecordSummary, RunId, StoredRecord, VcsMetadata,
    };
    use crate::benchmark::{FailureKind, FailurePhase, FailureStage, Statistics};

    fn synthetic_record(run_id: &str, recorded_at: &str) -> BenchmarkRecord {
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
                hardware: Metadata::Available("8 logical cpus".to_owned()),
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
            input_identity: Metadata::Unavailable(MetadataUnavailableReason::NotCollected),
            parts: vec![PartRecord {
                year: 2024,
                day: 7,
                part: 1,
                parse: PhaseRecord::Measured(Statistics::from_samples(&[100, 110, 120]).unwrap()),
                execute: PhaseRecord::Measured(
                    Statistics::from_samples(&[1_000, 1_100, 1_200]).unwrap(),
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
    fn renders_empty_state_with_and_without_warnings() {
        let empty = render(&HistoryPage::default(), &HistoryFilter::default());
        assert_eq!(empty, "No benchmark history recorded.\n");

        let with_warning = HistoryPage {
            records: Vec::new(),
            warnings: vec![HistoryWarning {
                file: "20261202T000001000Z-deadbeef.json".to_owned(),
                reason: HistoryWarningReason::InvalidJson,
            }],
            ..HistoryPage::default()
        };
        let rendered = render(&with_warning, &HistoryFilter::default());
        assert!(rendered.starts_with("No benchmark history recorded.\n"));
        assert!(rendered.contains("Warnings (1 skipped entry; files were left untouched):"));
        assert!(rendered.contains("20261202T000001000Z-deadbeef.json: corrupt JSON"));
    }

    #[test]
    fn renders_newest_first_records_with_medians_failures_and_warnings() {
        let newest = synthetic_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02.000Z");

        let mut older =
            synthetic_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01.000Z");
        older.selection.all = true;
        older.selection.day = None;
        older.vcs = Metadata::Available(VcsMetadata {
            revision: "fedcba987654".to_owned(),
            dirty: true,
        });
        older.parts.push(PartRecord {
            year: 2024,
            day: 8,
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
        older.summary = RecordSummary {
            parts_total: 2,
            parts_ok: 1,
            parts_failed: 1,
            status: RecordStatus::Partial,
        };

        let listing = HistoryPage {
            records: vec![
                StoredRecord {
                    relative_path: PathBuf::from(
                        ".aoc-toolkit/benchmarks/rust/runs/20261202T000002000Z-00000002.json",
                    ),
                    record: newest,
                },
                StoredRecord {
                    relative_path: PathBuf::from(
                        ".aoc-toolkit/benchmarks/rust/runs/20261202T000001000Z-00000001.json",
                    ),
                    record: older,
                },
            ],
            warnings: vec![HistoryWarning {
                file: "broken.json".to_owned(),
                reason: HistoryWarningReason::UnsupportedSchema(99),
            }],
            ..HistoryPage::default()
        };

        let rendered = render(&listing, &HistoryFilter::default());
        let expected = concat!(
            "Benchmark history (2 runs)\n",
            "\n",
            "20261202T000002000Z-00000002  2026-12-02T00:00:02.000Z  rust  profile=release  iters=100  warmup=10  status=success (1/1 ok)  selection=2024 Day 07  rev=0123456789ab\n",
            "  2024 Day 07  part 1  parse:     110 ns  execute:   1.100 us\n",
            "\n",
            "20261202T000001000Z-00000001  2026-12-02T00:00:01.000Z  rust  profile=release  iters=100  warmup=10  status=partial (1/2 ok, 1 failed)  selection=2024 --all  rev=fedcba987654 (dirty)\n",
            "  2024 Day 07  part 1  parse:     110 ns  execute:   1.100 us\n",
            "  2024 Day 08  part 2  parse: missing  execute: failed (panic at execute (measured iteration 2))\n",
            "\n",
            "Warnings (1 skipped entry; files were left untouched):\n",
            "  broken.json: unsupported schema version 99\n",
        );
        assert_eq!(rendered, expected);

        // Part filter hides non-matching parts within a multi-part record.
        let filtered = render(
            &listing,
            &HistoryFilter {
                day: Some(8),
                ..HistoryFilter::default()
            },
        );
        assert!(filtered.contains("2024 Day 08  part 2"));
        assert!(!filtered.contains("2024 Day 07  part 1"));
    }
}
