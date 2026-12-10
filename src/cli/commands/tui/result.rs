use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::application::run::{DayFailure, PartStatus};

use super::{
    components::{action_chip, filled_panel, outcome_badge, take_top},
    mouse::Hit,
    picker::{Outcome, Picker, Puzzle, ResultView, RunAttempt, RunIssue, Selection},
    work::{Operation, Target, Task},
};

pub(super) fn draw(frame: &mut Frame<'_>, picker: &mut Picker, view: ResultView, area: Rect) {
    let theme = picker.theme;
    let sep = theme.icons.separator;
    let (title, lines, tone) = match view {
        ResultView::Registry => (
            " Registry diagnostics ".to_owned(),
            plain_lines(picker.registry_diagnostics.as_deref().unwrap_or_default()),
            theme.warning,
        ),
        ResultView::Failure(target) => {
            let Some(error) = picker.failures.get(&target) else {
                return;
            };
            let (year, day) = target.puzzle;
            let part = target
                .part
                .map_or_else(String::new, |part| format!("Part {part}{sep}"));
            let operation = match target.operation {
                Operation::Run => "Run",
                Operation::Test => "Test",
            };
            (
                format!(" {year} / Day {day:02}{sep}{part}{operation} failed "),
                plain_lines(error),
                theme.error,
            )
        }
        ResultView::Test(puzzle, part) => {
            let Some(report) = picker.tests.get(&(puzzle, part)) else {
                return;
            };
            let (year, day) = puzzle;
            (
                part.map_or_else(
                    || format!(" {year} / Day {day:02}{sep}Tests "),
                    |part| format!(" {year} / Day {day:02}{sep}Part {part} tests "),
                ),
                plain_lines(&report.render()),
                if report.is_success() {
                    theme.success
                } else {
                    theme.error
                },
            )
        }
        ResultView::Run(puzzle, part) => {
            let Some(attempt) = picker.runs.get(&(puzzle, part)) else {
                return;
            };
            let (year, day) = puzzle;
            (
                format!(" {year} / Day {day:02}{sep}Result "),
                run_lines(picker, puzzle, part, attempt),
                outcome_badge(theme, attempt.outcome).style,
            )
        }
    };
    let block = filled_panel(theme, title, true).title_style(tone.bold());
    let inner = block.inner(area);
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    let maximum = paragraph
        .line_count(inner.width)
        .saturating_sub(usize::from(inner.height));
    picker.result_scroll = picker
        .result_scroll
        .min(u16::try_from(maximum).unwrap_or(u16::MAX));
    frame.render_widget(
        paragraph.scroll((picker.result_scroll, 0)).block(block),
        area,
    );
}

/// Rows [`draw_attempt`] needs.
pub(super) fn attempt_rows(
    picker: &Picker,
    task: Option<&Task>,
    puzzle: Puzzle,
    width: u16,
) -> u16 {
    let Some((selection, attempt)) = picker.latest_run(puzzle) else {
        return 0;
    };
    let target = Target {
        operation: Operation::Run,
        puzzle,
        part: selection,
    };
    let chips = attempt_actions(
        picker,
        task,
        target,
        attempt.id,
        attempt.outcome != Outcome::RanOk,
    );
    let (_, inline) = attempt_header(picker, puzzle, selection, attempt, width, &chips);
    let diagnostics = attempt_diagnostics(attempt);
    let excerpt = if diagnostics.trim().is_empty() {
        0
    } else {
        let lines = Paragraph::new(plain_lines(diagnostics)).wrap(Wrap { trim: false });
        u16::try_from(lines.line_count(width).min(3)).unwrap_or_default()
    };
    1 + u16::from(!inline) + excerpt
}

/// The `LAST RUN` summary, its actions and a short diagnostics excerpt.
pub(super) fn draw_attempt(
    frame: &mut Frame<'_>,
    picker: &Picker,
    task: Option<&Task>,
    puzzle: Puzzle,
    mut area: Rect,
) -> u16 {
    let Some((selection, attempt)) = picker.latest_run(puzzle) else {
        return 0;
    };
    let theme = picker.theme;
    let height = area
        .height
        .min(attempt_rows(picker, task, puzzle, area.width));
    area.height = height;
    let target = Target {
        operation: Operation::Run,
        puzzle,
        part: selection,
    };
    let chips = attempt_actions(
        picker,
        task,
        target,
        attempt.id,
        attempt.outcome != Outcome::RanOk,
    );
    let (line, inline) = attempt_header(picker, puzzle, selection, attempt, area.width, &chips);
    let row = take_top(&mut area, 1);
    let chip_row = if inline {
        let x = row.x + u16::try_from(line.width()).unwrap_or(row.width);
        frame.render_widget(line, row);
        Rect {
            x: x + 1,
            width: row.right().saturating_sub(x + 1),
            ..row
        }
    } else {
        frame.render_widget(line, row);
        take_top(&mut area, 1)
    };
    if !chips.is_empty() {
        frame.render_widget(picker.mouse.chips(chip_row, chips), chip_row);
    }
    let excerpt = Paragraph::new(plain_lines(attempt_diagnostics(attempt)))
        .wrap(Wrap { trim: false })
        .style(if attempt.outcome == Outcome::RanOk {
            theme.muted
        } else {
            theme.error
        });
    if !attempt_diagnostics(attempt).trim().is_empty() {
        frame.render_widget(excerpt, area);
    }
    height
}

/// Columns the chips take, with the spaces before each.
fn chips_width(chips: &[(Span<'static>, Option<Hit>)]) -> usize {
    chips.iter().map(|(chip, _)| chip.width() + 1).sum()
}

/// The summary line, and whether the chips share its row. The line sheds its tail
/// before the chips take a row away from the answer cards.
fn attempt_header(
    picker: &Picker,
    puzzle: Puzzle,
    selection: Selection,
    attempt: &RunAttempt,
    width: u16,
    chips: &[(Span<'static>, Option<Hit>)],
) -> (Line<'static>, bool) {
    let chips = chips_width(chips);
    let room = width.saturating_sub(u16::try_from(chips).unwrap_or(width));
    let line = attempt_line(picker, puzzle, selection, attempt, room);
    if line.width() + chips <= usize::from(width) {
        (line, true)
    } else {
        let line = attempt_line(picker, puzzle, selection, attempt, width);
        (line, false)
    }
}

/// `LAST RUN ✓ Ran OK · both parts · time · run #N`, dropping the tail that does not fit.
fn attempt_line(
    picker: &Picker,
    puzzle: Puzzle,
    selection: Selection,
    attempt: &RunAttempt,
    width: u16,
) -> Line<'static> {
    let theme = picker.theme;
    let outcome = outcome_badge(theme, attempt.outcome);
    let icon = if attempt.outcome == Outcome::RanOk {
        theme.icons.ran
    } else {
        theme.icons.panicked
    };
    let mut line = Line::from(vec![
        Span::styled("LAST RUN ", theme.muted.bold()),
        Span::styled(format!("{icon} "), outcome.style),
        outcome,
    ]);
    let mut tail =
        vec![selection.map_or_else(|| "both parts".into(), |part| format!("part {part}"))];
    if attempt.outcome == Outcome::RanOk {
        let times: Vec<_> = [1, 2]
            .into_iter()
            .filter(|part| selection.is_none_or(|only| only == *part))
            .filter_map(
                |part| match picker.run_part(puzzle, part, Some(selection)) {
                    Some((success, false)) => success.elapsed(),
                    _ => None,
                },
            )
            .collect();
        if !times.is_empty() {
            tail.push(theme.elapsed(times.into_iter().sum()));
        }
    }
    tail.extend(attempt.id.map(|id| format!("run #{id}")));
    for text in tail {
        let span = Span::styled(format!("{}{text}", theme.icons.separator), theme.muted);
        if line.width() + span.width() <= usize::from(width) {
            line.spans.push(span);
        }
    }
    line
}

fn attempt_diagnostics(attempt: &RunAttempt) -> &str {
    match &attempt.result {
        Ok(run) if !run.diagnostics.trim().is_empty() => run.diagnostics.as_str(),
        Ok(run) if !run.has_timings && run.status.success() => {
            "Timing report unavailable. Update the solver runner."
        }
        Err(RunIssue::Failed(error)) => error,
        Ok(_) | Err(RunIssue::Cancelled) => "",
    }
}

fn attempt_actions(
    picker: &Picker,
    task: Option<&Task>,
    target: Target,
    id: Option<u64>,
    failed: bool,
) -> Vec<(Span<'static>, Option<Hit>)> {
    let theme = picker.theme;
    let puzzle = target.puzzle;
    let selection = target.part;
    let has_logs = picker.latest_log_is(target, id);
    let can_retry =
        task.is_none() && picker.last_target == Some(target) && picker.is_puzzle_runnable(puzzle);
    let can_detail = picker.result_for(Some(puzzle)).is_some_and(
        |view| matches!(view, ResultView::Run(shown, part) if shown == puzzle && part == selection),
    );
    let mut actions = Vec::new();
    if has_logs {
        actions.push((
            action_chip(theme, "l", "Logs", false),
            Some(Hit::Key(KeyCode::Char('l'))),
        ));
    }
    // After success the cards already offer details and `r` already reruns.
    if can_retry && failed {
        actions.push((
            action_chip(theme, "R", "Retry", true),
            Some(Hit::Key(KeyCode::Char('R'))),
        ));
    }
    if can_detail && failed {
        actions.push((
            action_chip(theme, "d", "Details", false),
            Some(Hit::Key(KeyCode::Char('d'))),
        ));
    }
    actions
}

fn run_lines(
    picker: &Picker,
    puzzle: Puzzle,
    selection: Selection,
    attempt: &RunAttempt,
) -> Vec<Line<'static>> {
    let theme = picker.theme;
    let mut lines = Vec::new();
    if let Err(RunIssue::Failed(error)) = &attempt.result {
        lines.push(Line::styled("Run failed", theme.error));
        lines.extend(plain_lines(error));
    }
    let report = attempt.result.as_ref().ok();
    let day = report.and_then(|report| report.progress.as_ref()?.days.first());
    let parts = selection.as_ref().map_or(&[1, 2][..], std::slice::from_ref);
    for &part in parts {
        let status = day.and_then(|day| day.parts.iter().find(|item| item.part == part));
        let retained = picker.run_part(puzzle, part, Some(selection));
        if status.is_none() && retained.is_none() {
            continue;
        }
        let outcome = match status.map(|item| item.status) {
            Some(PartStatus::Succeeded) => Outcome::RanOk,
            Some(PartStatus::Panicked) => Outcome::Panicked,
            None => attempt.outcome,
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("Part {part}{}", theme.icons.separator),
                theme.accent,
            ),
            outcome_badge(theme, outcome),
        ]));
        if let Some((success, stale)) = retained {
            if stale {
                lines.push(Line::styled(
                    "Stale result from earlier success",
                    theme.warning,
                ));
            }
            match success.answer() {
                Some("") => lines.push(Line::from("Answer is empty")),
                Some(answer) => lines.extend(plain_lines(answer)),
                None => lines.push(Line::from(
                "Answer unavailable. Update aoc-toolkit in the solver's Cargo.toml, then rerun.",
                )),
            }
            if let Some(elapsed) = success.elapsed() {
                lines.push(Line::styled(
                    format!("Time   {}", theme.elapsed(elapsed)),
                    theme.info,
                ));
            }
        }
        lines.push(Line::default());
    }

    match &attempt.result {
        Ok(run) => {
            if let Some(failure) = day.and_then(|day| day.day_error) {
                let message = match failure {
                    DayFailure::Input => "Runner could not read prepared input",
                    DayFailure::Panic => "Solver panicked outside a part",
                };
                lines.push(Line::styled(message, theme.error));
            }
            if !run.diagnostics.trim().is_empty() {
                lines.push(Line::from("Runner diagnostics".bold()));
                lines.extend(plain_lines(&run.diagnostics));
            }
            if lines.is_empty() {
                lines.push(Line::from(format!("Runner exited with {}", run.status)));
            }
        }
        Err(RunIssue::Failed(_)) => {}
        Err(RunIssue::Cancelled) => lines.push(Line::styled("Cancelled", theme.warning)),
    }
    lines
}

pub(super) fn plain_lines(value: &str) -> Vec<Line<'static>> {
    value
        .split('\n')
        .map(|line| {
            let clean: String = line
                .trim_end_matches('\r')
                .chars()
                .map(|ch| if ch.is_control() { ' ' } else { ch })
                .collect();
            Line::from(clean)
        })
        .collect()
}
