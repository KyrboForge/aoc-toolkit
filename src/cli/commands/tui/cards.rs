//! Compact result cards for the puzzle workspace.

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Margin, Rect},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};

use crate::application::progress::VerifiedStar;

use super::{
    calendar,
    components::{Status, action_chip, outcome_chip, status_chip, take_top},
    mouse::Hit,
    picker::{Outcome, Panel, Picker, Puzzle},
    result::plain_lines,
    view::append_right,
    work::{Operation, Task},
};

const SIDE_BY_SIDE_WIDTH: u16 = 62;
pub(super) const MIN_CARD_HEIGHT: u16 = 3;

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
    } else if area.height > 2 * MIN_CARD_HEIGHT + 2 {
        let mut room = area;
        // When both cannot have what they want, neither gets less than half.
        let shared = area.height - 1;
        let other = desired_height(picker, puzzle, 2, area.width).min(shared / 2);
        let first = desired_height(picker, puzzle, 1, area.width).min(shared - other);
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
        .line_count(width.saturating_sub(2))
        .clamp(1, 3);
    if let Some((_, stale)) = picker.run_part(puzzle, part, None) {
        // padding, header, [stale note], gap, answer, summary, gap, actions, padding
        7 + u16::from(stale) + u16::try_from(answer_rows).unwrap_or_default()
    } else {
        4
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
    let retained = picker.run_part(puzzle, part, None);
    let stale = retained.is_some_and(|(_, stale)| stale);
    frame.render_widget(Block::new().style(theme.surfaces.surface), area);
    let mut inner = area.inner(Margin::new(1, 0));
    let spare = inner
        .height
        .saturating_sub(desired_height(picker, puzzle, part, area.width).saturating_sub(4));
    if spare >= 2 {
        take_top(&mut inner, 1);
    }
    frame.render_widget(
        header(picker, task, puzzle, part, focused, inner.width),
        take_top(&mut inner, 1),
    );
    if let Some((success, true)) = retained {
        let note = Line::styled(provenance(success.attempt()), theme.warning);
        frame.render_widget(note, take_top(&mut inner, 1));
    }
    if spare >= 3 {
        take_top(&mut inner, 1);
    }

    let code = KeyCode::Char(if part == 1 { '1' } else { '2' });
    let can_copy = task.is_none() && picker.copy_target(code).is_some();
    let can_detail = picker.result_for(Some(puzzle)).is_some();
    let answer = answer(picker, puzzle, part);
    let answer_rows = answer.line_count(inner.width);
    let show_actions = retained.is_some() && (can_copy || can_detail) && inner.height >= 3;
    let show_summary = retained.is_some() && inner.height > 1;
    let reserved = u16::from(show_actions) + u16::from(show_summary);
    let answer_height = u16::try_from(answer_rows)
        .unwrap_or(u16::MAX)
        .min(3)
        .min(inner.height.saturating_sub(reserved));
    let answer_style = if stale {
        theme.warning.bold()
    } else if retained.is_some() {
        theme.success.bold()
    } else {
        theme.muted
    };
    frame.render_widget(
        answer.style(answer_style),
        take_top(&mut inner, answer_height),
    );
    let hidden = answer_rows.saturating_sub(usize::from(answer_height));
    if show_summary {
        frame.render_widget(
            summary(picker, puzzle, part, hidden, inner.width),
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
            let label = if hidden > 0 { "More" } else { "Details" };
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

/// `PART n`, any state worth naming, and the verified star on the right.
fn header(
    picker: &Picker,
    task: Option<&Task>,
    puzzle: Puzzle,
    part: u8,
    focused: bool,
    width: u16,
) -> Line<'static> {
    let theme = picker.theme;
    let width = usize::from(width);
    let (prefix, tone) = if focused {
        (theme.icons.highlight, theme.accent)
    } else {
        ("", theme.muted.bold())
    };
    let mut line = Line::styled(format!("{prefix}PART {part}"), tone);
    let active = task
        .and_then(|task| task.request.target())
        .is_some_and(|target| {
            target.operation == Operation::Run
                && target.puzzle == puzzle
                && target.part.is_none_or(|only| only == part)
        });
    let outcome = if active {
        Some(status_chip(theme, Status::Running, "Running"))
    } else {
        // A successful answer speaks for itself.
        match picker.cards.get(&(puzzle, part)) {
            Some(card) if card.last == Outcome::RanOk => None,
            Some(card) => Some(outcome_chip(theme, card.last)),
            None => Some(Span::styled("Not run", theme.muted)),
        }
    };
    let stale = picker
        .run_part(puzzle, part, None)
        .is_some_and(|(_, stale)| stale);
    let stale = stale.then(|| status_chip(theme, Status::Warning, "STALE"));
    for chip in stale.into_iter().chain(outcome) {
        line.spans.extend([Span::raw(" "), chip]);
    }
    let snapshot = calendar::snapshot(picker, puzzle.0);
    let (icon, words, tone) = match calendar::verified(snapshot, puzzle.1, part) {
        VerifiedStar::Earned => (theme.icons.earned, "Star earned", theme.star),
        VerifiedStar::Missing => (theme.icons.missing, "No star", theme.muted),
        VerifiedStar::Unknown => (theme.icons.unknown, "Star unknown", theme.muted),
    };
    let mut star = Line::styled(format!("{icon} {words}"), tone);
    if line.width() + star.width() >= width {
        star = Line::styled(icon, tone);
    }
    if line.width() + star.width() < width {
        append_right(&mut line, star, width);
    }
    line
}

/// Where a stale answer came from.
fn provenance(attempt: Option<u64>) -> String {
    attempt.map_or_else(
        || "From an earlier run".to_owned(),
        |id| format!("From run #{id}"),
    )
}

/// Hidden answer rows, run time and test status.
fn summary(picker: &Picker, puzzle: Puzzle, part: u8, hidden: usize, width: u16) -> Line<'static> {
    let theme = picker.theme;
    let mut spans = Vec::new();
    if hidden > 0 {
        spans.push(Span::styled(
            format!("{} +{hidden} rows", theme.icons.ellipsis),
            theme.warning,
        ));
    }
    if let Some(time) = picker
        .run_part(puzzle, part, None)
        .and_then(|(success, _)| success.elapsed())
    {
        if !spans.is_empty() {
            spans.push(Span::raw(theme.icons.separator));
        }
        spans.push(Span::styled(theme.elapsed(time), theme.info));
    }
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
        let mut extra = vec![Span::styled(label, tone)];
        if !spans.is_empty() {
            extra.insert(0, Span::raw(theme.icons.separator));
        }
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
