use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitStatus;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

use super::{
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
    assert!(screen(&mut picker, 48, 15).contains("Quit"));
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
    for key in ['r', 'R', 'n', 'u', 'o', 's', 'f'] {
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
    for key in ['r', 'n', 'o', 'f'] {
        assert!(press(&mut picker, KeyCode::Char(key)).is_none());
    }
    assert!(screen(&mut picker, 100, 28).contains("Puzzle has not unlocked"));
}

#[test]
fn dashboard_reruns_the_original_part_after_browsing_elsewhere() {
    let mut picker = loaded_picker();
    assert!(matches!(
        press(&mut picker, KeyCode::Char('f')),
        Some(Request::Fetch((2025, 12)))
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

#[test]
fn result_renders_multiline_answers_and_registry_errors_as_plain_text() {
    let mut picker = loaded_picker();
    let execution_report = serde_json::from_value(serde_json::json!({
        "kind": "execution",
        "schema_version": 2,
        "days": [{
            "year": 2025, "day": 12,
            "parts": [{
                "part": 1, "status": "succeeded", "answer": "fixture line one\nfixture line two",
                "duration": {"seconds": 1, "nanoseconds": 0}
            }]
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
                    parts: vec![PartProgress {
                        part: 1,
                        status: PartStatus::Succeeded,
                    }],
                    day_error: None,
                }],
            }),
        },
        local: None,
        account: Account::Missing,
        warning: None,
    }));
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
