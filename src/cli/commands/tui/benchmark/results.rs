use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::benchmark::history::{
    Comparability, NoBaselineReason, PartBaselineOutcome, PhaseComparison, PhaseKind,
};

use super::super::{components, mouse::Mouse, theme::Theme};
use super::{
    BenchmarkResultView, BenchmarkWorkspace, RecordingStatusView, RunOutcomeBanner, compare,
    format, history, trend, view,
};

pub(super) fn draw(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &BenchmarkWorkspace,
    can_start: bool,
    mut area: Rect,
    mouse: &Mouse,
) -> bool {
    let Some(result) = &workspace.last_result else {
        return false;
    };
    if area.width < 96
        || area.height < 26
        || result.summary.completed_parts == 0
        || workspace.result_details
        || workspace.in_flight.is_some()
        || !matches!(
            workspace.last_outcome_banner,
            None | Some(RunOutcomeBanner::Completed)
        )
    {
        return false;
    }

    let [trend_area, comparison_area] =
        Layout::horizontal([Constraint::Percentage(58), Constraint::Fill(1)])
            .spacing(2)
            .areas(area);
    let comparison_block = components::filled_panel(theme, " COMPARISON ", false);
    let comparison = Paragraph::new(comparison_lines(theme, result)).wrap(Wrap { trim: true });
    let comparison_rows = rows(&comparison, comparison_block.inner(comparison_area).width);
    let status = Paragraph::new(view::wide_result_status(theme, workspace, result))
        .wrap(Wrap { trim: true });
    let status_rows = rows(&status, area.width);
    // Keep at least a table header and two record rows. Long warnings fall back
    // to the ordinary scrolling Results view.
    let panel_room = area.height.saturating_sub(status_rows.saturating_add(8));
    let min_middle = comparison_rows.saturating_add(2).max(7);
    if panel_room.saturating_sub(5) < min_middle {
        return false;
    }
    let middle_height = min_middle.max(panel_room.saturating_sub(7));

    view::draw_compact_result_config(
        theme,
        frame,
        workspace,
        can_start,
        components::take_top(&mut area, 1),
        mouse,
    );
    view::draw_result_cards(theme, frame, result, &mut area, true);
    frame.render_widget(status, components::take_top(&mut area, status_rows));
    components::take_top(&mut area, 1);
    let middle = components::take_top(&mut area, middle_height);
    let sized = |column: Rect| Rect::new(column.x, middle.y, column.width, middle.height);
    frame.render_widget(comparison.block(comparison_block), sized(comparison_area));
    draw_trend(theme, frame, workspace, result, sized(trend_area));
    components::take_top(&mut area, 1);
    draw_recent(theme, frame, workspace, result, area);
    true
}

fn rows(paragraph: &Paragraph<'_>, width: u16) -> u16 {
    u16::try_from(paragraph.line_count(width)).unwrap_or(u16::MAX)
}

pub(super) fn part_baseline(
    result: &BenchmarkResultView,
    part: u8,
) -> Option<&PartBaselineOutcome> {
    result
        .comparison
        .as_ref()?
        .iter()
        .find(|baseline| baseline.key.part == part)
        .map(|baseline| &baseline.outcome)
}

fn no_baseline_reason(result: &BenchmarkResultView) -> &'static str {
    match result.recording {
        RecordingStatusView::Saved { .. } => "Benchmark history comparison unavailable",
        RecordingStatusView::Skipped(_) => "Recording disabled for this run",
        RecordingStatusView::NotRecorded(_) => "No valid run record",
        RecordingStatusView::Failed(_) => "Recording failed",
        RecordingStatusView::DemoNotPersisted => "Demo comparison unavailable",
    }
}

pub(super) fn baseline_cards(
    result: &BenchmarkResultView,
    part: u8,
    theme: Theme,
) -> [(&'static str, String, String, ratatui::style::Style); 2] {
    let mut delta = "n/a".to_owned();
    let mut delta_note = "No baseline";
    let mut label = "No baseline";
    let mut reason = match part_baseline(result, part) {
        Some(PartBaselineOutcome::NoBaseline(reason)) => match reason {
            NoBaselineReason::NoEarlierResult => "No earlier record",
            NoBaselineReason::NoSuccessfulEarlierResult => "Earlier runs failed",
            NoBaselineReason::NoComparableEarlierResult => "No comparable run",
            NoBaselineReason::NotFoundWithinScanLimit(_) => "Scan limit reached",
        }
        .into(),
        _ => "See comparison panel".into(),
    };
    if let Some(PartBaselineOutcome::Baseline(found)) = part_baseline(result, part) {
        let comparability = &found.comparison.comparability;
        label = history::comparability_label(comparability);
        delta_note = "vs baseline";
        if let Some(PhaseComparison::Measured { percent, .. }) = found
            .comparison
            .parts
            .iter()
            .find(|p| p.part == part)
            .map(|p| &p.execute)
        {
            delta = format::percent_label(*percent);
        }
        reason = match comparability {
            Comparability::Comparable => format::short_run_id(&found.baseline_run_id),
            Comparability::WithCaveats(items) => {
                items.first().map_or_else(String::new, ToString::to_string)
            }
            Comparability::NotValid(items) => {
                items.first().map_or_else(String::new, ToString::to_string)
            }
        };
    }
    let delta_label = if theme.is_ascii() {
        "EXEC DELTA"
    } else {
        "EXEC Δ"
    };
    [
        (delta_label, delta, delta_note.into(), theme.warning),
        ("BASELINE", label.into(), reason, theme.accent),
    ]
}

pub(super) fn comparison_lines(theme: Theme, result: &BenchmarkResultView) -> Vec<Line<'static>> {
    let Some(parts) = result.comparison.as_ref().filter(|parts| !parts.is_empty()) else {
        return vec![Line::styled(
            format!("No baseline: {}", no_baseline_reason(result)),
            theme.warning,
        )];
    };

    let assessments: Vec<_> = parts
        .iter()
        .filter_map(|part| match &part.outcome {
            PartBaselineOutcome::Baseline(found) => Some(&found.comparison.comparability),
            PartBaselineOutcome::NoBaseline(_) => None,
        })
        .collect();
    let shared = assessments
        .first()
        .copied()
        .filter(|first| assessments.len() > 1 && assessments.iter().all(|other| other == first));

    let mut lines = Vec::new();
    for part in parts {
        let part_no = part.key.part;
        match &part.outcome {
            PartBaselineOutcome::NoBaseline(reason) => {
                lines.push(Line::styled(
                    format!("P{part_no} no baseline: {reason}"),
                    theme.warning,
                ));
            }
            PartBaselineOutcome::Baseline(found) => {
                let cmp = &found.comparison;
                lines.push(Line::styled(
                    format!(
                        "P{part_no} vs {}{}{}",
                        format::short_run_id(&found.baseline_run_id),
                        theme.icons.separator,
                        history::comparability_label(&cmp.comparability)
                    ),
                    theme.text().bold(),
                ));
                for part in &cmp.parts {
                    lines.push(delta_line(theme, "Execution", &part.execute));
                    lines.push(delta_line(theme, "Parse", &part.parse));
                }
                if shared.is_none() {
                    append_comparability(&mut lines, theme, &cmp.comparability);
                }
            }
        }
    }
    if let Some(assessment) = shared {
        append_comparability(&mut lines, theme, assessment);
    }
    lines
}

fn append_comparability(lines: &mut Vec<Line<'static>>, theme: Theme, assessment: &Comparability) {
    lines.extend(
        assessment
            .caveats()
            .iter()
            .map(|reason| Line::styled(format!("! {reason}"), theme.warning)),
    );
    lines.extend(
        assessment
            .reasons()
            .iter()
            .map(|reason| Line::styled(format!("! {reason}"), theme.warning)),
    );
    if !assessment.verdicts_allowed() {
        lines.push(Line::styled("No performance verdict", theme.muted.bold()));
        lines.push(Line::styled(
            "Differences are descriptive and not attributable to a code change.",
            theme.muted,
        ));
    }
}

fn delta_line(theme: Theme, label: &str, phase: &PhaseComparison) -> Line<'static> {
    match phase {
        PhaseComparison::Measured {
            delta_ns,
            percent,
            verdict,
            ..
        } => {
            let verdict = verdict.map_or_else(String::new, |verdict| {
                format!(" {}", format::verdict_label(theme, Some(verdict)))
            });
            Line::styled(
                format!(
                    "{label:<10} {} ({}){verdict}",
                    format::signed_delta(*delta_ns),
                    format::percent_label(*percent)
                ),
                theme.text(),
            )
        }
        PhaseComparison::Excluded { reason } => {
            Line::styled(format!("{label:<10} Excluded ({reason})"), theme.muted)
        }
    }
}

fn draw_trend(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &BenchmarkWorkspace,
    result: &BenchmarkResultView,
    area: Rect,
) {
    let part = result
        .days
        .first()
        .and_then(|day| day.parts.iter().map(|part| part.part).min())
        .unwrap_or(1);
    let block = components::filled_panel(
        theme,
        format!(" EXECUTION TREND{}HISTORY ", theme.icons.separator),
        false,
    );
    let mut inner = block.inner(area);
    frame.render_widget(block, area);
    let analysis = trend::analyze_trend(
        &workspace.records,
        result.puzzle,
        trend::TrendSeriesSelector {
            part,
            phase: PhaseKind::Execute,
        },
    );
    let label = Line::styled(
        format!(
            "Part {part}{}Median per recorded run",
            theme.icons.separator
        ),
        theme.muted,
    );
    frame.render_widget(label, components::take_top(&mut inner, 1));
    if let Some(note) = trend::unverified_note(theme, &analysis, usize::from(inner.width)) {
        frame.render_widget(
            Line::styled(note, theme.warning),
            components::take_top(&mut inner, 1),
        );
    }
    if let Some(note) = trend::exclusion_note(&analysis) {
        let note = Paragraph::new(note)
            .style(theme.muted)
            .wrap(Wrap { trim: true });
        let height = rows(&note, inner.width).min(inner.height.saturating_sub(1));
        frame.render_widget(note, components::take_top(&mut inner, height));
    }
    if analysis.points.is_empty() {
        frame.render_widget(
            Line::styled("No recorded execution medians", theme.muted),
            inner,
        );
        return;
    }
    let track_width = inner.width.saturating_sub(29);
    let (_, _, fills) = trend::normalize_series(&analysis.points, track_width);
    let plotted = analysis.points.iter().zip(fills);
    let count = plotted.len().min(usize::from(inner.height));
    let pitch = if usize::from(inner.height) >= count * 2 {
        2
    } else {
        1
    };
    let skip = plotted.len() - count;
    for (index, (point, fill)) in plotted.enumerate().skip(skip) {
        let latest = index + 1 == analysis.points.len();
        let label = if latest {
            "Latest".into()
        } else {
            format::timestamp_tight(&point.ts)
        };
        let tone = if latest {
            theme.success.bold()
        } else {
            theme.muted
        };
        let [bar, track] = trend::plot_bar(theme, fill, track_width, latest);
        let line = Line::from_iter([
            Span::styled(format!("{label:<13}"), tone),
            bar,
            track,
            Span::styled(format!(" {}", format::duration(point.median_ns)), tone),
        ]);
        let row = components::take_top(&mut inner, pitch);
        frame.render_widget(line, row);
    }
}

fn draw_recent(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &BenchmarkWorkspace,
    result: &BenchmarkResultView,
    area: Rect,
) {
    let block = components::filled_panel(theme, " RECENT RECORDS ", false);
    let mut inner = block.inner(area);
    frame.render_widget(block, area);
    let columns = [23, 14, 17, 17, 18];
    let headings = [
        "RECORDED",
        "TARGET",
        "PARSE MEDIAN",
        "EXEC MEDIAN",
        "COMPARABILITY",
    ];
    frame.render_widget(
        components::table_header(
            theme,
            Line::from_iter(history::table_cells(theme, columns, headings)),
        ),
        components::take_top(&mut inner, 1),
    );

    let puzzle = result.puzzle;
    let year = u16::try_from(puzzle.0).unwrap_or_default();
    let day = u8::try_from(puzzle.1).unwrap_or_default();
    let runs = compare::puzzle_runs_newest_first(&workspace.records, puzzle);
    let parts = result
        .days
        .first()
        .map_or(&[][..], |day| day.parts.as_slice());
    let mut entries = runs
        .iter()
        .flat_map(|record| {
            parts.iter().filter_map(|part| {
                record
                    .part(year, day, part.part)
                    .map(|part| (*record, part))
            })
        })
        .peekable();
    if entries.peek().is_none() {
        frame.render_widget(
            Line::styled("No history records for this target", theme.muted),
            inner,
        );
    }
    for (record, part) in entries.take(usize::from(inner.height)) {
        let comparability = match part_baseline(result, part.part) {
            Some(PartBaselineOutcome::Baseline(found)) => runs
                .iter()
                .find(|r| r.run_id == found.baseline_run_id)
                .map_or("Baseline unloaded", |baseline| {
                    history::record_comparability(
                        Some(baseline),
                        record,
                        year,
                        day,
                        Some(part.part),
                    )
                }),
            _ => "No baseline",
        };
        let values = [
            &format::timestamp_compact(&record.recorded_at),
            &format!("{year}/{day:02} P{}", part.part),
            &history::phase_median(&part.parse),
            &history::phase_median(&part.execute),
            comparability,
        ];
        let tones = [
            theme.text(),
            theme.muted,
            theme.info,
            theme.success,
            theme.text(),
        ];
        let line = Line::from_iter(
            history::table_cells(theme, columns, values)
                .zip(tones)
                .map(|(span, tone)| span.style(tone)),
        );
        frame.render_widget(line, components::take_top(&mut inner, 1));
    }
}
