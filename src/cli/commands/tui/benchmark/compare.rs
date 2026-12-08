use crate::cli::commands::tui::theme::Theme;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Stylize,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::benchmark::history::{
    BenchmarkRecord, Change, Comparability, ComparePolicy, Comparison, HistoryFilter, Metadata,
    PartBaselineOutcome, PhaseComparison, Reason, RunId, compare_scoped, select_baselines,
};
use crate::cli::commands::tui::picker::Puzzle;

use super::super::components;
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
    let mut area = area;
    let mut block = None;
    let lines = if runs.is_empty() {
        vec![
            Line::from("No benchmarks recorded for this puzzle yet."),
            Line::from("Action: [s] Start benchmark"),
        ]
    } else if runs.len() == 1 {
        vec![
            Line::from("Only 1 benchmark recorded for this puzzle."),
            Line::from("Record a second run or run again [s] to compare."),
        ]
    } else if let Some(resolved) = resolve_comparison(records, puzzle, state) {
        let lines = comparison_lines(theme, frame, &resolved, state, &mut area);
        if area.width >= 80 && area.height >= 8 {
            block = Some(components::filled_panel(theme, " DELTAS ", false));
        }
        lines
    } else {
        vec![Line::from("Unable to resolve baseline and target runs.")]
    };
    let inner = block.as_ref().map_or(area, |block| block.inner(area));
    let mut paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    let max_scroll = paragraph
        .line_count(inner.width)
        .saturating_sub(usize::from(inner.height));
    if let Some(block) = block {
        paragraph = paragraph.block(block);
    }
    state.scroll = state
        .scroll
        .min(u16::try_from(max_scroll).unwrap_or(u16::MAX));
    frame.render_widget(paragraph.scroll((state.scroll, 0)), area);
}

fn comparison_lines(
    theme: Theme,
    frame: &mut Frame<'_>,
    resolved: &ResolvedComparison<'_>,
    state: &CompareViewState,
    area: &mut Rect,
) -> Vec<Line<'static>> {
    let scope = Line::styled(
        format!(
            "Scope: {} {}",
            state.part_filter.label(),
            theme.chrome("(Tab part · ←/→ cycle baseline)")
        ),
        theme.muted,
    );
    let narrow = area.width < 76;
    let rich = !narrow && area.height >= 14;
    // Small views lead with the verdicts; identity details follow below the fold.
    let compact = narrow || area.height < 10;
    let cards = [("Baseline", resolved.baseline), ("Target", resolved.target)];
    let mut lines = Vec::new();
    let mut metadata = Vec::new();
    if rich {
        frame.render_widget(scope, components::take_top(area, 1));
        let pair = components::take_top(area, 4);
        let columns = Layout::horizontal([Constraint::Fill(1); 2])
            .spacing(2)
            .split(pair);
        for ((label, record), &column) in cards.into_iter().zip(columns.iter()) {
            let block = components::filled_panel(
                theme,
                format!(" {} ", label.to_uppercase()),
                label == "Target",
            );
            let inner = block.inner(column);
            let mut record = record_lines(theme, "", record);
            for line in &mut record {
                *line = Line::styled(
                    format::truncate_ellipsis(theme, &line.to_string(), usize::from(inner.width)),
                    line.style,
                );
            }
            frame.render_widget(Paragraph::new(record.to_vec()).block(block), column);
        }
        components::take_top(area, 1);
    } else if compact {
        lines.push(Line::styled(
            format!(
                "{} -> {}",
                format::short_run_id(&resolved.baseline.run_id),
                format::short_run_id(&resolved.target.run_id),
            ),
            theme.surfaces.elevated.bold(),
        ));
        for (label, record) in cards {
            let [_, environment] = record_lines(theme, label, record);
            metadata.push(Line::from(format!("{label}: {environment}")));
        }
        metadata.push(Line::from(format!("Scope: {}", state.part_filter.label())));
    } else {
        for (label, record) in cards {
            lines.extend(record_lines(theme, label, record));
        }
        lines.push(scope);
    }

    let caveats = comparability_lines(theme, resolved);
    let warning = !matches!(
        &resolved.comparison.comparability,
        Comparability::Comparable
    );
    let panel = components::warning_panel(theme, caveats.clone());
    let panel_height = u16::try_from(panel.line_count(area.width)).unwrap_or(u16::MAX);
    if rich && warning && panel_height + 5 <= area.height {
        frame.render_widget(panel, components::take_top(area, panel_height));
        components::take_top(area, 1);
    } else {
        let tone = if warning {
            theme.surfaces.warning_fill
        } else {
            theme.success
        };
        lines.extend(caveats.into_iter().map(|line| line.style(tone)));
    }

    append_parts_lines(theme, &mut lines, &mut metadata, resolved, area.width);
    lines.extend(metadata);
    if state.show_details {
        append_detail_lines(theme, &mut lines, resolved);
    }
    lines
}

fn record_lines(theme: Theme, label: &str, record: &BenchmarkRecord) -> [Line<'static>; 2] {
    let id = format::short_run_id(&record.run_id);
    let identity = if label.is_empty() {
        id
    } else {
        format!("{label}: {id}")
    };
    [
        Line::styled(identity, theme.surfaces.elevated.bold()),
        Line::styled(
            format!(
                "{}{sep}{}{sep}{}/{}",
                format::timestamp_tight(&record.recorded_at),
                format::sanitize_single_line(&record.profile),
                format::sanitize_single_line(&record.environment.os),
                format::sanitize_single_line(&record.environment.arch),
                sep = theme.icons.separator,
            ),
            theme.muted,
        ),
    ]
}

fn comparability_lines(theme: Theme, resolved: &ResolvedComparison<'_>) -> Vec<Line<'static>> {
    let cmp = &resolved.comparison;
    let mut lines = match &cmp.comparability {
        Comparability::Comparable => vec![Line::from("Comparability: Comparable").bold()],
        Comparability::WithCaveats(caveats) => {
            let mut lines =
                vec![Line::from(format!("Comparability: With caveats ({})", caveats.len())).bold()];
            lines.extend(
                caveats
                    .iter()
                    .map(|caveat| Line::from(format!(" ! {caveat}"))),
            );
            lines
        }
        Comparability::NotValid(reasons) => {
            let mut lines = vec![Line::from("Comparability: Not valid").bold()];
            lines.extend(
                reasons
                    .iter()
                    .map(|reason| Line::from(format!(" x {reason}"))),
            );
            lines
        }
    };
    if cmp.cross_environment_caveat {
        lines.push(
            Line::from(
                theme.chrome("! CROSS-ENVIRONMENT COMPARISON: raw deltas only — NO verdict"),
            )
            .bold(),
        );
    } else if resolved.needs_cross_env_confirm {
        lines.push(Line::from("[y] Confirm cross-environment raw comparison (no verdict)").bold());
    } else if !cmp.comparability.verdicts_allowed() {
        lines.push(Line::raw("No performance verdict").bold());
    }
    lines
}

fn append_parts_lines(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    full: &mut Vec<Line<'static>>,
    resolved: &ResolvedComparison<'_>,
    width: u16,
) {
    let cmp = &resolved.comparison;
    if cmp.parts.is_empty() {
        lines.push(Line::from(if resolved.needs_cross_env_confirm {
            "Measurements hidden until cross-environment comparison is confirmed [y]."
        } else {
            "No matching parts for the selected filter."
        }));
        return;
    }
    let aligned = width >= 76;
    for part in &cmp.parts {
        let heading = if aligned {
            format!(
                "{:<10}{:>14}{:>14}  DELTA",
                format!("Part {}", part.part),
                "BASELINE",
                "TARGET"
            )
        } else {
            format!("Part {}", part.part)
        };
        lines.push(components::table_header(theme, Line::from(heading)));
        for (label, phase) in [("Parse:", &part.parse), ("Execute:", &part.execute)] {
            append_phase(theme, lines, label, phase, aligned);
            if let PhaseComparison::Measured {
                baseline_median_ns,
                target_median_ns,
                delta_ns,
                ..
            } = phase
                && !aligned
            {
                full.push(Line::raw(format!(
                    "P{} {label} {} -> {} {}",
                    part.part,
                    format::duration(*baseline_median_ns),
                    format::duration(*target_median_ns),
                    format::signed_delta(*delta_ns),
                )));
            }
        }
    }
}

fn append_detail_lines(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    resolved: &ResolvedComparison<'_>,
) {
    lines.push(Line::default());
    lines.push(components::table_header(
        theme,
        Line::raw("Comparison details"),
    ));
    lines.push(Line::from(format!(
        "Iterations: {} -> {}{sep}Warmup: {} -> {}",
        resolved.baseline.selection.iterations,
        resolved.target.selection.iterations,
        resolved.baseline.selection.warmup,
        resolved.target.selection.warmup,
        sep = theme.icons.separator,
    )));
    lines.push(Line::from(format!(
        "Runtime: {} -> {}",
        metadata_label(&resolved.baseline.runtime),
        metadata_label(&resolved.target.runtime),
    )));
    lines.push(Line::from(format!(
        "Hardware: {} -> {}",
        metadata_label(&resolved.baseline.environment.hardware),
        metadata_label(&resolved.target.environment.hardware),
    )));
}

fn append_phase(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    label: &str,
    phase: &PhaseComparison,
    aligned: bool,
) {
    let PhaseComparison::Measured {
        baseline_median_ns,
        target_median_ns,
        delta_ns,
        percent,
        verdict,
    } = phase
    else {
        if let PhaseComparison::Excluded { reason } = phase {
            lines.push(Line::styled(
                format!(" {label} Excluded ({reason})"),
                theme.muted,
            ));
        }
        return;
    };
    let (baseline, target) = (
        format::duration(*baseline_median_ns),
        format::duration(*target_median_ns),
    );
    let percent = format::percent_label(*percent);
    let tone = match verdict {
        Some(Change::Faster) => theme.surfaces.success_fill,
        Some(Change::Slower) => theme.surfaces.warning_fill,
        Some(Change::Similar) => theme.surfaces.info_fill,
        None => theme.surfaces.elevated.patch(theme.muted),
    };
    let badge = Span::styled(
        format!(" {} ", format::verdict_label(theme, *verdict)),
        tone.bold(),
    );
    if aligned {
        let delta = format::signed_delta(*delta_ns);
        lines.push(Line::from(vec![
            Span::raw(format!("{label:<10}{baseline:>14}{target:>14}  ")),
            Span::styled(format!("{delta:>13} {percent:>8}"), theme.info),
            Span::raw(" "),
            badge,
        ]));
    } else {
        lines.push(Line::from(vec![
            Span::raw(format!("{label:<9} {target} ")),
            Span::styled(format!("{percent} "), theme.info),
            badge,
        ]));
    }
}

fn metadata_label(meta: &Metadata<String>) -> String {
    match meta {
        Metadata::Available(value) => format::sanitize_single_line(value),
        Metadata::Unavailable(reason) => reason.as_str().to_owned(),
    }
}
