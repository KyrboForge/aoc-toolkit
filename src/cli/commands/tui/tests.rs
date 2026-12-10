use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitStatus;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend, text::Span};

use super::{
    handle_copy,
    picker::Picker,
    should_quit,
    theme::Theme,
    view,
    work::{Account, ProjectData, Request, Update},
};
use crate::application::{
    progress::{DayAvailability, LocalProgress, ProgressDay, SolverRegistration, StarSnapshot},
    run::{DayProgress, PartProgress, PartStatus, ProgressReport, RunExecution},
    testing::{DayTestReport, TestCounts, TestReport},
};

pub(super) fn press(picker: &mut Picker, code: KeyCode) -> Option<Request> {
    picker.handle_key(KeyEvent::new(code, KeyModifiers::NONE), false)
}

#[test]
fn console_opens_while_busy_and_returns_to_the_result() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [Some("synthetic answer"), None]);
    press(&mut picker, KeyCode::Char('d'));
    picker.handle_key(KeyCode::Char('l').into(), true);
    let console = screen(&mut picker, 28, 10);
    assert!(console.contains("Console"), "{console}");
    assert!(console.contains("Run 2025/12 Both"), "{console}");
    assert!(console.contains("No captured output"), "{console}");
    press(&mut picker, KeyCode::Esc);
    assert!(screen(&mut picker, 80, 20).contains("synthetic answer"));
}

pub(super) fn screen(picker: &mut Picker, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, picker, None))
        .unwrap();
    let buffer = terminal.backend().buffer();
    buffer
        .content
        .chunks(usize::from(width))
        .map(|row| {
            let mut text = String::new();
            let mut column = 0;
            while let Some(cell) = row.get(column) {
                let symbol = cell.symbol();
                text.push_str(symbol);
                column += Span::raw(symbol).width().max(1);
            }
            text
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn loaded_picker() -> Picker {
    let mut picker = loaded_year_picker();
    press(&mut picker, KeyCode::Enter);
    picker
}

/// `loaded_picker` before a day is opened.
pub(super) fn loaded_year_picker() -> Picker {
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
    picker
}

#[test]
fn watch_shortcut_starts_from_a_runnable_part_selection() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Down);
    assert!(press(&mut picker, KeyCode::Char('W')).is_some());
}

#[test]
fn help_describes_the_watch_shortcut() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Char('?'));
    assert!(screen(&mut picker, 80, 35).contains("W Watch"));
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
    assert!(wide.contains("› 12") && wide.contains("Solver ready"));
    assert!(wide.contains("PART 1") && wide.contains("Not run") && wide.contains("Star earned"));
    assert!(wide.contains("Input cached"));
    assert!(wide.contains("Session recognized"));

    let compact = screen(&mut picker, 60, 20);
    assert!(compact.contains("› 12 ★☆"), "{compact}");

    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Down);
    press(&mut picker, KeyCode::Char('?'));
    assert!(screen(&mut picker, 60, 20).contains("Keyboard shortcuts"));
    press(&mut picker, KeyCode::Esc);
    for width in [60, 100] {
        let focused = screen(&mut picker, width, 28);
        assert!(
            focused.contains("› PART 2") && focused.contains("No star"),
            "{focused}"
        );
        assert_eq!(picker.part.selected(), Some(1));
    }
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
    assert_eq!(picker.puzzle(), Some((2026, 8)));
    press(&mut picker, KeyCode::Left);
    assert_eq!(picker.puzzle(), Some((2025, 8)));
    for _ in 0..7 {
        press(&mut picker, KeyCode::Up);
    }
    press(&mut picker, KeyCode::Right);
    assert_eq!(picker.puzzle(), Some((2026, 1)));
    for key in ['r', 'R', 'n', 'u', 'o', 's', 'f', 'F', 't', 'T'] {
        assert!(press(&mut picker, KeyCode::Char(key)).is_none());
    }
    assert!(screen(&mut picker, 60, 20).contains("DEMO"));
}

#[test]
fn dashboard_shows_actual_season_and_both_progress_axes_across_sizes() {
    let mut picker = Picker::new(true);
    assert!(press(&mut picker, KeyCode::Tab).is_none());
    for (width, height) in [(28, 10), (50, 16), (76, 24), (120, 27)] {
        let output = screen(&mut picker, width, height);
        for label in ["2026", "14/24", "unfinished"] {
            assert!(
                output.contains(label),
                "{width}×{height}: missing {label}\n{output}"
            );
        }
        assert!(!output.contains("07○··"), "{output}");
        if width >= 76 {
            assert!(output.contains("stars verified"), "{output}");
            assert!(output.contains("DECEMBER 2026"), "{output}");
        }
    }
    assert!(press(&mut picker, KeyCode::Enter).is_none());
    assert!(press(&mut picker, KeyCode::Left).is_none());
    assert!(press(&mut picker, KeyCode::Tab).is_none());
    assert!(screen(&mut picker, 76, 24).contains("Stars unknown"));
}

#[test]
fn calendar_cells_distinguish_local_and_verified_states_in_both_icon_sets() {
    let days = [
        (
            DayAvailability::Locked,
            SolverRegistration::Unregistered,
            None,
        ),
        (
            DayAvailability::Unlocked,
            SolverRegistration::Unregistered,
            None,
        ),
        (
            DayAvailability::Unlocked,
            SolverRegistration::Registered,
            None,
        ),
        (
            DayAvailability::Unlocked,
            SolverRegistration::Registered,
            Some(PartStatus::Succeeded),
        ),
        (
            DayAvailability::Unlocked,
            SolverRegistration::Registered,
            Some(PartStatus::Panicked),
        ),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(index, (availability, registration, part_two))| ProgressDay {
            day: index + 1,
            availability,
            registration,
            part_one: (index >= 3).then_some(PartStatus::Succeeded),
            part_two,
        },
    )
    .collect::<Vec<_>>();
    let mut picker = loaded_picker();
    picker.days = days;
    picker.day.select(None);
    let Some(ProjectData {
        account: Account::Known { stars, .. },
        ..
    }) = &mut picker.data
    else {
        panic!("known fixture");
    };
    stars.insert(2025, StarSnapshot::new(2025, 1, vec![0, 0, 1, 0]).unwrap());
    for (theme, expected) in [
        (
            Theme::default(),
            ["01■☆☆", "02○☆☆", "03◆★☆", "04✓☆☆", "05×··"],
        ),
        (ascii_theme(), ["01#--", "02o--", "03+*-", "04v--", "05x.."]),
    ] {
        picker.theme = theme;
        let mut terminal = Terminal::new(TestBackend::new(40, 1)).unwrap();
        terminal
            .draw(|frame| {
                theme.begin_frame(frame);
                super::calendar::draw(frame, &picker, frame.area(), 1);
            })
            .unwrap();
        let row: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        for tile in expected {
            assert!(row.contains(tile), "{row}");
        }
    }
}

fn ascii_theme() -> Theme {
    Theme::resolve(|key| (key == "AOC_ICONS").then(|| "ascii".into()))
}

#[test]
fn ascii_frames_cover_the_shell_picker_help_benchmark_and_create_dialog() {
    let mut picker = loaded_picker();
    picker.theme = ascii_theme();
    for (key, expected) in [
        (KeyCode::Tab, "Dashboard"),
        (KeyCode::Tab, "> 12"),
        (KeyCode::Char('?'), "Keyboard shortcuts"),
        (KeyCode::Esc, "> 12"),
        (KeyCode::Char('b'), "Benchmark"),
        (KeyCode::Esc, "> 12"),
        (KeyCode::Up, "> 11  no solver"),
        (KeyCode::Char('n'), "Create solver for 2025 / Day 11?"),
    ] {
        assert!(press(&mut picker, key).is_none());
        let output = screen(&mut picker, 80, 20);
        assert!(output.is_ascii(), "{output}");
        assert!(output.contains(expected), "{output}");
    }
}

#[test]
fn unicode_header_keeps_version_tabs_and_actions_visible() {
    let mut picker = Picker::new(true);
    let output = screen(&mut picker, 72, 20);
    let header = output.lines().next().unwrap();
    assert!(header.starts_with('🎄'));
    assert!(output.lines().nth(1).unwrap().contains("Benchmark"));
    assert!(header.contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn dashboard_displays_loading_and_empty_states() {
    let mut picker = Picker::new(false);
    let mut terminal = Terminal::new(TestBackend::new(72, 18)).unwrap();
    let running = super::work::tests::task(Request::Load, |_| Ok(Update::Cancelled));
    terminal
        .draw(|frame| super::dashboard::draw(frame, &picker, frame.area(), Some(&running)))
        .unwrap();
    let loading: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();
    assert!(loading.contains("Reading configured runner registry"));
    let empty = screen(&mut picker, 72, 18);
    assert!(empty.contains("Project registry unavailable. Press u to try again."));
    assert!(picker.last_target.is_none());
}

#[test]
fn missing_registry_offers_retry_and_no_project_actions() {
    let mut picker = Picker::new(false);
    picker.apply(Err("Fixture failed".into()));
    let output = screen(&mut picker, 60, 20);
    assert!(output.contains("Dashboard"));
    assert!(output.contains("Project registry unavailable"), "{output}");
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
    picker.started(&Request::Run((2025, 12), Some(2)));
    press(&mut picker, KeyCode::Left);
    press(&mut picker, KeyCode::Tab);
    let output = screen(&mut picker, 60, 20);
    assert!(output.contains("Dashboard"));
    assert!(output.contains("Day 12 / P2"));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('R')),
        Some(Request::Run((2025, 12), Some(2)))
    ));
    assert_eq!(picker.puzzle(), Some((2025, 12)));
    assert_eq!(picker.part.selected(), Some(1));
}

#[test]
fn dashboard_shows_recent_part_timings_at_the_minimum_size() {
    let mut picker = loaded_picker();
    picker.started(&Request::Run((2025, 12), None));
    show_solver_result(&mut picker, 2, [None, None]);
    assert!(press(&mut picker, KeyCode::Esc).is_none());
    assert!(press(&mut picker, KeyCode::Tab).is_none());
    for height in 10..=15 {
        let output = screen(&mut picker, 28, height);
        assert!(output.contains("Day 12 / P1+2 · Last run"), "{output}");
        assert!(output.contains("P1 1.00s · P2 2.00s"), "{output}");
    }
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
        part: None,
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
        account: None,
        input_account: None,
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
    press(&mut picker, KeyCode::Char('d'));
    let output = screen(&mut picker, 60, 20);
    assert!(output.contains("Part 1 · Ran OK"));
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
fn ascii_result_preserves_unicode_answer() {
    let mut picker = loaded_picker();
    picker.theme = ascii_theme();
    let answer = "Zażółć █▀· … → ★ ✓ 🎄!";
    show_solver_result(&mut picker, 1, [Some(answer), None]);
    press(&mut picker, KeyCode::Char('d'));

    let output = screen(&mut picker, 80, 20);
    assert!(output.contains(answer), "{output}");
    assert!(output.replace(answer, "").is_ascii(), "{output}");
    assert!(output.contains("+ 2025 / Day 12 . Result "), "{output}");
    assert!(output.contains("Part 1 . Ran OK"), "{output}");
    assert!(output.contains("c Copy part 1"), "{output}");
}

#[test]
fn ascii_result_preserves_unicode_panic_diagnostics() {
    let mut picker = loaded_picker();
    picker.theme = ascii_theme();
    let panic = "thread 'fixture' panicked: źródło · … → ★";
    picker.apply(Ok(Update::Ran {
        puzzle: (2025, 12),
        part: None,
        execution: RunExecution {
            status: ExitStatus::default(),
            diagnostics: panic.into(),
            execution_report: None,
            progress_report: Some(ProgressReport {
                schema_version: 1,
                days: vec![DayProgress {
                    year: 2025,
                    day: 12,
                    parts: vec![PartProgress {
                        part: 1,
                        status: PartStatus::Panicked,
                    }],
                    day_error: None,
                }],
            }),
        },
        local: None,
        account: None,
        input_account: None,
        warning: None,
    }));

    let output = screen(&mut picker, 80, 20);
    assert!(output.contains(panic), "{output}");
    assert!(output.replace(panic, "").is_ascii(), "{output}");
    assert!(output.contains("Part 1 . Panicked"), "{output}");
    assert!(output.contains("^/v Scroll . Esc Back"), "{output}");
}

#[test]
fn ascii_test_result_preserves_unicode_test_output() {
    let mut picker = loaded_picker();
    picker.theme = ascii_theme();
    let diagnostic = "fixture assertion failed at ścieżka.rs · → ✓";
    picker.apply(Ok(Update::Tested {
        puzzle: (2025, 12),
        part: Some(1),
        report: TestReport {
            days: vec![DayTestReport {
                year: 2025,
                day: 12,
                counts: TestCounts {
                    failed: 1,
                    ..TestCounts::default()
                },
                process_success: false,
                diagnostics: diagnostic.into(),
            }],
        },
    }));

    let output = screen(&mut picker, 80, 20);
    assert!(output.contains(diagnostic), "{output}");
    assert!(
        output.contains("2025 / Day 12 · Failed · 0 passed"),
        "{output}"
    );
    assert!(output.contains("^/v Scroll . Esc Back"), "{output}");
}

#[test]
fn ascii_status_preserves_unicode_error_notice() {
    let mut picker = loaded_picker();
    picker.theme = ascii_theme();
    let error = "Cannot open ścieżka → β.rs · permission denied";
    picker.apply(Err(error.into()));

    let output = screen(&mut picker, 80, 20);
    assert!(output.contains(error), "{output}");
}

#[test]
fn copies_the_requested_part_with_original_whitespace() {
    let mut picker = loaded_picker();
    picker.theme = ascii_theme();
    let multiline = "  fixture one 🎄\nfixture line two\n";
    show_solver_result(&mut picker, 2, [Some(multiline), Some("fixture two")]);
    press(&mut picker, KeyCode::Char('d'));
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
    let ascii_result = screen(&mut picker, 100, 28);
    assert!(ascii_result.contains("fixture one 🎄"));
    assert!(ascii_result.contains("c Copy part 2"));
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
    press(&mut picker, KeyCode::Char('d'));
    assert_eq!(picker.copy_target(KeyCode::Char('c')), Some((1, multiline)));
    assert_eq!(picker.copy_target(KeyCode::Char('2')), None);
}

#[test]
fn legacy_runner_shows_timings_and_upgrade_guidance_without_copy() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 1, [None, None]);
    press(&mut picker, KeyCode::Char('d'));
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

mod console;
mod dashboard;
mod lifecycle;
mod matrix;
mod mouse;
mod palette;
mod shell;
mod themes;
mod workspace;
