use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, BorderType, List, ListState, Paragraph, Wrap},
};

const EDITIONS: &[(u16, &[u8])] = &[(2025, &[1, 2, 4, 5]), (2026, &[1, 3, 7, 8, 12])];
const PARTS: [&str; 2] = ["Part 1   Ready", "Part 2   Pending"];
const SPLIT_WIDTH: u16 = 80;
const SELECTED: Style = Style::new().add_modifier(Modifier::REVERSED);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Days,
    Parts,
}

pub(super) struct Picker {
    edition: usize,
    day: ListState,
    part: ListState,
    panel: Panel,
    show_help: bool,
}

impl Default for Picker {
    fn default() -> Self {
        let edition = EDITIONS.len() - 1;
        Self {
            edition,
            day: ListState::default().with_selected(Some(EDITIONS[edition].1.len() - 1)),
            part: ListState::default().with_selected(Some(0)),
            panel: Panel::Days,
            show_help: false,
        }
    }
}

impl Picker {
    pub(super) fn handle_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }

        if self.show_help {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('?')) {
                self.show_help = false;
            }
            return;
        }

        match (self.panel, key.code) {
            (_, KeyCode::Char('?')) => self.show_help = true,
            (Panel::Days, KeyCode::Enter) => self.panel = Panel::Parts,
            (Panel::Parts, KeyCode::Esc) => self.panel = Panel::Days,
            (Panel::Days, KeyCode::Left) => self.select_edition(self.edition.saturating_sub(1)),
            (Panel::Days, KeyCode::Right) => {
                self.select_edition((self.edition + 1).min(EDITIONS.len() - 1));
            }
            (Panel::Days, KeyCode::Up | KeyCode::Down) => {
                let previous = self.day.selected();
                let last = EDITIONS[self.edition].1.len() - 1;
                move_selection(&mut self.day, key.code, last);
                if self.day.selected() != previous {
                    self.part.select(Some(0));
                }
            }
            (Panel::Parts, KeyCode::Up | KeyCode::Down) => {
                move_selection(&mut self.part, key.code, PARTS.len() - 1);
            }
            _ => {}
        }
    }

    fn select_edition(&mut self, edition: usize) {
        if edition == self.edition {
            return;
        }

        let current_day = self.selected_day();
        let (_, days) = EDITIONS[edition];
        let index = days
            .iter()
            .position(|day| *day == current_day)
            .unwrap_or(days.len() - 1);
        self.edition = edition;
        self.day = ListState::default().with_selected(Some(index));
        self.part.select(Some(0));
    }

    fn selected_day(&self) -> u8 {
        EDITIONS[self.edition].1[self.day.selected().unwrap_or_default()]
    }

    pub(super) fn draw(&mut self, frame: &mut Frame<'_>) {
        let area = frame.area();
        if area.width < 24 || area.height < 9 {
            frame.render_widget(
                Paragraph::new("Resize terminal · q Quit").wrap(Wrap { trim: true }),
                area,
            );
            return;
        }

        let footer_height = match area.width {
            24..=31 => 3,
            32..=59 => 2,
            _ => 1,
        };
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(footer_height),
        ])
        .areas(area);

        frame.render_widget(
            Paragraph::new(vec![
                Line::from(vec!["Advent of Code".bold(), "  /  Demo".into()]),
                Line::from("Puzzle picker"),
            ]),
            header,
        );

        if self.show_help {
            frame.render_widget(
                Paragraph::new("Left / Right   Change year\nUp / Down      Select day or part\nEnter          Open day\nEsc            Go back\nq / Ctrl+C     Quit")
                    .wrap(Wrap { trim: false })
                    .block(Block::bordered().border_type(BorderType::Rounded).title(" Keyboard shortcuts ")),
                body,
            );
        } else if area.width >= SPLIT_WIDTH {
            let [days, parts] =
                Layout::horizontal([Constraint::Length(28), Constraint::Min(0)]).areas(body);
            self.draw_days(frame, days);
            self.draw_parts(frame, parts);
        } else {
            match self.panel {
                Panel::Days => self.draw_days(frame, body),
                Panel::Parts => self.draw_parts(frame, body),
            }
        }

        let keys = match (self.show_help, self.panel) {
            (true, _) => "? / Esc Close help  ·  q Quit",
            (false, Panel::Days) => "←/→ Year  ·  ↑/↓ Day  ·  Enter Details  ·  ? Help  ·  q Quit",
            (false, Panel::Parts) => "↑/↓ Part  ·  Esc Back  ·  ? Help  ·  q Quit",
        };
        frame.render_widget(Paragraph::new(keys).wrap(Wrap { trim: true }), footer);
    }

    fn draw_days(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let (year, days) = EDITIONS[self.edition];
        let list = List::new(days.iter().map(|day| format!("Day {day:02}")))
            .block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .title(format!(" {year} · Days ")),
            )
            .highlight_symbol(if self.panel == Panel::Days {
                "› "
            } else {
                "  "
            })
            .highlight_style(if self.panel == Panel::Days {
                SELECTED
            } else {
                Style::new().add_modifier(Modifier::BOLD)
            });
        frame.render_stateful_widget(list, area, &mut self.day);
    }

    fn draw_parts(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let day = self.selected_day();
        let list = List::new(PARTS)
            .block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .title(format!(" Day {day:02} · Parts ")),
            )
            .highlight_symbol("› ")
            .highlight_style(SELECTED);
        if self.panel == Panel::Parts {
            frame.render_stateful_widget(list, area, &mut self.part);
        } else {
            frame.render_widget(list, area);
        }
    }
}

fn move_selection(state: &mut ListState, key: KeyCode, last: usize) {
    let index = state.selected().unwrap_or_default();
    let next = if key == KeyCode::Up {
        index.saturating_sub(1)
    } else {
        (index + 1).min(last)
    };
    state.select(Some(next));
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    fn press(picker: &mut Picker, key: KeyCode) {
        picker.handle_key(KeyEvent::new(key, KeyModifiers::NONE));
    }

    fn screen(picker: &mut Picker, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| picker.draw(frame)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    #[test]
    fn changing_edition_preserves_available_day_or_selects_latest() {
        let mut picker = Picker::default();
        assert_eq!(picker.selected_day(), 12);
        press(&mut picker, KeyCode::Left);
        assert_eq!(picker.selected_day(), 5);
        for _ in 0..3 {
            press(&mut picker, KeyCode::Up);
        }
        press(&mut picker, KeyCode::Right);
        assert_eq!(picker.selected_day(), 1);
    }

    #[test]
    fn compact_details_and_help_preserve_selection_across_resizes() {
        let mut picker = Picker::default();
        let wide = screen(&mut picker, 100, 28);
        assert!(wide.contains("2026 · Days"));
        assert!(wide.contains("Part 1   Ready"));
        assert!(wide.contains("› Day 12"));

        let compact = screen(&mut picker, 60, 20);
        assert!(compact.contains("› Day 12"));
        assert!(!compact.contains("Part 1   Ready"));
        assert!(screen(&mut picker, 48, 15).contains("q Quit"));
        assert!(screen(&mut picker, 20, 8).contains("Resize terminal"));

        press(&mut picker, KeyCode::Enter);
        press(&mut picker, KeyCode::Down);
        press(&mut picker, KeyCode::Char('?'));
        assert!(screen(&mut picker, 60, 20).contains("Keyboard shortcuts"));
        press(&mut picker, KeyCode::Esc);
        assert!(screen(&mut picker, 60, 20).contains("› Part 2   Pending"));
        assert!(screen(&mut picker, 100, 28).contains("› Part 2   Pending"));
        press(&mut picker, KeyCode::Esc);
        assert!(screen(&mut picker, 60, 20).contains("› Day 12"));
    }
}
