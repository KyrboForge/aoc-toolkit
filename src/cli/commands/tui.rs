use std::io::{self, IsTerminal};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{DefaultTerminal, Frame, widgets::Paragraph};

use crate::cli::error::CliError;

pub(crate) fn execute() -> Result<(), CliError> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(CliError::TuiTerminalRequired);
    }

    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(error) => {
            ratatui::restore();
            return Err(CliError::Tui(error));
        }
    };

    let result = event_loop(&mut terminal);
    let restored = ratatui::try_restore();

    result.and(restored).map_err(CliError::Tui)
}

fn event_loop(terminal: &mut DefaultTerminal) -> io::Result<()> {
    loop {
        terminal.draw(draw)?;

        if let Event::Key(key) = event::read()?
            && should_quit(key)
        {
            return Ok(());
        }
    }
}

fn draw(frame: &mut Frame<'_>) {
    frame.render_widget(
        Paragraph::new("Advent of Code\n\nq / Esc  Quit"),
        frame.area(),
    );
}

fn should_quit(key: KeyEvent) -> bool {
    key.kind == KeyEventKind::Press
        && (matches!(key.code, KeyCode::Esc | KeyCode::Char('q'))
            || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)))
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};

    use super::{draw, should_quit};

    #[test]
    fn renders_the_title_and_exit_help() {
        let mut terminal = Terminal::new(TestBackend::new(32, 4)).unwrap();
        terminal.draw(draw).unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].symbol(), "A");
        assert_eq!(buffer[(0, 2)].symbol(), "q");
        assert_eq!(buffer[(9, 2)].symbol(), "Q");
    }

    #[test]
    fn quits_on_q_escape_and_control_c() {
        for key in [
            KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE),
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
        ] {
            assert!(should_quit(key));
        }

        assert!(!should_quit(KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::NONE,
        )));
        assert!(!should_quit(KeyEvent::new_with_kind(
            KeyCode::Char('q'),
            KeyModifiers::NONE,
            KeyEventKind::Release,
        )));
    }
}
