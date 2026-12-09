//! Palette ordering: available actions lead, disabled ones stay visible and inert.

use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::super::{
    Flow, dispatch_key, mouse,
    picker::{Overlay, Picker},
    work::Request,
};
use super::{loaded_picker, screen};

const SIZES: [(u16, u16); 2] = [(50, 20), (100, 30)];

fn key(picker: &mut Picker, code: KeyCode) -> Option<Request> {
    match dispatch_key(
        picker,
        None,
        KeyEvent::new(code, KeyModifiers::NONE),
        |_| panic!("nothing is copied"),
    ) {
        Flow::Continue(request) => request,
        Flow::Quit => panic!("unexpected quit"),
    }
}

fn open(picker: &mut Picker, query: &str) {
    key(picker, KeyCode::Char(':'));
    for ch in query.chars() {
        assert!(key(picker, KeyCode::Char(ch)).is_none());
    }
}

fn palette_open(picker: &Picker) -> bool {
    matches!(picker.overlay, Some(Overlay::Palette(_)))
}

/// One palette row as rendered: its label line and whether it is marked unavailable.
struct Row {
    line: usize,
    text: String,
    unavailable: bool,
    selected: bool,
}

/// The action rows of the palette, top to bottom, excluding the detail line.
fn rows(frame: &str, labels: &[&str]) -> Vec<Row> {
    frame
        .lines()
        .enumerate()
        .filter(|(_, text)| labels.iter().any(|label| text.contains(label)))
        .map(|(line, text)| Row {
            line,
            text: text.to_owned(),
            unavailable: text.contains('!'),
            selected: text.contains("› "),
        })
        .collect()
}

/// Every action label the loaded workspace palette can show.
const LABELS: [&str; 8] = [
    "Open day details",
    "Switch to dashboard",
    "Run native tests",
    "Run both parts",
    "Cancel running task",
    "Open console",
    "Keyboard help",
    "Quit",
];

fn first_unavailable_is_after_every_available(rows: &[Row]) -> bool {
    let first = rows.iter().position(|row| row.unavailable);
    first.is_none_or(|first| rows[first..].iter().all(|row| row.unavailable))
}

#[test]
fn empty_query_lists_available_actions_before_unavailable_ones() {
    for (width, height) in SIZES {
        let mut picker = loaded_picker();
        open(&mut picker, "");
        let frame = screen(&mut picker, width, height);
        let shown = rows(&frame, &LABELS);
        let cancel = shown
            .iter()
            .find(|row| row.text.contains("Cancel running task"));
        let quit = shown.iter().find(|row| row.text.contains("Quit"));
        // Cancel is unavailable: it must come after every available action, so
        // it is either below `Quit` or scrolled out of the first screen.
        assert!(
            cancel.is_none_or(|cancel| cancel.line > quit.unwrap().line),
            "{width}x{height}\n{frame}"
        );
        assert!(
            first_unavailable_is_after_every_available(&shown),
            "{frame}"
        );
        assert!(shown[0].selected && !shown[0].unavailable, "{frame}");
        assert!(shown[0].text.contains("Open day details"), "{frame}");
    }
}

#[test]
fn first_compact_screen_shows_available_actions_first() {
    let mut picker = Picker::new(true);
    open(&mut picker, "");
    let frame = screen(&mut picker, 50, 20);
    let lines: Vec<_> = frame.lines().collect();
    let header = lines
        .iter()
        .position(|line| line.contains("CONTEXTUAL ACTIONS"))
        .unwrap();
    // Demo mode disables fetch, force refresh and watch: none may lead.
    let body = &lines[header + 1..];
    let first_disabled = body.iter().position(|line| line.contains('!'));
    let available = body
        .iter()
        .take_while(|line| !line.starts_with('╰'))
        .filter(|line| line.contains("  ") && !line.contains('!'))
        .count();
    assert!(available >= 5, "{frame}");
    assert!(
        first_disabled.is_none_or(|first| first >= 5),
        "disabled entries lead the first screen:\n{frame}"
    );
    assert!(body[0].contains("› "), "{frame}");
}

#[test]
fn filtered_query_keeps_relevance_filter_and_orders_available_first() {
    for (width, height) in SIZES {
        let mut picker = loaded_picker();
        open(&mut picker, "run");
        let frame = screen(&mut picker, width, height);
        let shown = rows(
            &frame,
            &["Run native tests", "Run both parts", "Cancel running task"],
        );
        assert_eq!(shown.len(), 3, "{width}x{height}\n{frame}");
        let labels: Vec<_> = shown
            .iter()
            .map(|row| {
                ["Run native tests", "Run both parts", "Cancel running task"]
                    .into_iter()
                    .find(|label| row.text.contains(label))
                    .unwrap()
            })
            .collect();
        // Table order inside each group; the disabled Cancel row (first in the
        // table) now trails the available ones.
        assert_eq!(
            labels,
            ["Run native tests", "Run both parts", "Cancel running task"]
        );
        assert!(!shown[0].unavailable && !shown[1].unavailable, "{frame}");
        assert!(shown[2].unavailable, "{frame}");
        assert!(shown[0].selected, "{frame}");
        assert!(!frame.contains("Open day details"), "{frame}");
    }
}

#[test]
fn disabled_entries_stay_visible_with_their_reasons() {
    let mut picker = loaded_picker();
    open(&mut picker, "cancel");
    let wide = screen(&mut picker, 100, 30);
    assert!(
        wide.contains("Cancel running task") && wide.contains("nothing to cancel"),
        "{wide}"
    );
    // The reason also survives where the row is too narrow to carry it inline.
    let compact = screen(&mut picker, 50, 20);
    assert!(
        compact.contains("Cancel running task") && compact.contains("Unavailable: nothing"),
        "{compact}"
    );

    let mut picker = Picker::new(true);
    open(&mut picker, "fetch input");
    let frame = screen(&mut picker, 100, 30);
    assert!(
        frame.contains("Fetch input") && frame.contains("demo mode"),
        "{frame}"
    );
}

#[test]
fn enter_and_click_never_run_a_disabled_entry() {
    for (width, height) in SIZES {
        let mut picker = loaded_picker();
        open(&mut picker, "cancel");
        // The only match is disabled, so it is what the initial selection lands on.
        assert!(key(&mut picker, KeyCode::Enter).is_none());
        assert!(palette_open(&picker));
        let frame = screen(&mut picker, width, height);
        assert!(click(&mut picker, &frame, "Cancel running task").is_none());
        assert!(palette_open(&picker), "{width}x{height}\n{frame}");
    }
}

#[test]
fn keyboard_navigation_reaches_the_reordered_actions() {
    let mut picker = loaded_picker();
    open(&mut picker, "run");
    // Run native tests, Run both parts, then the disabled Cancel and Rerun rows.
    assert!(selected_label(&mut picker).contains("Run native tests"));
    key(&mut picker, KeyCode::Down);
    assert!(selected_label(&mut picker).contains("Run both parts"));
    key(&mut picker, KeyCode::Down);
    assert!(selected_label(&mut picker).contains("Cancel running task"));
    assert!(key(&mut picker, KeyCode::Enter).is_none());
    assert!(palette_open(&picker));
    key(&mut picker, KeyCode::Down);
    assert!(selected_label(&mut picker).contains("Rerun last run or test"));
    key(&mut picker, KeyCode::Down);
    assert!(selected_label(&mut picker).contains("Run native tests"));
    key(&mut picker, KeyCode::Up);
    assert!(selected_label(&mut picker).contains("Rerun last run or test"));
    key(&mut picker, KeyCode::Up);
    key(&mut picker, KeyCode::Up);
    assert!(selected_label(&mut picker).contains("Run both parts"));
    assert!(matches!(
        key(&mut picker, KeyCode::Enter),
        Some(Request::Run((2025, 12), None))
    ));
    assert!(!palette_open(&picker));

    let mut picker = loaded_picker();
    open(&mut picker, "run");
    assert!(matches!(
        key(&mut picker, KeyCode::Enter),
        Some(Request::Test((2025, 12), _))
    ));
}

fn selected_label(picker: &mut Picker) -> String {
    let frame = screen(picker, 100, 30);
    // The day list behind the dialog has its own marker, on the same line.
    let selected: Vec<_> = frame
        .lines()
        .filter_map(|line| line.rsplit_once("› ").map(|(_, tail)| tail))
        .filter(|tail| {
            LABELS
                .iter()
                .chain(&["Rerun last run or test"])
                .any(|label| tail.starts_with(label))
        })
        .collect();
    assert_eq!(selected.len(), 1, "{frame}");
    selected[0].to_owned()
}

fn click(picker: &mut Picker, frame: &str, label: &str) -> Option<Request> {
    let (row, line) = frame
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(label) && line.contains('│'))
        .unwrap_or_else(|| panic!("{label} missing:\n{frame}"));
    let column = ratatui::text::Span::raw(&line[..line.find(label).unwrap()]).width();
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: u16::try_from(column).unwrap(),
        row: u16::try_from(row).unwrap(),
        modifiers: KeyModifiers::NONE,
    };
    match mouse::dispatch(
        picker,
        None,
        event,
        Instant::now() + Duration::from_secs(600),
        |_| panic!("nothing is copied"),
    ) {
        Flow::Continue(request) => request,
        Flow::Quit => panic!("unexpected quit"),
    }
}

#[test]
fn mouse_selection_hits_the_action_that_was_drawn() {
    for (width, height) in SIZES {
        let mut picker = loaded_picker();
        open(&mut picker, "");
        let frame = screen(&mut picker, width, height);
        assert!(
            matches!(
                click(&mut picker, &frame, "Run both parts"),
                Some(Request::Run((2025, 12), None))
            ),
            "{width}x{height}\n{frame}"
        );
        assert!(!palette_open(&picker));

        let mut picker = loaded_picker();
        open(&mut picker, "run");
        let frame = screen(&mut picker, width, height);
        assert!(matches!(
            click(&mut picker, &frame, "Run native tests"),
            Some(Request::Test((2025, 12), _))
        ));
    }
}
