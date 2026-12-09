//! Puzzle workspace: answer-first cards, one status source and stale retention.

use std::process::ExitStatus;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};

use super::{ascii_theme, loaded_picker, press, screen};
use crate::application::run::{
    DayProgress, PartProgress, PartStatus, ProgressReport, RunExecution,
};
use crate::cli::commands::tui::{
    handle_copy, mouse,
    picker::Picker,
    work::{Request, Update, tests::task},
};

const PUZZLE: (usize, usize) = (2025, 12);

fn exit(code: u8) -> ExitStatus {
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

/// What one part of a synthetic run did.
#[derive(Clone, Copy)]
enum Part<'a> {
    Answer(&'a str),
    Panic,
}

fn run(picker: &mut Picker, part: Option<u8>, parts: [Part<'_>; 2], diagnostics: &str) {
    let numbers: Vec<u8> = part.map_or_else(|| vec![1, 2], |only| vec![only]);
    let selected = |number: &u8| numbers.contains(number);
    let ok = parts.iter().all(|part| matches!(part, Part::Answer(_)));
    let execution_parts: Vec<_> = (1..=2u8)
        .filter(selected)
        .filter_map(|number| match parts[usize::from(number - 1)] {
            Part::Answer(answer) => Some(serde_json::json!({
                "part": number, "status": "succeeded", "answer": answer,
                "duration": {"seconds": number, "nanoseconds": 0}
            })),
            Part::Panic => None,
        })
        .collect();
    let execution_report = serde_json::from_value(serde_json::json!({
        "kind": "execution", "schema_version": 2,
        "days": [{"year": 2025, "day": 12, "parts": execution_parts}]
    }))
    .unwrap();
    picker.apply(Ok(Update::Ran {
        puzzle: PUZZLE,
        part,
        execution: RunExecution {
            status: if ok { ExitStatus::default() } else { exit(101) },
            diagnostics: diagnostics.into(),
            execution_report: Some(execution_report),
            progress_report: Some(ProgressReport {
                schema_version: 1,
                days: vec![DayProgress {
                    year: 2025,
                    day: 12,
                    parts: (1..=2u8)
                        .filter(selected)
                        .map(|number| PartProgress {
                            part: number,
                            status: match parts[usize::from(number - 1)] {
                                Part::Answer(_) => PartStatus::Succeeded,
                                Part::Panic => PartStatus::Panicked,
                            },
                        })
                        .collect(),
                    day_error: None,
                }],
            }),
        },
        local: None,
        account: None,
        input_account: Some(7),
        warning: None,
    }));
}

const SIZES: [(u16, u16); 4] = [(50, 20), (100, 30), (120, 38), (200, 50)];

pub(super) fn success(picker: &mut Picker) {
    run(
        picker,
        None,
        [
            Part::Answer("synthetic alpha"),
            Part::Answer("synthetic beta"),
        ],
        "",
    );
    press(picker, KeyCode::Esc);
}

pub(super) fn fail(picker: &mut Picker, kind: &str) {
    let target = Request::Run(PUZZLE, None).target().unwrap();
    match kind {
        "panic" => run(
            picker,
            None,
            [Part::Panic, Part::Panic],
            "thread 'main' panicked at synthetic.rs:1",
        ),
        "cancel" => {
            let task = task(Request::Run(PUZZLE, None), |_| Ok(Update::Cancelled));
            picker.task_started(&task);
            task.cancel();
            picker.finish_task(task);
        }
        _ => picker.finish_task(task(Request::Run(PUZZLE, None), move |_| {
            Ok(Update::Failed {
                target,
                error: "error[E0425]: synthetic compile diagnostic".into(),
            })
        })),
    }
    press(picker, KeyCode::Esc);
}

const FAILURES: [(&str, &str); 4] = [
    ("panic", "Panicked"),
    ("cancel", "Cancelled"),
    ("compile", "Run failed"),
    ("fail", "Run failed"),
];

#[test]
fn answer_and_exact_puzzle_are_visible_at_every_size() {
    for (width, height) in SIZES {
        let mut picker = loaded_picker();
        success(&mut picker);
        let output = screen(&mut picker, width, height);
        assert!(
            output.contains("synthetic alpha"),
            "{width}x{height}\n{output}"
        );
        assert!(output.contains("READY"), "{width}x{height}\n{output}");
        if width >= 100 {
            assert!(output.contains("2025 / Day 12 · Part 1"), "{output}");
            assert!(output.contains("synthetic beta"), "{output}");
        }
    }
}

#[test]
fn long_multiline_and_unicode_answers_are_preserved() {
    let long = format!("{}END", "x".repeat(300));
    let mut picker = loaded_picker();
    run(
        &mut picker,
        None,
        [
            Part::Answer("first line\nsecond ★ 日本語"),
            Part::Answer(&long),
        ],
        "",
    );
    press(&mut picker, KeyCode::Esc);
    let output = screen(&mut picker, 120, 38);
    assert!(output.contains("first line"), "{output}");
    assert!(output.contains("second ★ 日本語"), "{output}");
    assert_eq!(
        picker
            .copy_target(KeyCode::Char('1'))
            .map(|(_, answer)| answer),
        Some("first line\nsecond ★ 日本語")
    );
    assert_eq!(
        picker
            .copy_target(KeyCode::Char('2'))
            .map(|(_, answer)| answer),
        Some(long.as_str())
    );
    press(&mut picker, KeyCode::Char('d'));
    let details = screen(&mut picker, 120, 38);
    assert!(details.contains("END"), "{details}");
}

#[test]
fn failures_keep_the_last_good_answer_stale_and_never_ready() {
    for (kind, label) in FAILURES {
        for (width, height) in SIZES {
            let mut picker = loaded_picker();
            success(&mut picker);
            assert!(
                picker.prefill(PUZZLE, 1, None).is_some(),
                "fixture is submittable"
            );
            fail(&mut picker, kind);
            let output = screen(&mut picker, width, height);
            assert!(
                output.contains("synthetic alpha"),
                "{kind} {width}x{height}\n{output}"
            );
            assert!(
                output.contains("STALE"),
                "{kind} {width}x{height}\n{output}"
            );
            assert!(output.contains(label), "{kind} {width}x{height}\n{output}");
            assert!(
                !output.contains("READY"),
                "{kind} {width}x{height}\n{output}"
            );
            assert!(!output.contains("Stale result from"), "{output}");
            assert!(picker.prefill(PUZZLE, 1, None).is_none(), "{kind}");
            assert!(picker.prefill(PUZZLE, 2, None).is_none(), "{kind}");
        }
    }
}

#[test]
fn status_is_stated_once_beside_the_notice() {
    let mut picker = loaded_picker();
    success(&mut picker);
    fail(&mut picker, "compile");
    let output = screen(&mut picker, 100, 30);
    let status = output
        .lines()
        .find(|line| line.contains("Run failed ·") || line.contains("R Retry"))
        .unwrap();
    assert_eq!(status.matches("Run failed").count(), 1, "{status}");
    assert!(status.contains("R Retry"), "{status}");
}

#[test]
fn recovery_restores_ready_and_clears_stale() {
    let mut picker = loaded_picker();
    success(&mut picker);
    fail(&mut picker, "panic");
    run(
        &mut picker,
        None,
        [Part::Answer("fixed alpha"), Part::Answer("fixed beta")],
        "",
    );
    press(&mut picker, KeyCode::Esc);
    let output = screen(&mut picker, 100, 30);
    assert!(
        output.contains("READY") && output.contains("fixed alpha"),
        "{output}"
    );
    assert!(!output.contains("STALE"), "{output}");
    assert!(picker.prefill(PUZZLE, 1, None).is_some());
}

#[test]
fn one_failing_part_of_a_both_parts_run_stays_local() {
    let mut picker = loaded_picker();
    success(&mut picker);
    run(
        &mut picker,
        None,
        [Part::Answer("fresh alpha"), Part::Panic],
        "boom",
    );
    press(&mut picker, KeyCode::Esc);
    let output = screen(&mut picker, 120, 38);
    assert!(
        output.contains("fresh alpha") && output.contains("synthetic beta"),
        "{output}"
    );
    assert_eq!(output.matches("STALE").count(), 1, "{output}");
    assert!(!output.contains("READY"), "{output}");
    // A run with a panicking sibling is not a valid whole run, so nothing is prefilled.
    assert!(picker.prefill(PUZZLE, 1, None).is_none());
    assert!(picker.prefill(PUZZLE, 2, None).is_none());
}

#[test]
fn actions_dispatch_by_key_including_recovery_and_mocked_copy() {
    let mut picker = loaded_picker();
    success(&mut picker);
    assert!(matches!(
        press(&mut picker, KeyCode::Char('r')),
        Some(Request::Run(PUZZLE, None))
    ));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('t')),
        Some(Request::Test(PUZZLE, None))
    ));
    fail(&mut picker, "panic");
    press(&mut picker, KeyCode::Char('d'));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('R')),
        Some(Request::Run(PUZZLE, None))
    ));
    let mut copied = None;
    assert!(handle_copy(
        &mut picker,
        KeyEvent::from(KeyCode::Char('1')),
        |answer| {
            copied = Some(answer.to_owned());
            true
        }
    ));
    assert_eq!(copied.as_deref(), Some("synthetic alpha"));
    assert!(
        picker.notice.contains("Copied stale part 1 answer"),
        "{}",
        picker.notice
    );
    press(&mut picker, KeyCode::Char('d'));
    assert!(screen(&mut picker, 100, 30).contains("synthetic alpha"));
    press(&mut picker, KeyCode::Esc);
    assert!(!screen(&mut picker, 100, 30).contains("Registry"));
}

fn click(picker: &mut Picker, needle: &str, copy: impl FnOnce(&str) -> bool) -> Option<Request> {
    let frame = screen(picker, 120, 38);
    let (row, line) = frame
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(needle))
        .unwrap_or_else(|| panic!("{needle} missing:\n{frame}"));
    let column = ratatui::text::Span::raw(&line[..line.find(needle).unwrap()]).width();
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: u16::try_from(column).unwrap(),
        row: u16::try_from(row).unwrap(),
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    match mouse::dispatch(
        picker,
        None,
        event,
        Instant::now() + Duration::from_secs(60),
        copy,
    ) {
        crate::cli::commands::tui::Flow::Continue(request) => request,
        crate::cli::commands::tui::Flow::Quit => panic!("unexpected quit"),
    }
}

#[test]
fn actions_dispatch_by_mouse() {
    let mut picker = loaded_picker();
    success(&mut picker);
    let mut copied = None;
    click(&mut picker, "1 Copy", |answer| {
        copied = Some(answer.to_owned());
        true
    });
    assert_eq!(copied.as_deref(), Some("synthetic alpha"));
    assert!(matches!(
        click(&mut picker, "r Run", |_| false),
        Some(Request::Run(PUZZLE, None))
    ));
    assert!(matches!(
        click(&mut picker, "t Tests", |_| false),
        Some(Request::Test(PUZZLE, None))
    ));
    click(&mut picker, "d Details", |_| false);
    assert!(picker.result_view.is_some());
    fail(&mut picker, "panic");
    press(&mut picker, KeyCode::Char('d'));
    assert!(matches!(
        click(&mut picker, "R Rerun", |_| false),
        Some(Request::Run(PUZZLE, None))
    ));
}

#[test]
fn ascii_theme_states_stay_plain_and_readable() {
    let mut picker = loaded_picker();
    picker.theme = ascii_theme();
    success(&mut picker);
    fail(&mut picker, "panic");
    for (width, height) in SIZES {
        let output = screen(&mut picker, width, height);
        assert!(output.is_ascii(), "{width}x{height}\n{output}");
        assert!(
            output.contains("STALE") && output.contains("synthetic alpha"),
            "{output}"
        );
        assert!(!output.contains("READY"), "{output}");
    }
}

#[test]
fn resize_focus_and_escape_keep_the_answer_reachable() {
    let mut picker = loaded_picker();
    success(&mut picker);
    for (width, height) in [(120, 38), (50, 20), (200, 50), (50, 20)] {
        assert!(screen(&mut picker, width, height).contains("synthetic alpha"));
    }
    let before = picker.panel;
    press(&mut picker, KeyCode::Tab);
    press(&mut picker, KeyCode::Tab);
    press(&mut picker, KeyCode::Esc);
    assert!(screen(&mut picker, 100, 30).contains("synthetic alpha"));
    let _ = before;
}
