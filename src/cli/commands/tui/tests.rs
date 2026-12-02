use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitStatus;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

use super::{
    handle_copy,
    picker::Picker,
    should_quit, view,
    work::{Account, ProjectData, Request, Update},
};
use crate::application::{
    progress::{DayAvailability, LocalProgress, StarSnapshot},
    run::{DayProgress, PartProgress, PartStatus, ProgressReport, RunExecution},
};

fn press(picker: &mut Picker, code: KeyCode) -> Option<Request> {
    picker.handle_key(KeyEvent::new(code, KeyModifiers::NONE), false)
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

fn loaded_picker() -> Picker {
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
        benchmark_history: crate::benchmark::history::HistoryListing::default(),
        benchmark_warning: None,
    })));
    press(&mut picker, KeyCode::Enter);
    picker
}

#[test]
fn project_actions_match_selection_and_busy_state() {
    let mut picker = loaded_picker();
    assert_eq!(picker.puzzle(), Some((2025, 12)));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('r')),
        Some(Request::Run((2025, 12), None))
    ));
    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Down);
    assert!(matches!(
        press(&mut picker, KeyCode::Enter),
        Some(Request::Run((2025, 12), Some(2)))
    ));
    assert!(
        picker
            .handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), true)
            .is_none()
    );
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, KeyCode::Up);
    assert!(press(&mut picker, KeyCode::Char('r')).is_none());
    press(&mut picker, KeyCode::Char('n'));
    press(&mut picker, KeyCode::Esc);
    assert!(press(&mut picker, KeyCode::Char('y')).is_none());
    press(&mut picker, KeyCode::Char('n'));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('y')),
        Some(Request::Create((2025, 11)))
    ));
    picker.apply(Ok(Update::Created((2025, 11))));
    assert!(picker.runnable());
    assert!(matches!(
        press(&mut picker, KeyCode::Char('o')),
        Some(Request::Open((2025, 11)))
    ));
}

#[test]
fn renders_project_progress_and_keeps_details_through_resize() {
    let mut picker = loaded_picker();

    let wide = screen(&mut picker, 100, 28);
    assert!(wide.contains("› Day 12   Registered"));
    assert!(wide.contains("Part 1   Not run · Star earned"));
    assert!(wide.contains("Input cached"));
    assert!(wide.contains("Session recognized"));

    let compact = screen(&mut picker, 60, 20);
    assert!(compact.contains("› Day 12   Registered"));
    assert!(!compact.contains("Part 1"));

    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Down);
    press(&mut picker, KeyCode::Char('?'));
    assert!(screen(&mut picker, 60, 20).contains("Keyboard shortcuts"));
    press(&mut picker, KeyCode::Esc);
    assert!(screen(&mut picker, 60, 20).contains("› Part 2   Not run · No star"));
    assert!(screen(&mut picker, 100, 28).contains("› Part 2   Not run · No star"));
    press(&mut picker, KeyCode::Esc);
    let narrow = screen(&mut picker, 48, 15);
    assert!(narrow.contains("Quit"));
    assert!(narrow.contains("t Test"));
    let short = screen(&mut picker, 28, 10);
    assert!(short.contains("Quit"));
    assert!(short.contains("Help"));
    assert!(screen(&mut picker, 20, 8).contains("Resize terminal"));
}

#[test]
fn demo_navigation_never_enqueues_project_work() {
    let mut picker = Picker::new(true);
    assert_eq!(picker.puzzle(), Some((2026, 12)));
    press(&mut picker, KeyCode::Left);
    assert_eq!(picker.puzzle(), Some((2025, 5)));
    for _ in 0..3 {
        press(&mut picker, KeyCode::Up);
    }
    press(&mut picker, KeyCode::Right);
    assert_eq!(picker.puzzle(), Some((2026, 1)));
    for key in ['r', 'R', 'n', 'u', 'o', 's', 'f', 'F', 't', 'T'] {
        assert!(press(&mut picker, KeyCode::Char(key)).is_none());
    }
    assert!(screen(&mut picker, 60, 20).contains("/  Demo"));
}

#[test]
fn missing_registry_offers_retry_and_no_project_actions() {
    let mut picker = Picker::new(false);
    picker.apply(Err("Fixture failed".into()));
    let output = screen(&mut picker, 60, 20);
    assert!(output.contains("Dashboard"));
    assert!(output.contains("registry is unavailable"));
    assert!(output.contains("Fixture failed"));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('u')),
        Some(Request::Load)
    ));
    assert!(press(&mut picker, KeyCode::Char('n')).is_none());
}

#[test]
fn quits_on_q_and_control_c() {
    assert!(should_quit(KeyEvent::new(
        KeyCode::Char('q'),
        KeyModifiers::NONE
    )));
    assert!(should_quit(KeyEvent::new(
        KeyCode::Char('c'),
        KeyModifiers::CONTROL
    )));
    assert!(!should_quit(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE
    )));
    assert!(!should_quit(KeyEvent::new_with_kind(
        KeyCode::Char('q'),
        KeyModifiers::NONE,
        KeyEventKind::Release
    )));
}

#[test]
fn locked_days_and_modified_shortcuts_do_not_start_work() {
    let mut picker = loaded_picker();
    assert!(
        picker
            .handle_key(
                KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL),
                false
            )
            .is_none()
    );
    picker.days.last_mut().unwrap().availability = DayAvailability::Locked;
    for key in ['r', 'n', 'o', 'f', 'F', 't', 'T'] {
        assert!(press(&mut picker, KeyCode::Char(key)).is_none());
    }
    assert!(screen(&mut picker, 100, 28).contains("Puzzle has not unlocked"));
}

#[test]
fn force_refresh_targets_selected_unlocked_puzzle() {
    let mut picker = loaded_picker();
    assert!(matches!(
        picker.handle_key(
            KeyEvent::new(KeyCode::Char('F'), KeyModifiers::SHIFT),
            false
        ),
        Some(Request::Fetch {
            puzzle: (2025, 12),
            force: true,
        })
    ));
    assert!(
        picker
            .handle_key(KeyEvent::new(KeyCode::Char('F'), KeyModifiers::SHIFT), true)
            .is_none()
    );
    press(&mut picker, KeyCode::Up);
    assert!(matches!(
        press(&mut picker, KeyCode::Char('F')),
        Some(Request::Fetch {
            puzzle: (2025, 11),
            force: true,
        })
    ));
    assert!(screen(&mut picker, 100, 28).contains("F Refresh input"));
    let compact = screen(&mut picker, 48, 15);
    assert!(compact.contains("F Refresh input"));
    assert!(compact.contains("q Quit"));
    let minimum = screen(&mut picker, 28, 10);
    assert!(minimum.contains("? Help"));
    assert!(minimum.contains("q Quit"));
}

#[test]
fn dashboard_reruns_the_original_part_after_browsing_elsewhere() {
    let mut picker = loaded_picker();
    assert!(matches!(
        press(&mut picker, KeyCode::Char('f')),
        Some(Request::Fetch {
            puzzle: (2025, 12),
            force: false,
        })
    ));
    picker.started(Request::Run((2025, 12), Some(2)));
    press(&mut picker, KeyCode::Left);
    press(&mut picker, KeyCode::Tab);
    let output = screen(&mut picker, 60, 20);
    assert!(output.contains("Dashboard"));
    assert!(output.contains("2025 / Day 12 · Part 2"));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('R')),
        Some(Request::Run((2025, 12), Some(2)))
    ));
    assert_eq!(picker.puzzle(), Some((2025, 12)));
    assert_eq!(picker.part.selected(), Some(1));
}

fn show_solver_result(picker: &mut Picker, version: u8, answers: [Option<&str>; 2]) {
    let execution_report = serde_json::from_value(serde_json::json!({
        "kind": "execution",
        "schema_version": version,
        "days": [{
            "year": 2025, "day": 12,
            "parts": [
                {"part": 1, "status": "succeeded", "answer": answers[0],
                 "duration": {"seconds": 1, "nanoseconds": 0}},
                {"part": 2, "status": "succeeded", "answer": answers[1],
                 "duration": {"seconds": 2, "nanoseconds": 0}}
            ]
        }]
    }))
    .unwrap();
    picker.apply(Ok(Update::Ran {
        puzzle: (2025, 12),
        execution: RunExecution {
            status: ExitStatus::default(),
            diagnostics: String::new(),
            execution_report: Some(execution_report),
            progress_report: Some(ProgressReport {
                schema_version: 1,
                days: vec![DayProgress {
                    year: 2025,
                    day: 12,
                    parts: [1, 2]
                        .into_iter()
                        .map(|part| PartProgress {
                            part,
                            status: PartStatus::Succeeded,
                        })
                        .collect(),
                    day_error: None,
                }],
            }),
        },
        local: None,
        account: Account::Missing,
        warning: None,
    }));
}

#[test]
fn result_renders_multiline_answers_and_registry_errors_as_plain_text() {
    let mut picker = loaded_picker();
    show_solver_result(
        &mut picker,
        2,
        [
            Some("fixture line one\nfixture line two"),
            Some("fixture two"),
        ],
    );
    let output = screen(&mut picker, 60, 20);
    assert!(output.contains("fixture line one"));
    assert!(output.contains("fixture line two"));
    assert!(output.contains("Time   1.00s"));
    press(&mut picker, KeyCode::Esc);

    let diagnostics = format!(
        "fixture\x1b error\n{}\nend of diagnostics",
        "details\n".repeat(25)
    );
    picker.apply(Ok(Update::RegistryFailed(diagnostics)));
    let output = screen(&mut picker, 60, 20);
    assert!(output.contains("Registry diagnostics"));
    assert!(output.contains("fixture  error"));
    assert!(!output.contains('\x1b'));
    for _ in 0..4 {
        press(&mut picker, KeyCode::PageDown);
        screen(&mut picker, 60, 20);
    }
    assert!(screen(&mut picker, 60, 20).contains("end of diagnostics"));
}

#[test]
fn copies_the_requested_part_with_original_whitespace() {
    let mut picker = loaded_picker();
    let multiline = "  fixture one\nfixture line two\n";
    show_solver_result(&mut picker, 2, [Some(multiline), Some("fixture two")]);
    assert_eq!(picker.copy_target(KeyCode::Char('c')), Some((1, multiline)));
    assert_eq!(picker.copy_target(KeyCode::Char('1')), Some((1, multiline)));
    assert_eq!(
        picker.copy_target(KeyCode::Char('2')),
        Some((2, "fixture two"))
    );
    picker.part.select(Some(1));
    assert_eq!(
        picker.copy_target(KeyCode::Char('c')),
        Some((2, "fixture two"))
    );
    assert!(screen(&mut picker, 100, 28).contains("c Copy part 2"));
    let copy_key = KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE);
    assert!(handle_copy(&mut picker, copy_key, |answer| {
        assert_eq!(answer, multiline);
        true
    }));
    assert!(screen(&mut picker, 100, 28).contains("Copied part 1 answer"));
    assert!(handle_copy(&mut picker, copy_key, |_| false));
    assert!(screen(&mut picker, 100, 28).contains("Clipboard unavailable"));

    press(&mut picker, KeyCode::Char('?'));
    assert_eq!(picker.copy_target(KeyCode::Char('c')), None);
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, KeyCode::Esc);
    show_solver_result(&mut picker, 2, [Some(multiline), Some("")]);
    assert_eq!(picker.copy_target(KeyCode::Char('c')), Some((1, multiline)));
    assert_eq!(picker.copy_target(KeyCode::Char('2')), None);
}

#[test]
fn legacy_runner_shows_timings_and_upgrade_guidance_without_copy() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 1, [None, None]);
    let output = screen(&mut picker, 100, 28);
    assert!(output.contains("Time   1.00s"));
    assert!(output.contains("Update aoc-toolkit in the solver's Cargo.toml"));
    assert!(!output.contains("Copy"));
    assert_eq!(picker.copy_target(KeyCode::Char('c')), None);
}

#[test]
fn test_action_matches_day_and_part_and_can_repeat_report() {
    use crate::application::testing::{DayTestReport, TestCounts, TestReport};

    let mut picker = loaded_picker();
    assert!(matches!(
        press(&mut picker, KeyCode::Char('t')),
        Some(Request::Test((2025, 12), None))
    ));
    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Down);
    assert!(matches!(
        press(&mut picker, KeyCode::Char('t')),
        Some(Request::Test((2025, 12), Some(2)))
    ));
    picker.apply(Ok(Update::Tested {
        puzzle: (2025, 12),
        part: Some(2),
        report: TestReport {
            days: vec![DayTestReport {
                year: 2025,
                day: 12,
                counts: TestCounts {
                    passed: 1,
                    failed: 0,
                    ignored: 0,
                },
                process_success: true,
                diagnostics: String::new(),
            }],
        },
    }));
    assert!(screen(&mut picker, 100, 28).contains("1 passed"));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('R')),
        Some(Request::Test((2025, 12), Some(2)))
    ));
    assert!(Request::Test((2025, 12), Some(2)).can_cancel());
}
