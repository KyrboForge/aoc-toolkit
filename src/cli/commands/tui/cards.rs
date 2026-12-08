//! Result cards of the puzzle workspace, one per part.

use std::time::Duration;

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::application::{progress::VerifiedStar, run::PartStatus};

use super::{
    calendar,
    components::{execution_part, outcome_badge, panel, part_badge},
    picker::{Outcome, Panel, Picker, Puzzle},
    result::plain_lines,
    work::{Operation, Task},
};

const SIDE_BY_SIDE_WIDTH: u16 = 60;
/// Borders, summary, one answer line and the actions.
const CARD_HEIGHT: u16 = 5;

pub(super) fn draw(
    frame: &mut Frame<'_>,
    picker: &Picker,
    task: Option<&Task>,
    puzzle: Puzzle,
    area: Rect,
) {
    if area.height < CARD_HEIGHT {
        return;
    }
    let halves = [Constraint::Fill(1), Constraint::Fill(1)];
    let areas: [Rect; 2] = if area.width >= SIDE_BY_SIDE_WIDTH {
        Layout::horizontal(halves).areas(area)
    } else if area.height >= 2 * CARD_HEIGHT {
        Layout::vertical(halves).areas(area)
    } else {
        let selected = u8::from(picker.part.selected() == Some(1)) + 1;
        card(frame, picker, task, puzzle, selected, area);
        return;
    };
    for (part, area) in [1, 2].into_iter().zip(areas) {
        card(frame, picker, task, puzzle, part, area);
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
    let sep = theme.icons.separator;
    let selected = picker.part.selected() == Some(usize::from(part - 1));
    let state = picker.cards.get(&(puzzle, part));
    let run = state
        .and_then(|state| state.shown)
        .and_then(|shown| picker.runs.get(&(puzzle, shown)));
    let status = run
        .and_then(|run| run.progress_report.as_ref()?.days.first())
        .and_then(|day| day.parts.iter().find(|result| result.part == part))
        .map(|result| result.status);
    let running = task
        .and_then(|task| task.request.target())
        .is_some_and(|target| {
            target.operation == Operation::Run
                && target.puzzle == puzzle
                && target.part.is_none_or(|only| only == part)
        });
    let badge = if running {
        Span::styled("Running", theme.info.bold())
    } else {
        state.map_or_else(
            || part_badge(theme, None),
            |state| {
                let outcome = match (state.last, status) {
                    (Outcome::Cancelled | Outcome::RunFailed, _) | (_, None) => state.last,
                    (_, Some(PartStatus::Succeeded)) => Outcome::RanOk,
                    (_, Some(PartStatus::Panicked)) => Outcome::Panicked,
                };
                outcome_badge(theme, outcome)
            },
        )
    };
    let title = Line::from(vec![
        Span::raw(format!(" Part {part}{sep}")),
        badge,
        Span::raw(" "),
    ]);
    let block = panel(theme, title, selected && picker.panel == Panel::Parts);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [summary, body, actions] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(inner);

    let execution = run.and_then(|run| execution_part(run, part));
    let mut spans = Vec::new();
    if let Some(duration) = execution.and_then(|result| result.duration.as_ref()) {
        let time = Duration::new(duration.seconds, duration.nanoseconds);
        spans.push(Span::styled(
            format!("{}{sep}", theme.elapsed(time)),
            theme.info,
        ));
    }
    let snapshot = calendar::snapshot(picker, puzzle.0);
    spans.push(match calendar::verified(snapshot, puzzle.1, part) {
        VerifiedStar::Earned => Span::styled("Star earned", theme.star),
        VerifiedStar::Missing => Span::styled("No star", theme.muted),
        VerifiedStar::Unknown => Span::styled("Star ?", theme.muted),
    });
    frame.render_widget(Line::from(spans), summary);

    let lines = match execution.and_then(|result| result.answer.as_deref()) {
        Some("") => vec![Line::from("Answer is empty")],
        // The user's answer is shown as is, also in ASCII themes.
        Some(answer) => plain_lines(answer),
        None if status == Some(PartStatus::Panicked) => {
            vec![Line::styled("No answer", theme.muted)]
        }
        None if run.is_some() => vec![Line::from("Answer unavailable")],
        None => vec![Line::styled("No result this session", theme.muted)],
    };
    let answer = Paragraph::new(lines).wrap(Wrap { trim: false });
    let more = answer.line_count(body.width) > usize::from(body.height);
    frame.render_widget(answer, body);

    let code = KeyCode::Char(if part == 1 { '1' } else { '2' });
    let mut hints = Vec::new();
    if task.is_none() && picker.copy_target(code).is_some() {
        hints.push(format!("{part} Copy"));
    }
    if selected && picker.result_for(Some(puzzle)).is_some() {
        hints.push("d Details".into());
    }
    if more {
        hints.push("more below".into());
    }
    frame.render_widget(Line::styled(hints.join(sep), theme.key_hint), actions);
}
