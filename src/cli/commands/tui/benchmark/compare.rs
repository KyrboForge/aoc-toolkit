use crate::cli::commands::tui::theme::Theme;
use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::Line,
    widgets::{Paragraph, Wrap},
};

use crate::benchmark::history::{
    BenchmarkRecord, Comparability, ComparePolicy, Comparison, HistoryFilter, Metadata,
    PartBaselineOutcome, PhaseComparison, Reason, RunId, compare_scoped, select_baselines,
};
use crate::cli::commands::tui::picker::Puzzle;

use super::format;
use super::history::HistoryPartFilter;

#[derive(Debug, Default)]
pub(crate) struct CompareViewState {
    pub baseline_id: Option<RunId>,
    pub target_id: Option<RunId>,
    pub part_filter: HistoryPartFilter,
    pub allow_incomparable: bool,
    pub show_details: bool,
    pub scroll: u16,
}

impl CompareViewState {
    pub(crate) fn reset_pair(&mut self) {
        self.baseline_id = None;
        self.target_id = None;
        self.allow_incomparable = false;
        self.scroll = 0;
    }

    pub(crate) fn set_pair(&mut self, baseline: Option<RunId>, target: Option<RunId>) {
        self.baseline_id = baseline;
        self.target_id = target;
        self.allow_incomparable = false;
        self.scroll = 0;
    }
}

pub(crate) struct ResolvedComparison<'a> {
    pub baseline: &'a BenchmarkRecord,
    pub target: &'a BenchmarkRecord,
    pub comparison: Comparison,
    pub needs_cross_env_confirm: bool,
}

pub(crate) fn puzzle_runs_newest_first(
    records: &[BenchmarkRecord],
    puzzle: Puzzle,
) -> Vec<&BenchmarkRecord> {
    let Ok(year) = u16::try_from(puzzle.0) else {
        return Vec::new();
    };
    let Ok(day) = u8::try_from(puzzle.1) else {
        return Vec::new();
    };
    let mut runs: Vec<&BenchmarkRecord> = records
        .iter()
        .filter(|record| record.parts.iter().any(|p| p.year == year && p.day == day))
        .collect();
    runs.sort_by(|lhs, rhs| rhs.cmp_chronological(lhs));
    runs
}

pub(crate) fn resolve_comparison<'a>(
    records: &'a [BenchmarkRecord],
    puzzle: Puzzle,
    state: &CompareViewState,
) -> Option<ResolvedComparison<'a>> {
    let runs = puzzle_runs_newest_first(records, puzzle);
    if runs.len() < 2 {
        return None;
    }

    let year = u16::try_from(puzzle.0).ok()?;
    let day = u8::try_from(puzzle.1).ok()?;
    let part = state.part_filter.as_option_u8();

    let target = state
        .target_id
        .as_ref()
        .and_then(|id| runs.iter().copied().find(|r| &r.run_id == id))
        .unwrap_or(runs[0]);

    let scope = HistoryFilter {
        year: Some(year),
        day: Some(day),
        part,
        ..Default::default()
    };

    let baseline = state
        .baseline_id
        .as_ref()
        .and_then(|id| {
            runs.iter()
                .copied()
                .find(|r| &r.run_id == id && r.run_id != target.run_id)
        })
        .or_else(|| default_baseline(&runs, target, &scope))
        .or_else(|| runs.iter().copied().find(|r| r.run_id != target.run_id))?;

    let policy = ComparePolicy {
        allow_incomparable: state.allow_incomparable,
    };
    let comparison = compare_scoped(baseline, target, Some(year), Some(day), part, policy);
    let needs_cross_env_confirm = !state.allow_incomparable
        && matches!(
            &comparison.comparability,
            Comparability::NotValid(reasons) if !reasons.contains(&Reason::NoMatchingParts)
        );

    Some(ResolvedComparison {
        baseline,
        target,
        comparison,
        needs_cross_env_confirm,
    })
}

/// Default baseline for the explicit pair: the run chosen by the shared
/// per-part engine for the first part that has one.
fn default_baseline<'a>(
    runs: &[&'a BenchmarkRecord],
    target: &BenchmarkRecord,
    scope: &HistoryFilter,
) -> Option<&'a BenchmarkRecord> {
    select_baselines(runs.iter().copied(), target, scope)
        .into_iter()
        .find_map(|result| match result.outcome {
            PartBaselineOutcome::Baseline(found) => Some(found.baseline_run_id),
            PartBaselineOutcome::NoBaseline(_) => None,
        })
        .and_then(|id| runs.iter().copied().find(|r| r.run_id == id))
}

/// Cycles `state.baseline_id` through candidate runs for `puzzle` (skipping `target`).
pub(crate) fn cycle_baseline(
    records: &[BenchmarkRecord],
    puzzle: Puzzle,
    state: &mut CompareViewState,
    step: isize,
) {
    let runs = puzzle_runs_newest_first(records, puzzle);
    if runs.len() < 2 {
        return;
    }
    let current_target_id = resolve_comparison(records, puzzle, state)
        .map_or_else(|| runs[0].run_id.clone(), |r| r.target.run_id.clone());
    let current_baseline_id =
        resolve_comparison(records, puzzle, state).map(|r| r.baseline.run_id.clone());

    let candidates: Vec<&BenchmarkRecord> = runs
        .into_iter()
        .filter(|r| r.run_id != current_target_id)
        .collect();
    if candidates.is_empty() {
        return;
    }
    let pos = current_baseline_id
        .as_ref()
        .and_then(|id| candidates.iter().position(|r| &r.run_id == id))
        .unwrap_or(0);
    let next = if step < 0 {
        (pos + candidates.len() - 1) % candidates.len()
    } else {
        (pos + 1) % candidates.len()
    };
    state.target_id = Some(current_target_id);
    state.baseline_id = Some(candidates[next].run_id.clone());
    state.allow_incomparable = false;
    state.scroll = 0;
}

pub(crate) fn draw(
    theme: Theme,
    frame: &mut Frame<'_>,
    records: &[BenchmarkRecord],
    puzzle: Puzzle,
    state: &mut CompareViewState,
    area: Rect,
) {
    if area.is_empty() {
        return;
    }
    let runs = puzzle_runs_newest_first(records, puzzle);
    let width = usize::from(area.width);

    let lines = if runs.is_empty() {
        vec![
            Line::from("No benchmarks recorded for this puzzle yet."),
            Line::from("Action: [s] Start a benchmark"),
        ]
    } else if runs.len() == 1 {
        vec![
            Line::from("Only 1 benchmark recorded for this puzzle."),
            Line::from("Record a second run or run again with [s] to compare."),
        ]
    } else if let Some(resolved) = resolve_comparison(records, puzzle, state) {
        build_comparison_lines(theme, &resolved, state, width)
    } else {
        vec![Line::from("Unable to resolve baseline and target runs.")]
    };

    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    let max_scroll = paragraph
        .line_count(area.width)
        .saturating_sub(usize::from(area.height));
    state.scroll = state
        .scroll
        .min(u16::try_from(max_scroll).unwrap_or(u16::MAX));
    frame.render_widget(paragraph.scroll((state.scroll, 0)), area);
}

fn build_comparison_lines(
    theme: Theme,
    resolved: &ResolvedComparison<'_>,
    state: &CompareViewState,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    append_header_lines(theme, &mut lines, resolved, state, width);
    append_comparability_lines(theme, &mut lines, resolved, width);
    if width >= 52 {
        lines.push(Line::default());
    }
    append_parts_lines(theme, &mut lines, resolved, width);
    if state.show_details {
        append_detail_lines(theme, &mut lines, resolved, width);
    }
    lines
}

fn append_header_lines(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    resolved: &ResolvedComparison<'_>,
    state: &CompareViewState,
    width: usize,
) {
    if width < 52 {
        lines.push(Line::from(format::truncate_ellipsis(
            theme,
            &format!(
                "{} -> {} ({})",
                format::short_run_id(&resolved.baseline.run_id),
                format::short_run_id(&resolved.target.run_id),
                state.part_filter.label()
            ),
            width,
        )));
        return;
    }

    let base_line = format!(
        "Baseline: {} ({}, {}, {}/{})",
        format::short_run_id(&resolved.baseline.run_id),
        format::timestamp_tight(&resolved.baseline.recorded_at),
        format::sanitize_single_line(&resolved.baseline.profile),
        format::sanitize_single_line(&resolved.baseline.environment.os),
        format::sanitize_single_line(&resolved.baseline.environment.arch),
    );
    let tgt_line = format!(
        "Target:   {} ({}, {}, {}/{})",
        format::short_run_id(&resolved.target.run_id),
        format::timestamp_tight(&resolved.target.recorded_at),
        format::sanitize_single_line(&resolved.target.profile),
        format::sanitize_single_line(&resolved.target.environment.os),
        format::sanitize_single_line(&resolved.target.environment.arch),
    );
    lines.push(Line::from(format::truncate_ellipsis(
        theme, &base_line, width,
    )));
    lines.push(Line::from(format::truncate_ellipsis(
        theme, &tgt_line, width,
    )));
    lines.push(Line::from(format::truncate_ellipsis(
        theme,
        &format!(
            "Scope: {}  {}",
            state.part_filter.label(),
            theme.chrome("(Tab part · ←/→ cycle baseline)")
        ),
        width,
    )));
}

fn append_comparability_lines(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    resolved: &ResolvedComparison<'_>,
    width: usize,
) {
    let cmp = &resolved.comparison;
    match &cmp.comparability {
        Comparability::Comparable => {
            lines.push(Line::from("Comparability: Comparable").bold());
        }
        Comparability::WithCaveats(caveats) => {
            lines.push(
                Line::from(format!("Comparability: With caveats ({})", caveats.len())).bold(),
            );
            for caveat in caveats {
                lines.push(Line::from(format::truncate_ellipsis(
                    theme,
                    &format!("  ! {caveat}"),
                    width,
                )));
            }
        }
        Comparability::NotValid(reasons) => {
            lines.push(Line::from("Comparability: Not valid").bold());
            for reason in reasons {
                lines.push(Line::from(format::truncate_ellipsis(
                    theme,
                    &format!("  x {reason}"),
                    width,
                )));
            }
        }
    }

    if cmp.cross_environment_caveat {
        lines.push(
            Line::from(format::truncate_ellipsis(
                theme,
                &theme.chrome("! CROSS-ENVIRONMENT COMPARISON: raw deltas only — NO verdict"),
                width,
            ))
            .bold(),
        );
    } else if resolved.needs_cross_env_confirm {
        lines.push(
            Line::from(format::truncate_ellipsis(
                theme,
                "[y] Confirm cross-environment raw comparison (no verdict)",
                width,
            ))
            .bold(),
        );
    }
}

fn append_parts_lines(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    resolved: &ResolvedComparison<'_>,
    width: usize,
) {
    let cmp = &resolved.comparison;
    if cmp.parts.is_empty() {
        if resolved.needs_cross_env_confirm {
            lines.push(Line::from(
                "Measurements hidden until cross-environment comparison is confirmed [y].",
            ));
        } else {
            lines.push(Line::from("No matching parts for the selected filter."));
        }
        return;
    }

    for part in &cmp.parts {
        lines.push(Line::from(format!("Part {}", part.part)).bold());
        lines.push(phase_line(theme, "Parse  ", &part.parse, width));
        lines.push(phase_line(theme, "Execute", &part.execute, width));
    }
}

fn append_detail_lines(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    resolved: &ResolvedComparison<'_>,
    width: usize,
) {
    lines.push(Line::default());
    lines.push(Line::from("Comparison details").bold());
    lines.push(Line::from(format::truncate_ellipsis(
        theme,
        &format!(
            "  Iterations: {} vs {}{}Warmup: {} vs {}",
            resolved.baseline.selection.iterations,
            resolved.target.selection.iterations,
            theme.icons.separator,
            resolved.baseline.selection.warmup,
            resolved.target.selection.warmup,
        ),
        width,
    )));
    lines.push(Line::from(format::truncate_ellipsis(
        theme,
        &format!(
            "  Runtime: {} vs {}",
            metadata_label(&resolved.baseline.runtime),
            metadata_label(&resolved.target.runtime),
        ),
        width,
    )));
    lines.push(Line::from(format::truncate_ellipsis(
        theme,
        &format!(
            "  Hardware: {} vs {}",
            metadata_label(&resolved.baseline.environment.hardware),
            metadata_label(&resolved.target.environment.hardware),
        ),
        width,
    )));
}

fn phase_line(theme: Theme, label: &str, phase: &PhaseComparison, width: usize) -> Line<'static> {
    let text = match phase {
        PhaseComparison::Measured {
            baseline_median_ns,
            target_median_ns,
            delta_ns,
            percent,
            verdict,
        } => {
            let base = format::duration(*baseline_median_ns);
            let tgt = format::duration(*target_median_ns);
            let delta = format::signed_delta(*delta_ns);
            let pct = format::percent_label(*percent);
            let v = format::verdict_label(theme, *verdict);
            if width < 52 {
                format!("  {label}: {tgt} ({pct}) {v}")
            } else {
                format!("  {label}: {base} -> {tgt}  ({delta}, {pct})  {v}")
            }
        }
        PhaseComparison::Excluded { reason } => format!("  {label}: Excluded ({reason})"),
    };
    Line::from(format::truncate_ellipsis(theme, &text, width))
}

fn metadata_label(meta: &Metadata<String>) -> String {
    match meta {
        Metadata::Available(value) => format::sanitize_single_line(value),
        Metadata::Unavailable(reason) => reason.as_str().to_owned(),
    }
}
