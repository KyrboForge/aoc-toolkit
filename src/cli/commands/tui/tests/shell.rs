use std::collections::BTreeMap;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

use super::super::{
    Flow, dispatch_key,
    picker::{Overlay, Picker},
    settings::{IconChoice, Settings, ThemeChoice},
    view,
    work::{Request, Task, Update, tests::task},
};
use super::{ascii_theme, loaded_picker, press, screen};

fn send(picker: &mut Picker, running: Option<&Task>, key: impl Into<KeyEvent>) -> Flow {
    dispatch_key(picker, running, key.into(), |_| {
        panic!("nothing should be copied")
    })
}

fn request(flow: Flow) -> Option<Request> {
    match flow {
        Flow::Continue(request) => request,
        Flow::Quit => panic!("unexpected quit"),
    }
}

fn type_text(picker: &mut Picker, running: Option<&Task>, text: &str) {
    for ch in text.chars() {
        assert!(request(send(picker, running, KeyCode::Char(ch))).is_none());
    }
}

fn control(ch: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL)
}

#[test]
fn palette_runs_the_same_request_as_the_key() {
    for open in [control('k'), KeyCode::Char(':').into()] {
        let mut picker = loaded_picker();
        send(&mut picker, None, open);
        type_text(&mut picker, None, "native tests");
        let frame = screen(&mut picker, 80, 20);
        assert!(frame.contains("Run native tests"), "{frame}");
        assert!(matches!(
            request(send(&mut picker, None, KeyCode::Enter)),
            Some(Request::Test((2025, 12), _))
        ));
        assert!(picker.overlay.is_none());
    }
}

#[test]
fn palette_text_never_quits_cancels_or_copies() {
    let mut picker = loaded_picker();
    let running = task(Request::Run((2025, 12), None), |_| {
        Ok(Update::Notice("done"))
    });
    send(&mut picker, Some(&running), control('k'));
    type_text(&mut picker, Some(&running), "qxc12");
    assert!(!running.is_cancelled());
    assert!(screen(&mut picker, 60, 16).contains("No matching action"));
    send(&mut picker, Some(&running), KeyCode::Esc);
    assert!(picker.overlay.is_none() && !running.is_cancelled());

    send(&mut picker, Some(&running), control('k'));
    assert!(matches!(
        send(&mut picker, Some(&running), control('c')),
        Flow::Quit
    ));
    send(&mut picker, Some(&running), KeyCode::Esc);
    send(&mut picker, Some(&running), control('k'));
    type_text(&mut picker, Some(&running), "cancel running");
    send(&mut picker, Some(&running), KeyCode::Enter);
    assert!(running.is_cancelled());
}

#[test]
fn palette_lists_unavailable_actions_without_running_them() {
    let mut picker = Picker::new(true);
    send(&mut picker, None, control('k'));
    type_text(&mut picker, None, "fetch");
    let frame = screen(&mut picker, 80, 20);
    assert!(
        frame.contains("Fetch input") && frame.contains("Unavailable: demo mode"),
        "{frame}"
    );
    assert!(request(send(&mut picker, None, KeyCode::Enter)).is_none());
    assert!(matches!(picker.overlay, Some(Overlay::Palette(_))));
}

#[test]
fn palette_selection_wraps_and_stays_visible_on_small_terminals() {
    let mut picker = loaded_picker();
    picker.theme = ascii_theme();
    send(&mut picker, None, control('k'));
    send(&mut picker, None, KeyCode::BackTab);
    send(&mut picker, None, KeyCode::BackTab);
    let frame = screen(&mut picker, 28, 10);
    // Backwards from the first row wraps into the unavailable tail, which sorts last.
    assert!(frame.contains("> ! Rerun last run"), "{frame}");
    assert!(frame.is_ascii(), "{frame}");
}

#[test]
fn palette_uses_single_rows_at_all_sizes() {
    for (width, height) in [(120, 38), (100, 30)] {
        let mut picker = loaded_picker();
        send(&mut picker, None, control('k'));
        let frame = screen(&mut picker, width, height);
        let row = |label: &str| frame.lines().position(|line| line.contains(label));
        let first = row("Open day details").expect("first action");
        assert_eq!(row("Switch to dashboard"), Some(first + 1), "{frame}");
    }
}

#[test]
fn shift_tab_switches_screens_like_tab() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::BackTab);
    assert!(picker.is_dashboard());
    press(&mut picker, KeyCode::BackTab);
    assert!(!picker.is_dashboard());
}

#[test]
fn settings_are_saved_and_environment_wins() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("nested").join("tui.toml");
    let mut picker = loaded_picker();
    picker.settings = Settings::load(Some(path.clone()), BTreeMap::new(), true);
    press(&mut picker, KeyCode::Char(','));
    press(&mut picker, KeyCode::Right);
    press(&mut picker, KeyCode::Tab);
    press(&mut picker, KeyCode::Left);
    assert!(
        screen(&mut picker, 80, 20)
            .lines()
            .any(|line| line.contains("Icons") && line.contains("< ascii >"))
    );
    assert!(screen(&mut picker, 80, 20).is_ascii());
    press(&mut picker, KeyCode::Esc);
    assert!(picker.overlay.is_none());

    let loaded = Settings::load(Some(path.clone()), BTreeMap::new(), true);
    assert_eq!(loaded.saved.theme, ThemeChoice::Terminal);
    assert_eq!(loaded.saved.icons, IconChoice::Ascii);
    assert!(loaded.saved.mouse && loaded.warning.is_none());

    let env = BTreeMap::from([
        ("AOC_ICONS", "unicode".to_owned()),
        ("NO_COLOR", "1".to_owned()),
        ("AOC_REDUCED_MOTION", "1".to_owned()),
    ]);
    let overridden = Settings::load(Some(path), env, true);
    assert_eq!(overridden.theme().icons.busy, "●");
    assert_eq!(overridden.theme().success.fg, None);
    assert!(overridden.reduced_motion());
}

#[test]
fn unreadable_preferences_warn_and_read_only_settings_never_write() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("tui.toml");
    std::fs::write(&path, "theme = 12").unwrap();
    let mut picker = Picker::new(true);
    picker.settings = Settings::load(Some(path.clone()), BTreeMap::new(), false);
    press(&mut picker, KeyCode::Char(','));
    press(&mut picker, KeyCode::Enter);
    let frame = screen(&mut picker, 80, 20);
    assert!(frame.contains("Preferences unreadable"), "{frame}");
    assert!(frame.contains("Demo mode"), "{frame}");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "theme = 12");
}

#[test]
fn busy_spinner_moves_unless_motion_is_reduced() {
    let theme = ascii_theme();
    assert_ne!(
        theme.spinner(Duration::ZERO),
        theme.spinner(Duration::from_millis(100))
    );
    let mut running = task(Request::Load, |_| Ok(Update::Notice("done")));
    running.started -= Duration::from_secs(60);
    let mut picker = loaded_picker();
    picker.theme = theme;
    let frame = |picker: &mut Picker| {
        let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
        terminal
            .draw(|frame| view::draw(frame, picker, Some(&running)))
            .unwrap();
        format!("{:?}", terminal.backend().buffer())
    };
    assert!(!frame(&mut picker).contains("* Loading"));
    picker.settings = Settings::load(
        None,
        BTreeMap::from([("AOC_REDUCED_MOTION", "1".to_owned())]),
        false,
    );
    assert!(frame(&mut picker).contains("* Loading"));
}

#[test]
fn support_screen_opens_links_only_on_request() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Char('a'));
    let frame = screen(&mut picker, 100, 30);
    for expected in [
        "Eric Wastl",
        "We build the tools. Eric makes the magic happen.",
        "not to AoC Toolkit or KyrboForge",
        "https://adventofcode.com/support",
        "https://adventofcode.com/2025/sponsors",
    ] {
        assert!(frame.contains(expected), "{expected}: {frame}");
    }
    press(&mut picker, KeyCode::Down);
    let narrow = screen(&mut picker, 28, 10);
    assert!(narrow.contains("/support"), "{narrow}");
    assert!(matches!(
        press(&mut picker, KeyCode::Enter),
        Some(Request::OpenUrl(url)) if url == "https://adventofcode.com/support"
    ));

    let mut demo = Picker::new(true);
    press(&mut demo, KeyCode::Char('a'));
    assert!(press(&mut demo, KeyCode::Enter).is_none());
    assert!(screen(&mut demo, 80, 24).contains("does not open a browser"));
}

#[test]
fn dashboard_points_to_support() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Tab);
    let frame = screen(&mut picker, 120, 40);
    assert!(frame.contains("a Support AoC"), "{frame}");
    press(&mut picker, KeyCode::Char('a'));
    assert!(screen(&mut picker, 120, 40).contains("Eric makes the magic happen."));
}

#[test]
fn two_instances_do_not_overwrite_each_others_preferences() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("tui.toml");
    let mut first = loaded_picker();
    let mut second = loaded_picker();
    for picker in [&mut first, &mut second] {
        picker.settings = Settings::load(Some(path.clone()), BTreeMap::new(), true);
        press(picker, KeyCode::Char(','));
    }
    press(&mut first, KeyCode::Right);
    press(&mut second, KeyCode::Down);
    press(&mut second, KeyCode::Left);

    let saved = Settings::load(Some(path), BTreeMap::new(), true).saved;
    assert_eq!(saved.theme, ThemeChoice::Terminal);
    assert_eq!(saved.icons, IconChoice::Ascii);
}

#[test]
fn palette_keeps_the_disabled_reason_and_shortcut_in_view_at_50_columns() {
    let mut picker = Picker::new(true);
    send(&mut picker, None, control('k'));
    type_text(&mut picker, None, "fetch input");
    let frame = screen(&mut picker, 50, 20);
    for expected in ["Search actions:", "Fetch input", "Unavailable: demo mode"] {
        assert!(frame.contains(expected), "{expected}: {frame}");
    }
    assert!(
        frame.lines().any(|line| line.contains("Fetch input")
            && line.trim_end_matches([' ', '│', '|']).ends_with(" f")),
        "{frame}"
    );
    assert!(request(send(&mut picker, None, KeyCode::Enter)).is_none());
}

#[test]
fn settings_and_support_keep_controls_visible_at_50_columns() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Char(','));
    let frame = screen(&mut picker, 50, 20);
    for expected in ["Theme", "Icons", "Reduced motion", "Mouse", "Environment"] {
        assert!(frame.contains(expected), "{expected}: {frame}");
    }
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, KeyCode::Char('a'));
    let frame = screen(&mut picker, 50, 20);
    for expected in [
        "Eric Wastl",
        "Support Eric",
        "Official sponsors",
        "Visit Advent of Code",
    ] {
        assert!(frame.contains(expected), "{expected}: {frame}");
    }
}

#[test]
fn palette_selects_first_available_on_open_and_after_query_changes() {
    let mut picker = loaded_picker();
    picker.theme = ascii_theme();
    send(&mut picker, None, control('k'));
    let opened = screen(&mut picker, 120, 38);
    assert!(opened.contains("> Open day details"), "{opened}");
    // Unavailable rows sit below every available one, so they fall past this frame.
    assert!(!opened.contains("nothing to cancel"), "{opened}");

    type_text(&mut picker, None, "running");
    let disabled = screen(&mut picker, 50, 20);
    assert!(disabled.contains("> Cancel running task"), "{disabled}");
    assert!(
        disabled.contains("Unavailable: nothing to cancel"),
        "{disabled}"
    );

    for _ in 0..4 {
        send(&mut picker, None, KeyCode::Backspace);
    }
    let filtered = screen(&mut picker, 50, 20);
    assert!(filtered.contains("> Run native tests"), "{filtered}");
    send(&mut picker, None, KeyCode::Down);
    send(&mut picker, None, KeyCode::Char(' '));
    let typed = screen(&mut picker, 50, 20);
    assert!(typed.contains("> Run native tests"), "{typed}");
    assert!(matches!(
        request(send(&mut picker, None, KeyCode::Enter)),
        Some(Request::Test((2025, 12), _))
    ));
}

#[test]
fn dashboard_advanced_keys_still_dispatch_outside_the_footer() {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Tab);
    assert!(matches!(
        press(&mut picker, KeyCode::Char('u')),
        Some(Request::Load)
    ));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('s')),
        Some(Request::Sync(2025))
    ));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('F')),
        Some(Request::Fetch {
            puzzle: (2025, 12),
            force: true
        })
    ));

    for key in ['b', 'l', ',', 'a', '?', 'S', 'H'] {
        let request = request(send(&mut picker, None, KeyCode::Char(key)));
        if key == 'H' {
            assert!(matches!(request, Some(Request::Submission(_))));
        } else {
            assert!(request.is_none(), "shortcut {key}");
        }
        let present = match key {
            'b' => picker.benchmark.open,
            'l' => picker.console.is_some(),
            ',' => matches!(picker.overlay, Some(Overlay::Settings(_))),
            'a' => matches!(picker.overlay, Some(Overlay::Support(_))),
            '?' => picker.show_help,
            'S' | 'H' => matches!(picker.overlay, Some(Overlay::Submission(_))),
            _ => unreachable!(),
        };
        assert!(present, "shortcut {key}");
        send(&mut picker, None, KeyCode::Esc);
        assert!(picker.is_dashboard() && picker.overlay.is_none());
    }
    let latest = picker.latest_current_puzzle();
    assert!(press(&mut picker, KeyCode::Char('t')).is_none());
    assert_eq!(picker.puzzle(), latest);
    assert!(!picker.is_dashboard());
}
