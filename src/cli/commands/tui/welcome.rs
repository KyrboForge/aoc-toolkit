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
    components::{badge, dialog, panel},
    should_quit,
    theme::Theme,
};

pub(super) fn choose_init(cwd: &Path) -> Result<bool, CliError> {
    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(error) => {
            ratatui::restore();
            return Err(CliError::Tui(error));
        }
    };
    let result = event_loop(&mut terminal, cwd, Theme::from_env());
    let restored = ratatui::try_restore();
    let choice = result.map_err(CliError::Tui)?;
    restored.map_err(CliError::Tui)?;
    Ok(choice)
}

fn event_loop(terminal: &mut DefaultTerminal, cwd: &Path, theme: Theme) -> io::Result<bool> {
    let mut confirming = false;
    loop {
        terminal.draw(|frame| draw(frame, cwd, confirming, theme))?;
        if let Event::Key(key) = event::read()?
            && let Some(choice) = handle_key(key, &mut confirming)
        {
            return Ok(choice);
        }
    }
}

fn handle_key(key: KeyEvent, confirming: &mut bool) -> Option<bool> {
    if should_quit(key) {
        return Some(false);
    }
    if key.kind != KeyEventKind::Press || !key.modifiers.is_empty() {
        return None;
    }
    match (key.code, *confirming) {
        (KeyCode::Char('i'), false) => *confirming = true,
        (KeyCode::Char('y'), true) => return Some(true),
        (KeyCode::Esc | KeyCode::Char('n'), true) => *confirming = false,
        _ => {}
    }
    None
}

fn draw(frame: &mut Frame<'_>, cwd: &Path, confirming: bool, theme: Theme) {
    theme.begin_frame(frame);
    if confirming {
        let lines = vec![
            Line::from("Create a Rust Advent of Code project here?"),
            Line::from(cwd.display().to_string()),
            Line::from("Existing files will not be overwritten."),
            Line::from(""),
            Line::from("y Confirm  ·  n / Esc Back  ·  q Quit"),
        ];
        dialog(frame, frame.area(), theme, " Initialize project ", lines);
    } else {
        let lines = vec![
            Line::from(badge("Welcome to AOC Toolkit", theme.accent)),
            Line::from(""),
            Line::from("No aoc.toml found in this directory or its ancestors."),
            Line::from(cwd.display().to_string()),
            Line::from(""),
            Line::from("i Initialize a new project here"),
            Line::from("Or change to an existing project and run aoc again."),
            Line::from("For custom initialization, use aoc init --help."),
            Line::from("q Quit"),
        ];
        frame.render_widget(
            Paragraph::new(lines)
                .block(panel(theme, " Advent of Code ", false))
                .wrap(Wrap { trim: true }),
            frame.area(),
        );
    }
    theme.finish_frame(frame);
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};

    use super::{KeyCode, KeyEvent, Path, Theme, draw, handle_key};

    fn press(code: KeyCode, confirming: &mut bool) -> Option<bool> {
        handle_key(KeyEvent::new(code, KeyModifiers::NONE), confirming)
    }

    #[test]
    fn initialization_requires_explicit_confirmation() {
        let mut confirming = false;
        assert_eq!(press(KeyCode::Char('y'), &mut confirming), None);
        assert_eq!(press(KeyCode::Char('i'), &mut confirming), None);
        assert!(confirming);
        assert_eq!(press(KeyCode::Esc, &mut confirming), None);
        assert!(!confirming);
        assert_eq!(press(KeyCode::Char('y'), &mut confirming), None);
        assert_eq!(press(KeyCode::Char('i'), &mut confirming), None);
        assert_eq!(press(KeyCode::Char('y'), &mut confirming), Some(true));
    }

    #[test]
    fn quitting_does_not_initialize() {
        let mut confirming = true;
        assert_eq!(press(KeyCode::Char('q'), &mut confirming), Some(false));
        assert_eq!(
            handle_key(
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                &mut confirming,
            ),
            Some(false)
        );
    }

    #[test]
    fn welcome_screen_explains_how_to_initialize_or_quit() {
        let mut terminal = Terminal::new(TestBackend::new(80, 16)).unwrap();
        terminal
            .draw(|frame| draw(frame, Path::new("example"), false, Theme::default()))
            .unwrap();
        let screen = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect::<String>();
        assert!(screen.contains("Welcome to AOC Toolkit"));
        assert!(screen.contains("i Initialize a new project here"));
        assert!(screen.contains("q Quit"));
    }

    #[test]
    fn init_confirmation_uses_the_ascii_theme() {
        let theme = Theme::resolve(|key| (key == "TERM").then(|| "linux".into()));
        let mut terminal = Terminal::new(TestBackend::new(72, 16)).unwrap();
        terminal
            .draw(|frame| draw(frame, Path::new("example"), true, theme))
            .unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert!(screen.is_ascii());
        assert!(screen.contains("Create a Rust Advent of Code project here?"));
        assert!(screen.contains("y Confirm"));
    }
}
