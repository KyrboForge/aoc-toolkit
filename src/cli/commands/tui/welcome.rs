use std::io;
use std::path::Path;

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::{
    DefaultTerminal, Frame,
    text::Line,
    widgets::{Paragraph, Wrap},
};

use crate::cli::error::CliError;

use super::{
    components::{action_chip, badge, dialog, filled_panel},
    settings::Settings,
    should_quit,
    theme::Theme,
};

#[derive(Default)]
struct Form {
    confirming: bool,
    privacy_hooks: bool,
}

/// Returns whether to also install privacy hooks, or `None` to leave without initializing.
fn user_theme() -> Theme {
    Settings::from_user(false).theme()
}

pub(super) fn choose_init(cwd: &Path) -> Result<Option<bool>, CliError> {
    with_terminal(|terminal| event_loop(terminal, cwd, user_theme()))
}

/// Reports a failed hook install; returns whether to go on into the TUI.
pub(super) fn continue_without_hooks(error: &CliError) -> Result<bool, CliError> {
    let theme = user_theme();
    let reason = error.to_string();
    with_terminal(|terminal| {
        loop {
            terminal.draw(|frame| draw_hook_failure(frame, &reason, theme))?;
            if let Event::Key(key) = event::read()?
                && let Some(proceed) = hook_failure_key(key)
            {
                return Ok(proceed);
            }
        }
    })
}

fn with_terminal<T>(
    screen: impl FnOnce(&mut DefaultTerminal) -> io::Result<T>,
) -> Result<T, CliError> {
    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(error) => {
            ratatui::restore();
            return Err(CliError::Tui(error));
        }
    };
    let result = screen(&mut terminal);
    let restored = ratatui::try_restore();
    let value = result.map_err(CliError::Tui)?;
    restored.map_err(CliError::Tui)?;
    Ok(value)
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    cwd: &Path,
    theme: Theme,
) -> io::Result<Option<bool>> {
    let mut form = Form::default();
    loop {
        terminal.draw(|frame| draw(frame, cwd, &form, theme))?;
        if let Event::Key(key) = event::read()?
            && let Some(initialize) = handle_key(key, &mut form)
        {
            return Ok(initialize.then_some(form.privacy_hooks));
        }
    }
}

fn handle_key(key: KeyEvent, form: &mut Form) -> Option<bool> {
    if should_quit(key) {
        return Some(false);
    }
    if key.kind != KeyEventKind::Press || !key.modifiers.is_empty() {
        return None;
    }
    match (key.code, form.confirming) {
        (KeyCode::Char('i'), false) => form.confirming = true,
        (KeyCode::Char('h'), true) => form.privacy_hooks = !form.privacy_hooks,
        (KeyCode::Char('y'), true) => return Some(true),
        (KeyCode::Esc | KeyCode::Char('n'), true) => *form = Form::default(),
        _ => {}
    }
    None
}

fn draw(frame: &mut Frame<'_>, cwd: &Path, form: &Form, theme: Theme) {
    theme.begin_frame(frame);
    if form.confirming {
        let checkbox = if form.privacy_hooks { "[x]" } else { "[ ]" };
        let lines = vec![
            Line::from("Create a Rust Advent of Code project here?"),
            Line::from(cwd.display().to_string()),
            Line::from("Existing files will not be overwritten."),
            Line::from(""),
            Line::from(format!("{checkbox} h  Add privacy Git hooks (optional)")),
            Line::from("Hooks need an existing Git repository."),
            Line::from(""),
            Line::from(theme.chrome("y Confirm  ·  n / Esc Back  ·  q Quit")),
        ];
        dialog(frame, frame.area(), theme, " Initialize project ", lines);
    } else {
        let lines = vec![
            Line::from(badge("Welcome to AOC Toolkit", theme.accent)),
            Line::from(""),
            Line::from("No aoc.toml found in this directory or its ancestors."),
            Line::from(cwd.display().to_string()),
            Line::from(""),
            Line::from(action_chip(
                theme,
                "i",
                "Initialize a new project here",
                true,
            )),
            Line::from("Or change to an existing project and run aoc again."),
            Line::from("For custom initialization, use aoc init --help."),
            Line::from(action_chip(theme, "q", "Quit", false)),
        ];
        frame.render_widget(
            Paragraph::new(lines)
                .block(filled_panel(theme, " Advent of Code ", false))
                .wrap(Wrap { trim: true }),
            frame.area(),
        );
    }
}

fn hook_failure_key(key: KeyEvent) -> Option<bool> {
    if should_quit(key) {
        return Some(false);
    }
    (key.kind == KeyEventKind::Press && key.code == KeyCode::Enter).then_some(true)
}

fn draw_hook_failure(frame: &mut Frame<'_>, reason: &str, theme: Theme) {
    theme.begin_frame(frame);
    let lines = vec![
        Line::from("Project created."),
        Line::from(badge("Privacy hooks were not installed.", theme.error)),
        Line::from(""),
        Line::from(reason),
        Line::from("Options: aoc privacy install-hooks --help"),
        Line::from(""),
        Line::from(theme.chrome("Enter Continue  ·  q Quit")),
    ];
    dialog(frame, frame.area(), theme, " Privacy hooks ", lines);
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};

    use super::{
        Form, KeyCode, KeyEvent, Path, Theme, draw, draw_hook_failure, handle_key, hook_failure_key,
    };

    fn press(code: KeyCode, form: &mut Form) -> Option<bool> {
        handle_key(KeyEvent::new(code, KeyModifiers::NONE), form)
    }

    fn render(width: u16, form: &Form, theme: Theme) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, 16)).unwrap();
        terminal
            .draw(|frame| draw(frame, Path::new("example"), form, theme))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    #[test]
    fn privacy_hooks_stay_off_unless_toggled_on_the_confirmation_screen() {
        let mut form = Form::default();
        press(KeyCode::Char('h'), &mut form);
        assert!(!form.privacy_hooks);
        press(KeyCode::Char('i'), &mut form);
        assert!(render(72, &form, Theme::default()).contains("[ ] h  Add privacy Git hooks"));
        press(KeyCode::Char('h'), &mut form);
        assert!(render(72, &form, Theme::default()).contains("[x] h  Add privacy Git hooks"));
        assert_eq!(press(KeyCode::Char('y'), &mut form), Some(true));
        assert!(form.privacy_hooks);
        press(KeyCode::Char('h'), &mut form);
        assert!(!form.privacy_hooks);
    }

    #[test]
    fn cancelling_the_confirmation_forgets_the_hook_selection() {
        for cancel in [KeyCode::Esc, KeyCode::Char('n')] {
            let mut form = Form::default();
            press(KeyCode::Char('i'), &mut form);
            press(KeyCode::Char('h'), &mut form);
            press(cancel, &mut form);
            press(KeyCode::Char('i'), &mut form);
            assert!(!form.privacy_hooks);
        }
    }

    #[test]
    fn hook_failure_notice_explains_and_waits_for_a_choice() {
        let mut terminal = Terminal::new(TestBackend::new(72, 16)).unwrap();
        terminal
            .draw(|frame| draw_hook_failure(frame, "synthetic reason", Theme::default()))
            .unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        for text in [
            "Project created.",
            "Privacy hooks were not installed.",
            "synthetic reason",
            "Enter Continue",
        ] {
            assert!(screen.contains(text), "{text}");
        }

        let key = |code| hook_failure_key(KeyEvent::new(code, KeyModifiers::NONE));
        assert_eq!(key(KeyCode::Enter), Some(true));
        assert_eq!(key(KeyCode::Char('q')), Some(false));
        // The `y` that confirmed initialization must not dismiss the notice if repeated.
        assert_eq!(key(KeyCode::Char('y')), None);
    }

    #[test]
    fn initialization_requires_explicit_confirmation() {
        let mut form = Form::default();
        assert_eq!(press(KeyCode::Char('y'), &mut form), None);
        assert_eq!(press(KeyCode::Char('i'), &mut form), None);
        assert!(form.confirming);
        assert_eq!(press(KeyCode::Esc, &mut form), None);
        assert!(!form.confirming);
        assert_eq!(press(KeyCode::Char('y'), &mut form), None);
        assert_eq!(press(KeyCode::Char('i'), &mut form), None);
        assert_eq!(press(KeyCode::Char('y'), &mut form), Some(true));
    }

    #[test]
    fn quitting_does_not_initialize() {
        let mut form = Form {
            confirming: true,
            privacy_hooks: true,
        };
        assert_eq!(press(KeyCode::Char('q'), &mut form), Some(false));
        assert_eq!(
            handle_key(
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                &mut form,
            ),
            Some(false)
        );
    }

    #[test]
    fn welcome_screen_explains_how_to_initialize_or_quit() {
        let screen = render(80, &Form::default(), Theme::default());
        assert!(screen.contains("Welcome to AOC Toolkit"));
        assert!(screen.contains("i Initialize a new project here"));
        assert!(screen.contains("q Quit"));
    }

    #[test]
    fn init_confirmation_uses_the_ascii_theme() {
        let theme = Theme::resolve(|key| (key == "TERM").then(|| "linux".into()));
        let form = Form {
            confirming: true,
            privacy_hooks: false,
        };
        let screen = render(72, &form, theme);
        assert!(screen.is_ascii());
        assert!(screen.contains("Create a Rust Advent of Code project here?"));
        assert!(screen.contains("y Confirm"));
    }
}
