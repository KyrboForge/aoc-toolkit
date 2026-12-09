use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend, layout::Position, text::Span};

use super::super::{
    Flow,
    mouse::{self, Hit},
    picker::{Overlay, Panel, Picker},
    settings::ThemeChoice,
    view,
    work::{Request, Task, Update, tests::task},
};
use super::{loaded_picker, press, screen};

fn event(kind: MouseEventKind, (column, row): (u16, u16)) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn send(
    picker: &mut Picker,
    running: Option<&Task>,
    event: MouseEvent,
    at: Instant,
) -> Option<Request> {
    match mouse::dispatch(picker, running, event, at, |_| panic!("nothing is copied")) {
        Flow::Continue(request) => request,
        Flow::Quit => panic!("unexpected quit"),
    }
}

/// A single click, far enough from any earlier one not to be a double-click.
fn click(picker: &mut Picker, running: Option<&Task>, position: (u16, u16)) -> Option<Request> {
    static CLICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let nth = CLICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let at = Instant::now() + Duration::from_secs(nth);
    let down = event(MouseEventKind::Down(MouseButton::Left), position);
    send(picker, running, down, at)
}

fn wheel(picker: &mut Picker, kind: MouseEventKind) {
    assert!(send(picker, None, event(kind, (0, 0)), Instant::now()).is_none());
}

/// Position of `needle` in the rendered screen.
fn find(frame: &str, needle: &str) -> (u16, u16) {
    frame
        .lines()
        .enumerate()
        .find_map(|(row, line)| {
            let column = Span::raw(&line[..line.find(needle)?]).width();
            Some((u16::try_from(column).ok()?, u16::try_from(row).ok()?))
        })
        .unwrap_or_else(|| panic!("{needle} is not on screen:\n{frame}"))
}

fn hits(picker: &Picker) -> Vec<Hit> {
    picker
        .mouse
        .hits
        .borrow()
        .iter()
        .map(|&(_, hit)| hit)
        .collect()
}

fn selected_day(picker: &Picker) -> usize {
    picker.puzzle().unwrap().1
}

#[test]
fn tabs_switch_screens_and_the_active_one_is_inert() {
    for width in [60, 120] {
        let mut picker = loaded_picker();
        let frame = screen(&mut picker, width, 30);
        click(&mut picker, None, find(&frame, "Puzzles"));
        assert!(!picker.is_dashboard());
        click(&mut picker, None, find(&frame, "Dashboard"));
        assert!(picker.is_dashboard(), "{frame}");
        let frame = screen(&mut picker, width, 30);
        click(&mut picker, None, find(&frame, "Puzzles"));
        assert!(!picker.is_dashboard(), "{frame}");
    }
}

#[test]
fn benchmark_tabs_and_rows_select_through_the_drawn_regions() {
    use super::super::benchmark::{BenchmarkTab, config::RunFocus};

    let mut picker = Picker::new(true);
    for _ in 0..4 {
        press(&mut picker, KeyCode::Down);
    }
    let frame = screen(&mut picker, 100, 28);
    assert!(click(&mut picker, None, find(&frame, "Benchmark")).is_none());
    assert!(picker.benchmark.open);
    let puzzle = picker.benchmark.puzzle;
    let frame = screen(&mut picker, 100, 28);
    assert!(click(&mut picker, None, find(&frame, "Iterations:")).is_none());
    assert_eq!(picker.benchmark.run_focus, RunFocus::Iterations);
    assert!(click(&mut picker, None, find(&frame, "History")).is_none());
    assert_eq!(picker.benchmark.tab, BenchmarkTab::History);
    screen(&mut picker, 100, 28);
    let area = picker
        .mouse
        .hits
        .borrow()
        .iter()
        .find_map(|&(area, hit)| (hit == Hit::BenchmarkHistory(1)).then_some(area))
        .unwrap();
    assert!(click(&mut picker, None, (area.x, area.y)).is_none());
    assert_eq!(picker.benchmark.history.list_state.selected(), Some(1));
    assert_eq!(picker.benchmark.tab, BenchmarkTab::History);
    assert_eq!(picker.benchmark.puzzle, puzzle);

    let compact = screen(&mut picker, 50, 20);
    assert!(!compact.contains("COMPARABILITY"), "{compact}");
    let first = picker
        .mouse
        .hits
        .borrow()
        .iter()
        .find_map(|&(area, hit)| (hit == Hit::BenchmarkHistory(0)).then_some(area))
        .unwrap();
    assert_ne!(area, first);
    assert!(click(&mut picker, None, (first.x, first.y)).is_none());
    assert_eq!(picker.benchmark.history.list_state.selected(), Some(0));
}

#[test]
fn benchmark_navigation_preserves_the_active_run_and_watch_targets() {
    use super::super::watch::Watch;

    let mut picker = loaded_picker();
    let watched = Request::Run((2025, 12), Some(2)).target().unwrap();
    picker.watch = Some(Watch::new(watched));
    let running = task(Request::Run((2025, 12), Some(1)), |_| Ok(Update::Cancelled));
    let active = running.request.target().unwrap();
    picker.task_started(&running);
    let mut terminal = Terminal::new(TestBackend::new(100, 26)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, &mut picker, Some(&running)))
        .unwrap();
    let area = picker
        .mouse
        .hits
        .borrow()
        .iter()
        .find_map(|&(area, hit)| (hit == Hit::Key(KeyCode::Char('b'))).then_some(area))
        .unwrap();
    assert!(click(&mut picker, Some(&running), (area.x, area.y)).is_none());
    assert!(picker.benchmark.open);
    assert_eq!(picker.last_target, Some(active));
    assert_eq!(picker.watch.as_ref().unwrap().target, watched);
    assert!(!running.is_cancelled());
    picker.finish_task(running);
}

#[test]
fn support_link_click_matches_enter() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Char('a'));
    let frame = screen(&mut picker, 80, 24);
    assert!(matches!(
        click(&mut picker, None, find(&frame, "https://adventofcode.com/support")),
        Some(Request::OpenUrl(url)) if url == "https://adventofcode.com/support"
    ));
    assert!(matches!(
        press(&mut picker, KeyCode::Enter),
        Some(Request::OpenUrl(url)) if url == "https://adventofcode.com/support"
    ));
}

#[test]
fn calendar_cells_select_the_drawn_day_at_every_size() {
    for (width, height) in [(40, 24), (80, 30), (160, 45)] {
        let mut picker = loaded_picker();
        press(&mut picker, KeyCode::Tab);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| view::draw(frame, &mut picker, None))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        let cells: Vec<_> = picker
            .mouse
            .hits
            .borrow()
            .iter()
            .filter_map(|&(area, hit)| match hit {
                Hit::Day(index) => Some((area, index)),
                _ => None,
            })
            .collect();
        assert_eq!(cells.len(), picker.days.len(), "{width}x{height}");
        for &(area, index) in &cells {
            let text: String = (area.x..area.right())
                .map(|x| buffer[Position::new(x, area.y)].symbol())
                .collect();
            assert!(
                text.contains(&format!("{:02}", picker.days[index].day)),
                "{text}"
            );
        }
        let (area, index) = cells[2];
        assert!(click(&mut picker, None, (area.x + 1, area.y)).is_none());
        assert_eq!(picker.day.selected(), Some(index));
        assert!(picker.is_dashboard());
    }
}

#[test]
fn rows_select_without_running() {
    for width in [60, 100] {
        let mut picker = loaded_picker();
        let frame = screen(&mut picker, width, 30);
        assert!(click(&mut picker, None, find(&frame, "10  No solver")).is_none());
        assert_eq!(selected_day(&picker), 10);
        press(&mut picker, KeyCode::Enter);
        let frame = screen(&mut picker, width, 30);
        assert!(click(&mut picker, None, find(&frame, "Part 2 ")).is_none());
        assert!(picker.panel == Panel::Parts);
        assert_eq!(picker.part.selected(), Some(1));
    }
}

#[test]
fn footer_button_runs_once_on_a_double_click() {
    let mut picker = loaded_picker();
    let frame = screen(&mut picker, 100, 30);
    let down = event(
        MouseEventKind::Down(MouseButton::Left),
        find(&frame, "r Run both"),
    );
    let first = Instant::now();
    assert!(matches!(
        send(&mut picker, None, down, first),
        Some(Request::Run((2025, 12), None))
    ));
    let second = first + Duration::from_millis(150);
    assert!(send(&mut picker, None, down, second).is_none());
    let later = second + Duration::from_secs(1);
    assert!(send(&mut picker, None, down, later).is_some());
}

#[test]
fn clicks_during_a_task_leave_it_and_its_target_alone() {
    let mut picker = loaded_picker();
    let frame = screen(&mut picker, 100, 30);
    let run = find(&frame, "r Run both");
    let running = task(Request::Run((2025, 12), None), |_| {
        Ok(Update::Notice("done"))
    });
    // Both the stale position and the redrawn screen start nothing.
    assert!(click(&mut picker, Some(&running), run).is_none());
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, &mut picker, Some(&running)))
        .unwrap();
    assert!(!hits(&picker).contains(&Hit::Key(KeyCode::Char('r'))));
    assert!(click(&mut picker, Some(&running), find(&frame, "10  No solver")).is_none());
    assert!(!running.is_cancelled());
    assert!(matches!(running.request, Request::Run((2025, 12), None)));
}

#[test]
fn benchmark_run_chip_dispatches_the_same_request_as_enter() {
    for (width, height) in [(50, 20), (100, 30)] {
        let mut picker = loaded_picker();
        press(&mut picker, KeyCode::Char('b'));
        let frame = screen(&mut picker, width, height);
        assert!(matches!(
            click(&mut picker, None, find(&frame, "Run benchmark")),
            Some(Request::Benchmark(_))
        ));
    }
}

#[test]
fn palette_rows_run_like_enter_and_cover_what_is_below() {
    let mut picker = loaded_picker();
    for (width, height) in [(50, 20), (100, 40)] {
        press(&mut picker, KeyCode::Char(':'));
        let frame = screen(&mut picker, width, height);
        assert!(
            frame
                .lines()
                .any(|line| line.contains("Search actions:") && line.contains("Esc Close")),
            "{frame}"
        );
        assert!(frame.contains("nothing to cancel"), "{frame}");
        assert!(
            hits(&picker)
                .iter()
                .all(|hit| matches!(hit, Hit::Palette(_) | Hit::Key(KeyCode::Esc))),
            "{:?}",
            hits(&picker)
        );
        assert!(matches!(
            click(&mut picker, None, find(&frame, "Run native tests")),
            Some(Request::Test((2025, 12), _))
        ));
        assert!(picker.overlay.is_none());
    }
}

#[test]
fn settings_rows_change_and_turning_mouse_off_stops_input() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Char(','));
    let frame = screen(&mut picker, 80, 24);
    click(&mut picker, None, find(&frame, "◀ auto ▶"));
    assert_ne!(picker.settings.saved.theme, ThemeChoice::Auto);
    click(&mut picker, None, find(&frame, "Mouse "));
    assert!(!picker.settings.saved.mouse);
    assert!(matches!(picker.overlay, Some(Overlay::Settings(3))));
    click(&mut picker, None, find(&frame, "Mouse "));
    click(&mut picker, None, find(&frame, "Esc Back"));
    wheel(&mut picker, MouseEventKind::ScrollUp);
    assert!(!picker.settings.saved.mouse);
    assert!(matches!(picker.overlay, Some(Overlay::Settings(3))));
}

#[test]
fn wheel_acts_like_up_and_down() {
    let mut picker = loaded_picker();
    wheel(&mut picker, MouseEventKind::ScrollUp);
    assert_eq!(selected_day(&picker), 11);
    wheel(&mut picker, MouseEventKind::ScrollDown);
    assert_eq!(selected_day(&picker), 12);
    press(&mut picker, KeyCode::Char('?'));
    wheel(&mut picker, MouseEventKind::ScrollDown);
    assert_eq!(picker.help_scroll, 1);
}

#[test]
fn new_solver_confirmation_is_keyboard_only() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Up);
    press(&mut picker, KeyCode::Char('n'));
    let frame = screen(&mut picker, 80, 24);
    assert_eq!(hits(&picker), [Hit::Key(KeyCode::Esc)]);
    assert!(click(&mut picker, None, find(&frame, "y Create")).is_none());
    wheel(&mut picker, MouseEventKind::ScrollDown);
    assert!(picker.confirm_create);
    click(&mut picker, None, find(&frame, "Esc Back"));
    assert!(!picker.confirm_create);
}

#[test]
fn only_clicks_and_wheel_are_worth_a_redraw() {
    for kind in [
        MouseEventKind::Moved,
        MouseEventKind::Drag(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
        MouseEventKind::Down(MouseButton::Right),
    ] {
        assert!(mouse::is_noise(&Event::Mouse(event(kind, (0, 0)))));
    }
    for kind in [
        MouseEventKind::ScrollUp,
        MouseEventKind::Down(MouseButton::Left),
    ] {
        assert!(!mouse::is_noise(&Event::Mouse(event(kind, (0, 0)))));
    }
}

#[test]
fn resizing_replaces_day_and_chip_hit_rectangles() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Tab);
    let mut terminal = Terminal::new(TestBackend::new(120, 38)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, &mut picker, None))
        .unwrap();
    let area_for = |picker: &Picker, hit| {
        picker
            .mouse
            .hits
            .borrow()
            .iter()
            .find_map(|&(area, item)| (item == hit).then_some(area))
            .unwrap()
    };
    let wide_day = area_for(&picker, Hit::Day(11));
    let wide_tab = area_for(&picker, Hit::Key(KeyCode::Tab));
    terminal.backend_mut().resize(50, 20);
    terminal
        .draw(|frame| view::draw(frame, &mut picker, None))
        .unwrap();
    let compact_day = area_for(&picker, Hit::Day(11));
    let compact_tab = area_for(&picker, Hit::Key(KeyCode::Tab));
    assert_ne!(wide_day, compact_day);
    assert_ne!(wide_tab, compact_tab);
    assert!(
        picker
            .mouse
            .hits
            .borrow()
            .iter()
            .all(|(area, _)| area.right() <= 50 && area.bottom() <= 20)
    );
    assert!(click(&mut picker, None, (compact_day.x, compact_day.y)).is_none());
    assert_eq!(picker.puzzle(), Some((2025, 12)));
    assert!(picker.is_dashboard());
    assert!(click(&mut picker, None, (compact_tab.x, compact_tab.y)).is_none());
    assert!(!picker.is_dashboard());
}

#[test]
fn palette_action_hit_regions_follow_resized_rows() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Char(':'));
    let wide = screen(&mut picker, 120, 38);
    let old = find(&wide, "Open day details");
    let compact = screen(&mut picker, 50, 20);
    let current = find(&compact, "Open day details");
    assert_ne!(old, current);
    let cancelled = find(&compact, "Cancel running task");
    assert!(click(&mut picker, None, cancelled).is_none());
    assert!(matches!(picker.overlay, Some(Overlay::Palette(_))));
    assert!(click(&mut picker, None, current).is_none());
    assert!(picker.overlay.is_none());
    assert!(picker.panel == Panel::Parts);
}

#[test]
fn benchmark_config_hit_regions_follow_wide_results_and_compact_form() {
    use super::super::benchmark::config::RunFocus;

    let mut picker = Picker::new(true);
    picker.benchmark.open_for((2026, 12), Some(2));
    press(&mut picker, KeyCode::Enter);
    let wide = screen(&mut picker, 120, 38);
    let large_warmup = find(&wide, "Warmup [10]");
    let large_iterations = find(&wide, "Iterations [100]");
    assert_eq!(large_warmup.1, large_iterations.1);
    assert_ne!(large_warmup.0, large_iterations.0);
    assert!(click(&mut picker, None, large_warmup).is_none());
    assert_eq!(picker.benchmark.run_focus, RunFocus::Warmup);

    let compact = screen(&mut picker, 50, 20);
    let compact_iterations = find(&compact, "Iterations [100]");
    assert_ne!(large_iterations, compact_iterations);
    assert!(click(&mut picker, None, compact_iterations).is_none());
    assert_eq!(picker.benchmark.run_focus, RunFocus::Iterations);

    let wide = screen(&mut picker, 120, 38);
    assert!(wide.contains("› Iterations [100]"), "{wide}");
    press(&mut picker, KeyCode::Char('e'));
    let editing = screen(&mut picker, 120, 38);
    assert!(
        editing.contains("› Iterations: [100] [editing]"),
        "{editing}"
    );
    assert!(
        !hits(&picker)
            .iter()
            .any(|hit| matches!(hit, Hit::BenchmarkFocus(_)))
    );
}

#[test]
fn dashboard_primary_and_footer_chips_dispatch_at_compact_size() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Tab);
    let frame = screen(&mut picker, 50, 20);
    assert!(matches!(
        click(&mut picker, None, find(&frame, "r Run day 12")),
        Some(Request::Run((2025, 12), None))
    ));
    let footer = frame.lines().last().unwrap();
    let at = |label| (find(footer, label).0, 19);
    assert!(click(&mut picker, None, at("r Run day 12")).is_some());
    click(&mut picker, None, at("? Help"));
    assert!(picker.show_help);
    press(&mut picker, KeyCode::Esc);
    screen(&mut picker, 50, 20);
    click(&mut picker, None, at(": Actions"));
    assert!(matches!(picker.overlay, Some(Overlay::Palette(_))));
}

#[test]
fn dashboard_create_chip_opens_a_keyboard_only_confirmation() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Tab);
    press(&mut picker, KeyCode::Left);
    let frame = screen(&mut picker, 50, 20);
    assert!(click(&mut picker, None, find(&frame, "n Create day 11")).is_none());
    let confirmation = screen(&mut picker, 50, 20);
    assert!(confirmation.contains("Create solver for 2025 / Day 11?"));
    assert!(click(&mut picker, None, find(&confirmation, "y Create")).is_none());
    assert!(picker.confirm_create);
    assert!(matches!(
        press(&mut picker, KeyCode::Char('y')),
        Some(Request::Create((2025, 11)))
    ));
}
