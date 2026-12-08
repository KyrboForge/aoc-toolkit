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
    components::{action_chip, filled_panel, outcome_badge, outcome_chip, take_top},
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

pub(super) fn has_attempt(picker: &Picker, puzzle: Puzzle) -> bool {
    picker.latest_run(puzzle).is_some()
}

pub(super) fn draw_attempt(
    frame: &mut Frame<'_>,
    picker: &Picker,
    task: Option<&Task>,
    puzzle: Puzzle,
    area: Rect,
) -> u16 {
    let Some((selection, attempt)) = picker.latest_run(puzzle) else {
        return 0;
    };
    if area.height < 3 {
        return 0;
    }
    let theme = picker.theme;
    let target = Target {
        operation: Operation::Run,
        puzzle,
        part: selection,
    };
    let part_label = selection.map_or_else(|| "BOTH PARTS".into(), |part| format!("PART {part}"));
    let id = attempt.id.map_or_else(String::new, |id| format!("  #{id}"));
    let block = filled_panel(
        theme,
        format!(" LATEST RUN ATTEMPT  /  {part_label}{id} "),
        false,
    )
    .style(theme.surfaces.shell);
    let stale = [1, 2].into_iter().any(|part| {
        selection.is_none_or(|only| only == part)
            && picker
                .run_part(puzzle, part, Some(selection))
                .is_some_and(|(_, stale)| stale)
    });
    let diagnostics = attempt_diagnostics(attempt);
    let actions = attempt_actions(picker, task, target, attempt.id);
    let outcome = outcome_chip(theme, attempt.outcome);
    let excerpt = Paragraph::new(plain_lines(diagnostics))
        .wrap(Wrap { trim: false })
        .style(if attempt.outcome == Outcome::RanOk {
            theme.muted
        } else {
            theme.error
        });
    let diagnostic_rows = if diagnostics.trim().is_empty() {
        0
    } else {
        u16::try_from(excerpt.line_count(block.inner(area).width).min(3)).unwrap_or_default()
    };
    let spacious = area.height >= 9 && (stale || diagnostic_rows > 0);
    let desired = 3
        + diagnostic_rows
        + u16::from(stale)
        + u16::from(!actions.is_empty())
        + 2 * u16::from(spacious);
    let area = Rect {
        height: area.height.min(desired),
        ..area
    };
    let mut inner = block.inner(area);
    frame.render_widget(block, area);
    if spacious {
        take_top(&mut inner, 1);
    }
    frame.render_widget(Line::from(outcome), take_top(&mut inner, 1));
    if spacious {
        take_top(&mut inner, 1);
    }
    let reserve = u16::from(stale) + u16::from(!actions.is_empty());
    let excerpt_height = diagnostic_rows.min(
        inner
            .height
            .saturating_sub(reserve.min(inner.height.saturating_sub(1))),
    );
    frame.render_widget(excerpt, take_top(&mut inner, excerpt_height));
    if stale && inner.height > u16::from(!actions.is_empty()) {
        frame.render_widget(
            Line::styled(
                "Earlier answer retained / no submission prefill",
                theme.warning,
            ),
            take_top(&mut inner, 1),
        );
    }
    let action_area = take_top(&mut inner, 1);
    frame.render_widget(picker.mouse.chips(action_area, actions), action_area);
    area.height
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
    if can_retry {
        actions.push((
            action_chip(theme, "R", "Retry", true),
            Some(Hit::Key(KeyCode::Char('R'))),
        ));
    }
    if can_detail {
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
            if let Some(elapsed) = success.elapsed() {
                lines.push(Line::styled(
                    format!("Time   {}", theme.elapsed(elapsed)),
                    theme.info,
                ));
            }
            match success.answer() {
                Some("") => lines.push(Line::from("Answer is empty")),
                Some(answer) => lines.extend(plain_lines(answer)),
                None => lines.push(Line::from(
                "Answer unavailable. Update aoc-toolkit in the solver's Cargo.toml, then rerun.",
                )),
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
