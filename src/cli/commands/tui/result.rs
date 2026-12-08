use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::application::run::{DayFailure, PartStatus};

use super::{
    components::{outcome_badge, panel},
    picker::{Outcome, Picker, Puzzle, ResultView, RunAttempt, RunIssue, Selection},
    work::Operation,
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
    let block = panel(theme, title, true).title_style(tone.bold());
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
