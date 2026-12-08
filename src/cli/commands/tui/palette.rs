//! Command palette: filters the action table and replays the chosen key.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Clear, List, ListState, Paragraph},
};

use super::{
    actions::{self, Action},
    components::panel,
    mouse::{self, Hit},
    picker::{Overlay, Picker},
    work::Task,
};

const MAX_QUERY: usize = 32;

#[derive(Default)]
pub(super) struct Palette {
    query: String,
    selected: usize,
}

impl Palette {
    pub(super) fn select(&mut self, row: usize) {
        self.selected = row;
    }
}

fn matching(picker: &Picker, task: Option<&Task>, query: &str) -> Vec<Action> {
    let query = query.to_lowercase();
    actions::context(picker, task)
        .into_iter()
        .chain(actions::global(picker, task))
        .filter(|action| action.key != KeyCode::Char(':'))
        .filter(|action| action.label.to_lowercase().contains(&query))
        .collect()
}

impl Picker {
    /// Consumes text input before global shortcuts see it. Returns the key to
    /// dispatch: the original one, or the one of a chosen palette action.
    pub(super) fn route_input(&mut self, key: KeyEvent, task: Option<&Task>) -> Option<KeyEvent> {
        let Some(Overlay::Palette(palette)) = &self.overlay else {
            return Some(key);
        };
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && key.code == KeyCode::Char('c') {
            return Some(key);
        }
        let moving = matches!(key.code, KeyCode::Up | KeyCode::Down);
        if key.kind != KeyEventKind::Press && !(key.kind == KeyEventKind::Repeat && moving) {
            return None;
        }
        let rows = matching(self, task, &palette.query);
        let chosen = rows.get(palette.selected);
        let count = rows.len().max(1);
        let Some(Overlay::Palette(palette)) = &mut self.overlay else {
            return None;
        };
        match key.code {
            KeyCode::Esc => self.overlay = None,
            KeyCode::Char('k') if control => self.overlay = None,
            KeyCode::Up | KeyCode::BackTab => {
                palette.selected = (palette.selected + count - 1) % count;
            }
            KeyCode::Down | KeyCode::Tab => palette.selected = (palette.selected + 1) % count,
            KeyCode::Backspace => {
                palette.query.pop();
                palette.selected = 0;
            }
            KeyCode::Enter => {
                if let Some(action) = chosen.filter(|action| action.unavailable.is_none()) {
                    self.overlay = None;
                    return Some(KeyEvent::from(action.key));
                }
            }
            KeyCode::Char(ch)
                if !control
                    && !key.modifiers.contains(KeyModifiers::ALT)
                    && !ch.is_control()
                    && palette.query.len() < MAX_QUERY =>
            {
                palette.query.push(ch);
                palette.selected = 0;
            }
            _ => {}
        }
        None
    }
}

pub(super) fn draw(
    frame: &mut Frame<'_>,
    picker: &Picker,
    task: Option<&Task>,
    palette: &Palette,
    area: Rect,
) {
    let theme = picker.theme;
    let rows = matching(picker, task, &palette.query);
    let width = area.width.min(64);
    let height = u16::try_from(rows.len().max(1))
        .unwrap_or(u16::MAX)
        .saturating_add(3)
        .min(area.height);
    let area = Rect::new(area.x + (area.width - width) / 2, area.y, width, height);
    frame.render_widget(Clear, area);
    frame.buffer_mut().set_style(area, theme.base);
    let block = panel(theme, " Actions ", true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [query, list] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Filter: ", theme.muted),
            Span::raw(palette.query.as_str()),
            Span::styled("_", theme.accent),
        ])),
        query,
    );
    if rows.is_empty() {
        frame.render_widget(Paragraph::new("No matching action"), list);
        return;
    }
    let mut state = ListState::default().with_selected(Some(palette.selected.min(rows.len() - 1)));
    let items = rows.iter().map(|action| {
        let name = format!("{:<6} ", action.key_name());
        match action.unavailable {
            None => Line::from(vec![
                Span::styled(name, theme.key_hint),
                Span::raw(action.label),
            ]),
            Some(reason) => Line::styled(
                format!("{name}{} (unavailable: {reason})", action.label),
                theme.muted,
            ),
        }
    });
    frame.render_stateful_widget(
        List::new(items)
            .highlight_symbol(theme.icons.highlight)
            .highlight_style(theme.selection),
        list,
        &mut state,
    );
    picker
        .mouse
        .rows(list, state.offset(), rows.len(), |index| {
            let action = &rows[index];
            (action.unavailable.is_none() && mouse::clickable(action.key))
                .then_some(Hit::Palette(index))
        });
}
