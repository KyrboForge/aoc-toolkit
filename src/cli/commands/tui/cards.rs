//! Result cards of the puzzle workspace, one per part.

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
    components::{outcome_badge, panel, part_badge},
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
    let retained = picker.run_part(puzzle, part, None);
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
            |state| outcome_badge(theme, state.last),
        )
    };
    let mut title = vec![Span::raw(format!(" Part {part}{sep}")), badge];
    // In the title, where it survives narrow cards that cut the summary line.
    if retained.is_some_and(|(_, stale)| stale) {
        title.push(Span::raw(sep));
        title.push(Span::styled("Stale", theme.warning));
    }
    title.push(Span::raw(" "));
    let title = Line::from(title);
    let block = panel(theme, title, selected && picker.panel == Panel::Parts);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [summary, body, actions] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(inner);

    let mut spans = Vec::new();
    if let Some(time) = retained.and_then(|(success, _)| success.elapsed()) {
        spans.push(Span::styled(
            format!("Time {}{sep}", theme.elapsed(time)),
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

    let lines = match retained.and_then(|(success, _)| success.answer()) {
        Some("") => vec![Line::from("Answer is empty")],
        // The user's answer is shown as is, also in ASCII themes.
        Some(answer) => plain_lines(answer),
        None if state.is_some_and(|state| state.last == Outcome::Panicked) => {
            vec![Line::styled("No answer", theme.muted)]
        }
        None if retained.is_some() => vec![Line::from("Answer unavailable")],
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
