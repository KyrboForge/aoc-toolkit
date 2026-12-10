use ratatui::{Terminal, backend::TestBackend};

use crate::application::output::{OutputStatus, OutputStream};

use super::super::{handle_task_key, work::tests::task};
use super::{KeyCode, Request, Theme, Update, loaded_picker, press, screen, show_solver_result};

const RUN: Request = Request::Run((2025, 12), None);
const CONSOLE: KeyCode = KeyCode::Char('l');

#[test]
fn narrow_console_keeps_execution_and_full_width_output_rows_visible() {
    let mut picker = loaded_picker();
    picker.theme = Theme::default();
    let active = task(RUN, |_| Ok(Update::Cancelled));
    let log = active.output.clone().unwrap();
    log.push(OutputStream::Stdout, b"synthetic stdout\n");
    log.push(OutputStream::Stderr, b"synthetic stderr\n");
    picker.task_started(&active);
    press(&mut picker, CONSOLE);

    let mut terminal = Terminal::new(TestBackend::new(50, 20)).unwrap();
    terminal
        .draw(|frame| super::super::view::draw(frame, &mut picker, Some(&active)))
        .unwrap();
    let rows = terminal.backend().buffer().content.chunks(50);
    let mut text = String::new();
    let mut row_colors = Vec::new();
    for row in rows {
        let line: String = row.iter().map(ratatui::buffer::Cell::symbol).collect();
        if line.contains("synthetic ") {
            assert_eq!(row[6].bg, row[47].bg, "{line}");
            row_colors.push(row[47].bg);
        }
        text.push_str(&line);
    }
    for label in [
        "EXECUTION / LIVE CONSOLE",
        " OUTPUT ",
        "Running",
        "out synthetic stdout",
        "err synthetic stderr",
    ] {
        assert!(text.contains(label), "{label}: {text}");
    }
    assert_eq!(row_colors.len(), 2);
    assert_ne!(row_colors[0], row_colors[1]);
    picker.finish_task(active);
}

#[test]
fn rerun_replaces_only_the_attempt_and_survives_worker_panic() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [Some("cached answer"), None]);
    let first = task(RUN, |_| Ok(Update::Cancelled));
    let old_output = first.output.clone().unwrap();
    old_output.push(OutputStream::Stdout, b"old attempt\n");
    picker.task_started(&first);
    handle_task_key(&mut picker, Some(&first), CONSOLE.into());
    assert!(screen(&mut picker, 80, 20).contains("Running"));
    assert!(handle_task_key(&mut picker, Some(&first), KeyCode::Char('R').into()).is_none());
    handle_task_key(&mut picker, Some(&first), KeyCode::Char('x').into());
    picker.finish_task(first);
    assert!(screen(&mut picker, 80, 20).contains("Cancelled"));

    press(&mut picker, KeyCode::Char('?'));
    assert!(screen(&mut picker, 80, 28).contains("End/f Follow"));
    press(&mut picker, KeyCode::Esc);
    let request = press(&mut picker, KeyCode::Char('R')).unwrap();
    assert!(matches!(request, Request::Run((2025, 12), None)));
    let retry = task(request, |_| panic!("synthetic worker panic"));
    let new_output = retry.output.clone().unwrap();
    assert!(new_output.read(|view| view.attempt) > old_output.read(|view| view.attempt));
    assert!(!old_output.push(OutputStream::Stdout, b"late output"));
    picker.task_started(&retry);
    assert!(!screen(&mut picker, 80, 20).contains("old attempt"));
    new_output.push(OutputStream::Stderr, b"new attempt\n");
    picker.finish_task(retry);
    let display = screen(&mut picker, 80, 20);
    assert!(display.contains("Failed"), "{display}");
    assert!(display.contains("err new attempt"), "{display}");
    assert!(!display.contains("late output"), "{display}");
    assert!(!new_output.push(OutputStream::Stderr, b"after panic"));
    press(&mut picker, KeyCode::Esc);
    let display = screen(&mut picker, 80, 20);
    assert!(display.contains("Background task failed"), "{display}");
    press(&mut picker, CONSOLE);
    assert!(screen(&mut picker, 80, 20).contains("err new attempt"));
}

#[test]
fn console_keeps_the_exact_target_and_evicts_the_oldest_attempt() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [Some("cached answer"), None]);
    press(&mut picker, KeyCode::Char('d'));
    let tasks = [
        (
            Request::Run((2025, 12), Some(1)),
            b"different part\n".as_slice(),
        ),
        (Request::Test((2025, 12), None), b"different operation\n"),
    ];
    for (request, line) in tasks {
        let task = task(request, |_| Ok(Update::Cancelled));
        task.output
            .as_ref()
            .unwrap()
            .push(OutputStream::Stdout, line);
        picker.task_started(&task);
        picker.finish_task(task);
    }
    press(&mut picker, CONSOLE);
    let display = screen(&mut picker, 80, 20);
    assert!(display.contains("Run 2025/12 Both"), "{display}");
    assert!(display.contains("No captured output"), "{display}");
    assert!(!display.contains("different operation"), "{display}");
    let rerun = press(&mut picker, KeyCode::Char('R')).unwrap();
    assert!(matches!(rerun, Request::Run((2025, 12), None)));
    let attempt = task(rerun, |_| Ok(Update::Cancelled));
    attempt
        .output
        .as_ref()
        .unwrap()
        .push(OutputStream::Stdout, b"displayed run\n");
    picker.task_started(&attempt);
    picker.finish_task(attempt);
    assert!(screen(&mut picker, 80, 20).contains("displayed run"));
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, CONSOLE);
    assert!(screen(&mut picker, 80, 20).contains("displayed run"));
    press(&mut picker, KeyCode::Esc);
    assert!(screen(&mut picker, 80, 20).contains("cached answer"));
    for day in 1..=8 {
        let task = task(Request::Run((2025, day), None), |_| Ok(Update::Cancelled));
        task.output
            .as_ref()
            .unwrap()
            .push(OutputStream::Stdout, b"latest attempt\n");
        picker.task_started(&task);
        picker.finish_task(task);
    }
    press(&mut picker, CONSOLE);
    let display = screen(&mut picker, 80, 20);
    assert!(display.contains("Run 2025/12 Both"), "{display}");
    assert!(display.contains("No captured output"), "{display}");
    assert!(!display.contains("displayed run"), "{display}");
    assert!(!display.contains("latest attempt"), "{display}");
    assert!(matches!(
        press(&mut picker, KeyCode::Char('R')),
        Some(Request::Run((2025, 12), None))
    ));
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, CONSOLE);
    assert!(screen(&mut picker, 80, 20).contains("latest attempt"));
}

#[test]
fn scrolling_stays_anchored_when_output_is_appended_and_evicted() {
    let mut picker = loaded_picker();
    let active = task(RUN, |_| Ok(Update::Cancelled));
    let log = active.output.clone().unwrap();
    for n in 0..1999 {
        log.push(OutputStream::Stdout, format!("row-{n:04}\n").as_bytes());
    }
    picker.task_started(&active);
    press(&mut picker, CONSOLE);
    let tail = screen(&mut picker, 80, 20);
    assert!(
        tail.contains("Follow") && tail.contains("row-1998"),
        "{tail}"
    );

    press(&mut picker, KeyCode::Home);
    press(&mut picker, KeyCode::PageDown);
    let first_row = |display: &str| {
        display
            .lines()
            .find(|line| line.contains("out row-"))
            .unwrap()
            .to_owned()
    };
    let anchored = screen(&mut picker, 80, 20);
    assert!(anchored.contains("Manual"), "{anchored}");
    assert!(!anchored.contains("row-0000"), "{anchored}");
    log.push(OutputStream::Stdout, b"row-1999\n");
    let appended = screen(&mut picker, 80, 20);
    assert_eq!(first_row(&appended), first_row(&anchored));
    assert!(!appended.contains("omitted"), "{appended}");
    log.push(OutputStream::Stdout, b"row-2000\nrow-2001\nrow-2002\n");
    let evicted = screen(&mut picker, 80, 20);
    assert_eq!(first_row(&evicted), first_row(&anchored));
    assert!(evicted.contains("earlier output omitted: 3 lines"));

    press(&mut picker, KeyCode::Home);
    assert!(first_row(&screen(&mut picker, 80, 20)).contains("row-0003"));
    press(&mut picker, KeyCode::Down);
    assert!(first_row(&screen(&mut picker, 80, 20)).contains("row-0004"));
    log.push(OutputStream::Stdout, b"row-2003\nrow-2004\n");
    assert!(first_row(&screen(&mut picker, 80, 20)).contains("row-0005"));
    press(&mut picker, KeyCode::End);
    assert!(screen(&mut picker, 80, 20).contains("row-2004"));
    press(&mut picker, KeyCode::Up);
    assert!(!screen(&mut picker, 80, 20).contains("row-2004"));
    press(&mut picker, KeyCode::Char('f'));
    assert!(screen(&mut picker, 80, 20).contains("row-2004"));
    picker.finish_task(active);
}

#[test]
fn minimum_ascii_console_wraps_wide_and_combining_graphemes() {
    let mut picker = loaded_picker();
    picker.theme = Theme::resolve(|key| (key == "AOC_ICONS").then(|| "ascii".into()));
    let active = task(RUN, |_| Ok(Update::Cancelled));
    let log = active.output.clone().unwrap();
    log.push(
        OutputStream::Stdout,
        "123456789012345678901界e\u{301}last\n".as_bytes(),
    );
    log.push(OutputStream::Stderr, b"fixture stderr\n");
    picker.task_started(&active);
    press(&mut picker, CONSOLE);
    press(&mut picker, KeyCode::Home);
    let first = screen(&mut picker, 28, 10);
    assert!(first.contains("+ Console "), "{first}");
    assert!(first.contains("Run 2025/12 Both . #"), "{first}");
    assert!(first.contains("^/v PgUp/PgDn"), "{first}");
    assert!(first.contains("Home End/f"), "{first}");
    assert!(first.contains("Esc Back"), "{first}");
    assert!(first.contains("R Rerun"), "{first}");
    assert!(first.contains("out 123456789012345678901"), "{first}");
    assert!(
        !first
            .lines()
            .find(|line| line.contains("out 123"))
            .unwrap()
            .contains('界')
    );
    press(&mut picker, KeyCode::Down);
    let second = screen(&mut picker, 28, 10);
    assert!(second.contains("out 界e\u{301}last"), "{second}");
    assert!(second.contains("err fixture stderr"), "{second}");
    press(&mut picker, KeyCode::PageUp);
    assert!(screen(&mut picker, 28, 10).contains("out 123456789012345678901"));
    picker.finish_task(active);
    let closed = log.read(|view| (view.status, view.elapsed));
    assert_eq!(closed.0, OutputStatus::Cancelled);
    assert!(screen(&mut picker, 28, 10).contains("Cancelled"));
    assert_eq!(log.read(|view| (view.status, view.elapsed)), closed);
}

#[test]
fn page_down_reaches_the_end_of_an_output_line_split_by_the_capture_limit() {
    let mut picker = loaded_picker();
    let active = task(RUN, |_| Ok(Update::Cancelled));
    let log = active.output.clone().unwrap();
    let text = format!("start {} finish\n", "x".repeat(4_200));
    log.push(OutputStream::Stdout, text.as_bytes());
    picker.task_started(&active);
    press(&mut picker, CONSOLE);
    press(&mut picker, KeyCode::Home);
    assert!(screen(&mut picker, 28, 10).contains("out start"));
    // At this size each output row holds 22 cells. Paging stays in manual mode.
    let last = (0..100)
        .map(|_| {
            press(&mut picker, KeyCode::PageDown);
            screen(&mut picker, 28, 10)
        })
        .find(|display| display.contains("finish"))
        .expect("the final wrapped row must be reachable by scrolling");
    assert!(last.contains("Manual"), "{last}");
    picker.finish_task(active);
}

#[test]
fn wide_console_leaves_no_blank_rows_inside_the_execution_header() {
    let mut picker = loaded_picker();
    let active = task(RUN, |_| Ok(Update::Cancelled));
    active
        .output
        .as_ref()
        .unwrap()
        .push(OutputStream::Stdout, b"synthetic stdout\n");
    picker.task_started(&active);
    press(&mut picker, CONSOLE);
    let mut terminal = Terminal::new(TestBackend::new(120, 38)).unwrap();
    terminal
        .draw(|frame| super::super::view::draw(frame, &mut picker, Some(&active)))
        .unwrap();
    let rows: Vec<String> = terminal
        .backend()
        .buffer()
        .content
        .chunks(120)
        .map(|row| row.iter().map(ratatui::buffer::Cell::symbol).collect())
        .collect();
    let heading = rows
        .iter()
        .position(|row| row.contains("EXECUTION / LIVE CONSOLE"))
        .unwrap();
    let output = rows.iter().position(|row| row.contains("OUTPUT")).unwrap();
    assert!(rows[heading + 1].contains("Running"));
    assert_eq!(output, heading + 4, "{}", rows.join("\n"));
    assert!(rows[output + 2].contains("synthetic stdout"));
    picker.finish_task(active);
}
