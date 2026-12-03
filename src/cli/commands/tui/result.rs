use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::Line,
    widgets::{Paragraph, Wrap},
};

use crate::application::run::{DayFailure, PartStatus, RunExecution};

use super::{
    picker::{Picker, ResultView},
    view::panel,
};

pub(super) fn draw(frame: &mut Frame<'_>, picker: &mut Picker, view: ResultView, area: Rect) {
    let (title, lines) = match view {
        ResultView::Registry => (
            " Registry diagnostics ".to_owned(),
            plain_lines(picker.registry_diagnostics.as_deref().unwrap_or_default()),
        ),
        ResultView::Test(puzzle, part) => {
            let Some(report) = picker.tests.get(&(puzzle, part)) else {
                return;
            };
            let (year, day) = puzzle;
            (
                part.map_or_else(
                    || format!(" {year} / Day {day:02} · Tests "),
                    |part| format!(" {year} / Day {day:02} · Part {part} tests "),
                ),
                plain_lines(&report.render()),
            )
        }
        ResultView::Run(puzzle) => {
            let Some(run) = picker.recent.get(&puzzle) else {
                return;
            };
            let (year, day) = puzzle;
            (format!(" {year} / Day {day:02} · Result "), run_lines(run))
        }
    };
    let block = panel(title);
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

fn run_lines(run: &RunExecution) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if let Some(day) = run
        .progress_report
        .as_ref()
        .and_then(|report| report.days.first())
    {
        for part in &day.parts {
            let status = match part.status {
                PartStatus::Succeeded => "Passed",
                PartStatus::Panicked => "Panicked",
            };
            lines.push(Line::from(format!("Part {} · {status}", part.part).bold()));
            if part.status == PartStatus::Succeeded {
                let execution = run
                    .execution_report
                    .as_ref()
                    .and_then(|report| report.days.first())
                    .and_then(|day| {
                        day.parts
                            .iter()
                            .find(|candidate| candidate.part == part.part)
                    });
                if let Some(duration) = execution.and_then(|result| result.duration.as_ref()) {
                    let elapsed = std::time::Duration::new(duration.seconds, duration.nanoseconds);
                    lines.push(Line::from(format!("Time   {elapsed:.2?}")));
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
            lines.push(Line::from(failure));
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

fn plain_lines(value: &str) -> Vec<Line<'static>> {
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
