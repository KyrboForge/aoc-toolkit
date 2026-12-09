use ratatui::text::{Line, Span};

use crate::benchmark::history::{
    Comparability, NoBaselineReason, PartBaselineOutcome, PhaseComparison,
};

use super::super::theme::Theme;
use super::{BenchmarkResultView, RecordingStatusView, format, history};

pub(super) fn overview_comparison(
    theme: Theme,
    result: &BenchmarkResultView,
    year: u16,
    day: u8,
    part: u8,
    width: usize,
) -> Vec<Line<'static>> {
    let outcome = result.comparison.iter().flatten().find(|baseline| {
        let key = baseline.key;
        (key.year, key.day, key.part) == (year, day, part)
    });
    let found = match outcome.map(|entry| &entry.outcome) {
        Some(PartBaselineOutcome::Baseline(found)) => found,
        no_baseline => {
            let reason = match no_baseline {
                Some(PartBaselineOutcome::NoBaseline(NoBaselineReason::NoEarlierResult)) => {
                    "no earlier run for this part"
                }
                Some(PartBaselineOutcome::NoBaseline(
                    NoBaselineReason::NoSuccessfulEarlierResult,
                )) => "earlier runs failed",
                Some(PartBaselineOutcome::NoBaseline(
                    NoBaselineReason::NoComparableEarlierResult,
                )) => "no comparable earlier run",
                Some(PartBaselineOutcome::NoBaseline(
                    NoBaselineReason::NotFoundWithinScanLimit(_),
                )) => "history scan limit reached",
                _ => no_baseline_reason(result),
            };
            return vec![Line::styled(format!("No verdict: {reason}"), theme.muted)];
        }
    };

    let comparison = &found.comparison;
    let separator = theme.icons.separator;
    let assessment = &comparison.comparability;
    let mut status = Line::styled(format!("Execution vs baseline{separator}"), theme.muted);
    if let Some(PhaseComparison::Measured {
        percent,
        verdict: Some(verdict),
        ..
    }) = comparison
        .parts
        .iter()
        .find(|entry| (entry.year, entry.day, entry.part) == (year, day, part))
        .map(|part| &part.execute)
    {
        status.push_span(Span::styled(
            format!(
                "{} ({})",
                format::verdict_label(theme, Some(*verdict)),
                format::percent_label(*percent)
            ),
            theme.text(),
        ));
    } else {
        status.push_span(Span::styled("No verdict", theme.text().bold()));
    }

    let caveats = assessment.caveats();
    let reasons = assessment.reasons();
    let primary_reason = reasons.first().map(ToString::to_string).or_else(|| {
        caveats
            .iter()
            .find(|caveat| caveat.withholds_verdict())
            .or_else(|| caveats.first())
            .map(ToString::to_string)
    });
    if let Some(reason) = primary_reason {
        let more = caveats.len() + reasons.len() - 1;
        let suffix = if more == 0 {
            String::new()
        } else {
            format!(" (+{more})")
        };
        let caveat = Span::styled(format!("Caveat: {reason}{suffix}"), theme.warning);
        if status.width() + Span::raw(separator).width() + caveat.width() <= width {
            status.push_span(separator);
            status.push_span(caveat);
        } else {
            return vec![status, Line::from(caveat)];
        }
    }
    vec![status]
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
