//! Command palette: filters the action table and replays the chosen key.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Clear, Paragraph, Wrap},
};

use super::{
    actions::{self, Action},
    components::{dialog_area, filled_panel, table_header, take_top},
    mouse::{self, Hit},
    picker::{Overlay, Picker},
    work::Task,
};

const MAX_QUERY: usize = 32;

#[derive(Default)]
pub(super) struct Palette {
    query: String,
    selected: Option<usize>,
}

impl Palette {
    fn selected(&self, rows: &[Action]) -> usize {
        self.selected
            .unwrap_or_else(|| {
                rows.iter()
                    .position(|action| action.unavailable.is_none())
                    .unwrap_or(0)
            })
            .min(rows.len().saturating_sub(1))
    }

    pub(super) fn select(&mut self, row: usize) {
        self.selected = Some(row);
    }
}

fn matching(picker: &Picker, task: Option<&Task>, query: &str) -> Vec<Action> {
    let query = query.to_lowercase();
    let mut rows: Vec<_> = actions::context(picker, task)
        .into_iter()
        .chain(actions::global(picker, task))
        .filter(|action| action.key != KeyCode::Char(':'))
        .filter(|action| action.label.to_lowercase().contains(&query))
        .collect();
    // Stable: available actions lead, each group keeps its table order.
    rows.sort_by_key(|action| action.unavailable.is_some());
    rows
}

impl Picker {
    pub(super) fn paste_text(&mut self, text: &str, task: Option<&Task>) {
        match self.overlay {
            Some(
                Overlay::Palette(_) | Overlay::Submission(super::submission::Dialog::Entry { .. }),
            ) => {
                for ch in text.chars().filter(|ch| !ch.is_control()) {
                    let key = KeyEvent::from(KeyCode::Char(ch));
                    if let Some(key) = self.route_input(key, task) {
                        self.handle_key(key, task.is_some());
                    }
                }
            }
            Some(Overlay::Submission(super::submission::Dialog::Confirm { .. })) => {
                self.notice = "Paste ignored. Please type the code.".into();
            }
            None if !self.show_help => self.benchmark.paste_text(text),
            _ => {}
        }
    }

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
        let selected = palette.selected(&rows);
        let chosen = rows.get(selected);
        let count = rows.len().max(1);
        let Some(Overlay::Palette(palette)) = &mut self.overlay else {
            return None;
        };
        match key.code {
            KeyCode::Esc => self.overlay = None,
            KeyCode::Char('k') if control => self.overlay = None,
            KeyCode::Up | KeyCode::BackTab => {
                palette.select((selected + count - 1) % count);
            }
            KeyCode::Down | KeyCode::Tab => palette.select((selected + 1) % count),
            KeyCode::Backspace => {
                if palette.query.pop().is_some() {
                    palette.selected = None;
                }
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
                palette.selected = None;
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
    let selected = palette.selected(&rows);
    let reason = rows.get(selected).and_then(|action| action.unavailable);
    // The body is shorter than the terminal: 38 rows leave 35, 30 leave 27.
    let roomy = area.height >= 32 && area.width >= 64;
    let count = u16::try_from(rows.len().clamp(1, 18)).unwrap_or(18);
    let extent = count + if roomy { 8 } else { 4 } + u16::from(reason.is_some());
    let area = dialog_area(area, 76, extent);
    frame.render_widget(Clear, area);
    let block = filled_panel(theme, " Command palette ", true);
    let mut inner = block.inner(area);
    frame.render_widget(block, area);

    if roomy {
        take_top(&mut inner, 1);
    }
    let field = take_top(&mut inner, if roomy { 3 } else { 1 });
    frame.buffer_mut().set_style(field, theme.surfaces.elevated);
    let center = Rect::new(
        field.x,
        field.y + field.height / 2,
        field.width,
        field.height.min(1),
    );
    let [query_area, close_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(11)]).areas(center);
    let query = Line::from(vec![
        Span::styled(" Search actions: ", theme.text().bold()),
        Span::raw(palette.query.as_str()),
        Span::styled("_", theme.accent),
    ]);
    // Keep the end of the search visible when the query fills the field.
    let scroll = u16::try_from(query.width().saturating_sub(usize::from(query_area.width)))
        .unwrap_or(u16::MAX);
    frame.render_widget(Paragraph::new(query).scroll((0, scroll)), query_area);
    let close = Span::styled(
        " Esc Close ",
        theme.surfaces.shell.patch(theme.muted).bold(),
    );
    frame.render_widget(Line::from(close), close_area);

    if roomy {
        take_top(&mut inner, 1);
    }
    if inner.height >= 4 {
        frame.render_widget(
            table_header(theme, Line::raw(" CONTEXTUAL ACTIONS")),
            take_top(&mut inner, 1),
        );
    }
    if rows.is_empty() {
        frame.render_widget(Paragraph::new(" No matching action"), inner);
        return;
    }
    if let Some(reason) = reason {
        let detail = Paragraph::new(Line::styled(
            format!("Unavailable: {reason}"),
            theme.warning,
        ))
        .wrap(Wrap { trim: true });
        let height = u16::try_from(detail.line_count(inner.width))
            .unwrap_or(u16::MAX)
            .min(inner.height.saturating_sub(1));
        inner.height -= height;
        frame.render_widget(
            detail,
            Rect::new(inner.x, inner.bottom(), inner.width, height),
        );
    }
    let count = usize::from(inner.height.min(count));
    let offset = (selected + 1).saturating_sub(count);
    for (index, action) in rows.iter().enumerate().skip(offset).take(count) {
        let row = take_top(&mut inner, 1);
        draw_row(frame, theme, row, action, index == selected);
        if action.unavailable.is_none() && mouse::clickable(action.key) {
            picker.mouse.region(row, Hit::Palette(index));
        }
    }
}

fn draw_row(
    frame: &mut Frame<'_>,
    theme: super::theme::Theme,
    row: Rect,
    action: &Action,
    selected: bool,
) {
    if selected {
        frame.buffer_mut().set_style(row, theme.selection);
    }
    let shortcut = if action.key == KeyCode::Enter {
        "Enter".to_owned()
    } else {
        action.key_name()
    };
    let tone = if action.unavailable.is_some() {
        theme.muted
    } else {
        theme.text()
    };
    let chip = Span::styled(
        format!(" {shortcut} "),
        theme.surfaces.elevated.patch(tone).bold(),
    );
    let chip_width = u16::try_from(chip.width()).unwrap_or_default();
    let line = Rect::new(row.x, row.y, row.width, 1);
    let [label_area, shortcut_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(chip_width)]).areas(line);
    let marker = if selected {
        theme.icons.highlight
    } else {
        "  "
    };
    let mut label = Line::from(vec![Span::raw(marker), Span::styled(action.label, tone)]);
    if let Some(reason) = action.unavailable {
        let inline = format!("  ! {reason}");
        if label.width() + Span::raw(inline.as_str()).width() <= usize::from(label_area.width) {
            label.push_span(Span::styled(inline, theme.muted));
        } else {
            label.spans.insert(1, Span::styled("! ", theme.muted));
        }
    }
    frame.render_widget(label, label_area);
    frame.render_widget(Line::from(chip), shortcut_area);
}
