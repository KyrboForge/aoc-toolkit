//! Compact result cards for the puzzle workspace.

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::application::progress::VerifiedStar;

use super::{
    calendar,
    components::{Status, action_chip, filled_panel, outcome_chip, status_chip, take_top},
    mouse::Hit,
    picker::{Panel, Picker, Puzzle},
    result::plain_lines,
    work::{Operation, Task},
};

const SIDE_BY_SIDE_WIDTH: u16 = 62;
const MIN_CARD_HEIGHT: u16 = 5;

pub(super) fn draw(
    frame: &mut Frame<'_>,
    picker: &Picker,
    task: Option<&Task>,
    puzzle: Puzzle,
    area: Rect,
) -> u16 {
    if area.height < MIN_CARD_HEIGHT {
        return 0;
    }
    let halves = [Constraint::Fill(1); 2];
    let wide = area.width >= SIDE_BY_SIDE_WIDTH;
    let selected = u8::from(picker.part.selected() == Some(1)) + 1;
    if wide {
        let areas: [Rect; 2] = Layout::horizontal(halves).spacing(2).areas(area);
        let height = areas
            .iter()
            .zip([1, 2])
            .map(|(area, part)| desired_height(picker, puzzle, part, area.width))
            .max()
            .unwrap_or(MIN_CARD_HEIGHT)
            .min(area.height);
        for (part, area) in [1, 2].into_iter().zip(areas) {
            card(frame, picker, task, puzzle, part, Rect { height, ..area });
        }
        height
    } else if area.height > 2 * MIN_CARD_HEIGHT {
        let mut room = area;
        let first =
            desired_height(picker, puzzle, 1, area.width).min(area.height - MIN_CARD_HEIGHT - 1);
        card(frame, picker, task, puzzle, 1, take_top(&mut room, first));
        take_top(&mut room, 1);
        let second = desired_height(picker, puzzle, 2, area.width).min(room.height);
        card(frame, picker, task, puzzle, 2, take_top(&mut room, second));
        first + 1 + second
    } else {
        let height = desired_height(picker, puzzle, selected, area.width).min(area.height);
        card(
            frame,
            picker,
            task,
            puzzle,
            selected,
            Rect { height, ..area },
        );
        height
    }
}

fn answer(picker: &Picker, puzzle: Puzzle, part: u8) -> Paragraph<'static> {
    let theme = picker.theme;
    let retained = picker.run_part(puzzle, part, None);
    let lines = match retained.and_then(|(success, _)| success.answer()) {
        Some("") => vec![Line::styled("Answer empty", theme.muted)],
        Some(answer) => plain_lines(answer),
        None if retained.is_some() => vec![Line::styled("Answer unavailable", theme.muted)],
        None => vec![Line::styled("No result this session", theme.muted)],
    };
    Paragraph::new(lines).wrap(Wrap { trim: false })
}

fn desired_height(picker: &Picker, puzzle: Puzzle, part: u8, width: u16) -> u16 {
    let answer_rows = answer(picker, puzzle, part)
        .line_count(width.saturating_sub(4))
        .clamp(1, 3);
    if let Some((_, stale)) = picker.run_part(puzzle, part, None) {
        // borders, status, [stale note], gap, answer, summary, gap, actions
        7 + u16::from(stale) + u16::try_from(answer_rows).unwrap_or_default()
    } else {
        6
    }
}

fn card(
    frame: &mut Frame<'_>,
    picker: &Picker,
    task: Option<&Task>,
    puzzle: Puzzle,
    part: u8,
    area: Rect,
) {
    let theme = picker.theme;
    let index = usize::from(part - 1);
    let focused = picker.panel == Panel::Parts && picker.part.selected() == Some(index);
    let previous = picker.cards.get(&(puzzle, part));
    let retained = picker.run_part(puzzle, part, None);
    let stale = retained.is_some_and(|(_, stale)| stale);
    let active = task
        .and_then(|task| task.request.target())
        .is_some_and(|target| {
            target.operation == Operation::Run
                && target.puzzle == puzzle
                && target.part.is_none_or(|only| only == part)
        });
    let outcome = if active {
        status_chip(theme, Status::Running, "Running")
    } else if let Some(card) = previous {
        outcome_chip(theme, card.last)
    } else {
        status_chip(theme, Status::Info, "Not run")
    };
    let block = filled_panel(
        theme,
        title(theme.icons.separator, puzzle, part, area.width),
        focused,
    );
    let mut inner = block.inner(area);
    frame.render_widget(block, area);
    let mut labels = vec![outcome];
    if stale {
        labels.extend([
            Span::raw("  "),
            status_chip(theme, Status::Warning, "STALE"),
        ]);
    }
    let status_area = take_top(&mut inner, 1);
    frame.render_widget(Line::from(labels), status_area);
    if let Some((success, true)) = retained {
        let note = Line::styled(provenance(success.attempt()), theme.warning);
        frame.render_widget(note, take_top(&mut inner, 1));
    }
    if retained.is_some() && inner.height >= 5 {
        take_top(&mut inner, 1);
    }

    let code = KeyCode::Char(if part == 1 { '1' } else { '2' });
    let can_copy = task.is_none() && picker.copy_target(code).is_some();
    let can_detail = picker.result_for(Some(puzzle)).is_some();
    let answer = answer(picker, puzzle, part);
    let answer_rows = answer.line_count(inner.width);
    let show_actions = (can_copy || can_detail) && inner.height >= 2;
    let show_summary = inner.height > 1 + u16::from(show_actions);
    let reserved = u16::from(show_actions) + u16::from(show_summary);
    let answer_height = u16::try_from(answer_rows)
        .unwrap_or(u16::MAX)
        .min(inner.height.saturating_sub(reserved));
    let answer_style = if stale {
        theme.warning.bold()
    } else {
        ratatui::style::Style::new().bold()
    };
    frame.render_widget(
        answer.style(answer_style),
        take_top(&mut inner, answer_height),
    );
    if show_summary {
        frame.render_widget(
            summary(picker, puzzle, part, inner.width),
            take_top(&mut inner, 1),
        );
    }
    if show_actions {
        if inner.height >= 2 {
            take_top(&mut inner, 1);
        }
        let actions = take_top(&mut inner, 1);
        let mut chips = Vec::new();
        if can_copy {
            chips.push((
                action_chip(theme, &part.to_string(), "Copy", false),
                Some(Hit::Key(code)),
            ));
        }
        if can_detail {
            let label = if answer_rows > usize::from(answer_height) {
                "More"
            } else {
                "Details"
            };
            chips.push((
                action_chip(theme, "d", label, false),
                Some(Hit::PartDetails(index)),
            ));
        }
        if stale {
            chips.push((Span::styled("No prefill", theme.muted), None));
        }
        frame.render_widget(picker.mouse.chips(actions, chips), actions);
    }
    picker.mouse.region(area, Hit::Part(index));
}

/// Where a stale answer came from.
fn provenance(attempt: Option<u64>) -> String {
    attempt.map_or_else(
        || "From an earlier run".to_owned(),
        |id| format!("From run #{id}"),
    )
}

/// The exact puzzle and part, shortened to the part alone when the card is narrow.
fn title(separator: &str, (year, day): Puzzle, part: u8, width: u16) -> String {
    if width >= 30 {
        format!(" {year} / Day {day:02}{separator}Part {part} ")
    } else {
        format!(" Part {part} ")
    }
}

fn summary(picker: &Picker, puzzle: Puzzle, part: u8, width: u16) -> Line<'static> {
    let theme = picker.theme;
    let mut spans = Vec::new();
    if let Some(time) = picker
        .run_part(puzzle, part, None)
        .and_then(|(success, _)| success.elapsed())
    {
        spans.extend([
            Span::styled(theme.elapsed(time), theme.info),
            Span::raw(theme.icons.separator),
        ]);
    }
    let snapshot = calendar::snapshot(picker, puzzle.0);
    spans.push(match calendar::verified(snapshot, puzzle.1, part) {
        VerifiedStar::Earned => {
            Span::styled(format!("{} Star earned", theme.icons.earned), theme.star)
        }
        VerifiedStar::Missing => {
            Span::styled(format!("{} No star", theme.icons.missing), theme.muted)
        }
        VerifiedStar::Unknown => Span::styled("? Star unknown", theme.muted),
    });
    // shortcut: test status only when it fits the card, wrap onto a second row if cards grow.
    let tests = picker
        .tests
        .get(&(puzzle, Some(part)))
        .or_else(|| picker.tests.get(&(puzzle, None)));
    if let Some(report) = tests {
        let (label, tone) = if report.is_success() {
            ("Tests passed", theme.success)
        } else {
            ("Tests failed", theme.error)
        };
        let extra = [Span::raw(theme.icons.separator), Span::styled(label, tone)];
        let line = Line::from(
            spans
                .iter()
                .cloned()
                .chain(extra.iter().cloned())
                .collect::<Vec<_>>(),
        );
        if line.width() <= usize::from(width) {
            return line;
        }
    }
    Line::from(spans)
}
