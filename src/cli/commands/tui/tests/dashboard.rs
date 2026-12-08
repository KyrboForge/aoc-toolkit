use std::collections::{BTreeMap, BTreeSet};

use crossterm::event::KeyCode;

use crate::application::progress::{LocalProgress, StarSnapshot};

use super::super::{
    picker::{Outcome, Panel, Picker},
    theme::Theme,
    work::{Account, ProjectData, Request, Update, tests::task},
};
use super::{loaded_picker, press, screen, show_solver_result};

fn dashboard() -> Picker {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Tab);
    picker
}

#[test]
fn calendar_selection_is_shared_with_the_workspace() {
    let mut picker = dashboard();
    assert_eq!(picker.puzzle(), Some((2025, 12)));
    let frame = screen(&mut picker, 120, 40);
    assert!(frame.contains("Latest puzzle Day 12"), "{frame}");
    assert!(frame.contains("Registered 1 · Unregistered 11"), "{frame}");
    assert!(frame.contains("Unfinished 1 · Input cached"), "{frame}");

    let columns = picker.calendar_columns.get();
    assert!(columns > 1);
    press(&mut picker, KeyCode::Right);
    assert_eq!(picker.puzzle(), Some((2025, 12)));
    press(&mut picker, KeyCode::Left);
    assert_eq!(picker.puzzle(), Some((2025, 11)));
    assert!(screen(&mut picker, 120, 40).contains("Selected Day 11"));
    assert!(press(&mut picker, KeyCode::Char('r')).is_none());
    press(&mut picker, KeyCode::Right);
    assert!(matches!(
        press(&mut picker, KeyCode::Char('r')),
        Some(Request::Run((2025, 12), None))
    ));

    press(&mut picker, KeyCode::Left);
    press(&mut picker, KeyCode::Enter);
    assert!(!picker.is_dashboard());
    assert!(picker.panel == Panel::Days);
    assert_eq!(picker.puzzle(), Some((2025, 11)));
}

#[test]
fn dashboard_quick_create_asks_for_confirmation() {
    let mut picker = dashboard();
    press(&mut picker, KeyCode::Left);
    assert!(press(&mut picker, KeyCode::Char('n')).is_none());
    let frame = screen(&mut picker, 80, 24);
    assert!(
        frame.contains("Create solver for 2025 / Day 11?"),
        "{frame}"
    );
    assert!(matches!(
        press(&mut picker, KeyCode::Char('y')),
        Some(Request::Create((2025, 11)))
    ));
}

#[test]
fn result_cards_keep_answers_intact_and_copyable() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [Some("żółć 🎄\nsecond line"), Some("42")]);
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, KeyCode::Enter);

    let wide = screen(&mut picker, 120, 30);
    let titles = wide.lines().find(|line| line.contains("Part 1 · Ran OK"));
    assert!(titles.unwrap().contains("Part 2 · Ran OK"), "{wide}");
    for expected in ["żółć 🎄", "second line", "1.00s", "Star earned", "2 Copy"] {
        assert!(wide.contains(expected), "{expected}: {wide}");
    }
    assert_eq!(
        picker.copy_target(KeyCode::Char('1')),
        Some((1, "żółć 🎄\nsecond line"))
    );

    let stacked = screen(&mut picker, 60, 30);
    let titles = stacked
        .lines()
        .find(|line| line.contains("Part 1 · Ran OK"));
    assert!(!titles.unwrap().contains("Part 2"), "{stacked}");
    assert!(stacked.contains("Part 2 · Ran OK"), "{stacked}");
}

#[test]
fn cancelled_and_failed_attempts_keep_earlier_results_in_a_bounded_history() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [Some("kept answer"), None]);
    press(&mut picker, KeyCode::Esc);
    picker.finish_task(task(Request::Run((2025, 12), None), |_| {
        Ok(Update::Cancelled)
    }));
    let frame = screen(&mut picker, 120, 30);
    assert!(frame.contains("Part 1 · Cancelled"), "{frame}");
    assert!(frame.contains("kept answer"), "{frame}");

    // A failed build of one part does not drop the result of the full run.
    picker.finish_task(task(Request::Run((2025, 12), Some(2)), |_| {
        Err("synthetic compile error".into())
    }));
    press(&mut picker, KeyCode::Esc);
    let frame = screen(&mut picker, 120, 30);
    assert!(frame.contains("Part 2 · Run failed"), "{frame}");
    assert!(frame.contains("kept answer"), "{frame}");

    for _ in 0..8 {
        show_solver_result(&mut picker, 2, [None, None]);
    }
    assert_eq!(picker.history.len(), 5);
    assert_eq!(picker.history[0].1, Outcome::RanOk);
}

#[test]
fn compact_dashboard_scrolls_warnings_without_moving_the_calendar() {
    let mut picker = loaded_picker();
    let data = picker.data.as_mut().unwrap();
    data.warning = Some(format!(
        "Project warning {} end of project warning",
        "detail ".repeat(9)
    ));
    press(&mut picker, KeyCode::Tab);
    let puzzle = picker.puzzle();
    assert!(screen(&mut picker, 28, 10).contains("Project warning"));
    let mut found = false;
    for _ in 0..10 {
        press(&mut picker, KeyCode::PageDown);
        found |= screen(&mut picker, 28, 10).contains("end of project warning");
    }
    assert!(found, "the whole warning must be reachable");
    assert_eq!(picker.puzzle(), puzzle);
}

#[test]
fn compact_result_labels_retained_answers_and_scrolls_diagnostics() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [Some("retained answer"), None]);
    press(&mut picker, KeyCode::Esc);
    picker.finish_task(task(Request::Run((2025, 12), Some(1)), |_| {
        Err("synthetic run error\nend of diagnostics".into())
    }));
    picker.copy_feedback(1, true);
    assert_eq!(picker.notice, "Copied stale part 1 answer");
    let initial = screen(&mut picker, 28, 10);
    assert!(initial.contains("synthetic run error"), "{initial}");
    let rows = (0..10)
        .map(|_| {
            press(&mut picker, KeyCode::Down);
            screen(&mut picker, 28, 10)
        })
        .collect::<String>();
    assert!(rows.contains("Stale result"), "{rows}");
    assert!(rows.contains("retained answer"), "{rows}");
}

#[test]
fn compact_benchmark_failure_exposes_diagnostics_without_a_prior_result() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Char('b'));
    picker.apply(Ok(Update::BenchmarkFailed(format!(
        "synthetic benchmark error\n{}\nlast detail",
        "detail\n".repeat(12),
    ))));
    let initial = screen(&mut picker, 28, 10);
    assert!(initial.contains("Benchmark failed"), "{initial}");
    for _ in 0..4 {
        press(&mut picker, KeyCode::PageDown);
    }
    let end = screen(&mut picker, 28, 10);
    assert!(end.contains("last detail"), "{end}");
}

#[test]
fn dashboard_shows_recent_executions_and_warnings() {
    let mut picker = Picker::new(false);
    picker.year = 2025;
    let snapshot = StarSnapshot::new(2025, 1, vec![0; 12])
        .unwrap()
        .without_confirmations();
    picker.apply(Ok(Update::Loaded(ProjectData {
        registered: BTreeSet::from([(2025, 12)]),
        local: LocalProgress::default(),
        account: Account::Known {
            inputs: BTreeMap::new(),
            stars: BTreeMap::from([(2025, snapshot)]),
        },
        warning: Some("synthetic project warning".into()),
    })));
    picker.finish_task(task(Request::Run((2025, 12), Some(1)), |_| {
        Ok(Update::Cancelled)
    }));
    for (width, height) in [(80, 30), (120, 30)] {
        let frame = screen(&mut picker, width, height);
        for expected in [
            "! synthetic project warning",
            "! Star confirmations",
            "2025-12 P1 · Cancelled",
        ] {
            assert!(frame.contains(expected), "{expected}: {frame}");
        }
    }
}

#[test]
fn dashboard_and_workspace_fit_every_size_and_theme() {
    for (key, value) in [
        ("AOC_THEME", "catppuccin"),
        ("AOC_THEME", "terminal"),
        ("AOC_THEME", "mono"),
        ("AOC_ICONS", "ascii"),
    ] {
        let mut picker = loaded_picker();
        picker.theme = Theme::resolve(|name| (name == key).then(|| value.into()));
        show_solver_result(&mut picker, 2, [Some("first"), Some("second")]);
        press(&mut picker, KeyCode::Esc);
        for (width, height) in [(28, 10), (60, 20), (80, 24), (140, 40)] {
            let workspace = screen(&mut picker, width, height);
            press(&mut picker, KeyCode::Tab);
            let dashboard = screen(&mut picker, width, height);
            press(&mut picker, KeyCode::Tab);
            assert!(dashboard.contains("Day 12"), "{dashboard}");
            if width >= 80 {
                assert!(workspace.contains("first"), "{workspace}");
                assert!(dashboard.contains("Season calendar"), "{dashboard}");
            }
            if value == "ascii" {
                assert!(workspace.is_ascii(), "{workspace}");
                assert!(dashboard.is_ascii(), "{dashboard}");
            }
        }
    }
}

#[test]
fn dashboard_marks_unknown_stars_and_syncs_the_shown_year() {
    let mut picker = dashboard();
    picker.year = 2015;
    let frame = screen(&mut picker, 120, 30);
    assert!(frame.contains("?/"), "{frame}");
    assert!(matches!(
        press(&mut picker, KeyCode::Char('s')),
        Some(Request::Sync(2015))
    ));
}
