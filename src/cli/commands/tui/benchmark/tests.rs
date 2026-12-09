use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::atomic::AtomicBool;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend, style::Color};
use tempfile::tempdir;

use crate::application::benchmark::{
    BenchmarkDayOutcome, BenchmarkDayResult, BenchmarkError, BenchmarkExecution,
    BenchmarkPartOutcome, BenchmarkPartResult, BenchmarkPhase, BenchmarkRequest,
};
use crate::application::benchmark_history::{
    NotRecordedReason, RecordMode, RecordedBenchmark, RecordingOutcome, SkipReason,
    record_benchmark,
};
use crate::application::progress::{LocalProgress, StarSnapshot};
use crate::application::run::RunOptions;
use crate::benchmark::history::{
    BenchmarkRecord, ComparePolicy, EnvironmentMetadata, FailureRecord, HISTORY_SCHEMA_VERSION,
    HistoryCursor, HistoryFilter, HistoryPage, HistoryQuery, HistoryWarning, HistoryWarningReason,
    LocalHistoryStore, METHODOLOGY_VERSION, Metadata, PartRecord, PhaseKind, PhaseRecord,
    ProjectScope, RecordStatus, RecordSummary, RunId, SelectionMetadata, StoredRecord, VcsMetadata,
    compare_scoped,
};
use crate::benchmark::{
    BenchmarkFailure, BenchmarkOptions, FailureKind, FailurePhase, FailureStage, MAX_ITERATIONS,
    MAX_SAMPLE_NS, MAX_WARMUP, Statistics,
};
use crate::cli::commands::tui::{
    picker::Picker,
    should_cancel_task, should_quit,
    theme::Theme,
    view,
    work::{Account, ProjectData, Request, Task, Update},
};
use crate::project::{Project, ProjectConfig};

use super::config::ConfigField;
use super::{
    BenchmarkResultView, BenchmarkTab, BenchmarkTaskRequest, BenchmarkWorkspace,
    RecordingStatusView,
};

fn press(picker: &mut Picker, code: KeyCode) -> Option<Request> {
    picker.handle_key(KeyEvent::new(code, KeyModifiers::NONE), false)
}

fn press_busy(picker: &mut Picker, code: KeyCode) -> Option<Request> {
    picker.handle_key(KeyEvent::new(code, KeyModifiers::NONE), true)
}

fn screen(picker: &mut Picker, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, picker, None))
        .unwrap();
    let buffer = terminal.backend().buffer();
    buffer
        .content
        .chunks(usize::from(width))
        .map(|row| {
            row.iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn loaded_picker_with_history(listing: HistoryPage) -> Picker {
    let mut picker = Picker::new(false);
    picker.year = 2025;
    picker.apply(Ok(Update::Loaded(ProjectData {
        registered: BTreeSet::from([(2025, 12)]),
        local: LocalProgress::default(),
        account: Account::Known {
            inputs: BTreeMap::from([((2025, 12), true)]),
            stars: BTreeMap::from([(2025, StarSnapshot::new(2025, 1, vec![1; 12]).unwrap())]),
        },
        warning: None,
    })));
    picker.benchmark.apply_history_page(listing, None, false);
    picker
}

fn exit_status(code: u8) -> ExitStatus {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        ExitStatus::from_raw(i32::from(code) << 8)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::ExitStatusExt;
        ExitStatus::from_raw(u32::from(code))
    }
}

fn stats(median_ns: u64) -> Statistics {
    Statistics {
        samples: 100,
        min_ns: median_ns.saturating_sub(median_ns / 10),
        median_ns,
        mean_ns: median_ns.saturating_add(median_ns / 20),
        max_ns: median_ns.saturating_add(median_ns / 2),
    }
}

#[allow(clippy::too_many_arguments)]
fn sample_record(
    id: &str,
    ts: &str,
    year: u16,
    day: u8,
    profile: &str,
    os: &str,
    arch: &str,
    parts: Vec<PartRecord>,
) -> BenchmarkRecord {
    let parts_ok = parts.iter().filter(|p| p.is_success()).count();
    let parts_failed = parts.iter().filter(|p| p.is_failed()).count();
    let status = if parts_failed == 0 {
        RecordStatus::Success
    } else if parts_ok > 0 {
        RecordStatus::Partial
    } else {
        RecordStatus::Failed
    };
    BenchmarkRecord {
        schema_version: HISTORY_SCHEMA_VERSION,
        run_id: RunId::parse(id).unwrap(),
        recorded_at: ts.to_owned(),
        toolkit_version: "0.1.0-alpha.5".to_owned(),
        methodology_version: METHODOLOGY_VERSION,
        project: ProjectScope {
            id: "test-proj".to_owned(),
            name: Metadata::Available("test-proj".to_owned()),
        },
        language: "rust".to_owned(),
        profile: profile.to_owned(),
        runtime: Metadata::Available("rustc 1.90.0".to_owned()),
        environment: EnvironmentMetadata {
            os: os.to_owned(),
            arch: arch.to_owned(),
            hardware: Metadata::Available("synthetic-hw-a".to_owned()),
        },
        selection: SelectionMetadata {
            year: Some(year),
            day: Some(day),
            part: (parts.len() == 1).then(|| parts[0].part),
            all: false,
            iterations: 100,
            warmup: 10,
        },
        vcs: Metadata::Available(VcsMetadata {
            revision: "abcdef123456".to_owned(),
            dirty: false,
        }),
        input_identity: Metadata::Available("synthetic-input".to_owned()),
        parts,
        summary: RecordSummary {
            parts_total: parts_ok + parts_failed,
            parts_ok,
            parts_failed,
            status,
        },
    }
}

fn measured_part(year: u16, day: u8, part: u8, parse_ns: u64, exec_ns: u64) -> PartRecord {
    PartRecord {
        year,
        day,
        part,
        parse: PhaseRecord::Measured(stats(parse_ns)),
        execute: PhaseRecord::Measured(stats(exec_ns)),
    }
}

fn test_project(root: &std::path::Path) -> Project {
    let config: ProjectConfig = toml::from_str(
        r#"
schema_version = 1

[project]
language = "rust"
solutions = "src"

[runner]
manifest = "Cargo.toml"
profile = "release"
"#,
    )
    .unwrap();
    Project {
        root: root.to_path_buf(),
        config,
    }
}

#[test]
fn demo_records_validate() {
    for record in super::demo::build_demo_records() {
        record.validate().unwrap();
    }
}

#[test]
fn navigation_dashboard_to_benchmark_workspace_and_back() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    assert!(picker.is_dashboard());
    assert!(screen(&mut picker, 80, 24).contains("b Bench"));

    assert!(press(&mut picker, KeyCode::Char('b')).is_none());
    assert!(picker.benchmark.open);
    assert_eq!(picker.benchmark.puzzle, Some((2025, 12)));
    assert_eq!(picker.benchmark.tab, BenchmarkTab::Run);
    assert!(screen(&mut picker, 80, 24).contains("2025 / Day 12"));

    // Navigate sub-tabs and back to Run, then back to Dashboard
    press(&mut picker, KeyCode::Char('h'));
    assert_eq!(picker.benchmark.tab, BenchmarkTab::History);
    press(&mut picker, KeyCode::Esc);
    assert_eq!(picker.benchmark.tab, BenchmarkTab::Run);
    press(&mut picker, KeyCode::Backspace);
    assert!(!picker.benchmark.open);
    assert!(picker.is_dashboard());

    // Open from Puzzles -> Part 2 details pre-selects Part 2
    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Down);
    press(&mut picker, KeyCode::Char('b'));
    assert!(picker.benchmark.open);
    assert_eq!(picker.benchmark.config.part.as_option_u8(), Some(2));
    press(&mut picker, KeyCode::Esc);
    assert!(!picker.benchmark.open);
}

#[test]
fn config_validation_handles_defaults_bounds_and_non_numeric() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    press(&mut picker, KeyCode::Char('b'));

    // Enter starts immediately with defaults (100 / 10)
    let req = press(&mut picker, KeyCode::Enter).expect("default benchmark request");
    assert!(matches!(
        req,
        Request::Benchmark(BenchmarkTaskRequest {
            puzzle: (2025, 12),
            part: None,
            iterations: 100,
            warmup: 10,
            record: RecordMode::Record,
        })
    ));

    // Empty inputs resolve to defaults (100 / 10)
    press(&mut picker, KeyCode::Down); // Iterations
    for _ in 0..3 {
        press(&mut picker, KeyCode::Backspace);
    }
    press(&mut picker, KeyCode::Down); // Warmup
    press(&mut picker, KeyCode::Delete);
    let req_empty = press(&mut picker, KeyCode::Char('s')).expect("empty resolves to defaults");
    assert!(matches!(
        req_empty,
        Request::Benchmark(BenchmarkTaskRequest {
            iterations: 100,
            warmup: 10,
            ..
        })
    ));

    // Boundary values accepted
    let form = &mut picker.benchmark.config;
    form.set_iterations_text("1");
    form.set_warmup_text("0");
    assert_eq!(form.validate(), Ok((None, 1, 0)));
    form.set_iterations_text(MAX_ITERATIONS.to_string());
    form.set_warmup_text(MAX_WARMUP.to_string());
    assert_eq!(form.validate(), Ok((None, MAX_ITERATIONS, MAX_WARMUP)));

    // Out-of-bounds values rejected with inline errors
    for bad_iters in ["0", "100001", "99999999999999999999999"] {
        picker.benchmark.config.set_iterations_text(bad_iters);
        assert_eq!(
            picker.benchmark.config.validate(),
            Err(ConfigField::Iterations)
        );
        assert!(press(&mut picker, KeyCode::Enter).is_none());
        let rendered = screen(&mut picker, 80, 24);
        assert!(rendered.contains("Iterations must be between 1 and 100000"));
    }
    picker.benchmark.config.set_iterations_text("100");
    for bad_warm in ["10001", "99999999999999999999999"] {
        picker.benchmark.config.set_warmup_text(bad_warm);
        assert_eq!(picker.benchmark.config.validate(), Err(ConfigField::Warmup));
        assert!(press(&mut picker, KeyCode::Enter).is_none());
        let rendered = screen(&mut picker, 80, 24);
        assert!(rendered.contains("Warmup must be between 0 and 10000"));
    }

    // Non-numeric input via `e` free-text edit mode
    picker.benchmark.config.set_warmup_text("10");
    picker.benchmark.run_focus = super::config::RunFocus::Iterations;
    press(&mut picker, KeyCode::Char('e'));
    assert!(picker.benchmark.is_editing());
    press(&mut picker, KeyCode::Delete);
    picker.paste_text("abc\r", None);
    assert!(picker.benchmark.is_editing());
    assert!(
        picker
            .benchmark
            .config
            .iterations_error
            .as_deref()
            .is_some_and(|e| e.contains("whole number"))
    );
    // Enter exits edit mode without launching invalid request
    assert!(press(&mut picker, KeyCode::Enter).is_none());
    assert!(!picker.benchmark.is_editing());
    assert!(press(&mut picker, KeyCode::Enter).is_none());
    assert!(screen(&mut picker, 80, 24).contains("Iterations must be a whole number"));
}

#[test]
fn part_selection_request_start_overlap_prevention_and_rerun() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    press(&mut picker, KeyCode::Char('b'));

    // Cycle Both -> Part 1 -> Part 2
    press(&mut picker, KeyCode::Right);
    assert_eq!(picker.benchmark.config.part.as_option_u8(), Some(1));
    press(&mut picker, KeyCode::Tab);
    assert_eq!(picker.benchmark.config.part.as_option_u8(), Some(2));

    // Set custom iterations = 250, warmup = 25
    press(&mut picker, KeyCode::Down);
    press(&mut picker, KeyCode::Delete);
    for ch in ['2', '5', '0'] {
        press(&mut picker, KeyCode::Char(ch));
    }
    press(&mut picker, KeyCode::Down);
    press(&mut picker, KeyCode::Delete);
    for ch in ['2', '5'] {
        press(&mut picker, KeyCode::Char(ch));
    }

    let req = press(&mut picker, KeyCode::Char('s')).unwrap();
    let Request::Benchmark(bench_req) = req else {
        panic!("expected Request::Benchmark");
    };
    assert_eq!(
        bench_req,
        BenchmarkTaskRequest {
            puzzle: (2025, 12),
            part: Some(2),
            iterations: 250,
            warmup: 25,
            record: RecordMode::Record,
        }
    );

    // Mark started -> overlap prevention blocks s / Enter / r and explains why
    picker.started(&req);
    assert!(press_busy(&mut picker, KeyCode::Char('s')).is_none());
    assert!(picker.notice.contains("already running"));
    assert!(press_busy(&mut picker, KeyCode::Enter).is_none());
    assert!(press_busy(&mut picker, KeyCode::Char('r')).is_none());

    // Stream real phases
    picker.apply(Ok(Update::BenchmarkPhase(BenchmarkPhase::Planning)));
    assert!(screen(&mut picker, 80, 24).contains("Planning (building runner)"));
    picker.apply(Ok(Update::BenchmarkPhase(BenchmarkPhase::PreparingInputs)));
    assert!(screen(&mut picker, 80, 24).contains("Preparing puzzle inputs"));
    picker.apply(Ok(Update::BenchmarkPhase(BenchmarkPhase::Running {
        parts: 1,
        iterations: 250,
        warmup: 25,
    })));
    let running_screen = screen(&mut picker, 80, 24);
    assert!(running_screen.contains("Running 1 part (250 iters, 25 warmup)"));
    assert!(!running_screen.contains('%'));
    picker.apply(Ok(Update::BenchmarkPhase(BenchmarkPhase::Recording)));
    assert!(screen(&mut picker, 80, 24).contains("Recording benchmark history"));

    // Cancellation key handling & update
    assert!(should_cancel_task(
        &req,
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)
    ));
    assert!(should_cancel_task(
        &req,
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE)
    ));
    assert!(should_cancel_task(
        &req,
        KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)
    ));
    assert!(!should_cancel_task(
        &Request::Load,
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE)
    ));

    // Pressing Esc while running marks cancelling without leaving workspace
    press_busy(&mut picker, KeyCode::Esc);
    assert!(picker.benchmark.open);
    assert!(screen(&mut picker, 80, 24).contains("Cancelling benchmark"));

    picker.apply(Ok(Update::BenchmarkCancelled));
    assert!(screen(&mut picker, 80, 24).contains("Cancelled (not recorded)"));

    // Change config, then press `r` -> reruns previous configuration (Part 2, 250, 25)
    press(&mut picker, KeyCode::Char('p'));
    let rerun = press(&mut picker, KeyCode::Char('r')).unwrap();
    assert!(matches!(
        rerun,
        Request::Benchmark(BenchmarkTaskRequest {
            puzzle: (2025, 12),
            part: Some(2),
            iterations: 250,
            warmup: 25,
            record: RecordMode::Record,
        })
    ));
}

#[test]
fn worker_task_loads_benchmark_history_and_record_benchmark_respects_cancel() {
    let dir = tempdir().unwrap();
    let project = std::sync::Arc::new(test_project(dir.path()));
    let store = LocalHistoryStore::new(dir.path(), "rust").unwrap();
    let rec = sample_record(
        "20261202T010000000Z-aaaa0001",
        "2026-12-02T01:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 1_000, 10_000)],
    );
    store.save(&rec).unwrap();

    let corrupt_path = dir
        .path()
        .join(".aoc-toolkit/benchmarks/rust/runs/20261202T020000000Z-bbbb0002.json");
    fs::write(&corrupt_path, b"{corrupt").unwrap();

    let task = Task::spawn(
        std::sync::Arc::clone(&project),
        Request::LoadBenchmarkHistory(None),
    )
    .unwrap();
    let update = task.finish().unwrap();
    match update {
        Update::BenchmarkHistoryLoaded {
            page,
            warning,
            append,
        } => {
            assert!(warning.is_none());
            assert!(!append);
            assert_eq!(page.records.len(), 1);
            assert_eq!(page.warnings.len(), 1);
        }
        _ => panic!("expected BenchmarkHistoryLoaded"),
    }

    // Cancelled benchmark via AtomicBool never spawns runner or persists anything
    let cancelled = AtomicBool::new(true);
    let request = BenchmarkRequest::new(RunOptions::default(), 10, 1).unwrap();
    let err = record_benchmark(
        &project,
        &request,
        &cancelled,
        &mut |_| {},
        RecordMode::Record,
    )
    .unwrap_err();
    assert!(matches!(err, BenchmarkError::Cancelled));
    assert_eq!(
        store
            .query(&HistoryQuery::new(HistoryFilter::default(), 10))
            .unwrap()
            .records
            .len(),
        1
    );
}

#[test]
fn result_renders_medians_details_partial_failures_and_recording_variants() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    press(&mut picker, KeyCode::Char('b'));

    let execution = BenchmarkExecution {
        options: BenchmarkOptions::new(100, 10).unwrap(),
        status: exit_status(1),
        diagnostics: "synthetic diagnostic\x1b".to_owned(),
        days: vec![BenchmarkDayResult {
            year: 2025,
            day: 12,
            outcome: BenchmarkDayOutcome::Measured {
                parts: vec![
                    BenchmarkPartResult {
                        part: 1,
                        outcome: BenchmarkPartOutcome::Completed {
                            parse: stats(12_345),
                            execute: stats(456_789),
                        },
                    },
                    BenchmarkPartResult {
                        part: 2,
                        outcome: BenchmarkPartOutcome::Failed(BenchmarkFailure {
                            stage: FailureStage::Execute,
                            kind: FailureKind::Panic,
                            phase: Some(FailurePhase::Measured),
                            iteration: Some(7),
                            completed_iterations: 6,
                        }),
                    },
                ],
            },
        }],
    };

    let run_id = RunId::parse("20261202T030000000Z-cccc0003").unwrap();
    picker.benchmark.last_result = Some(super::BenchmarkResultView::from_execution_for_test(
        (2025, 12),
        &execution,
        RecordingStatusView::Saved {
            run_id: run_id.clone(),
        },
        None,
    ));

    for (width, height) in [(50, 20), (80, 24), (120, 38)] {
        let overview = screen(&mut picker, width, height);
        for expected in [
            "Median times",
            "Part 1 · 100 samples",
            "Parse 12.345 us",
            "Execution 456.789 us",
            "Part 2  [FAILED]  execute panic in measured",
            "No verdict",
        ] {
            assert!(overview.contains(expected), "{expected}: {overview}");
        }
        assert!(overview.contains("iteration 7"), "{overview}");
        assert!(!overview.contains("min="), "{overview}");
        assert!(!overview.contains(run_id.as_str()), "{overview}");
    }

    // Toggle details with `d`
    press(&mut picker, KeyCode::Char('d'));
    let detailed = screen(&mut picker, 80, 24);
    assert!(detailed.contains("Summary: 1/2 completed, 1 failed"));
    assert!(detailed.contains(&format!("Recording: Saved {run_id}")));
    assert!(detailed.contains("100 iterations, 10 warmup, profile release"));
    assert!(detailed.contains("n=100 min="));
    assert!(detailed.contains("mean="));
    assert!(detailed.contains("max="));
    assert!(detailed.contains("Runner diagnostics:"));
    assert!(detailed.contains("No baseline: Benchmark history comparison unavailable"));
    assert!(!detailed.contains('\x1b'));

    // Check remaining recording variants + no absolute paths leaked
    for (variant, expected_fragment) in [
        (
            RecordingStatusView::Skipped(SkipReason::NoHistory),
            "Recording: Not recorded (disabled for this run)",
        ),
        (
            RecordingStatusView::NotRecorded(NotRecordedReason::InvalidExecution),
            "Recording: Not recorded (invalid execution)",
        ),
        (
            RecordingStatusView::Failed(super::format::format_store_error_safe(
                &crate::benchmark::history::HistoryStoreError::Io {
                    path: PathBuf::from("/private/secret/home/run.json"),
                    source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
                },
            )),
            "Recording: Failed: history storage I/O error",
        ),
    ] {
        picker.benchmark.last_result.as_mut().unwrap().recording = variant;
        let rendered = screen(&mut picker, 80, 24);
        assert!(rendered.contains(expected_fragment));
        assert!(!rendered.contains("/private/secret/home"));
    }
}

#[test]
fn ascii_benchmark_preserves_unicode_history_warning() {
    let filename = "historia-źródło-★.json";
    let mut picker = loaded_picker_with_history(HistoryPage {
        warnings: vec![HistoryWarning {
            file: filename.into(),
            reason: HistoryWarningReason::InvalidJson,
        }],
        ..HistoryPage::default()
    });
    picker.theme =
        super::super::theme::Theme::resolve(|key| (key == "AOC_ICONS").then(|| "ascii".into()));
    press(&mut picker, KeyCode::Char('b'));
    press(&mut picker, KeyCode::Char('h'));
    press(&mut picker, KeyCode::Char('w'));

    let output = screen(&mut picker, 80, 24);
    assert!(output.contains(filename), "{output}");
    assert!(output.replace(filename, "").is_ascii(), "{output}");
    assert!(
        output.contains("^/v Scroll . Esc / w Close warnings"),
        "{output}"
    );
}

#[test]
fn history_list_empty_state_filter_scroll_and_corrupt_warnings() {
    let mut picker = loaded_picker_with_history(HistoryPage {
        records: Vec::new(),
        warnings: vec![HistoryWarning {
            file: "20261202T000000000Z-deadbeef.json".to_owned(),
            reason: HistoryWarningReason::InvalidJson,
        }],
        ..HistoryPage::default()
    });
    press(&mut picker, KeyCode::Char('b'));
    press(&mut picker, KeyCode::Char('h'));

    let empty_screen = screen(&mut picker, 80, 24);
    assert!(empty_screen.contains("No benchmarks recorded for this puzzle yet."));
    assert!(empty_screen.contains("Start a benchmark"));
    assert!(empty_screen.contains("1 corrupt/unsupported record skipped (w to view)"));

    // View warnings with `w`, then close
    press(&mut picker, KeyCode::Char('w'));
    let warnings_screen = screen(&mut picker, 80, 24);
    assert!(warnings_screen.contains("20261202T000000000Z-deadbeef.json"));
    assert!(warnings_screen.contains("corrupt JSON"));
    press(&mut picker, KeyCode::Esc);
    assert!(picker.benchmark.warnings_modal.is_none());

    // Populate multiple runs to verify newest-first order, part filter, and scrolling
    let r1 = sample_record(
        "20261201T100000000Z-00000001",
        "2026-12-01T10:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 100, 1_000)],
    );
    let r2 = sample_record(
        "20261202T100000000Z-00000002",
        "2026-12-02T10:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 2, 200, 2_000)],
    );
    picker.benchmark.records = vec![r1.clone(), r2.clone()];

    let list_screen = screen(&mut picker, 80, 24);
    let pos_r2 = list_screen.find("12-02 10:00").unwrap();
    let pos_r1 = list_screen.find("12-01 10:00").unwrap();
    assert!(pos_r2 < pos_r1, "history must be ordered newest-first");

    // Filter by Part 1 -> only r1 matches
    press(&mut picker, KeyCode::Tab);
    let part1_screen = screen(&mut picker, 80, 24);
    assert!(part1_screen.contains("Filter: Part 1 · 1 run"));
    assert!(part1_screen.contains("P1 MEDIAN") && part1_screen.contains("1.000 us"));
    assert!(!part1_screen.contains("P1:") && !part1_screen.contains("2.000 us"));

    // Filter back to All parts and scroll
    press(&mut picker, KeyCode::Tab);
    press(&mut picker, KeyCode::Tab);
    assert_eq!(picker.benchmark.history.list_state.selected(), Some(0));
    press(&mut picker, KeyCode::Down);
    assert_eq!(picker.benchmark.history.list_state.selected(), Some(1));
}

#[test]
fn run_shows_already_loaded_record_medians_at_both_widths() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    picker.benchmark.records = trend_workspace(false, false).records;
    press(&mut picker, KeyCode::Char('b'));
    for (width, height) in [(50, 20), (120, 38)] {
        let frame = screen(&mut picker, width, height);
        for label in [
            "LATEST RECORDED RUN",
            "P1 PARSE MEDIAN",
            "30 ns",
            "P1 EXEC MEDIAN",
            "300 ns",
        ] {
            assert!(frame.contains(label), "{label}: {frame}");
        }
    }
}

#[test]
fn narrow_compare_shows_both_parts_without_scrolling() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    picker.benchmark.records = [("02", 8_000), ("01", 10_000)]
        .into_iter()
        .map(|(date, median)| {
            sample_record(
                &format!("202612{date}T100000000Z-000000{date}"),
                &format!("2026-12-{date}T10:00:00.000Z"),
                2025,
                12,
                "release",
                "linux",
                "x86_64",
                vec![
                    measured_part(2025, 12, 1, median, median * 10),
                    measured_part(2025, 12, 2, median, median * 3),
                ],
            )
        })
        .collect();
    press(&mut picker, KeyCode::Char('b'));
    press(&mut picker, KeyCode::Char('c'));

    let frame = screen(&mut picker, 50, 20);
    for label in ["Part 1", "Part 2", "80.000 us", "24.000 us"] {
        assert!(frame.contains(label), "{label}: {frame}");
    }
}

#[test]
fn unidentified_hardware_shows_caveat_and_no_verdict_at_80x24_and_40x12() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    let mut base = sample_record(
        "20261201T100000000Z-00000001",
        "2026-12-01T10:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 10_000, 100_000)],
    );
    let mut target = sample_record(
        "20261202T100000000Z-00000002",
        "2026-12-02T10:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 8_000, 80_000)],
    );
    for record in [&mut base, &mut target] {
        record.environment.hardware = Metadata::Available("8 logical cpus".to_owned());
    }
    picker.benchmark.records = vec![target, base];
    press(&mut picker, KeyCode::Char('b'));
    press(&mut picker, KeyCode::Char('c'));
    assert_eq!(picker.benchmark.tab, BenchmarkTab::Compare);

    let wide = screen(&mut picker, 80, 24);
    assert!(wide.contains("hardware not identified"));
    assert!(wide.contains("no verdict"));
    assert!(!wide.contains("▼ faster"));
    let narrow = screen(&mut picker, 40, 12);
    assert!(narrow.contains("hardware not identified"));
    assert!(!narrow.contains("▼ faster"));
    assert!(!narrow.contains("▲ slower"));
    let _ = screen(&mut picker, 50, 20);
    press(&mut picker, KeyCode::PageDown);
    let scrolled = screen(&mut picker, 50, 20);
    assert!(scrolled.contains("80.000 us"), "{scrolled}");
    assert!(scrolled.contains("no verdict"), "{scrolled}");
    assert!(!scrolled.contains("▼ faster"));
}

#[test]
fn compare_separates_parse_execute_and_requires_confirm_for_cross_env() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    let base_linux = sample_record(
        "20261201T100000000Z-00000001",
        "2026-12-01T10:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 10_000, 100_000)],
    );
    let cross_macos = sample_record(
        "20261201T120000000Z-00000002",
        "2026-12-01T12:00:00.000Z",
        2025,
        12,
        "release",
        "macos",
        "aarch64",
        vec![measured_part(2025, 12, 1, 12_000, 50_000)],
    );
    let mut target_linux = sample_record(
        "20261202T100000000Z-00000003",
        "2026-12-02T10:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 8_000, 80_000)],
    );
    target_linux.vcs = Metadata::Available(VcsMetadata {
        revision: "999999999999".to_owned(),
        dirty: true,
    });
    picker.benchmark.records = vec![
        target_linux.clone(),
        cross_macos.clone(),
        base_linux.clone(),
    ];

    press(&mut picker, KeyCode::Char('b'));
    press(&mut picker, KeyCode::Char('h'));

    // Pin `base_linux` (index 2) as baseline and compare with `target_linux` (index 0)
    press(&mut picker, KeyCode::Down);
    press(&mut picker, KeyCode::Down);
    press(&mut picker, KeyCode::Char(' '));
    assert_eq!(
        picker.benchmark.history.selected_baseline,
        Some(base_linux.run_id.clone())
    );
    press(&mut picker, KeyCode::Up);
    press(&mut picker, KeyCode::Up);
    press(&mut picker, KeyCode::Enter);
    assert_eq!(picker.benchmark.tab, BenchmarkTab::Compare);

    let cmp_screen = screen(&mut picker, 80, 24);
    assert!(cmp_screen.contains("Comparability: With caveats"));
    assert!(cmp_screen.contains("different VCS revision"));
    assert!(cmp_screen.contains("dirty working tree"));
    assert!(cmp_screen.contains("Parse:"));
    assert!(cmp_screen.contains("Execute:"));
    assert!(cmp_screen.contains("▼ faster"));

    // Select cross-env baseline (`cross_macos`) -> requires explicit `y` confirm, NO verdict!
    picker
        .benchmark
        .compare
        .set_pair(Some(cross_macos.run_id.clone()), Some(target_linux.run_id));
    let blocked_screen = screen(&mut picker, 80, 24);
    assert!(blocked_screen.contains("Comparability: Not valid"));
    assert!(blocked_screen.contains("different operating system"));
    assert!(blocked_screen.contains("[y] Confirm cross-environment"));
    assert!(!blocked_screen.contains("▼ faster"));
    assert!(!blocked_screen.contains("▲ slower"));

    press(&mut picker, KeyCode::Char('y'));
    let confirmed_screen = screen(&mut picker, 80, 24);
    assert!(confirmed_screen.contains("CROSS-ENVIRONMENT COMPARISON"));
    assert!(confirmed_screen.contains("Parse:"));
    assert!(confirmed_screen.contains("Execute:"));
    assert!(confirmed_screen.contains("— no verdict"));
    assert!(!confirmed_screen.contains("faster"));
    assert!(!confirmed_screen.contains("slower"));
}

fn render_workspace(ws: &mut BenchmarkWorkspace, w: u16, h: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal
        .draw(|frame| {
            super::view::draw(
                Theme::default(),
                frame,
                ws,
                false,
                false,
                frame.area(),
                &super::super::mouse::Mouse::default(),
            );
        })
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(usize::from(w))
        .map(|r| {
            r.iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn trend_handles_none_one_constant_and_zero_series() {
    let mut workspace = BenchmarkWorkspace::new(false);
    workspace.open = true;
    workspace.puzzle = Some((2025, 12));
    workspace.tab = BenchmarkTab::Trend;
    workspace.window.loaded = true;

    // 1. None
    assert!(
        render_workspace(&mut workspace, 80, 20).contains("No comparable successful measurements")
    );

    // 2. One
    workspace.records = vec![sample_record(
        "20261201T100000000Z-00000001",
        "2026-12-01T10:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 100, 420)],
    )];
    assert!(
        render_workspace(&mut workspace, 80, 20).contains("Only 1 comparable measurement recorded")
    );

    // 3. Constant
    workspace.records.push(sample_record(
        "20261201T110000000Z-00000002",
        "2026-12-01T11:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 100, 420)],
    ));
    assert!(render_workspace(&mut workspace, 80, 20).contains("Constant at 420 ns"));

    // 4. Zero
    workspace.records = vec![
        sample_record(
            "20261201T100000000Z-00000001",
            "2026-12-01T10:00:00.000Z",
            2025,
            12,
            "release",
            "linux",
            "x86_64",
            vec![measured_part(2025, 12, 1, 0, 0)],
        ),
        sample_record(
            "20261201T110000000Z-00000002",
            "2026-12-01T11:00:00.000Z",
            2025,
            12,
            "release",
            "linux",
            "x86_64",
            vec![measured_part(2025, 12, 1, 0, 0)],
        ),
    ];
    assert!(render_workspace(&mut workspace, 80, 20).contains("Constant at 0 ns"));
    assert!(render_workspace(&mut workspace, 40, 12).contains("0 ns"));
}

#[test]
fn trend_handles_huge_failed_missing_mixed_profile_and_switching() {
    let mut workspace = BenchmarkWorkspace::new(false);
    workspace.open = true;
    workspace.puzzle = Some((2025, 12));
    workspace.tab = BenchmarkTab::Trend;
    workspace.window.loaded = true;

    let mut failed = sample_record(
        "20261201T120000000Z-00000003",
        "2026-12-01T12:00:00.000Z",
        2025,
        12,
        "release",
        "linux",
        "x86_64",
        vec![PartRecord {
            year: 2025,
            day: 12,
            part: 1,
            parse: PhaseRecord::Missing,
            execute: PhaseRecord::Failed(FailureRecord {
                stage: FailureStage::Execute,
                kind: FailureKind::Panic,
                phase: Some(FailurePhase::Measured),
                iteration: Some(1),
                completed_iterations: 0,
            }),
        }],
    );
    failed.summary.status = RecordStatus::Failed;
    let dev_profile = sample_record(
        "20261201T130000000Z-00000004",
        "2026-12-01T13:00:00.000Z",
        2025,
        12,
        "dev",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 50, 999)],
    );
    workspace.records = vec![
        sample_record(
            "20261201T100000000Z-00000001",
            "2026-12-01T10:00:00.000Z",
            2025,
            12,
            "release",
            "linux",
            "x86_64",
            vec![measured_part(2025, 12, 1, 10, 0)],
        ),
        sample_record(
            "20261201T110000000Z-00000002",
            "2026-12-01T11:00:00.000Z",
            2025,
            12,
            "release",
            "linux",
            "x86_64",
            vec![measured_part(2025, 12, 1, 20, MAX_SAMPLE_NS)],
        ),
        sample_record(
            "20261201T140000000Z-00000005",
            "2026-12-01T14:00:00.000Z",
            2025,
            12,
            "release",
            "linux",
            "x86_64",
            vec![measured_part(2025, 12, 1, 30, u64::MAX)],
        ),
        failed,
        dev_profile,
    ];
    let huge_screen = render_workspace(&mut workspace, 80, 20);
    assert!(huge_screen.contains("3 pts"));
    assert!(huge_screen.contains("1 failed/missing excluded"));
    assert!(huge_screen.contains("1 excluded: differs in build profile"));

    // Tab switches Part 1 Execute -> Part 1 Parse -> Part 2 Execute
    workspace.trend.selector.cycle_next();
    assert_eq!(workspace.trend.selector.part, 1);
    assert_eq!(workspace.trend.selector.phase, PhaseKind::Parse);
    workspace.trend.selector.cycle_next();
    assert_eq!(workspace.trend.selector.part, 2);
    assert_eq!(workspace.trend.selector.phase, PhaseKind::Execute);
}

fn trend_workspace(unknown_input: bool, logical_cpus_only: bool) -> BenchmarkWorkspace {
    let mut workspace = BenchmarkWorkspace::new(false);
    workspace.open = true;
    workspace.puzzle = Some((2025, 12));
    workspace.tab = BenchmarkTab::Trend;
    workspace.window.loaded = true;
    workspace.records = (1..=3_u64)
        .map(|n| {
            let mut record = sample_record(
                &format!("2026120{n}T100000000Z-0000000{n}"),
                &format!("2026-12-0{n}T10:00:00.000Z"),
                2025,
                12,
                "release",
                "linux",
                "x86_64",
                vec![measured_part(2025, 12, 1, 10 * n, 100 * n)],
            );
            if unknown_input {
                record.input_identity = Metadata::Unavailable(
                    crate::benchmark::history::MetadataUnavailableReason::NotCollected,
                );
            }
            if logical_cpus_only {
                record.environment.hardware = Metadata::Available("8 logical cpus".to_owned());
            }
            record
        })
        .collect();
    workspace
}

#[test]
fn trend_caveat_is_shown_when_comparability_is_unverified_and_stays_visible_when_small() {
    let mut workspace = trend_workspace(true, true);
    let wide = render_workspace(&mut workspace, 80, 24);
    assert!(wide.contains("Unverified: input, hardware"), "{wide}");
    assert!(wide.contains("descriptive timing history"), "{wide}");
    let small = render_workspace(&mut workspace, 40, 12);
    assert!(small.contains("Unverified: input, hardware"), "{small}");

    // The caveat and the exclusion note share the summary area.
    workspace.records.push(sample_record(
        "20261130T100000000Z-00000004",
        "2026-11-30T10:00:00.000Z",
        2025,
        12,
        "dev",
        "linux",
        "x86_64",
        vec![measured_part(2025, 12, 1, 1, 1)],
    ));
    let both = render_workspace(&mut workspace, 40, 12);
    assert!(both.contains("Unverified: "), "{both}");
    assert!(both.contains("1 excluded"), "{both}");

    for screen in [wide, small, both] {
        let lower = screen.to_lowercase();
        for causal in [
            "improved",
            "regress",
            "your change",
            "caused",
            "faster",
            "slower",
        ] {
            assert!(!lower.contains(causal), "{causal}: {screen}");
        }
    }
}

#[test]
fn trend_plots_stay_ascii_and_colorless_in_ascii_mono_mode() {
    let theme = Theme::resolve(|key| match key {
        "AOC_ICONS" => Some("ascii".into()),
        "AOC_THEME" => Some("mono".into()),
        _ => None,
    });
    // Both the inline and stacked bars use the same normalized medians.
    for (width, height) in [(80, 24), (40, 12)] {
        let mut workspace = trend_workspace(true, true);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                super::view::draw(
                    theme,
                    frame,
                    &mut workspace,
                    false,
                    false,
                    frame.area(),
                    &super::super::mouse::Mouse::default(),
                );
            })
            .unwrap();
        for cell in &terminal.backend().buffer().content {
            assert!(cell.symbol().is_ascii(), "{width}x{height}: {cell:?}");
            assert_eq!(cell.fg, Color::Reset, "{width}x{height}: {cell:?}");
        }
        if width == 80 {
            let lengths: Vec<_> = terminal
                .backend()
                .buffer()
                .content
                .chunks(usize::from(width))
                .map(|row| row.iter().filter(|cell| cell.symbol() == "#").count())
                .filter(|&count| count > 1)
                .map(|count| count - 1) // Run number prefix.
                .collect();
            assert_eq!(lengths.len(), 3);
            assert_eq!(lengths[0], lengths[2] * 3);
            assert_eq!(lengths[1], lengths[2] * 2);
        }
    }
}

#[test]
fn trend_caveat_is_absent_for_verified_comparable_points() {
    let mut workspace = trend_workspace(false, false);
    for (w, h) in [(80, 24), (40, 12)] {
        let out = render_workspace(&mut workspace, w, h);
        assert!(out.contains("3 pts"), "{out}");
        assert!(!out.contains("Unverified"), "{out}");
    }
}

#[test]
fn small_terminals_and_help_screen_render_cleanly_without_panics() {
    let mut picker = Picker::new(true);

    // Help screen in demo & real modes lists benchmark shortcuts
    press(&mut picker, KeyCode::Char('?'));
    let demo_help = screen(&mut picker, 80, 24);
    assert!(demo_help.contains("Benchmark workspace"));
    assert!(demo_help.contains("History"));
    assert!(demo_help.contains("Compare"));
    assert!(demo_help.contains("Trend"));
    press(&mut picker, KeyCode::Esc);

    let mut real_picker = loaded_picker_with_history(HistoryPage::default());
    press(&mut real_picker, KeyCode::Char('?'));
    let real_help = screen(&mut real_picker, 80, 24);
    assert!(real_help.contains("Open benchmark workspace"));
    assert!(real_help.contains("Cancel running benchmark"));

    // Open demo benchmark and synthesize a result
    press(&mut picker, KeyCode::Char('b'));
    press(&mut picker, KeyCode::Enter);

    for (w, h) in [(40, 12), (60, 16), (80, 24)] {
        for tab_key in [
            KeyCode::Char('b'),
            KeyCode::Char('h'),
            KeyCode::Char('c'),
            KeyCode::Char('t'),
        ] {
            press(&mut picker, tab_key);
            let out = screen(&mut picker, w, h);
            assert!(out.contains("Quit"), "missing Quit hint at {w}x{h}");
            assert!(out.contains("Help"), "missing Help hint at {w}x{h}");
        }
    }
    assert!(should_quit(KeyEvent::new(
        KeyCode::Char('q'),
        KeyModifiers::NONE
    )));
}

#[test]
fn demo_mode_is_deterministic_offline_and_never_creates_benchmark_storage() {
    let temp = tempdir().unwrap();
    let mut picker_a = Picker::new(true);
    let mut picker_b = Picker::new(true);

    // Run full demo flow in memory (including empty history puzzle 2026/1)
    for picker in [&mut picker_a, &mut picker_b] {
        for _ in 0..4 {
            press(picker, KeyCode::Down);
        }
        assert_eq!(picker.puzzle(), Some((2026, 12)));
        assert!(press(picker, KeyCode::Char('b')).is_none());
        assert!(press(picker, KeyCode::Enter).is_none());
        assert!(press(picker, KeyCode::Char('h')).is_none());
        assert!(press(picker, KeyCode::Char('c')).is_none());
        assert!(press(picker, KeyCode::Char('t')).is_none());
    }
    assert_eq!(
        picker_a.benchmark.last_result,
        picker_b.benchmark.last_result
    );
    let result = picker_a.benchmark.last_result.as_ref().unwrap();
    assert_eq!(result.recording, RecordingStatusView::DemoNotPersisted);

    // Navigate to empty demo puzzle 2026/1 and verify empty state + synthetic run
    press(&mut picker_a, KeyCode::Esc);
    press(&mut picker_a, KeyCode::Esc);
    for _ in 0..11 {
        press(&mut picker_a, KeyCode::Up);
    }
    assert_eq!(picker_a.puzzle(), Some((2026, 1)));
    assert!(press(&mut picker_a, KeyCode::Char('b')).is_none());
    assert!(press(&mut picker_a, KeyCode::Char('h')).is_none());
    assert!(screen(&mut picker_a, 80, 24).contains("No benchmarks recorded for this puzzle yet."));
    assert!(press(&mut picker_a, KeyCode::Enter).is_none());
    assert!(screen(&mut picker_a, 80, 24).contains("no earlier run for this part"));
    press(&mut picker_a, KeyCode::Char('d'));
    assert!(screen(&mut picker_a, 120, 38).contains("no earlier run recorded this part"));

    // Demo mode must never create `.aoc-toolkit/benchmarks` or touch store
    assert!(!temp.path().join(".aoc-toolkit").exists());

    // Also verify demo compare_scoped usage against cross-env record
    let cross = picker_a
        .benchmark
        .records
        .iter()
        .find(|r| r.environment.os == "macos")
        .unwrap();
    let newest = picker_a
        .benchmark
        .records
        .iter()
        .find(|r| r.run_id.as_str() == "20261202T103000000Z-d12a0006")
        .unwrap();
    let cmp = compare_scoped(
        cross,
        newest,
        Some(2026),
        Some(12),
        None,
        ComparePolicy {
            allow_incomparable: true,
        },
    );
    assert!(cmp.cross_environment_caveat);
}

#[test]
fn demo_isolation_subprocess_never_creates_benchmark_storage_in_cwd() {
    const FIXTURE: &str = "AOC_TOOLKIT_TEST_DEMO_ISOLATION";
    let dir = tempdir().unwrap();
    let cache = dir.path().join("cache");
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "cli::commands::tui::benchmark::tests::demo_isolation_fixture",
        ])
        .current_dir(dir.path())
        .env(FIXTURE, "1")
        .env("AOC_TOOLKIT_CACHE_DIR", &cache)
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(!dir.path().join(".aoc-toolkit").exists());
    assert!(!cache.exists());
}

#[test]
#[ignore = "runs in an isolated empty cwd"]
fn demo_isolation_fixture() {
    if std::env::var_os("AOC_TOOLKIT_TEST_DEMO_ISOLATION").is_none() {
        return;
    }
    let mut picker = Picker::new(true);
    assert!(press(&mut picker, KeyCode::Char('b')).is_none());
    assert!(press(&mut picker, KeyCode::Enter).is_none());
    assert!(press(&mut picker, KeyCode::Char('d')).is_none());
    assert!(press(&mut picker, KeyCode::Char('h')).is_none());
    assert!(press(&mut picker, KeyCode::Char('c')).is_none());
    assert!(press(&mut picker, KeyCode::Char('t')).is_none());
    let _ = screen(&mut picker, 80, 24);
    assert!(!std::path::Path::new(".aoc-toolkit").exists());
}

#[test]
#[ignore = "dumps rendered TUI screens for visual inspection when run explicitly"]
fn dump_benchmark_screens_for_review() {
    let default_path = "/private/tmp/claude-501/-Users-obryk-dev-private-aoc-toolkit/4060c54f-1668-4029-a2e0-b36a6058ba3b/scratchpad/tui-screens.txt";
    let out_path =
        std::env::var("AOC_TUI_DUMP_SCREENS").unwrap_or_else(|_| default_path.to_owned());

    let mut picker = Picker::new(true);
    press(&mut picker, KeyCode::Char('b'));
    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Char('d'));

    let mut dump = String::new();
    let mut push_screen = |label: &str, p: &mut Picker, w: u16, h: u16| {
        let _ = writeln!(dump, "=== {label} ({w}x{h}) ===");
        dump.push_str(&screen(p, w, h));
        dump.push_str("\n\n");
    };

    let mut overview = Picker::new(true);
    for _ in 0..4 {
        press(&mut overview, KeyCode::Down);
    }
    assert_eq!(overview.puzzle(), Some((2026, 12)));
    press(&mut overview, KeyCode::Char('b'));
    press(&mut overview, KeyCode::BackTab);
    let baseline = overview
        .benchmark
        .records
        .iter_mut()
        .find(|record| record.run_id.as_str().ends_with("d12a0006"))
        .unwrap();
    baseline.environment.hardware = Metadata::Available("8 logical CPUs".into());
    press(&mut overview, KeyCode::Enter);
    push_screen("Results overview", &mut overview, 100, 30);
    press(&mut picker, KeyCode::Char('d'));
    push_screen("Results (details ON)", &mut picker, 80, 24);
    push_screen("Results (details ON)", &mut picker, 40, 12);

    press(&mut picker, KeyCode::Char('h'));
    push_screen("History", &mut picker, 80, 24);
    push_screen("History", &mut picker, 40, 12);

    press(&mut picker, KeyCode::Char('c'));
    push_screen("Compare", &mut picker, 80, 24);
    push_screen("Compare", &mut picker, 40, 12);

    // Cross-env confirmed compare
    for _ in 0..3 {
        press(&mut picker, KeyCode::Right);
    }
    press(&mut picker, KeyCode::Char('y'));
    push_screen("Compare (Cross-Env Confirmed)", &mut picker, 80, 24);
    push_screen("Compare (Cross-Env Confirmed)", &mut picker, 40, 12);

    press(&mut picker, KeyCode::Char('t'));
    push_screen("Trend", &mut picker, 80, 24);
    push_screen("Trend", &mut picker, 40, 12);

    if let Some(parent) = std::path::Path::new(&out_path).parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&out_path, dump).unwrap();
}

#[test]
fn history_loads_lazily_pages_on_demand_and_recording_does_not_reload() {
    let mut picker = Picker::new(false);
    picker.year = 2025;
    picker.apply(Ok(Update::Loaded(ProjectData {
        registered: BTreeSet::from([(2025, 12)]),
        local: LocalProgress::default(),
        account: Account::Known {
            inputs: BTreeMap::from([((2025, 12), true)]),
            stars: BTreeMap::from([(2025, StarSnapshot::new(2025, 1, vec![1; 12]).unwrap())]),
        },
        warning: None,
    })));
    press(&mut picker, KeyCode::Enter);

    // Startup and opening the workspace read no history.
    assert!(!picker.benchmark.window.requested);
    assert!(press(&mut picker, KeyCode::Char('b')).is_none());

    // First history-backed tab open requests exactly one page; reopening does not repeat it.
    assert!(matches!(
        press(&mut picker, KeyCode::Char('h')),
        Some(Request::LoadBenchmarkHistory(None))
    ));
    assert!(press(&mut picker, KeyCode::Char('c')).is_none());
    assert!(press(&mut picker, KeyCode::Char('t')).is_none());

    let record = |id: &str, ts: &str| {
        sample_record(
            id,
            ts,
            2025,
            12,
            "release",
            "linux",
            "x86_64",
            vec![measured_part(2025, 12, 1, 1_000, 10_000)],
        )
    };
    let stored = |r: BenchmarkRecord| StoredRecord {
        relative_path: std::path::PathBuf::from(format!("{}.json", r.run_id)),
        record: r,
    };
    let cursor = HistoryCursor::before_run(&RunId::parse("20261202T020000000Z-aaaa0002").unwrap());
    picker.apply(Ok(Update::BenchmarkHistoryLoaded {
        page: HistoryPage {
            records: vec![stored(record(
                "20261202T020000000Z-aaaa0002",
                "2026-12-02T02:00:00.000Z",
            ))],
            next: Some(cursor),
            ..HistoryPage::default()
        },
        warning: None,
        append: false,
    }));
    assert_eq!(picker.benchmark.records.len(), 1);

    // `m` requests the next page with the stored cursor and appends it.
    press(&mut picker, KeyCode::Char('h'));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('m')),
        Some(Request::LoadBenchmarkHistory(Some(_)))
    ));
    picker.apply(Ok(Update::BenchmarkHistoryLoaded {
        page: HistoryPage {
            records: vec![stored(record(
                "20261202T010000000Z-aaaa0001",
                "2026-12-02T01:00:00.000Z",
            ))],
            ..HistoryPage::default()
        },
        warning: None,
        append: true,
    }));
    assert_eq!(picker.benchmark.records.len(), 2);
    assert!(picker.benchmark.window.next.is_none());
    assert!(press(&mut picker, KeyCode::Char('m')).is_none());

    // A recording extends the window in memory without a reload request.
    picker.benchmark.apply_completed(
        BenchmarkResultView::from_execution_for_test(
            (2025, 12),
            &BenchmarkExecution {
                options: BenchmarkOptions::new(1, 0).unwrap(),
                status: exit_status(0),
                diagnostics: String::new(),
                days: Vec::new(),
            },
            RecordingStatusView::DemoNotPersisted,
            None,
        ),
        Some(record(
            "20261202T030000000Z-aaaa0003",
            "2026-12-02T03:00:00.000Z",
        )),
    );
    assert_eq!(picker.benchmark.records.len(), 3);
}

fn open_record_row(picker: &mut Picker) {
    press(picker, KeyCode::Char('b'));
    for _ in 0..3 {
        press(picker, KeyCode::Down);
    }
    assert_eq!(picker.benchmark.run_focus, super::config::RunFocus::Record);
}

#[test]
fn record_row_defaults_to_yes_and_is_reachable_with_wrapping_navigation() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    assert_eq!(picker.benchmark.config.record, RecordMode::Record);
    press(&mut picker, KeyCode::Char('b'));
    assert!(screen(&mut picker, 80, 24).contains("Record:     [Yes] (Space/←/→ toggle)"));

    open_record_row(&mut picker);
    // Down at the last row without a result stays put; Up walks back to Part.
    press(&mut picker, KeyCode::Down);
    assert_eq!(picker.benchmark.run_focus, super::config::RunFocus::Record);
    for _ in 0..3 {
        press(&mut picker, KeyCode::Up);
    }
    assert_eq!(picker.benchmark.run_focus, super::config::RunFocus::Part);

    // With a result, Down continues from Record into the result pane and Up returns.
    picker.benchmark.last_result = Some(BenchmarkResultView::from_execution_for_test(
        (2025, 12),
        &BenchmarkExecution {
            options: BenchmarkOptions::new(100, 10).unwrap(),
            status: exit_status(0),
            diagnostics: String::new(),
            days: Vec::new(),
        },
        RecordingStatusView::DemoNotPersisted,
        None,
    ));
    open_record_row(&mut picker);
    press(&mut picker, KeyCode::Down);
    assert_eq!(picker.benchmark.run_focus, super::config::RunFocus::Result);
    press(&mut picker, KeyCode::Up);
    assert_eq!(picker.benchmark.run_focus, super::config::RunFocus::Record);
}

#[test]
fn record_toggle_feeds_request_and_rerun_and_leaves_text_editing_alone() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    open_record_row(&mut picker);
    press(&mut picker, KeyCode::Char(' '));
    assert_eq!(picker.benchmark.config.record, RecordMode::Skip);
    assert!(screen(&mut picker, 80, 24).contains("Record:     [No]"));
    press(&mut picker, KeyCode::Right);
    assert_eq!(picker.benchmark.config.record, RecordMode::Record);
    press(&mut picker, KeyCode::Left);
    assert_eq!(picker.benchmark.config.record, RecordMode::Skip);
    // Tab still cycles the part, not the record setting.
    press(&mut picker, KeyCode::Tab);
    assert_eq!(picker.benchmark.config.record, RecordMode::Skip);
    assert_eq!(picker.benchmark.config.part.as_option_u8(), Some(1));

    let req = press(&mut picker, KeyCode::Enter).unwrap();
    let Request::Benchmark(task_req) = &req else {
        panic!("expected Request::Benchmark");
    };
    assert_eq!(task_req.record, RecordMode::Skip);
    picker.started(&req);
    picker.apply(Ok(Update::BenchmarkCancelled));

    // Rerun keeps the previous run's setting even if the form changed since.
    press(&mut picker, KeyCode::Char(' '));
    assert_eq!(picker.benchmark.config.record, RecordMode::Record);
    let Some(Request::Benchmark(rerun)) = press(&mut picker, KeyCode::Char('r')) else {
        panic!("expected rerun");
    };
    assert_eq!(rerun.record, RecordMode::Skip);
    assert_eq!(picker.benchmark.config.record, RecordMode::Skip);

    // Text editing is unaffected: Space on Iterations does nothing to the setting.
    press(&mut picker, KeyCode::Up);
    press(&mut picker, KeyCode::Char(' '));
    assert_eq!(picker.benchmark.config.record, RecordMode::Skip);
}

#[test]
fn skipped_run_result_shows_disabled_status_and_loads_no_history() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    open_record_row(&mut picker);
    picker.benchmark.last_result = Some(BenchmarkResultView::from_execution_for_test(
        (2025, 12),
        &BenchmarkExecution {
            options: BenchmarkOptions::new(100, 10).unwrap(),
            status: exit_status(0),
            diagnostics: String::new(),
            days: Vec::new(),
        },
        RecordingStatusView::Skipped(SkipReason::NoHistory),
        None,
    ));
    press(&mut picker, KeyCode::Char('d'));
    let out = screen(&mut picker, 80, 24);
    assert!(out.contains("Recording: Not recorded (disabled for this run)"));
    // A skipped run carries no saved record, so the history window is untouched.
    picker
        .benchmark
        .apply_completed(picker.benchmark.last_result.clone().unwrap(), None);
    assert_eq!(picker.benchmark.records, Vec::new());
}

#[test]
fn demo_record_row_is_fixed_and_not_toggleable() {
    let mut picker = Picker::new(true);
    press(&mut picker, KeyCode::Char('b'));
    for _ in 0..3 {
        press(&mut picker, KeyCode::Down);
    }
    press(&mut picker, KeyCode::Char(' '));
    press(&mut picker, KeyCode::Right);
    assert_eq!(picker.benchmark.config.record, RecordMode::Record);
    assert!(screen(&mut picker, 80, 24).contains("Record:     [No] (demo: not recorded)"));
    press(&mut picker, KeyCode::Enter);
    assert_eq!(
        picker.benchmark.last_result.as_ref().unwrap().recording,
        RecordingStatusView::DemoNotPersisted
    );
    press(&mut picker, KeyCode::Char('d'));
    assert!(screen(&mut picker, 80, 24).contains("Recording: Not recorded (demo mode)"));
}

#[test]
fn record_row_fits_at_80x24_and_40x12() {
    let mut picker = loaded_picker_with_history(HistoryPage::default());
    press(&mut picker, KeyCode::Char('b'));
    let wide = screen(&mut picker, 80, 24);
    let narrow = screen(&mut picker, 40, 12);
    assert!(wide.contains("Record:     [Yes]"));
    assert!(narrow.contains("Record:     [Yes]"));
    for line in narrow.lines() {
        assert_eq!(line.chars().count(), 40);
    }
}

#[test]
fn trend_plot_heights_are_proportional_to_actual_medians() {
    use crate::benchmark::history::TrendPoint;

    let run_id = RunId::parse("20261201T100000000Z-00000001").unwrap();
    let points = [0, 25, 100].map(|median_ns| TrendPoint {
        run_id: run_id.clone(),
        ts: "2026-12-01T10:00:00.000Z".into(),
        median_ns,
    });
    let (_, _, heights) = super::trend::normalize_series(&points, 1_000);
    assert_eq!(heights, [0, 250, 1_000]);
}

#[test]
fn result_overview_shows_medians_and_no_verdict_at_each_review_size() {
    let mut picker = Picker::new(true);
    picker.benchmark.open_for((2026, 12), Some(2));
    let previous = picker
        .benchmark
        .records
        .iter_mut()
        .find(|record| record.run_id.as_str().ends_with("d12a0006"))
        .unwrap();
    previous.environment.hardware = Metadata::Available("8 CPUs".into());
    press(&mut picker, KeyCode::Enter);

    for (width, height) in [(50, 20), (100, 30), (120, 38), (200, 50)] {
        let overview = screen(&mut picker, width, height);
        for text in [
            "Median times",
            "Part 2",
            "100 samples",
            "Parse ",
            "Execution ",
            "vs baseline",
            "No verdict",
            "different hardware metadata",
            "d Details",
        ] {
            assert!(
                overview.contains(text),
                "{width}x{height} missing {text}: {overview}"
            );
        }
        for hidden in ["min=", "RECENT RECORDS", "EXECUTION TREND HISTORY"] {
            assert!(
                !overview.contains(hidden),
                "{width}x{height} shows {hidden}: {overview}"
            );
        }
    }
}

#[test]
fn result_details_and_tabs_are_reachable_with_keyboard_and_mouse() {
    use super::super::mouse::{self, Hit};

    let mut picker = Picker::new(true);
    picker.benchmark.open_for((2026, 12), Some(2));
    press(&mut picker, KeyCode::Enter);

    for (width, height) in [(50, 20), (100, 30)] {
        let overview = screen(&mut picker, width, height);
        assert!(overview.contains("d Details"), "{overview}");
        let click_key = |picker: &mut Picker, key, elapsed| {
            let area = picker
                .mouse
                .hits
                .borrow()
                .iter()
                .find(|(_, hit)| *hit == Hit::Key(key))
                .expect("visible clickable target")
                .0;
            let event = MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: area.x,
                row: area.y,
                modifiers: KeyModifiers::NONE,
            };
            let _ = mouse::dispatch(picker, None, event, elapsed, |_| false);
        };
        let now = std::time::Instant::now();
        click_key(&mut picker, KeyCode::Char('d'), now);
        let details = screen(&mut picker, width, height);
        for text in ["d Overview", "n=100 min=", "mean=", "max=", "Recording:"] {
            assert!(
                details.contains(text),
                "{width}x{height} missing {text}: {details}"
            );
        }
        press(&mut picker, KeyCode::Char('d'));
        assert!(screen(&mut picker, width, height).contains("d Details"));
        for (index, (key, tab)) in [
            ('h', BenchmarkTab::History),
            ('c', BenchmarkTab::Compare),
            ('t', BenchmarkTab::Trend),
        ]
        .into_iter()
        .enumerate()
        {
            click_key(
                &mut picker,
                KeyCode::Char(key),
                now + std::time::Duration::from_secs(index as u64 + 1),
            );
            assert_eq!(picker.benchmark.tab, tab);
            let selection = |picker: &Picker| {
                let workspace = &picker.benchmark;
                (
                    workspace.history.part_filter,
                    workspace.compare.part_filter,
                    workspace.trend.selector,
                )
            };
            let before = selection(&picker);
            press(&mut picker, KeyCode::Tab);
            assert_ne!(before, selection(&picker));
            press(&mut picker, KeyCode::BackTab);
            assert_eq!(before, selection(&picker));
            let _ = screen(&mut picker, width, height);
            press(&mut picker, KeyCode::Esc);
            assert_eq!(picker.benchmark.tab, BenchmarkTab::Run);
            let _ = screen(&mut picker, width, height);
        }
        press(&mut picker, KeyCode::Char('d'));
        assert!(screen(&mut picker, width, height).contains("n=100 min="));
        press(&mut picker, KeyCode::Char('d'));
    }
}

#[test]
fn result_overview_keeps_both_parts_visible_and_tab_cycles_parts() {
    let mut picker = Picker::new(true);
    picker.benchmark.open_for((2026, 12), Some(2));
    press(&mut picker, KeyCode::Enter);
    let single = screen(&mut picker, 120, 38);
    assert!(single.contains("Part 2 · 100 samples"), "{single}");
    assert!(!single.contains("Part 1 · 100 samples"), "{single}");
    assert!(single.contains("Execution vs baseline"), "{single}");
    assert!(single.contains("faster"), "{single}");
    assert!(!single.contains("RUN OPTIONS"), "{single}");

    press(&mut picker, KeyCode::Tab);
    press(&mut picker, KeyCode::Enter);
    for (width, height) in [(50, 20), (100, 30), (120, 38), (200, 50)] {
        let both = screen(&mut picker, width, height);
        assert!(both.contains("Part 1 · 100 samples"), "{both}");
        assert!(both.contains("Part 2 · 100 samples"), "{both}");
        let timings = both
            .lines()
            .filter(|line| line.contains("Parse ") && line.contains("Execution "));
        assert_eq!(timings.count(), 2, "{both}");
    }
    let _ = picker.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT), false);
    assert_eq!(picker.benchmark.config.part.as_option_u8(), Some(2));
    press(&mut picker, KeyCode::Right);
    assert_eq!(picker.benchmark.config.part.as_option_u8(), None);
    press(&mut picker, KeyCode::Esc);
    assert!(!picker.benchmark.open);
}

#[test]
fn result_details_keep_history_warnings_and_full_comparison_reachable_at_50x20() {
    let mut picker = Picker::new(true);
    picker.benchmark.open_for((2026, 12), Some(2));
    let record = picker
        .benchmark
        .records
        .iter_mut()
        .find(|record| record.run_id.as_str().ends_with("d12a0006"))
        .unwrap();
    record.environment.hardware = Metadata::Available("8 logical CPUs".into());
    picker.benchmark.warnings.push(HistoryWarning {
        file: "synthetic.json".into(),
        reason: HistoryWarningReason::TooLarge,
    });
    press(&mut picker, KeyCode::Enter);
    let compact = screen(&mut picker, 50, 20);
    assert!(
        compact.contains("Caveat: different hardware metadata"),
        "{compact}"
    );
    assert!(compact.contains("No verdict"), "{compact}");
    assert!(compact.contains("corrupt/unsupported record"), "{compact}");
    assert!(!compact.contains("RECENT RECORDS"), "{compact}");
    assert!(
        !compact.contains("▲ slower") && !compact.contains("▼ faster"),
        "{compact}"
    );

    press(&mut picker, KeyCode::Char('d'));
    let expanded = screen(&mut picker, 50, 20);
    assert!(expanded.contains("Summary: 1/1 completed"), "{expanded}");
    press(&mut picker, KeyCode::PageDown);
    let scrolled = screen(&mut picker, 50, 20);
    assert!(
        scrolled.contains("! different hardware metadata"),
        "{scrolled}"
    );
    assert!(scrolled.contains("No performance verdict"), "{scrolled}");
    press(&mut picker, KeyCode::Char('w'));
    let warnings = screen(&mut picker, 50, 20);
    assert!(warnings.contains("synthetic.json"), "{warnings}");
}

#[test]
fn result_details_wrap_the_full_no_baseline_reason_in_both_layouts() {
    use crate::benchmark::history::{NoBaselineReason, PartBaselineOutcome};
    let mut picker = Picker::new(true);
    picker.benchmark.open_for((2026, 12), Some(2));
    press(&mut picker, KeyCode::Enter);
    let result = picker.benchmark.last_result.as_mut().unwrap();
    result.comparison.as_mut().unwrap()[0].outcome =
        PartBaselineOutcome::NoBaseline(NoBaselineReason::NoComparableEarlierResult);
    for (width, height) in [(50, 20), (120, 38)] {
        let overview = screen(&mut picker, width, height);
        assert!(
            overview.contains("No verdict") && overview.contains("no comparable earlier run"),
            "{overview}"
        );
        press(&mut picker, KeyCode::Char('d'));
        // Wrap and scrolling retain every axis of the detailed reason.
        let mut detail = screen(&mut picker, width, height);
        if width == 50 {
            press(&mut picker, KeyCode::PageDown);
            detail.push_str(&screen(&mut picker, width, height));
        }
        assert!(detail.contains("no baseline:"), "{detail}");
        let clean = detail.replace('│', " ");
        let words = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(words.contains("input identity differ)"), "{detail}");
        press(&mut picker, KeyCode::Char('d'));
    }
}

#[test]
fn benchmark_result_keeps_unicode_metadata_in_ascii_mono() {
    let theme = Theme::resolve(|key| match key {
        "AOC_ICONS" => Some("ascii".into()),
        "AOC_THEME" => Some("mono".into()),
        _ => None,
    });
    let mut picker = Picker::new(true);
    picker.theme = theme;
    picker.benchmark.open_for((2026, 12), Some(2));
    press(&mut picker, KeyCode::Enter);
    let profile = "最適化-test".repeat(7);
    picker
        .benchmark
        .last_result
        .as_mut()
        .unwrap()
        .profile
        .clone_from(&profile);
    let overview = screen(&mut picker, 50, 20);
    assert!(overview.is_ascii(), "{overview}");
    assert!(overview.contains("Part 2 . 100 samples"), "{overview}");
    press(&mut picker, KeyCode::Char('d'));

    let mut terminal = Terminal::new(TestBackend::new(50, 20)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, &mut picker, None))
        .unwrap();
    let buffer = terminal.backend().buffer();
    for cell in &buffer.content {
        assert_eq!(cell.fg, Color::Reset, "{cell:?}");
        assert_eq!(cell.bg, Color::Reset, "{cell:?}");
    }
    let text = buffer
        .content
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect::<String>();
    assert_eq!(text.matches('最').count(), 7, "{text}");
    assert_eq!(text.matches('化').count(), 7, "{text}");
    assert!(text.contains("profile"));
}

#[test]
fn completed_run_loads_history_only_when_no_window_is_loaded() {
    let finished = |id: &str, day_hour: &str| Update::Benchmarked {
        puzzle: (2025, 12),
        profile: "release".into(),
        recorded: RecordedBenchmark {
            execution: BenchmarkExecution {
                options: BenchmarkOptions::new(1, 0).unwrap(),
                status: exit_status(0),
                diagnostics: String::new(),
                days: Vec::new(),
            },
            recording: RecordingOutcome::Skipped(SkipReason::NoHistory),
            comparison: None,
        },
        saved: None,
        history: (
            HistoryPage {
                records: vec![StoredRecord {
                    relative_path: PathBuf::from("run.json"),
                    record: sample_record(
                        id,
                        day_hour,
                        2025,
                        12,
                        "release",
                        "linux",
                        "x86_64",
                        vec![measured_part(2025, 12, 1, 1_000, 10_000)],
                    ),
                }],
                ..HistoryPage::default()
            },
            None,
        ),
    };
    let mut picker = Picker::new(false);

    picker.apply(Ok(finished(
        "20261202T010000000Z-aaaa0001",
        "2026-12-02T01:00:00.000Z",
    )));
    assert!(picker.benchmark.window.loaded);
    assert_eq!(picker.benchmark.records.len(), 1);

    // A loaded window (possibly paged further) is never replaced.
    picker.apply(Ok(finished(
        "20261202T020000000Z-aaaa0002",
        "2026-12-02T02:00:00.000Z",
    )));
    assert_eq!(picker.benchmark.records.len(), 1);
    assert_eq!(
        picker.benchmark.records[0].run_id.to_string(),
        "20261202T010000000Z-aaaa0001"
    );
}
