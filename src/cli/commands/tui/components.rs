use std::borrow::Cow;

use ratatui::{
    Frame,
    layout::{Margin, Rect},
    style::Style,
    text::{Line, Span, Text},
    widgets::{Block, Clear, Padding, Paragraph, Wrap},
};

use super::{picker::Outcome, theme::Theme};

pub(super) fn panel<'a>(theme: Theme, title: impl Into<Line<'a>>, focused: bool) -> Block<'a> {
    let (border, title_style) = if focused {
        (theme.focused_border, theme.accent)
    } else {
        (theme.border, theme.muted.bold())
    };
    Block::bordered()
        .border_set(theme.panel_border())
        .border_style(border)
        .title_style(title_style)
        .title(title)
}

pub(super) fn filled_panel<'a>(
    theme: Theme,
    title: impl Into<Line<'a>>,
    focused: bool,
) -> Block<'a> {
    panel(theme, title, focused)
        .style(theme.surfaces.surface)
        .padding(Padding::horizontal(1))
}

pub(super) fn tab_chip(theme: Theme, label: &'static str, active: bool) -> Span<'static> {
    let style = if active {
        theme.surfaces.primary
    } else {
        theme.surfaces.elevated.patch(theme.muted)
    };
    Span::styled(format!(" {} ", theme.chrome(label)), style.bold())
}

pub(super) fn action_chip(theme: Theme, key: &str, label: &str, primary: bool) -> Span<'static> {
    let style = if primary {
        theme.surfaces.primary
    } else {
        theme.surfaces.elevated
    };
    Span::styled(format!(" {key} {label} "), style.bold())
}

#[derive(Clone, Copy)]
pub(super) enum Status {
    Success,
    Running,
    Warning,
    Error,
    Info,
}

pub(super) fn status_chip(theme: Theme, status: Status, label: &str) -> Span<'static> {
    let (symbol, tone) = match status {
        Status::Success => (theme.icons.ran, theme.surfaces.success_fill),
        Status::Running => (theme.icons.busy, theme.surfaces.info_fill),
        Status::Warning => ("!", theme.surfaces.warning_fill),
        Status::Error => (theme.icons.panicked, theme.surfaces.error_fill),
        Status::Info => (theme.icons.available, theme.surfaces.info_fill),
    };
    Span::styled(format!(" {symbol} {label} "), tone.bold())
}

/// A coloured one-cell stripe and up to three lines of content.
pub(super) fn metric_card(
    frame: &mut Frame<'_>,
    area: Rect,
    theme: Theme,
    label: Cow<'static, str>,
    value: String,
    detail: String,
    tone: Style,
) {
    if area.is_empty() {
        return;
    }
    frame.buffer_mut().set_style(area, theme.surfaces.surface);
    let stripe = Rect { width: 1, ..area };
    if theme.surfaces.surface.bg.is_some() {
        frame.buffer_mut().set_style(
            stripe,
            Style {
                bg: tone.fg,
                ..Style::new()
            },
        );
    } else {
        for row in stripe.rows() {
            frame.render_widget(
                Line::styled(if theme.is_ascii() { "|" } else { "│" }, tone),
                row,
            );
        }
    }
    let indent = if area.width > 12 { 2 } else { 1 };
    let top = u16::from(area.height >= 5);
    let text = Rect::new(
        area.x + indent,
        area.y + top,
        area.width - indent,
        area.height - top,
    );
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(label, theme.muted.bold()),
            Line::styled(value, tone.bold()),
            Line::styled(detail, theme.muted),
        ]),
        text,
    );
}

pub(super) fn day_tile(frame: &mut Frame<'_>, area: Rect, style: Style, lines: Vec<Line<'_>>) {
    frame.render_widget(Paragraph::new(lines).centered().style(style), area);
}

pub(super) fn table_header(theme: Theme, line: Line<'_>) -> Line<'_> {
    line.style(theme.surfaces.elevated.patch(theme.muted).bold())
}

pub(super) fn table_selected(theme: Theme, line: Line<'_>) -> Line<'_> {
    line.style(theme.selection)
}

pub(super) fn warning_panel<'a>(theme: Theme, lines: impl Into<Text<'a>>) -> Paragraph<'a> {
    Paragraph::new(lines)
        .wrap(Wrap { trim: true })
        .style(theme.surfaces.warning_fill)
}

pub(super) fn dialog_area(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

pub(super) fn shell_content(area: Rect) -> Rect {
    if area.width >= 80 {
        area.inner(Margin::new(2, 0))
    } else {
        area
    }
}

pub(super) fn header(frame: &mut Frame<'_>, area: Rect, theme: Theme, lines: Vec<Line<'_>>) {
    frame.buffer_mut().set_style(area, theme.surfaces.shell);
    frame.render_widget(Paragraph::new(lines), shell_content(area));
}

/// Paints the footer beneath the content; callers supply the actual visible shortcut rows.
pub(super) fn footer(frame: &mut Frame<'_>, area: Rect, theme: Theme, lines: Vec<Line<'_>>) {
    frame.buffer_mut().set_style(area, theme.surfaces.shell);
    frame.render_widget(Paragraph::new(lines), shell_content(area));
}

pub(super) fn badge<'a>(label: impl Into<std::borrow::Cow<'a, str>>, tone: Style) -> Span<'a> {
    Span::styled(label, tone.bold())
}

pub(super) fn outcome_badge(theme: Theme, outcome: Outcome) -> Span<'static> {
    let (label, tone) = match outcome {
        Outcome::RanOk => ("Ran OK", theme.success),
        Outcome::Panicked => ("Panicked", theme.error),
        Outcome::RunFailed => ("Run failed", theme.error),
        Outcome::TestsPassed => ("Tests passed", theme.success),
        Outcome::TestsFailed => ("Tests failed", theme.error),
        Outcome::Cancelled => ("Cancelled", theme.warning),
    };
    badge(label, tone)
}

pub(super) fn outcome_chip(theme: Theme, outcome: Outcome) -> Span<'static> {
    let status = match outcome {
        Outcome::RanOk | Outcome::TestsPassed => Status::Success,
        Outcome::Panicked | Outcome::RunFailed | Outcome::TestsFailed => Status::Error,
        Outcome::Cancelled => Status::Warning,
    };
    let label = outcome_badge(theme, outcome).content;
    status_chip(theme, status, &label)
}

pub(super) fn dialog<'a>(
    frame: &mut Frame<'_>,
    area: Rect,
    theme: Theme,
    title: &'a str,
    text: impl Into<Text<'a>>,
) {
    let block = panel(theme, title, true);
    let content = Paragraph::new(text).wrap(Wrap { trim: true });
    let width = area.width.min(60);
    let height = u16::try_from(content.line_count(width.saturating_sub(2)))
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let area = centered(area, width, height);
    frame.render_widget(Clear, area);
    frame.buffer_mut().set_style(area, theme.base);
    frame.render_widget(content.block(block), area);
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

/// Takes at most `rows` from the top of the available area.
pub(super) fn take_top(area: &mut Rect, rows: u16) -> Rect {
    let height = rows.min(area.height);
    let top = Rect { height, ..*area };
    area.y += height;
    area.height -= height;
    top
}
