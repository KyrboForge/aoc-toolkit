use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span, Text},
    widgets::{Block, Clear, Paragraph, Wrap},
};

use crate::application::run::{ExecutionPart, PartStatus, RunExecution};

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

pub(super) fn navigation<const N: usize>(
    theme: Theme,
    labels: [&'static str; N],
    active: usize,
) -> Line<'static> {
    Line::from_iter(labels.into_iter().enumerate().flat_map(|(index, label)| {
        let style = if active == index {
            theme.accent.reversed()
        } else {
            theme.muted
        };
        [Span::raw(" "), Span::styled(label, style)]
    }))
}

pub(super) fn stat_card(
    frame: &mut Frame<'_>,
    area: Rect,
    theme: Theme,
    label: &str,
    value: String,
    tone: Style,
) {
    frame.render_widget(
        Paragraph::new(Span::styled(value, tone.bold()))
            .centered()
            .block(panel(theme, format!(" {label} "), false)),
        area,
    );
}

pub(super) fn badge<'a>(label: impl Into<std::borrow::Cow<'a, str>>, tone: Style) -> Span<'a> {
    Span::styled(label, tone.bold())
}

pub(super) fn part_badge(theme: Theme, status: Option<PartStatus>) -> Span<'static> {
    match status {
        Some(PartStatus::Succeeded) => badge("Ran OK", theme.success),
        Some(PartStatus::Panicked) => badge("Panicked", theme.error),
        None => badge("Not run", theme.muted),
    }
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

pub(super) fn execution_part(run: &RunExecution, part: u8) -> Option<&ExecutionPart> {
    run.execution_report
        .as_ref()?
        .days
        .first()?
        .parts
        .iter()
        .find(|result| result.part == part)
}

pub(super) fn progress_bar(
    theme: Theme,
    earned: Option<usize>,
    total: usize,
    width: usize,
) -> [Span<'static>; 4] {
    let filled = earned.unwrap_or(0) * width / total.max(1);
    [
        Span::styled("[", theme.muted),
        Span::styled(theme.icons.progress_full.repeat(filled), theme.star),
        Span::styled(
            theme
                .icons
                .progress_empty
                .repeat(width.saturating_sub(filled)),
            theme.border,
        ),
        Span::styled("]", theme.muted),
    ]
}

pub(super) fn status_indicator(theme: Theme, text: &str, busy: bool) -> Line<'_> {
    let (icon, tone) = if busy {
        (theme.icons.busy, theme.info)
    } else {
        (theme.icons.idle, theme.muted)
    };
    Line::from(vec![
        badge(icon, tone),
        Span::raw(" "),
        Span::styled(if text.is_empty() { "Ready" } else { text }, tone),
    ])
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

#[derive(PartialEq, Eq)]
pub(super) enum Size {
    Compact,
    Standard,
    Wide,
}

impl Size {
    pub fn for_dashboard(area: Rect) -> Self {
        if area.width < 58 || area.height < 12 {
            Self::Compact
        } else if area.width < 104 {
            Self::Standard
        } else {
            Self::Wide
        }
    }
}

pub(super) fn grid_columns(width: u16, cell_width: u16, count: usize) -> usize {
    usize::from(width / cell_width).clamp(1, count.max(1))
}
