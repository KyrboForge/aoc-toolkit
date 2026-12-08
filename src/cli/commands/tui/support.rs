//! Support Advent of Code screen. Links open only on an explicit action.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span, Text},
    widgets::{List, ListState, Paragraph, Wrap},
};

use super::{
    components::{dialog_area, filled_panel},
    picker::{Overlay, Picker},
    work::Request,
};

const CREDIT: &str = "AoC Toolkit exists thanks to Advent of Code and the work of Eric Wastl.";
const MOTTO: &str = "We build the tools. Eric makes the magic happen.";
const NOTICE: &str = "Support goes to Eric and Advent of Code, not to AoC Toolkit or KyrboForge.";
const LINK_LABELS: [&str; 3] = ["Visit Advent of Code", "Support Eric", "Official sponsors"];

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
    let width = area.width.min(90);
    let block = filled_panel(theme, " Support Advent of Code ", true);
    let text_width = block.inner(Rect { width, ..area }).width;
    let link_width = usize::from(text_width)
        .saturating_sub(Span::raw(theme.icons.highlight).width())
        .max(1);
    let items = links(picker.year)
        .into_iter()
        .zip(LINK_LABELS)
        .map(|(url, label)| {
            let mut lines = Vec::new();
            if link_width >= 22 + url.len() {
                lines.push(Line::from(vec![
                    Span::styled(format!("{label:<20}  "), theme.info.bold()),
                    Span::styled(url, theme.muted),
                ]));
            } else {
                if width >= 45 {
                    lines.push(Line::styled(label, theme.info.bold()));
                }
                // URLs are ASCII and must remain readable at narrow widths.
                lines.extend(url.as_bytes().chunks(link_width).map(|row| {
                    Line::styled(String::from_utf8_lossy(row).into_owned(), theme.info)
                }));
            }
            Text::from(lines)
        })
        .collect::<Vec<_>>();
    let heights: Vec<_> = items
        .iter()
        .map(|item| u16::try_from(item.height()).unwrap_or(u16::MAX))
        .collect();
    let links_height = heights.iter().sum::<u16>();

    let spacious = area.height >= 20 && width >= 64;
    let mut copy = vec![
        Line::styled(MOTTO, theme.success.bold()).centered(),
        Line::raw(CREDIT),
    ];
    if spacious {
        copy.insert(1, Line::default());
        copy.push(Line::default());
        copy.push(Line::raw("If the toolkit helps you, consider supporting the person who makes Advent of Code possible."));
    }
    let copy = Paragraph::new(copy).wrap(Wrap { trim: true });
    let notice = Paragraph::new(Line::styled(NOTICE, theme.warning)).wrap(Wrap { trim: true });
    let copy_height = u16::try_from(copy.line_count(text_width)).unwrap_or(u16::MAX);
    let notice_height = u16::try_from(notice.line_count(text_width)).unwrap_or(u16::MAX);
    let area = dialog_area(
        area,
        width,
        copy_height + links_height + notice_height + 2 + 3 * u16::from(spacious),
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let notice_rows = notice_height.min(inner.height.saturating_sub(links_height + 1));
    let [text, list, warning] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(links_height.min(inner.height)),
        Constraint::Length(notice_rows),
    ])
    .areas(inner);
    let scroll = support.scroll.min(copy_height.saturating_sub(text.height));
    frame.render_widget(copy.scroll((scroll, 0)), text);
    frame.render_widget(notice, warning);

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
        if y >= list.bottom() {
            break;
        }
        picker.mouse.region(
            Rect {
                y,
                height: height.min(list.bottom() - y),
                ..list
            },
            super::mouse::Hit::Support(index),
        );
        y += height;
    }
}
