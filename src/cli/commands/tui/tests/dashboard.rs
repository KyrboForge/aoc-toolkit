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
    assert!(frame.contains("Day 12   r Run day 12"), "{frame}");
    assert!(frame.contains("Solver registered"), "{frame}");
    assert!(frame.contains("Input cached"), "{frame}");

    let columns = picker.calendar_columns.get();
    assert!(columns > 1);
    press(&mut picker, KeyCode::Right);
    assert_eq!(picker.puzzle(), Some((2025, 12)));
    press(&mut picker, KeyCode::Left);
    assert_eq!(picker.puzzle(), Some((2025, 11)));
    assert!(screen(&mut picker, 120, 40).contains("Day 11"));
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
    let titles = wide.lines().find(|line| line.contains("Part 1"));
    assert!(titles.unwrap().contains("Part 2"), "{wide}");
    for expected in [
        "Ran OK",
        "żółć 🎄",
        "second line",
        "1.00s",
        "Star earned",
        "2 Copy",
    ] {
        assert!(wide.contains(expected), "{expected}: {wide}");
    }
    assert_eq!(
        picker.copy_target(KeyCode::Char('1')),
        Some((1, "żółć 🎄\nsecond line"))
    );

    let stacked = screen(&mut picker, 60, 30);
    let titles = stacked.lines().find(|line| line.contains("Part 1"));
    assert!(!titles.unwrap().contains("Part 2"), "{stacked}");
    assert!(stacked.contains("Part 2"), "{stacked}");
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
    assert!(
        frame.contains("Part 1") && frame.contains("Cancelled") && frame.contains("STALE"),
        "{frame}"
    );
    assert!(frame.contains("kept answer"), "{frame}");

    // A failed build of one part does not drop the result of the full run.
    picker.finish_task(task(Request::Run((2025, 12), Some(2)), |_| {
        Err("synthetic compile error".into())
    }));
    press(&mut picker, KeyCode::Esc);
    let frame = screen(&mut picker, 120, 30);
    assert!(
        frame.contains("Part 2") && frame.contains("Run failed") && frame.contains("STALE"),
        "{frame}"
    );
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
            "Day 12 / P1 · Cancelled",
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
            assert!(dashboard.contains("12/12 unlocked"), "{dashboard}");
            if width >= 80 {
                assert!(workspace.contains("first"), "{workspace}");
                assert!(dashboard.contains("DECEMBER 2025"), "{dashboard}");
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

#[test]
fn season_tiles_cover_both_edition_lengths_and_use_focus_tokens() {
    use super::super::{mouse::Hit, view};
    use ratatui::{Terminal, backend::TestBackend, layout::Position, style::Modifier};

    let mut picker = Picker::new(true);
    for (count, change_edition) in [(12, false), (25, true)] {
        if change_edition {
            press(&mut picker, KeyCode::Left);
            press(&mut picker, KeyCode::Left);
        }
        press(&mut picker, KeyCode::Tab);
        let mut terminal = Terminal::new(TestBackend::new(120, 38)).unwrap();
        terminal
            .draw(|frame| view::draw(frame, &mut picker, None))
            .unwrap();
        {
            let hits = picker.mouse.hits.borrow();
            let tiles: Vec<_> = hits
                .iter()
                .filter_map(|(area, hit)| match hit {
                    Hit::Day(index) => Some((area, *index)),
                    _ => None,
                })
                .collect();
            assert_eq!(tiles.len(), count);
            for (index, (area, tile)) in tiles.into_iter().enumerate() {
                assert_eq!(tile, index);
                let top = &terminal.backend().buffer()[Position::new(area.x, area.y)];
                if Some(index) == picker.day.selected() {
                    assert_eq!(Some(top.bg), picker.theme.selection.bg);
                    assert!(top.modifier.contains(Modifier::BOLD));
                } else {
                    assert_ne!(Some(top.bg), picker.theme.selection.bg);
                }
            }
        }
        press(&mut picker, KeyCode::Tab);
    }
    press(&mut picker, KeyCode::Enter);
    let mut terminal = Terminal::new(TestBackend::new(120, 38)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, &mut picker, None))
        .unwrap();
    let hits = picker.mouse.hits.borrow();
    let focused = hits
        .iter()
        .find_map(|(area, hit)| (*hit == Hit::Part(0)).then_some(area))
        .unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(
        Some(buffer[(focused.x, focused.y)].fg),
        picker.theme.focused_border.fg
    );
}

#[test]
fn partial_verified_progress_stays_a_lower_bound() {
    let mut picker = dashboard();
    let Some(ProjectData {
        account: Account::Known { stars, .. },
        ..
    }) = &mut picker.data
    else {
        panic!("known fixture");
    };
    stars.insert(2025, StarSnapshot::new(2025, 1, vec![2, 1]).unwrap());
    let partial = screen(&mut picker, 120, 38);
    assert!(partial.contains("3+?/24"), "{partial}");
    assert!(partial.contains("1+?/12"), "{partial}");
    assert!(partial.contains("Partial snapshot"), "{partial}");
    assert!(!partial.contains('█'), "{partial}");

    let Some(ProjectData {
        account: Account::Known { stars, .. },
        ..
    }) = &mut picker.data
    else {
        panic!("known fixture");
    };
    stars.clear();
    let unknown = screen(&mut picker, 120, 38);
    assert!(
        unknown.contains("?/24") && unknown.contains("?/12"),
        "{unknown}"
    );
    assert!(
        unknown.contains("Unknown / No cached snapshot"),
        "{unknown}"
    );
    assert!(!unknown.contains('█'), "{unknown}");
}

#[test]
fn long_stale_answer_has_a_scrollable_detail_and_copies_exactly() {
    let mut picker = loaded_picker();
    let answer = format!(
        "{}\n{}\nlast line with trailing spaces  ",
        "多🎄".repeat(90),
        "an earlier line\n".repeat(16)
    );
    show_solver_result(&mut picker, 2, [Some(&answer), Some("other part")]);
    press(&mut picker, KeyCode::Esc);
    picker.finish_task(task(Request::Run((2025, 12), Some(1)), |_| {
        Ok(Update::Failed {
            target: Request::Run((2025, 12), Some(1)).target().unwrap(),
            error: "Synthetic build diagnostic".into(),
        })
    }));
    press(&mut picker, KeyCode::Esc);
    let workspace = screen(&mut picker, 120, 38);
    for expected in [
        "STALE",
        "other part",
        "d More",
        "Synthetic build diagnostic",
    ] {
        assert!(workspace.contains(expected), "{expected}: {workspace}");
    }
    assert!(picker.prefill((2025, 12), 1, None).is_none());
    assert_eq!(
        picker.copy_target(KeyCode::Char('1')),
        Some((1, answer.as_str()))
    );
    press(&mut picker, KeyCode::Char('d'));
    let first = screen(&mut picker, 50, 20);
    assert!(first.contains("Stale result"), "{first}");
    for _ in 0..15 {
        press(&mut picker, KeyCode::PageDown);
    }
    let bottom = screen(&mut picker, 50, 20);
    assert!(
        bottom.contains("last line with trailing spaces  "),
        "{bottom}"
    );
}

#[test]
fn narrow_workspace_keeps_diagnostics_and_recovery_with_retained_answers() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [Some("retained answer"), None]);
    press(&mut picker, KeyCode::Esc);
    let failed = task(Request::Run((2025, 12), Some(1)), |_| {
        Err("synthetic run error".into())
    });
    picker.task_started(&failed);
    picker.finish_task(failed);
    press(&mut picker, KeyCode::Esc);
    let frame = screen(&mut picker, 50, 20);
    for expected in [
        "retained answer",
        "STALE",
        "synthetic run error",
        "Logs",
        "Retry",
    ] {
        assert!(frame.contains(expected), "{expected}: {frame}");
    }
}

#[test]
fn standard_dashboard_fits_three_row_tiles_and_recent_activity() {
    use super::super::{mouse::Hit, view};
    use ratatui::{Terminal, backend::TestBackend};

    let mut picker = Picker::new(true);
    press(&mut picker, KeyCode::Tab);
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, &mut picker, None))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let activity = buffer
        .content
        .chunks_exact(usize::from(buffer.area.width))
        .any(|row| {
            row.iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
                .contains("Day 07 / P2 · Ran OK")
        });
    assert!(activity, "recent activity must fit below the calendar");
    assert!(
        picker
            .mouse
            .hits
            .borrow()
            .iter()
            .any(|(area, hit)| { matches!(hit, Hit::Day(_)) && area.height == 3 })
    );
}

#[test]
fn dashboard_counts_only_unlocked_days_and_combines_local_and_verified_completion() {
    use crate::application::{
        progress::{DayAvailability, SolverRegistration},
        run::PartStatus,
    };

    let mut picker = dashboard();
    let Some(ProjectData {
        account: Account::Known { stars, .. },
        ..
    }) = &mut picker.data
    else {
        panic!("known fixture");
    };
    stars.insert(
        2025,
        StarSnapshot::new(2025, 1, vec![2, 1, 1, 0, 0, 0]).unwrap(),
    );
    for day in &mut picker.days {
        day.availability = if day.day <= 6 {
            DayAvailability::Unlocked
        } else {
            DayAvailability::Locked
        };
        day.registration = if matches!(day.day, 5 | 6 | 8) {
            SolverRegistration::Unregistered
        } else {
            SolverRegistration::Registered
        };
        day.part_one = (day.day == 4).then_some(PartStatus::Succeeded);
        day.part_two = (day.day == 2).then_some(PartStatus::Succeeded);
    }
    let wide = screen(&mut picker, 120, 38);
    assert!(wide.contains("2 unfinished · 2 unregistered"), "{wide}");
    assert!(wide.contains("6/12 unlocked"), "{wide}");
    picker.theme = super::ascii_theme();
    let compact = screen(&mut picker, 50, 20);
    assert!(
        compact.contains("2 unfinished . 2 unregistered"),
        "{compact}"
    );
    assert!(compact.contains("6/12 unlocked"), "{compact}");
}

#[test]
fn dashboard_puts_the_selected_action_before_progress_at_every_size() {
    let mut picker = dashboard();
    for (width, height) in [(50, 20), (80, 24), (100, 30), (120, 38), (200, 50)] {
        let frame = screen(&mut picker, width, height);
        let row = |text| frame.lines().position(|line| line.contains(text)).unwrap();
        assert!(row("r Run day 12") < row("VERIFIED STARS"), "{frame}");
        for label in [
            "12/24",
            "0/12",
            "Days run 0",
            "11 unregistered",
            "1 unfinished",
        ] {
            assert!(frame.contains(label), "{width}x{height}: {label}\n{frame}");
        }
        let footer = frame.lines().last().unwrap();
        for label in ["r Run day 12", "? Help", ": Actions", "Arrows Day"] {
            assert!(footer.contains(label), "{width}x{height}: {label}\n{frame}");
        }
        assert_eq!(footer.contains("Tab Puzzles"), width >= 80, "{footer}");
        assert!(
            !footer.contains("Benchmark") && !footer.contains("Sync"),
            "{footer}"
        );
    }
}

#[test]
fn dashboard_recommends_only_actions_supported_by_the_selected_day() {
    use crate::application::progress::DayAvailability;

    let mut picker = dashboard();
    let cached = screen(&mut picker, 50, 20);
    assert!(cached.contains("r Run day 12"), "{cached}");
    assert!(matches!(
        press(&mut picker, KeyCode::Char('r')),
        Some(Request::Run((2025, 12), None))
    ));

    let Account::Known { inputs, .. } = &mut picker.data.as_mut().unwrap().account else {
        panic!("known fixture");
    };
    inputs.insert((2025, 12), false);
    let uncached = screen(&mut picker, 50, 20);
    assert!(uncached.contains("f Fetch day 12"), "{uncached}");
    assert!(matches!(
        press(&mut picker, KeyCode::Char('f')),
        Some(Request::Fetch {
            puzzle: (2025, 12),
            force: false
        })
    ));

    picker.data.as_mut().unwrap().account = Account::Missing;
    let missing = screen(&mut picker, 50, 20);
    assert!(missing.contains("o Read day 12"), "{missing}");
    assert!(missing.contains("Session missing"), "{missing}");
    assert!(!missing.contains("f Fetch day"), "{missing}");
    assert!(matches!(
        press(&mut picker, KeyCode::Char('o')),
        Some(Request::Open((2025, 12)))
    ));

    press(&mut picker, KeyCode::Left);
    let new = screen(&mut picker, 50, 20);
    assert!(new.contains("n Create day 11"), "{new}");
    assert!(press(&mut picker, KeyCode::Char('n')).is_none());
    assert!(picker.confirm_create);
    assert!(press(&mut picker, KeyCode::Enter).is_none());
    assert!(!picker.confirm_create && picker.is_dashboard());

    picker.days[10].availability = DayAvailability::Locked;
    let locked = screen(&mut picker, 50, 20);
    assert!(
        locked.contains("Enter Open day 11") && locked.contains("Locked"),
        "{locked}"
    );
    assert!(press(&mut picker, KeyCode::Enter).is_none());
    assert!(!picker.is_dashboard() && picker.overlay.is_none());
}

#[test]
fn demo_dashboard_offers_navigation_without_project_actions() {
    let mut picker = Picker::new(true);
    press(&mut picker, KeyCode::Tab);
    let frame = screen(&mut picker, 50, 20);
    assert!(frame.contains("Offline"), "{frame}");
    assert!(frame.contains("Enter Open day 08"), "{frame}");
    assert!(frame.lines().last().unwrap().contains(": Actions"));
    assert!(press(&mut picker, KeyCode::Enter).is_none());
    assert!(!picker.is_dashboard());
}

#[test]
fn dashboard_footer_adapts_by_width_and_help_lists_every_shortcut() {
    let mut picker = dashboard();
    for (width, enter, tab, quit) in [
        (50, false, false, false),
        (80, true, true, false),
        (100, true, true, true),
        (120, true, true, true),
    ] {
        let footer = screen(&mut picker, width, 30);
        let footer = footer.lines().last().unwrap();
        for label in ["r Run day 12", "? Help", ": Actions"] {
            assert!(footer.contains(label), "{width}: {footer}");
        }
        assert_eq!(footer.contains("Enter Details"), enter, "{footer}");
        assert_eq!(footer.contains("Tab Puzzles"), tab, "{footer}");
        assert_eq!(footer.contains("q Quit"), quit, "{footer}");
    }

    press(&mut picker, KeyCode::Char('?'));
    let mut help = String::new();
    for _ in 0..20 {
        help += &screen(&mut picker, 100, 30);
        press(&mut picker, KeyCode::PageDown);
    }
    for shortcut in [
        "? Help",
        "Ctrl+K / : Actions",
        ", Settings",
        "a Support AoC",
        "Shift+Tab",
        "b Open benchmark workspace",
        "PgUp / PgDn Scroll warnings",
        "T Last test result",
        "F Refresh input",
        "u Reload project",
        "s Sync stars",
        "R Rerun",
        "c Copy answer",
        "W Watch",
        "D Open watched result",
        "l Console",
        "S Submit review",
        "H History",
        "x Cancel task",
        "q / Ctrl+C Quit",
    ] {
        assert!(help.contains(shortcut), "{shortcut}");
    }
}

/// A synthetic 25-day edition: days 1-10 registered, 1-5 fully starred.
fn full_edition() -> Picker {
    let mut picker = Picker::new(false);
    picker.year = 2024;
    let stars = (1..=25).map(|day| if day <= 5 { 2 } else { 0 }).collect();
    picker.apply(Ok(Update::Loaded(ProjectData {
        registered: (1..=10).map(|day| (2024, day)).collect(),
        local: LocalProgress::default(),
        account: Account::Known {
            inputs: BTreeMap::new(),
            stars: BTreeMap::from([(2024, StarSnapshot::new(2024, 1, stars).unwrap())]),
        },
        warning: None,
    })));
    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Tab);
    picker
}

#[test]
fn compact_dashboard_shows_counts_and_the_selected_day_at_the_edges() {
    for (key, day) in [(KeyCode::Right, 25), (KeyCode::Left, 1)] {
        let mut picker = full_edition();
        for _ in 0..30 {
            press(&mut picker, key);
        }
        assert_eq!(picker.puzzle(), Some((2024, day)));
        let frame = screen(&mut picker, 50, 20);
        assert!(
            frame.contains("5 unfinished · 15 unregistered"),
            "day {day}\n{frame}"
        );
        assert!(
            frame.contains(&format!("› {day:02}")) || frame.contains(&format!("›{day:02}")),
            "day {day} is marked and in view\n{frame}"
        );
    }
}
