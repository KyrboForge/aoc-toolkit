//! Colour contracts of the monochrome (`NO_COLOR`) and terminal themes.

use crossterm::event::KeyCode;
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::{Buffer, Cell},
    style::{Color, Modifier},
};

use super::super::{picker::Picker, theme::Theme, view};
use super::workspace::{fail, success};
use super::{loaded_picker, press};

const SIZES: [(u16, u16); 2] = [(50, 20), (100, 30)];

/// Theme name and the environment that selects it; `NO_COLOR` must equal `mono`.
const THEMES: [(&str, &[(&str, &str)]); 3] = [
    ("mono", &[("AOC_THEME", "mono")]),
    ("no_color", &[("NO_COLOR", "1")]),
    ("terminal", &[("AOC_THEME", "terminal")]),
];

fn theme(env: &[(&str, &str)]) -> Theme {
    Theme::resolve(|key| {
        env.iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| (*value).to_owned())
    })
}

fn buffer(picker: &mut Picker, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| view::draw(frame, picker, None))
        .unwrap();
    terminal.backend().buffer().clone()
}

fn text(buffer: &Buffer) -> String {
    buffer
        .content
        .iter()
        .map(Cell::symbol)
        .collect::<Vec<_>>()
        .join("")
}

/// Cells of the first occurrence of `needle`, matched across cell symbols.
fn cells<'a>(buffer: &'a Buffer, needle: &str) -> Vec<&'a Cell> {
    let mut joined = String::new();
    let mut owner = Vec::new();
    for (index, cell) in buffer.content.iter().enumerate() {
        joined.push_str(cell.symbol());
        owner.resize(joined.len(), index);
    }
    let start = joined
        .find(needle)
        .unwrap_or_else(|| panic!("{needle} is not on screen:\n{}", text(buffer)));
    let mut indexes: Vec<_> = owner[start..start + needle.len()].to_vec();
    indexes.dedup();
    indexes.into_iter().map(|i| &buffer.content[i]).collect()
}

fn dashboard() -> Picker {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Tab);
    picker
}

fn workspace_success() -> Picker {
    let mut picker = loaded_picker();
    success(&mut picker);
    picker
}

fn workspace_failed(kind: &str) -> Picker {
    let mut picker = workspace_success();
    fail(&mut picker, kind);
    picker
}

fn colours(buffer: &Buffer) -> impl Iterator<Item = Color> + '_ {
    buffer
        .content
        .iter()
        .flat_map(|cell| [cell.fg, cell.bg, cell.underline_color])
}

fn is_named_ansi(colour: Color) -> bool {
    !matches!(colour, Color::Rgb(..) | Color::Indexed(_))
}

/// The colour contract of `name` over every cell of the frame.
fn assert_contract(name: &str, buffer: &Buffer, context: &str) {
    if name == "terminal" {
        assert!(
            colours(buffer).all(is_named_ansi),
            "{context}: terminal theme uses only named ANSI colours"
        );
        assert!(
            buffer.content.iter().all(|cell| cell.bg == Color::Reset),
            "{context}: terminal theme paints no background"
        );
        assert!(
            buffer.content.iter().any(|cell| cell.fg != Color::Reset),
            "{context}: terminal theme still uses colour"
        );
    } else {
        assert!(
            colours(buffer).all(|colour| colour == Color::Reset),
            "{context}: {name} theme uses no colour\n{}",
            text(buffer)
        );
    }
}

fn assert_frames(name: &str, env: &[(&str, &str)], make: impl Fn() -> Picker, expected: &[&str]) {
    for (width, height) in SIZES {
        let mut picker = make();
        picker.theme = theme(env);
        let frame = buffer(&mut picker, width, height);
        let context = format!("{name} {width}x{height}");
        let joined = text(&frame);
        for needle in expected {
            assert!(joined.contains(needle), "{context}: {needle}\n{joined}");
        }
        assert_contract(name, &frame, &context);
    }
}

#[test]
fn dashboard_follows_each_colour_contract() {
    for (name, env) in THEMES {
        assert_frames(name, env, dashboard, &["Dashboard", "unfinished"]);
    }
}

#[test]
fn workspace_success_follows_each_colour_contract() {
    for (name, env) in THEMES {
        assert_frames(name, env, workspace_success, &["synthetic alpha", "Ran OK"]);
    }
}

#[test]
fn failed_runs_are_stale_in_words_and_follow_each_colour_contract() {
    for (kind, label) in [("compile", "Run failed"), ("panic", "Panicked")] {
        for (name, env) in THEMES {
            assert_frames(
                name,
                env,
                || workspace_failed(kind),
                &["synthetic alpha", "STALE", label],
            );
        }
    }
}

#[test]
fn status_is_distinguishable_without_colour() {
    for (name, env) in THEMES {
        for (width, height) in SIZES {
            let mut ready = workspace_success();
            ready.theme = theme(env);
            let ready = text(&buffer(&mut ready, width, height));
            let mut stale = workspace_failed("compile");
            stale.theme = theme(env);
            let stale = text(&buffer(&mut stale, width, height));
            let context = format!("{name} {width}x{height}");
            assert!(
                ready.contains("Ran OK") && !ready.contains("STALE"),
                "{context}"
            );
            assert!(
                stale.contains("STALE") && !stale.contains("Ran OK"),
                "{context}"
            );
        }
    }
}

#[test]
fn mono_marks_failure_with_a_non_colour_attribute() {
    let attributes = Modifier::BOLD | Modifier::UNDERLINED | Modifier::REVERSED;
    for (name, env) in THEMES.iter().filter(|(name, _)| *name != "terminal") {
        let mut picker = workspace_failed("compile");
        picker.theme = theme(env);
        let frame = buffer(&mut picker, 100, 30);
        assert!(
            cells(&frame, "Run failed")
                .iter()
                .any(|cell| cell.modifier.intersects(attributes)),
            "{name}: failure is bold, underlined or reversed"
        );
    }
}

#[test]
fn no_color_resolves_to_the_mono_styles() {
    // Compared on the theme, not on frames: transient focus styling varies between renders.
    let (mono, no_color) = (theme(THEMES[0].1), theme(THEMES[1].1));
    assert!(std::ptr::eq(mono.surfaces, no_color.surfaces));
    for (name, a, b) in [
        ("base", mono.base, no_color.base),
        ("muted", mono.muted, no_color.muted),
        ("accent", mono.accent, no_color.accent),
        ("info", mono.info, no_color.info),
        ("success", mono.success, no_color.success),
        ("warning", mono.warning, no_color.warning),
        ("error", mono.error, no_color.error),
        ("star", mono.star, no_color.star),
        ("border", mono.border, no_color.border),
        (
            "focused_border",
            mono.focused_border,
            no_color.focused_border,
        ),
        ("selection", mono.selection, no_color.selection),
        ("key_hint", mono.key_hint, no_color.key_hint),
    ] {
        assert_eq!(a, b, "{name}");
    }
}
