mod picker;

use std::io::{self, IsTerminal};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{DefaultTerminal, Frame, widgets::Paragraph};

use crate::cli::error::CliError;

pub(crate) fn execute(demo: bool) -> Result<(), CliError> {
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

    let result = event_loop(&mut terminal, demo);
    let restored = ratatui::try_restore();

    result.and(restored).map_err(CliError::Tui)
}

fn event_loop(terminal: &mut DefaultTerminal, demo: bool) -> io::Result<()> {
    let mut picker = demo.then(picker::Picker::default);
    loop {
        terminal.draw(|frame| match &mut picker {
            Some(picker) => picker.draw(frame),
            None => draw(frame),
        })?;

        if let Event::Key(key) = event::read()? {
            if should_quit(key)
                || (picker.is_none() && key.kind == KeyEventKind::Press && key.code == KeyCode::Esc)
            {
                return Ok(());
            }
            if let Some(picker) = &mut picker {
                picker.handle_key(key);
            }
        }
    }
}

fn draw(frame: &mut Frame<'_>) {
    frame.render_widget(
        Paragraph::new(concat!(
            "Advent of Code\n\nq / Esc  Quit\n\n",
            "Try aoc tui --demo to explore the puzzle picker."
        )),
        frame.area(),
    );
}

fn should_quit(key: KeyEvent) -> bool {
    key.kind == KeyEventKind::Press
        && (key.code == KeyCode::Char('q')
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
    fn quits_on_q_and_control_c() {
        for key in [
            KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE),
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
        ] {
            assert!(should_quit(key));
        }
        assert!(!should_quit(KeyEvent::new(
            KeyCode::Esc,
            KeyModifiers::NONE
        )));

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
