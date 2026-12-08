use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::application::run::{DayFailure, PartStatus, RunExecution};

use super::{
    components::{execution_part, outcome_badge, panel, part_badge},
    picker::{Picker, ResultView, run_outcome},
    theme::Theme,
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
            let Some(run) = picker.runs.get(&(puzzle, part)) else {
                return;
            };
            let (year, day) = puzzle;
            (
                format!(" {year} / Day {day:02}{sep}Result "),
                run_lines(run, theme),
                outcome_badge(theme, run_outcome(run)).style,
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

fn run_lines(run: &RunExecution, theme: Theme) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if let Some(day) = run
        .progress_report
        .as_ref()
        .and_then(|report| report.days.first())
    {
        for part in &day.parts {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("Part {}{}", part.part, theme.icons.separator),
                    theme.accent,
                ),
                part_badge(theme, Some(part.status)),
            ]));
            if part.status == PartStatus::Succeeded {
                let execution = execution_part(run, part.part);
                if let Some(duration) = execution.and_then(|result| result.duration.as_ref()) {
                    let elapsed = std::time::Duration::new(duration.seconds, duration.nanoseconds);
                    lines.push(Line::styled(
                        format!("Time   {}", theme.elapsed(elapsed)),
                        theme.info,
                    ));
                }
                if let Some(answer) = execution.and_then(|result| result.answer.as_deref()) {
                    if answer.is_empty() {
                        lines.push(Line::from("Answer is empty"));
                    } else {
                        lines.extend(plain_lines(answer));
                    }
                } else {
                    lines.push(Line::from("Answer unavailable. Update aoc-toolkit in the solver's Cargo.toml, then rerun."));
                }
            }
            lines.push(Line::default());
        }
        let failure = match day.day_error {
            Some(DayFailure::Input) => Some("Runner could not read prepared input"),
            Some(DayFailure::Panic) => Some("Solver panicked outside a part"),
            None => None,
        };
        if let Some(failure) = failure {
            lines.push(Line::styled(failure, theme.error));
        }
    }
    if !run.diagnostics.trim().is_empty() {
        lines.push(Line::from("Runner diagnostics".bold()));
        lines.extend(plain_lines(&run.diagnostics));
    }
    if lines.is_empty() {
        lines.push(Line::from(format!("Runner exited with {}", run.status)));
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
