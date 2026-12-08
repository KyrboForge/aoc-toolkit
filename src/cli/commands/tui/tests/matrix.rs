use std::collections::BTreeSet;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::super::{
    picker::{Panel, Picker},
    theme::Theme,
    view,
    work::{Account, ProjectData, Request, Update, tests::task},
};
use super::{ascii_theme, loaded_picker, press, screen, show_solver_result};
use crate::application::progress::LocalProgress;

#[test]
fn every_screen_draws_at_every_size_in_every_theme() {
    let themes = ["catppuccin", "terminal", "mono"]
        .map(|name| Theme::resolve(|key| (key == "AOC_THEME").then(|| name.into())));
    // Opening a screen yields no work, and `view::draw` returns nothing, so
    // neither navigation nor rendering can start a request.
    let screens: [(&[KeyCode], &str); 9] = [
        (&[KeyCode::Tab], "Dashboard"),
        (&[KeyCode::Tab, KeyCode::Tab], "SEASON"),
        (&[KeyCode::Char('l')], "Console"),
        (&[KeyCode::Char(',')], "Settings"),
        (&[KeyCode::Char('a')], "Support"),
        (&[KeyCode::Char(':')], "Command palette"),
        (&[KeyCode::Char('?')], "Keyboard shortcuts"),
        (&[KeyCode::Char('b')], "Bench"),
        (&[KeyCode::Char('S')], "Submit answer"),
    ];
    for theme in themes.into_iter().chain([ascii_theme()]) {
        let ascii = theme.icons.ellipsis == ".";
        for (keys, title) in screens {
            let mut picker = loaded_picker();
            picker.theme = theme;
            picker.submission.live = false;
            for &key in keys {
                assert!(press(&mut picker, key).is_none(), "{title}");
            }
            for (width, height) in [(28, 10), (80, 24), (140, 40)] {
                let frame = screen(&mut picker, width, height);
                let heading = if title == "Console" && width >= 80 {
                    "LIVE CONSOLE"
                } else {
                    title
                };
                assert!(frame.contains(heading), "{title} {width}x{height}: {frame}");
                assert!(!ascii || frame.is_ascii(), "{title}: {frame}");
            }
        }
    }
}

#[test]
fn loading_empty_failed_and_cancelled_look_different() {
    const MARKERS: [&str; 4] = [
        "Reading",
        "No registered solvers yet",
        "Fixture failed",
        "Cancelled",
    ];

    let loading = {
        let mut picker = Picker::new(false);
        let running = task(Request::Load, |_| Ok(Update::Cancelled));
        let mut terminal = Terminal::new(TestBackend::new(100, 40)).unwrap();
        terminal
            .draw(|frame| view::draw(frame, &mut picker, Some(&running)))
            .unwrap();
        let cells = &terminal.backend().buffer().content;
        cells.iter().map(ratatui::buffer::Cell::symbol).collect()
    };
    let mut empty = Picker::new(false);
    empty.apply(Ok(Update::Loaded(ProjectData {
        registered: BTreeSet::new(),
        local: LocalProgress::default(),
        account: Account::Missing,
        warning: None,
    })));
    let mut failed = Picker::new(false);
    failed.apply(Err("Fixture failed".into()));
    let mut cancelled = Picker::new(false);
    cancelled.finish_task(task(Request::Load, |_| Ok(Update::Cancelled)));

    let frames: [String; 4] = [
        loading,
        screen(&mut empty, 100, 40),
        screen(&mut failed, 100, 40),
        screen(&mut cancelled, 100, 40),
    ];
    for (index, frame) in frames.iter().enumerate() {
        for (other, marker) in MARKERS.iter().enumerate() {
            assert_eq!(frame.contains(marker), index == other, "{marker}: {frame}");
        }
    }
}

#[test]
fn support_links_are_the_three_official_pages_and_demo_opens_none() {
    let mut picker = loaded_picker();
    let mut demo = Picker::new(true);
    press(&mut picker, KeyCode::Char('a'));
    press(&mut demo, KeyCode::Char('a'));
    let mut opened = Vec::new();
    for _ in 0..3 {
        match press(&mut picker, KeyCode::Enter) {
            Some(Request::OpenUrl(url)) => opened.push(url),
            _ => panic!("Enter should open the selected link"),
        }
        assert!(press(&mut demo, KeyCode::Enter).is_none());
        press(&mut picker, KeyCode::Down);
        press(&mut demo, KeyCode::Down);
    }
    assert_eq!(
        opened,
        [
            "https://adventofcode.com",
            "https://adventofcode.com/support",
            "https://adventofcode.com/2025/sponsors",
        ]
    );
}

#[test]
fn backspace_goes_back_where_help_says_it_does() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [None, None]);
    press(&mut picker, KeyCode::Backspace);
    assert!(picker.result_view.is_none());
    for key in ['l', '?'] {
        press(&mut picker, KeyCode::Char(key));
        press(&mut picker, KeyCode::Backspace);
        assert!(picker.console.is_none() && !picker.show_help, "{key}");
    }
    picker.panel = Panel::Days;
    press(&mut picker, KeyCode::Enter);
    assert!(picker.panel == Panel::Parts);
    press(&mut picker, KeyCode::Backspace);
    assert!(picker.panel == Panel::Days);
}
