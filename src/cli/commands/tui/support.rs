//! Support Advent of Code screen. Links open only on an explicit action.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Text},
    widgets::{List, ListState, Paragraph, Wrap},
};

use super::{
    components::panel,
    picker::{Overlay, Picker},
    work::Request,
};

const COPY: [&str; 4] = [
    "AoC Toolkit wouldn't exist without Advent of Code and the incredible work of Eric Wastl.",
    "If this toolkit makes your Advent of Code experience a little better, consider supporting the person who makes the adventure possible in the first place.",
    "We build the tools. Eric makes the magic happen.",
    "Support goes to Eric and Advent of Code, not to AoC Toolkit or KyrboForge.",
];

#[derive(Clone, Copy, Default)]
pub(super) struct Support {
    pub selected: usize,
    scroll: u16,
}

fn links(year: usize) -> [String; 3] {
    [
        "https://adventofcode.com".into(),
        "https://adventofcode.com/support".into(),
        format!("https://adventofcode.com/{year}/sponsors"),
    ]
}

impl Picker {
    pub(super) fn handle_support_key(
        &mut self,
        key: KeyEvent,
        mut support: Support,
        busy: bool,
    ) -> Option<Request> {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace => {
                self.overlay = None;
                return None;
            }
            KeyCode::Up | KeyCode::BackTab => support.selected = (support.selected + 2) % 3,
            KeyCode::Down | KeyCode::Tab => support.selected = (support.selected + 1) % 3,
            KeyCode::PageUp => support.scroll = support.scroll.saturating_sub(3),
            // shortcut: stored scroll is capped, not measured; clamp on render if the copy grows.
            KeyCode::PageDown => support.scroll = support.scroll.saturating_add(3).min(30),
            KeyCode::Enter if key.kind == KeyEventKind::Press => {
                if self.demo {
                    self.notice = "Demo mode does not open a browser".into();
                } else if busy {
                    self.notice = "Wait for the running task".into();
                } else {
                    let url = links(self.year)[support.selected].clone();
                    return Some(Request::OpenUrl(url));
                }
            }
            _ => {}
        }
        self.overlay = Some(Overlay::Support(support));
        None
    }
}

pub(super) fn draw(frame: &mut Frame<'_>, picker: &Picker, support: Support, area: Rect) {
    let theme = picker.theme;
    let block = panel(theme, " Support Advent of Code ", true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    // Narrow terminals wrap each URL so it stays readable.
    let width = usize::from(inner.width)
        .saturating_sub(theme.icons.highlight.chars().count())
        .max(1);
    let items = links(picker.year).map(|url| {
        let rows = url.as_bytes().chunks(width);
        Text::from_iter(rows.map(|row| Line::from(String::from_utf8_lossy(row).into_owned())))
    });
    let heights = items
        .each_ref()
        .map(|item| u16::try_from(item.height()).unwrap_or(u16::MAX));
    let [text, list] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(heights.iter().sum())])
            .areas(inner);
    let lines: Vec<_> = COPY
        .into_iter()
        .flat_map(|paragraph| [Line::from(paragraph), Line::default()])
        .collect();
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: true });
    let maximum = paragraph
        .line_count(text.width)
        .saturating_sub(usize::from(text.height));
    let scroll = support
        .scroll
        .min(u16::try_from(maximum).unwrap_or(u16::MAX));
    frame.render_widget(paragraph.scroll((scroll, 0)), text);
    let mut state = ListState::default().with_selected(Some(support.selected));
    frame.render_stateful_widget(
        List::new(items)
            .highlight_symbol(theme.icons.highlight)
            .highlight_style(theme.selection),
        list,
        &mut state,
    );
    let mut y = list.y;
    for (index, height) in heights.into_iter().enumerate().skip(state.offset()) {
        if y + height > list.bottom() {
            break;
        }
        picker.mouse.region(
            Rect { y, height, ..list },
            super::mouse::Hit::Support(index),
        );
        y += height;
    }
}
