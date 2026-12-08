use crate::cli::commands::tui::theme::Theme;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Stylize,
    text::{Line, Span},
    widgets::{List, ListState, Paragraph, Wrap},
};

use crate::benchmark::history::{
    BenchmarkRecord, Comparability, ComparePolicy, HistoryWarning, PhaseRecord, RecordStatus,
    RunId, compare_scoped,
};
use crate::cli::commands::tui::picker::Puzzle;

use super::super::components;
use super::format;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum HistoryPartFilter {
    #[default]
    All,
    Part1,
    Part2,
}

impl HistoryPartFilter {
    pub(crate) const fn next(self) -> Self {
        match self {
            Self::All => Self::Part1,
            Self::Part1 => Self::Part2,
            Self::Part2 => Self::All,
        }
    }

    pub(crate) const fn prev(self) -> Self {
        match self {
            Self::All => Self::Part2,
            Self::Part1 => Self::All,
            Self::Part2 => Self::Part1,
        }
    }

    pub(crate) const fn as_option_u8(self) -> Option<u8> {
        match self {
            Self::All => None,
            Self::Part1 => Some(1),
            Self::Part2 => Some(2),
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::All => "All parts",
            Self::Part1 => "Part 1",
            Self::Part2 => "Part 2",
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct HistoryViewState {
    pub part_filter: HistoryPartFilter,
    pub list_state: ListState,
    pub selected_baseline: Option<RunId>,
}

impl HistoryViewState {
    pub(crate) fn clamp_selection(&mut self, len: usize) {
        if len == 0 {
            self.list_state.select(None);
            return;
        }
        let next = self
            .list_state
            .selected()
            .map_or(0, |index| index.min(len - 1));
        self.list_state.select(Some(next));
    }

    pub(crate) fn move_selection(&mut self, delta: isize, len: usize) {
        if len == 0 {
            self.list_state.select(None);
            return;
        }
        let current = self.list_state.selected().unwrap_or(0);
        let next = if delta < 0 {
            current.saturating_sub(delta.unsigned_abs())
        } else {
            current
                .saturating_add(delta.unsigned_abs())
                .min(len.saturating_sub(1))
        };
        self.list_state.select(Some(next));
    }
}

pub(crate) fn puzzle_has_any_records(records: &[BenchmarkRecord], puzzle: Puzzle) -> bool {
    let Ok(year) = u16::try_from(puzzle.0) else {
        return false;
    };
    let Ok(day) = u8::try_from(puzzle.1) else {
        return false;
    };
    records
        .iter()
        .any(|record| record.parts.iter().any(|p| p.year == year && p.day == day))
}

pub(crate) fn filtered_records_for_puzzle(
    records: &[BenchmarkRecord],
    puzzle: Puzzle,
    part_filter: HistoryPartFilter,
) -> Vec<&BenchmarkRecord> {
    let Ok(year) = u16::try_from(puzzle.0) else {
        return Vec::new();
    };
    let Ok(day) = u8::try_from(puzzle.1) else {
        return Vec::new();
    };
    let part = part_filter.as_option_u8();
    let mut matching: Vec<&BenchmarkRecord> = records
        .iter()
        .filter(|record| {
            record.parts.iter().any(|entry| {
                entry.year == year && entry.day == day && part.is_none_or(|p| entry.part == p)
            })
        })
        .collect();
    matching.sort_by(|lhs, rhs| rhs.cmp_chronological(lhs));
    matching
}

pub(crate) fn draw(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &mut super::BenchmarkWorkspace,
    puzzle: Puzzle,
    area: Rect,
    mouse: &super::super::mouse::Mouse,
) {
    if area.is_empty() {
        return;
    }

    let has_any = puzzle_has_any_records(&workspace.records, puzzle);
    let filtered =
        filtered_records_for_puzzle(&workspace.records, puzzle, workspace.history.part_filter);
    workspace.history.clamp_selection(filtered.len());

    let header_lines = build_header_lines(
        theme,
        workspace.history.part_filter,
        filtered.len(),
        &workspace.warnings,
        workspace.history_error.as_deref(),
        usize::from(area.width),
    );
    let header_height = u16::try_from(header_lines.len()).unwrap_or(2);
    let mut list_area = area;
    let header_area = components::take_top(&mut list_area, header_height);
    frame.render_widget(
        Paragraph::new(header_lines).wrap(Wrap { trim: false }),
        header_area,
    );
    if filtered.is_empty() {
        let lines = empty_state_lines(theme, has_any, workspace.history.part_filter);
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), list_area);
        return;
    }
    let wide = area.width >= 76;
    let selected = workspace
        .history
        .list_state
        .selected()
        .and_then(|idx| filtered.get(idx));
    let detail = selected.map(|record| selected_run_detail(theme, record, puzzle, wide));
    let detail_height = detail.as_ref().map_or(0, |lines| {
        let body = Paragraph::new(lines.clone()).wrap(Wrap { trim: false });
        let height = body
            .line_count(area.width.saturating_sub(4))
            .saturating_add(2);
        u16::try_from(height)
            .unwrap_or(u16::MAX)
            .min(list_area.height.saturating_sub(3))
    });
    let count = u16::try_from(filtered.len()).unwrap_or(u16::MAX);
    let list_height = (count + 1).min(list_area.height.saturating_sub(detail_height));
    let [mut list_area, detail_area, _] = Layout::vertical([
        Constraint::Length(list_height),
        Constraint::Length(detail_height),
        Constraint::Min(0),
    ])
    .areas(list_area);

    let width = usize::from(list_area.width).saturating_sub(2);
    let columns = history_columns(wide, width);
    draw_column_headings(theme, frame, &mut list_area, columns);
    let baseline = workspace
        .history
        .selected_baseline
        .as_ref()
        .or(workspace.compare.baseline_id.as_ref())
        .and_then(|id| workspace.records.iter().find(|record| &record.run_id == id));
    let items = filtered.iter().map(|record| {
        format_history_row(
            theme,
            record,
            puzzle,
            &workspace.history,
            workspace.compare.target_id.as_ref(),
            baseline,
            columns,
        )
    });
    let list = List::new(items)
        .highlight_symbol(theme.icons.highlight)
        .highlight_style(theme.selection);
    frame.render_stateful_widget(list, list_area, &mut workspace.history.list_state);
    mouse.rows(
        list_area,
        workspace.history.list_state.offset(),
        filtered.len(),
        |index| Some(super::super::mouse::Hit::BenchmarkHistory(index)),
    );
    if let Some(detail) = detail
        && detail_area.height >= 3
    {
        let block = components::filled_panel(theme, " SELECTED RECORD ", false);
        frame.render_widget(
            Paragraph::new(detail)
                .wrap(Wrap { trim: false })
                .block(block),
            detail_area,
        );
    }
}

fn draw_column_headings(theme: Theme, frame: &mut Frame<'_>, list: &mut Rect, columns: [usize; 6]) {
    if list.height >= 2 {
        let header = components::take_top(list, 1);
        let mut line = Line::raw("  ");
        line.spans.extend(table_cells(
            theme,
            columns,
            [
                "STATE",
                "RECORDED",
                "P1 MEDIAN",
                "P2 MEDIAN",
                "PROFILE / ENV",
                "COMPARABILITY",
            ],
        ));
        frame
            .buffer_mut()
            .set_style(header, theme.surfaces.elevated);
        frame.render_widget(components::table_header(theme, line), header);
    }
}

fn build_header_lines(
    theme: Theme,
    part_filter: HistoryPartFilter,
    count: usize,
    warnings: &[HistoryWarning],
    history_error: Option<&str>,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let filter_line = format!(
        "Filter: {}{}{count} run{} (Tab switch part)",
        part_filter.label(),
        theme.icons.separator,
        if count == 1 { "" } else { "s" }
    );
    lines.push(Line::from(format::truncate_ellipsis(theme, &filter_line, width)).bold());

    lines.extend(
        history_notices(theme, warnings, history_error)
            .into_iter()
            .map(|line| {
                Line::styled(
                    format::truncate_ellipsis(theme, &line.to_string(), width),
                    line.style,
                )
            }),
    );
    lines
}

pub(super) fn history_notices(
    theme: Theme,
    warnings: &[HistoryWarning],
    history_error: Option<&str>,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if let Some(err) = history_error {
        lines.push(Line::styled(
            format!("History unavailable: {}", format::sanitize_single_line(err)),
            theme.warning,
        ));
    }
    if !warnings.is_empty() {
        let suffix = if warnings.len() == 1 { "" } else { "s" };
        lines.push(Line::styled(
            format!(
                "! {} corrupt/unsupported record{suffix} skipped (w to view)",
                warnings.len()
            ),
            theme.warning,
        ));
    }
    lines
}

fn empty_state_lines(
    theme: Theme,
    has_any: bool,
    part_filter: HistoryPartFilter,
) -> Vec<Line<'static>> {
    if has_any {
        vec![
            Line::from(format!(
                "No {} benchmarks recorded for this puzzle yet.",
                part_filter.label()
            )),
            Line::from(theme.chrome("Action: [Tab] Show all parts  ·  [s] Start a benchmark")),
        ]
    } else {
        vec![
            Line::from("No benchmarks recorded for this puzzle yet."),
            Line::from(""),
            Line::from("Action: [s / Enter] Start a benchmark"),
        ]
    }
}

fn history_columns(wide: bool, width: usize) -> [usize; 6] {
    if wide {
        let comparability = if width >= 96 { 15 } else { 0 };
        let environment = width.saturating_sub(61 + comparability);
        [12, 21, 14, 14, environment, comparability]
    } else {
        let timings = width.saturating_sub(22);
        [9, 13, timings.div_ceil(2), timings / 2, 0, 0]
    }
}

pub(super) fn table_cells<const N: usize>(
    theme: Theme,
    columns: [usize; N],
    values: [&str; N],
) -> impl Iterator<Item = Span<'static>> {
    columns
        .into_iter()
        .zip(values)
        .filter(|(width, _)| *width > 0)
        .map(move |(width, value)| {
            let value = format::truncate_ellipsis(theme, value, width.saturating_sub(1));
            let padding = width.saturating_sub(Span::raw(value.as_str()).width());
            Span::raw(format!("{value}{:padding$}", ""))
        })
}

fn format_history_row(
    theme: Theme,
    record: &BenchmarkRecord,
    puzzle: Puzzle,
    state: &HistoryViewState,
    pinned_target: Option<&RunId>,
    baseline: Option<&BenchmarkRecord>,
    columns: [usize; 6],
) -> Line<'static> {
    let year = u16::try_from(puzzle.0).unwrap_or(0);
    let day = u8::try_from(puzzle.1).unwrap_or(0);
    let (status, tone) = match record.summary.status {
        RecordStatus::Success => ("OK", theme.success),
        RecordStatus::Partial => ("Partial", theme.warning),
        RecordStatus::Failed => ("Failed", theme.error),
    };
    let pin = if baseline.is_some_and(|baseline| baseline.run_id == record.run_id) {
        " Base"
    } else if pinned_target == Some(&record.run_id) {
        " Tgt"
    } else {
        ""
    };
    let status = format!("{status}{pin}");
    let wide = columns[4] > 0;
    let timestamp = if wide {
        format::timestamp_compact(&record.recorded_at)
    } else {
        format::timestamp_tight(&record.recorded_at)
    };
    let [one, two] = [1, 2].map(|part| {
        if state
            .part_filter
            .as_option_u8()
            .is_some_and(|wanted| wanted != part)
        {
            return String::new();
        }
        let Some(entry) = record.part(year, day, part) else {
            return theme.chrome("—").into_owned();
        };
        match (&entry.parse, &entry.execute) {
            (_, PhaseRecord::Measured(exec)) => format::duration(exec.median_ns),
            (PhaseRecord::Measured(parse), PhaseRecord::Missing) => {
                format!("{} p", format::duration(parse.median_ns))
            }
            _ => "FAIL".to_owned(),
        }
    });
    let env = record_environment(record);
    let comparability = if columns[5] > 0 {
        record_comparability(
            baseline,
            record,
            year,
            day,
            state.part_filter.as_option_u8(),
        )
    } else {
        ""
    };
    let mut cells = table_cells(
        theme,
        columns,
        [&status, &timestamp, &one, &two, &env, comparability],
    );
    let mut spans = Vec::new();
    if let Some(status) = cells.next() {
        spans.push(status.style(tone));
    }
    spans.extend(cells);
    Line::from(spans)
}

pub(super) const fn comparability_label(comparability: &Comparability) -> &'static str {
    match comparability {
        Comparability::Comparable => "Comparable",
        Comparability::WithCaveats(_) => "With caveats",
        Comparability::NotValid(_) => "Not valid",
    }
}

pub(super) fn record_comparability(
    baseline: Option<&BenchmarkRecord>,
    record: &BenchmarkRecord,
    year: u16,
    day: u8,
    part: Option<u8>,
) -> &'static str {
    let Some(baseline) = baseline else {
        return "No baseline";
    };
    if baseline.run_id == record.run_id {
        return "Baseline";
    }
    let comparison = compare_scoped(
        baseline,
        record,
        Some(year),
        Some(day),
        part,
        ComparePolicy::default(),
    );
    comparability_label(&comparison.comparability)
}

fn record_environment(record: &BenchmarkRecord) -> String {
    format!(
        "{} / {}/{}",
        format::sanitize_single_line(&record.profile),
        format::sanitize_single_line(&record.environment.os),
        format::sanitize_single_line(&record.environment.arch),
    )
}

fn selected_run_detail(
    theme: Theme,
    record: &BenchmarkRecord,
    puzzle: Puzzle,
    wide: bool,
) -> Vec<Line<'static>> {
    let year = u16::try_from(puzzle.0).unwrap_or(0);
    let day = u8::try_from(puzzle.1).unwrap_or(0);
    let vcs = match &record.vcs {
        crate::benchmark::history::Metadata::Available(v) => {
            let dirty = if v.dirty { "*" } else { "" };
            format!("{} {dirty}", &v.revision[..v.revision.len().min(8)])
        }
        crate::benchmark::history::Metadata::Unavailable(reason) => reason.as_str().to_owned(),
    };
    let identity = format!(
        "{}{sep}{}",
        format::short_run_id(&record.run_id),
        record_environment(record),
        sep = theme.icons.separator,
    );
    let configuration = format!(
        "{} iters / {} warmup{sep}vcs {vcs}",
        record.selection.iterations,
        record.selection.warmup,
        sep = theme.icons.separator
    );

    let mut lines = vec![
        Line::styled(identity, theme.muted),
        Line::from(configuration),
    ];
    let phases: Vec<_> = record
        .parts
        .iter()
        .filter(|p| p.year == year && p.day == day)
        .map(|entry| {
            (
                entry.part,
                phase_median(&entry.parse),
                phase_median(&entry.execute),
            )
        })
        .collect();
    let width = if wide {
        phases
            .iter()
            .map(|(_, parse, _)| parse.len())
            .max()
            .unwrap_or(0)
    } else {
        0
    };
    for (part, parse, exec) in phases {
        lines.push(Line::from(format!(
            "P{part}  Parse {parse:<width$}  Exec {exec}"
        )));
    }
    lines
}

pub(super) fn phase_median(phase: &PhaseRecord) -> String {
    match phase {
        PhaseRecord::Measured(stats) => format::duration(stats.median_ns),
        PhaseRecord::Failed(failure) => format!("FAIL({})", format::format_failure_record(failure)),
        PhaseRecord::Missing => "-".into(),
    }
}
