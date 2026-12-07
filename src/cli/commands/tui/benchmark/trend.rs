use crate::cli::commands::tui::theme::Theme;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Stylize,
    symbols::Marker,
    text::{Line, Span},
    widgets::{Axis, Chart, Dataset, GraphType, Paragraph, Sparkline, Wrap},
};

use crate::benchmark::history::{
    BenchmarkRecord, Caveat, ComparePolicy, ExcludedTrendPoint, MetadataField, PhaseKind,
    PhaseRecord, TrendExclusion, TrendFilter, TrendPoint, TrendSeries, compare, trend_points,
};
use crate::cli::commands::tui::picker::Puzzle;

use super::format;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TrendSeriesSelector {
    pub part: u8,
    pub phase: PhaseKind,
}

impl Default for TrendSeriesSelector {
    fn default() -> Self {
        Self {
            part: 1,
            phase: PhaseKind::Execute,
        }
    }
}

impl TrendSeriesSelector {
    pub(crate) const fn cycle_next(&mut self) {
        *self = match (self.part, self.phase) {
            (1, PhaseKind::Execute) => Self {
                part: 1,
                phase: PhaseKind::Parse,
            },
            (1, PhaseKind::Parse) => Self {
                part: 2,
                phase: PhaseKind::Execute,
            },
            (2, PhaseKind::Execute) => Self {
                part: 2,
                phase: PhaseKind::Parse,
            },
            _ => Self {
                part: 1,
                phase: PhaseKind::Execute,
            },
        };
    }

    pub(crate) const fn toggle_part(&mut self) {
        self.part = if self.part == 1 { 2 } else { 1 };
    }

    pub(crate) const fn toggle_phase(&mut self) {
        self.phase = match self.phase {
            PhaseKind::Execute => PhaseKind::Parse,
            PhaseKind::Parse => PhaseKind::Execute,
        };
    }
}

#[derive(Debug, Default)]
pub(crate) struct TrendViewState {
    pub selector: TrendSeriesSelector,
    pub scroll: u16,
}

pub(crate) struct TrendAnalysis<'a> {
    pub points: Vec<TrendPoint>,
    pub anchor: Option<&'a BenchmarkRecord>,
    pub total_part_records: usize,
    pub excluded_failed_or_missing: usize,
    pub excluded: Vec<ExcludedTrendPoint>,
    /// Axes (`input`, `runtime`, `hardware`) whose comparability among the
    /// plotted points is unverified, per the shared verdict policy.
    pub unverified: Vec<&'static str>,
}

pub(crate) fn analyze_trend(
    records: &[BenchmarkRecord],
    puzzle: Puzzle,
    selector: TrendSeriesSelector,
) -> TrendAnalysis<'_> {
    let Ok(year) = u16::try_from(puzzle.0) else {
        return empty_analysis();
    };
    let Ok(day) = u8::try_from(puzzle.1) else {
        return empty_analysis();
    };

    let TrendSeries { points, excluded } = trend_points(
        records.iter(),
        year,
        day,
        selector.part,
        selector.phase,
        &TrendFilter::default(),
    );

    let mut total_part_records = 0usize;
    let mut excluded_failed_or_missing = 0usize;

    for record in records {
        let Some(part_record) = record.part(year, day, selector.part) else {
            continue;
        };
        total_part_records += 1;
        match part_record.phase(selector.phase) {
            PhaseRecord::Measured(_) => {}
            PhaseRecord::Failed(_) | PhaseRecord::Missing => excluded_failed_or_missing += 1,
        }
    }

    let anchor = points
        .last()
        .and_then(|latest| records.iter().find(|r| r.run_id == latest.run_id));

    let unverified = anchor.map_or_else(Vec::new, |anchor| {
        unverified_axes(
            anchor,
            points.iter().filter_map(|p| find_record(records, p)),
        )
    });

    TrendAnalysis {
        points,
        anchor,
        total_part_records,
        excluded_failed_or_missing,
        excluded,
        unverified,
    }
}

fn find_record<'a>(
    records: &'a [BenchmarkRecord],
    point: &TrendPoint,
) -> Option<&'a BenchmarkRecord> {
    records.iter().find(|r| r.run_id == point.run_id)
}

/// Uses the comparison policy that withholds verdicts: any caveat with
/// `withholds_verdict` between the anchor and a plotted record (the anchor
/// itself included) marks that axis as unverified.
fn unverified_axes<'a>(
    anchor: &BenchmarkRecord,
    plotted: impl Iterator<Item = &'a BenchmarkRecord>,
) -> Vec<&'static str> {
    let mut axes = Vec::new();
    for record in plotted {
        let comparison = compare(anchor, record, ComparePolicy::default());
        for caveat in comparison.comparability.caveats() {
            let label = match caveat {
                Caveat::UnknownInputIdentity => "input",
                Caveat::MissingMetadata(MetadataField::Runtime)
                | Caveat::DifferentRuntimeVersion => "runtime",
                Caveat::MissingMetadata(MetadataField::Hardware)
                | Caveat::DifferentHardware
                | Caveat::HardwareNotIdentified => "hardware",
                _ => continue,
            };
            if !axes.contains(&label) {
                axes.push(label);
            }
        }
    }
    axes.sort_by_key(|label| {
        ["input", "runtime", "hardware"]
            .iter()
            .position(|a| a == label)
    });
    axes
}

fn unverified_note(theme: Theme, analysis: &TrendAnalysis<'_>, width: usize) -> Option<String> {
    if analysis.unverified.is_empty() {
        return None;
    }
    let list = analysis.unverified.join(", ");
    Some(if width >= 72 {
        format!(
            "Unverified: {list}{}",
            theme.chrome(" · descriptive timing history, not a verified trend")
        )
    } else {
        format!("Unverified: {list}")
    })
}

const fn empty_analysis<'a>() -> TrendAnalysis<'a> {
    TrendAnalysis {
        points: Vec::new(),
        anchor: None,
        total_part_records: 0,
        excluded_failed_or_missing: 0,
        excluded: Vec::new(),
        unverified: Vec::new(),
    }
}

/// Normalizes raw `u64` nanosecond medians safely to `0..=1_000` using `u128`
/// arithmetic so neither `0` nor `u64::MAX` can overflow or divide by zero.
pub(crate) fn normalize_series(points: &[TrendPoint]) -> (u64, u64, Vec<u16>) {
    let Some(min_ns) = points.iter().map(|p| p.median_ns).min() else {
        return (0, 0, Vec::new());
    };
    let max_ns = points.iter().map(|p| p.median_ns).max().unwrap_or(min_ns);

    if max_ns == 0 {
        return (0, 0, vec![0; points.len()]);
    }
    if min_ns == max_ns {
        return (min_ns, max_ns, vec![500; points.len()]);
    }

    let span = u128::from(max_ns - min_ns);
    let scaled = points
        .iter()
        .map(|point| {
            let offset = u128::from(point.median_ns - min_ns);
            // Map to 100..=1000 so the smallest non-constant point stays visible on Sparkline.
            let raw = 100 + (offset * 900) / span;
            u16::try_from(raw.min(1_000)).unwrap_or(1_000)
        })
        .collect();
    (min_ns, max_ns, scaled)
}

pub(crate) fn draw(
    theme: Theme,
    frame: &mut Frame<'_>,
    records: &[BenchmarkRecord],
    puzzle: Puzzle,
    state: &mut TrendViewState,
    area: Rect,
) {
    if area.is_empty() {
        return;
    }

    let width = usize::from(area.width);
    let analysis = analyze_trend(records, puzzle, state.selector);
    let header = format!(
        "Trend: Part {}{}{}  (Tab switch part/phase)",
        state.selector.part,
        theme.icons.separator,
        state.selector.phase.as_str()
    );

    if analysis.points.len() < 2 {
        draw_insufficient_points(
            theme,
            frame,
            &analysis,
            state.selector,
            &header,
            width,
            area,
        );
        return;
    }

    draw_series(theme, frame, &analysis, state, &header, width, area);
}

fn draw_insufficient_points(
    theme: Theme,
    frame: &mut Frame<'_>,
    analysis: &TrendAnalysis<'_>,
    selector: TrendSeriesSelector,
    header: &str,
    width: usize,
    area: Rect,
) {
    let mut lines = vec![Line::from(format::truncate_ellipsis(theme, header, width)).bold()];
    if analysis.points.is_empty() {
        lines.push(Line::from(format::truncate_ellipsis(
            theme,
            &format!(
                "No comparable successful measurements for Part {} ({}).",
                selector.part,
                selector.phase.as_str()
            ),
            width,
        )));
        lines.push(Line::from("Need at least 2 points to plot a trend."));
    } else {
        let only = &analysis.points[0];
        lines.push(Line::from(format::truncate_ellipsis(
            theme,
            &theme.chrome(
                "Only 1 comparable measurement recorded — need at least 2 points to plot a trend.",
            ),
            width,
        )));
        lines.push(Line::from(format::truncate_ellipsis(
            theme,
            &format!(
                "Single point: {}{}{}",
                format::timestamp_compact(&only.ts),
                theme.icons.separator,
                format::duration(only.median_ns)
            ),
            width,
        )));
    }
    if let Some(note) = exclusion_note(analysis) {
        lines.push(Line::from(format::truncate_ellipsis(theme, &note, width)));
    }
    if analysis.total_part_records == 0 {
        lines.push(Line::from("Action: [s] Start a benchmark"));
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), area);
}

fn draw_series(
    theme: Theme,
    frame: &mut Frame<'_>,
    analysis: &TrendAnalysis<'_>,
    state: &mut TrendViewState,
    header: &str,
    width: usize,
    area: Rect,
) {
    let (min_ns, max_ns, scaled) = normalize_series(&analysis.points);
    let latest_ns = analysis.points.last().map_or(0, |p| p.median_ns);
    let anchor_desc = analysis.anchor.map_or_else(String::new, |anchor| {
        format!(
            "{} ({}/{})",
            format::sanitize_single_line(&anchor.profile),
            format::sanitize_single_line(&anchor.environment.os),
            format::sanitize_single_line(&anchor.environment.arch)
        )
    });

    let mut summary_lines =
        vec![Line::from(format::truncate_ellipsis(theme, header, width)).bold()];
    let stats_line = format_stats_line(
        theme,
        analysis.points.len(),
        latest_ns,
        min_ns,
        max_ns,
        &anchor_desc,
        width,
    );
    summary_lines.push(Line::from(format::truncate_ellipsis(
        theme,
        &stats_line,
        width,
    )));
    if let Some(note) = unverified_note(theme, analysis, width) {
        summary_lines
            .push(Line::from(format::truncate_ellipsis(theme, &note, width)).style(theme.warning));
    }
    if let Some(note) = exclusion_note(analysis) {
        summary_lines.push(Line::from(format::truncate_ellipsis(theme, &note, width)));
    }

    let summary_height = u16::try_from(summary_lines.len()).unwrap_or(2);
    let show_table = area.height >= summary_height + 11;
    let table_height = if show_table { 4 } else { 0 };
    let [summary_area, plot_area, table_area] = Layout::vertical([
        Constraint::Length(summary_height),
        Constraint::Min(1),
        Constraint::Length(table_height),
    ])
    .areas(area);

    frame.render_widget(
        Paragraph::new(summary_lines).wrap(Wrap { trim: false }),
        summary_area,
    );

    if plot_area.height >= 7 && plot_area.width >= 38 {
        render_chart(
            theme,
            frame,
            &analysis.points,
            min_ns,
            max_ns,
            &scaled,
            plot_area,
        );
    } else {
        render_sparkline(theme, frame, max_ns, &scaled, plot_area);
    }

    if show_table {
        let mut point_lines = Vec::with_capacity(analysis.points.len());
        for (idx, point) in analysis.points.iter().enumerate().rev() {
            let line = format!(
                "#{:<2} {}{}{} ({})",
                idx + 1,
                format::timestamp_tight(&point.ts),
                theme.icons.separator,
                format::duration(point.median_ns),
                format::short_run_id(&point.run_id),
            );
            point_lines.push(Line::from(format::truncate_ellipsis(theme, &line, width)));
        }
        let paragraph = Paragraph::new(point_lines).wrap(Wrap { trim: false });
        let max_scroll = paragraph
            .line_count(table_area.width)
            .saturating_sub(usize::from(table_area.height));
        state.scroll = state
            .scroll
            .min(u16::try_from(max_scroll).unwrap_or(u16::MAX));
        frame.render_widget(paragraph.scroll((state.scroll, 0)), table_area);
    }
}

fn format_stats_line(
    theme: Theme,
    count: usize,
    latest_ns: u64,
    min_ns: u64,
    max_ns: u64,
    anchor_desc: &str,
    width: usize,
) -> String {
    let sep = theme.icons.separator;
    if min_ns == max_ns {
        if width < 52 {
            format!("{count} pts{sep}Constant {}", format::duration(min_ns))
        } else {
            format!(
                "{count} pts{sep}{anchor_desc}{sep}Constant at {}",
                format::duration(min_ns)
            )
        }
    } else if width < 52 {
        format!(
            "{count} pts{sep}Now {} ({}..{})",
            format::duration(latest_ns),
            format::duration(min_ns),
            format::duration(max_ns),
        )
    } else {
        format!(
            "{count} pts{sep}Latest {}{sep}Min {}{sep}Max {}",
            format::duration(latest_ns),
            format::duration(min_ns),
            format::duration(max_ns),
        )
    }
}

fn render_sparkline(theme: Theme, frame: &mut Frame<'_>, max_ns: u64, scaled: &[u16], area: Rect) {
    let data: Vec<u64> = scaled.iter().copied().map(u64::from).collect();
    let max_bound = if max_ns == 0 { 1 } else { 1_000 };
    let spark = Sparkline::default()
        .data(&data)
        .max(max_bound)
        .style(theme.info);
    frame.render_widget(spark, area);
    theme.ascii_plot(frame, area);
}

fn render_chart(
    theme: Theme,
    frame: &mut Frame<'_>,
    points: &[TrendPoint],
    min_ns: u64,
    max_ns: u64,
    scaled: &[u16],
    area: Rect,
) {
    let coords: Vec<(f64, f64)> = scaled
        .iter()
        .enumerate()
        .map(|(idx, &val)| {
            let x = f64::from(u16::try_from(idx).unwrap_or(u16::MAX));
            let y = f64::from(val) / 10.0;
            (x, y)
        })
        .collect();
    let max_x =
        f64::from(u16::try_from(points.len().saturating_sub(1)).unwrap_or(u16::MAX)).max(1.0);

    let y_labels = if min_ns == max_ns {
        if max_ns == 0 {
            vec![Span::from("0 ns"), Span::from("0 ns")]
        } else {
            vec![
                Span::from(format::duration(min_ns)),
                Span::from(format::duration(min_ns)),
            ]
        }
    } else {
        let center_ns = min_ns + (max_ns - min_ns) / 2;
        vec![
            Span::from(format::duration(min_ns)),
            Span::from(format::duration(center_ns)),
            Span::from(format::duration(max_ns)),
        ]
    };

    let first_ts = points
        .first()
        .map_or_else(String::new, |p| format::timestamp_tight(&p.ts));
    let last_ts = points
        .last()
        .map_or_else(String::new, |p| format::timestamp_tight(&p.ts));

    let datasets = vec![
        Dataset::default()
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .style(theme.info)
            .data(&coords),
    ];

    let chart = Chart::new(datasets)
        .x_axis(
            Axis::default()
                .bounds([0.0, max_x])
                .labels(vec![Span::from(first_ts), Span::from(last_ts)]),
        )
        .y_axis(Axis::default().bounds([0.0, 100.0]).labels(y_labels));
    frame.render_widget(chart, area);
    // Ratatui draws the history timestamps on the bottom row.
    theme.ascii_plot(
        frame,
        Rect {
            height: area.height - 1,
            ..area
        },
    );
}

fn exclusion_note(analysis: &TrendAnalysis<'_>) -> Option<String> {
    let mut notes = Vec::new();
    if analysis.excluded_failed_or_missing > 0 {
        notes.push(format!(
            "{} failed/missing excluded",
            analysis.excluded_failed_or_missing
        ));
    }
    if !analysis.excluded.is_empty() {
        let mut reasons: Vec<TrendExclusion> = Vec::new();
        for reason in analysis.excluded.iter().flat_map(|p| &p.reasons) {
            if !reasons.contains(reason) {
                reasons.push(*reason);
            }
        }
        let reasons: Vec<String> = reasons.iter().map(ToString::to_string).collect();
        notes.push(format!(
            "{} excluded: differs in {}",
            analysis.excluded.len(),
            reasons.join(", ")
        ));
    }
    if notes.is_empty() {
        None
    } else {
        Some(format!("Note: {}", notes.join(", ")))
    }
}
