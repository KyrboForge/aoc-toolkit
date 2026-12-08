use crate::cli::commands::tui::theme::Theme;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::application::benchmark::BenchmarkSummary;
use crate::application::benchmark_history::{NotRecordedReason, RecordMode, SkipReason};
use crate::benchmark::history::{Comparability, PartBaselineOutcome, PhaseComparison};

const DESCRIPTIVE_NOTE: &str = "Differences are descriptive and not attributable to a code change.";
use crate::benchmark::{DEFAULT_ITERATIONS, DEFAULT_WARMUP, MAX_ITERATIONS, MAX_WARMUP};
use crate::cli::commands::tui::view::panel;

use super::super::mouse::{Hit, Mouse};
use super::config::{ConfigField, RunFocus};
use super::{
    BenchmarkResultView, BenchmarkTab, BenchmarkWorkspace, RecordingStatusView, RunOutcomeBanner,
    compare, format, history, trend,
};

pub(crate) fn draw(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &mut BenchmarkWorkspace,
    task_cancelling: bool,
    area: Rect,
    mouse: &Mouse,
) {
    if area.is_empty() {
        return;
    }

    let Some(puzzle) = workspace.puzzle else {
        frame.render_widget(
            Paragraph::new("No puzzle selected.").block(panel(theme, " Benchmark ")),
            area,
        );
        return;
    };

    let width = usize::from(area.width);
    let title = workspace_title(theme, puzzle, workspace.tab, width);
    if !workspace.is_editing()
        && workspace.in_flight.is_none()
        && workspace.warnings_modal.is_none()
    {
        for (tab, label, key) in tab_labels(width) {
            if tab != workspace.tab
                && let Some(start) = title.find(label)
            {
                let x = u16::try_from(Span::raw(&title[..start]).width()).unwrap_or_default();
                let width = u16::try_from(label.len()).unwrap_or_default();
                mouse.region(
                    Rect::new(area.x + 1 + x, area.y, width, 1),
                    Hit::Key(crossterm::event::KeyCode::Char(key)),
                );
            }
        }
    }
    let block = panel(theme, title);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.is_empty() {
        return;
    }

    if workspace.warnings_modal.is_some() {
        draw_warnings(theme, frame, workspace, inner);
        return;
    }

    if workspace.tab == BenchmarkTab::Run {
        draw_run_tab(theme, frame, workspace, task_cancelling, inner, mouse);
        return;
    }
    let Some(inner) = draw_history_window_note(theme, frame, workspace, inner) else {
        return;
    };
    match workspace.tab {
        BenchmarkTab::Run => {}
        BenchmarkTab::History => {
            history::draw(theme, frame, workspace, puzzle, inner, mouse);
        }
        BenchmarkTab::Compare => {
            compare::draw(
                theme,
                frame,
                &workspace.records,
                puzzle,
                &mut workspace.compare,
                inner,
            );
        }
        BenchmarkTab::Trend => {
            trend::draw(
                theme,
                frame,
                &workspace.records,
                puzzle,
                &mut workspace.trend,
                inner,
            );
        }
    }
}

/// Explains what part of the history the History/Compare/Trend tabs cover.
///
/// Returns the area left for the tab, or `None` when the history is not loaded yet.
fn draw_history_window_note(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &BenchmarkWorkspace,
    area: Rect,
) -> Option<Rect> {
    let window = &workspace.window;
    if !window.loaded {
        let text = if window.requested {
            theme.chrome("Loading benchmark history…")
        } else {
            "Benchmark history is not loaded. Press u to load it.".into()
        };
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), area);
        return None;
    }
    if window.next.is_none() || area.height < 3 {
        return Some(area);
    }
    let [note, rest] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let limit = if window.scan_limited {
        " (scan limit reached)"
    } else {
        ""
    };
    let text = format!(
        "{} most recent loaded{limit}{}m load more",
        workspace.records.len(),
        theme.icons.separator
    );
    frame.render_widget(
        Paragraph::new(format::truncate_ellipsis(
            theme,
            &text,
            usize::from(area.width),
        ))
        .dim(),
        note,
    );
    Some(rest)
}

fn tab_labels(width: usize) -> [(BenchmarkTab, &'static str, char); 4] {
    let labels = if width < 64 {
        ["Run", "Hist", "Cmp", "Trnd"]
    } else {
        ["Run", "History", "Compare", "Trend"]
    };
    let [run, history, compare, trend] = labels;
    [
        (BenchmarkTab::Run, run, 'b'),
        (BenchmarkTab::History, history, 'h'),
        (BenchmarkTab::Compare, compare, 'c'),
        (BenchmarkTab::Trend, trend, 't'),
    ]
}

fn workspace_title(
    theme: Theme,
    puzzle: (usize, usize),
    tab: BenchmarkTab,
    width: usize,
) -> String {
    let (year, day) = puzzle;
    let tabs = tab_labels(width)
        .map(|(item, label, _)| {
            if item == tab {
                format!("[{label}]")
            } else {
                label.to_owned()
            }
        })
        .join(" ");
    let sep = theme.icons.separator;
    let raw = if width < 52 {
        format!(" D{day:02}{sep}{tabs} ")
    } else {
        format!(" {year} / Day {day:02}{sep}{tabs} ")
    };
    format::truncate_ellipsis(theme, &raw, width.saturating_sub(2))
}

fn draw_warnings(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &mut BenchmarkWorkspace,
    area: Rect,
) {
    let width = usize::from(area.width);
    let mut lines = vec![
        Line::from(format::truncate_ellipsis(
            theme,
            &format!(
                "History warnings ({}){}",
                workspace.warnings.len(),
                theme.chrome(" — skipped files are preserved untouched")
            ),
            width,
        ))
        .bold(),
        Line::default(),
    ];
    if workspace.warnings.is_empty() {
        lines.push(Line::from("No history warnings."));
    } else {
        for (idx, warning) in workspace.warnings.iter().enumerate() {
            lines.push(Line::from(format::truncate_ellipsis(
                theme,
                &format!(
                    "{}. {}",
                    idx + 1,
                    format::sanitize_single_line(&warning.file)
                ),
                width,
            )));
            lines.push(Line::from(format::truncate_ellipsis(
                theme,
                &format!(
                    "   {}",
                    format::sanitize_single_line(&warning.reason.to_string())
                ),
                width,
            )));
        }
    }
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    let max_scroll = paragraph
        .line_count(area.width)
        .saturating_sub(usize::from(area.height));
    let scroll = workspace
        .warnings_modal
        .unwrap_or(0)
        .min(u16::try_from(max_scroll).unwrap_or(u16::MAX));
    workspace.warnings_modal = Some(scroll);
    frame.render_widget(paragraph.scroll((scroll, 0)), area);
}

fn draw_run_tab(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &mut BenchmarkWorkspace,
    task_cancelling: bool,
    area: Rect,
    mouse: &Mouse,
) {
    let width = usize::from(area.width);
    let failed = matches!(
        workspace.last_outcome_banner,
        Some(RunOutcomeBanner::Failed(_))
    );
    let has_output = workspace.last_result.is_some() || failed;
    let hide_config_for_compact_result = area.height < 6
        && workspace.in_flight.is_none()
        && has_output
        && workspace.config.editing.is_none()
        && (failed || matches!(workspace.run_focus, RunFocus::Part | RunFocus::Result));

    if hide_config_for_compact_result {
        let body_lines = build_run_body_lines(theme, workspace, task_cancelling, width);
        let paragraph = Paragraph::new(body_lines).wrap(Wrap { trim: false });
        let max_scroll = paragraph
            .line_count(area.width)
            .saturating_sub(usize::from(area.height));
        workspace.result_scroll = workspace
            .result_scroll
            .min(u16::try_from(max_scroll).unwrap_or(u16::MAX));
        frame.render_widget(paragraph.scroll((workspace.result_scroll, 0)), area);
        return;
    }

    let compact_config = area.height < 9
        && workspace.in_flight.is_none()
        && has_output
        && workspace.config.editing.is_none()
        && (failed || matches!(workspace.run_focus, RunFocus::Part | RunFocus::Result));

    let config_lines = if compact_config {
        vec![compact_config_line(theme, workspace, width)]
    } else {
        full_config_lines(theme, workspace, width)
    };

    let config_height = u16::try_from(config_lines.len()).unwrap_or(4);
    if !compact_config && !workspace.is_editing() && workspace.in_flight.is_none() {
        let warmup = 2 + u16::from(workspace.config.iterations_error.is_some());
        let record = warmup + 1 + u16::from(workspace.config.warmup_error.is_some());
        for (row, field) in [
            (0, RunFocus::Part),
            (1, RunFocus::Iterations),
            (warmup, RunFocus::Warmup),
            (record, RunFocus::Record),
        ] {
            if row < area.height {
                mouse.region(
                    Rect {
                        y: area.y + row,
                        height: 1,
                        ..area
                    },
                    Hit::BenchmarkFocus(field),
                );
            }
        }
    }
    if area.height <= config_height {
        frame.render_widget(
            Paragraph::new(config_lines).wrap(Wrap { trim: false }),
            area,
        );
        return;
    }

    let [config_area, result_area] =
        Layout::vertical([Constraint::Length(config_height), Constraint::Min(1)]).areas(area);

    frame.render_widget(
        Paragraph::new(config_lines).wrap(Wrap { trim: false }),
        config_area,
    );

    let body_lines = build_run_body_lines(
        theme,
        workspace,
        task_cancelling,
        usize::from(result_area.width),
    );
    let paragraph = Paragraph::new(body_lines).wrap(Wrap { trim: false });
    let max_scroll = paragraph
        .line_count(result_area.width)
        .saturating_sub(usize::from(result_area.height));
    workspace.result_scroll = workspace
        .result_scroll
        .min(u16::try_from(max_scroll).unwrap_or(u16::MAX));
    frame.render_widget(paragraph.scroll((workspace.result_scroll, 0)), result_area);
}

fn compact_config_line(
    theme: Theme,
    workspace: &BenchmarkWorkspace,
    width: usize,
) -> Line<'static> {
    let iters = workspace.config.iterations_text.trim();
    let iters = if iters.is_empty() { "100" } else { iters };
    let warm = workspace.config.warmup_text.trim();
    let warm = if warm.is_empty() { "10" } else { warm };
    let text = format!(
        "Config: {}{sep}{iters} iters{sep}{warm} warmup{}  {}",
        workspace.config.part.label(),
        if workspace.config.record == RecordMode::Skip && !workspace.demo {
            theme.chrome(" · no record")
        } else {
            "".into()
        },
        theme.chrome("(↓ edit)"),
        sep = theme.icons.separator,
    );
    Line::from(format::truncate_ellipsis(theme, &text, width))
}

fn full_config_lines(
    theme: Theme,
    workspace: &BenchmarkWorkspace,
    width: usize,
) -> Vec<Line<'static>> {
    let focus = workspace.run_focus;
    let editing = workspace.config.editing;
    let selected_style = Style::new().add_modifier(Modifier::REVERSED);

    let prefix = |field| {
        if focus == field {
            theme.icons.highlight
        } else {
            "  "
        }
    };
    let part_prefix = prefix(RunFocus::Part);
    let part_hint = theme.chrome(if width < 52 {
        "(←/→)"
    } else {
        "(←/→ or Tab)"
    });
    let part_text = format!(
        "{part_prefix}Part: {} {part_hint}",
        workspace.config.part.label()
    );
    let mut part_line = Line::from(format::truncate_ellipsis(theme, &part_text, width));
    if focus == RunFocus::Part {
        part_line = part_line.style(selected_style);
    }

    let iter_prefix = prefix(RunFocus::Iterations);
    let iter_val = &workspace.config.iterations_text;
    let iter_hint = if editing == Some(ConfigField::Iterations) {
        "[editing]"
    } else if iter_val.trim().is_empty() {
        &format!("(default {DEFAULT_ITERATIONS})")
    } else if width >= 58 {
        &format!("(1..={MAX_ITERATIONS}, e edit)")
    } else {
        "(e edit)"
    };
    let iter_text = format!("{iter_prefix}Iterations: [{iter_val}] {iter_hint}");
    let mut iter_line = Line::from(format::truncate_ellipsis(theme, &iter_text, width));
    if focus == RunFocus::Iterations {
        iter_line = iter_line.style(selected_style);
    }

    let warm_prefix = prefix(RunFocus::Warmup);
    let warm_val = &workspace.config.warmup_text;
    let warm_hint = if editing == Some(ConfigField::Warmup) {
        "[editing]"
    } else if warm_val.trim().is_empty() {
        &format!("(default {DEFAULT_WARMUP})")
    } else if width >= 58 {
        &format!("(0..={MAX_WARMUP}, e edit)")
    } else {
        "(e edit)"
    };
    let warm_text = format!("{warm_prefix}Warmup:     [{warm_val}] {warm_hint}");
    let mut warm_line = Line::from(format::truncate_ellipsis(theme, &warm_text, width));
    if focus == RunFocus::Warmup {
        warm_line = warm_line.style(selected_style);
    }

    let record_prefix = prefix(RunFocus::Record);
    let record_text = if workspace.demo {
        format!("{record_prefix}Record:     [No] (demo: not recorded)")
    } else {
        let value = if workspace.config.record == RecordMode::Record {
            "Yes"
        } else {
            "No"
        };
        let hint = theme.chrome(if width < 52 {
            "(Space/←/→)"
        } else {
            "(Space/←/→ toggle)"
        });
        format!("{record_prefix}Record:     [{value}] {hint}")
    };
    let mut record_line = Line::from(format::truncate_ellipsis(theme, &record_text, width));
    if focus == RunFocus::Record {
        record_line = record_line.style(selected_style);
    }

    let mut lines = vec![part_line, iter_line];
    if let Some(err) = &workspace.config.iterations_error {
        lines.push(Line::from(format::truncate_ellipsis(
            theme,
            &format!("  ! {err}"),
            width,
        )));
    }
    lines.push(warm_line);
    if let Some(err) = &workspace.config.warmup_error {
        lines.push(Line::from(format::truncate_ellipsis(
            theme,
            &format!("  ! {err}"),
            width,
        )));
    }
    lines.push(record_line);
    lines
}

fn build_run_body_lines(
    theme: Theme,
    workspace: &BenchmarkWorkspace,
    task_cancelling: bool,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();

    if let Some(in_flight) = &workspace.in_flight {
        let cancelling = task_cancelling || in_flight.cancelling;
        let phase_text = format::format_phase(in_flight.phase, cancelling, theme);
        lines.push(Line::default());
        lines.push(Line::from(format::truncate_ellipsis(theme, &phase_text, width)).bold());
        let part_label = in_flight
            .part
            .map_or_else(|| "Both parts".to_owned(), |p| format!("Part {p}"));
        lines.push(Line::from(format::truncate_ellipsis(
            theme,
            &format!(
                "Target: {part_label}{sep}{} iters{sep}{} warmup",
                in_flight.iterations,
                in_flight.warmup,
                sep = theme.icons.separator
            ),
            width,
        )));
        lines.push(Line::from("Press Esc or c to cancel."));
        return lines;
    }

    match &workspace.last_outcome_banner {
        Some(RunOutcomeBanner::Cancelled) => {
            lines.push(
                Line::from("Status: Cancelled (not recorded)")
                    .style(theme.warning)
                    .bold(),
            );
        }
        Some(RunOutcomeBanner::Failed(err)) => {
            lines.push(
                Line::from("Status: Benchmark failed")
                    .style(theme.error)
                    .bold(),
            );
            lines.extend(super::super::result::plain_lines(err));
        }
        Some(RunOutcomeBanner::Completed) | None => {}
    }

    if let Some(result) = &workspace.last_result {
        lines.extend(result_lines(theme, result, workspace.result_details, width));
    } else if workspace.last_outcome_banner.is_none() {
        lines.push(Line::default());
        let action = if workspace.demo {
            "Press Enter or s to run synthetic demo benchmark."
        } else {
            "Press Enter or s to run benchmark (defaults: 100 iters, 10 warmup)."
        };
        lines.push(Line::from(format::truncate_ellipsis(theme, action, width)));
    }

    lines
}

fn result_lines(
    theme: Theme,
    result: &BenchmarkResultView,
    show_details: bool,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    lines.push(
        Line::from(format::truncate_ellipsis(
            theme,
            &summary_line(result.summary),
            width,
        ))
        .bold(),
    );
    lines.push(Line::from(format::truncate_ellipsis(
        theme,
        &recording_line(&result.recording),
        width,
    )));

    append_result_days(theme, &mut lines, result, show_details, width);
    append_result_comparison(theme, &mut lines, result, width);

    if show_details && !result.diagnostics.trim().is_empty() {
        lines.push(Line::from("Runner diagnostics:").bold());
        for raw_line in result.diagnostics.lines() {
            lines.push(Line::from(format::truncate_ellipsis(
                theme,
                &format::sanitize_single_line(raw_line),
                width,
            )));
        }
    }

    lines
}

fn append_result_days(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    result: &BenchmarkResultView,
    show_details: bool,
    width: usize,
) {
    for day in &result.days {
        if let Some(failure) = day.input_failure {
            let msg = format!(
                "Day {:02} [INPUT FAILED]: {}",
                day.day,
                format::format_benchmark_failure(failure)
            );
            lines.push(Line::from(format::truncate_ellipsis(theme, &msg, width)));
            continue;
        }
        for part in &day.parts {
            match &part.outcome {
                super::BenchmarkPartOutcomeView::Completed { parse, execute } => {
                    lines.push(Line::from(format!("Part {}  [OK]", part.part)).bold());
                    append_phase_stats(theme, lines, "Parse  ", *parse, show_details, width);
                    append_phase_stats(theme, lines, "Execute", *execute, show_details, width);
                }
                super::BenchmarkPartOutcomeView::Failed(failure) => {
                    let msg = format!(
                        "Part {}  [FAILED]  {}",
                        part.part,
                        format::format_benchmark_failure(*failure)
                    );
                    lines.push(Line::from(format::truncate_ellipsis(theme, &msg, width)).bold());
                }
            }
        }
    }
}

fn append_phase_stats(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    label: &str,
    stats: crate::benchmark::Statistics,
    show_details: bool,
    width: usize,
) {
    lines.push(Line::from(format::truncate_ellipsis(
        theme,
        &format!("  {label} median: {}", format::duration(stats.median_ns)),
        width,
    )));
    if show_details {
        lines.push(Line::from(format::truncate_ellipsis(
            theme,
            &format!(
                "    n={} min={} mean={} max={}",
                stats.samples,
                format::duration(stats.min_ns),
                format::duration(stats.mean_ns),
                format::duration(stats.max_ns),
            ),
            width,
        )));
    }
}

fn append_result_comparison(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    result: &BenchmarkResultView,
    width: usize,
) {
    let Some(parts) = &result.comparison else {
        lines.push(Line::from(format::truncate_ellipsis(
            theme,
            "Comparison: No comparable previous run",
            width,
        )));
        return;
    };

    for part_result in parts {
        let key = part_result.key;
        match &part_result.outcome {
            PartBaselineOutcome::NoBaseline(reason) => {
                lines.push(Line::from(format::truncate_ellipsis(
                    theme,
                    &format!("P{} no baseline: {reason}", key.part),
                    width,
                )));
            }
            PartBaselineOutcome::Baseline(found) => {
                let cmp = &found.comparison;
                let status_label = match &cmp.comparability {
                    Comparability::Comparable => "Comparable".to_owned(),
                    Comparability::WithCaveats(c) => format!("With caveats ({})", c.len()),
                    Comparability::NotValid(r) => format!("Not valid ({})", r.len()),
                };
                lines.push(
                    Line::from(format::truncate_ellipsis(
                        theme,
                        &format!(
                            "P{} vs {}{}{status_label}",
                            key.part,
                            format::short_run_id(&found.baseline_run_id),
                            theme.icons.separator
                        ),
                        width,
                    ))
                    .bold(),
                );
                for part in &cmp.parts {
                    lines.push(Line::from(format::truncate_ellipsis(
                        theme,
                        &format_inline_phase(theme, part.part, "parse", &part.parse),
                        width,
                    )));
                    lines.push(Line::from(format::truncate_ellipsis(
                        theme,
                        &format_inline_phase(theme, part.part, "exec ", &part.execute),
                        width,
                    )));
                }
                for caveat in cmp.comparability.caveats() {
                    lines.push(Line::from(format::truncate_ellipsis(
                        theme,
                        &format!("  ! {caveat}"),
                        width,
                    )));
                }
            }
        }
    }
    lines.push(Line::from(format::truncate_ellipsis(
        theme,
        DESCRIPTIVE_NOTE,
        width,
    )));
}

fn summary_line(summary: BenchmarkSummary) -> String {
    if summary.failed_parts == 0 && summary.failed_days == 0 {
        format!(
            "Summary: {}/{} completed",
            summary.completed_parts, summary.requested_parts
        )
    } else {
        format!(
            "Summary: {}/{} completed, {} failed",
            summary.completed_parts, summary.requested_parts, summary.failed_parts
        )
    }
}

fn recording_line(recording: &RecordingStatusView) -> String {
    match recording {
        RecordingStatusView::Saved { run_id } => format!("Recording: Saved {run_id}"),
        RecordingStatusView::Skipped(SkipReason::NoHistory) => {
            "Recording: Not recorded (disabled for this run)".to_owned()
        }
        RecordingStatusView::NotRecorded(NotRecordedReason::InvalidExecution) => {
            "Recording: Not recorded (invalid execution)".to_owned()
        }
        RecordingStatusView::Failed(reason) => format!("Recording: Failed: {reason}"),
        RecordingStatusView::DemoNotPersisted => "Recording: Not recorded (demo mode)".to_owned(),
    }
}

fn format_inline_phase(theme: Theme, part: u8, label: &str, phase: &PhaseComparison) -> String {
    match phase {
        PhaseComparison::Measured {
            delta_ns,
            percent,
            verdict,
            ..
        } => {
            format!(
                "  P{part} {label}: {} ({}) {}",
                format::percent_label(*percent),
                format::signed_delta(*delta_ns),
                format::verdict_label(theme, *verdict),
            )
        }
        PhaseComparison::Excluded { reason } => {
            format!("  P{part} {label}: Excluded ({reason})")
        }
    }
}

/// Builds context-sensitive footer shortcut hints for the Benchmark Workspace.
pub(crate) fn shortcuts(
    workspace: &BenchmarkWorkspace,
    runnable: bool,
    busy: bool,
    width: u16,
) -> String {
    if workspace.warnings_modal.is_some() {
        return "↑/↓ Scroll  ·  Esc / w Close warnings  ·  q Quit".to_owned();
    }
    if workspace.config.editing.is_some() {
        return "Type value  ·  Backspace Erase  ·  Enter / Esc Done editing".to_owned();
    }
    if workspace.in_flight.is_some() {
        return "Esc / c / x Cancel benchmark  ·  ? Help  ·  q Quit".to_owned();
    }

    let narrow = width < 56;
    let mut parts: Vec<&str> = Vec::new();
    match workspace.tab {
        BenchmarkTab::Run => {
            if !busy && runnable {
                parts.push(if narrow {
                    "Enter Start"
                } else {
                    "s/Enter Start"
                });
            }
            if workspace.run_focus == RunFocus::Record && !workspace.demo {
                parts.push(if narrow {
                    "Space Rec"
                } else {
                    "Space Toggle record"
                });
            }
            if workspace.last_result.is_some() {
                parts.push(if narrow { "d Detail" } else { "d Details" });
            }
            if !busy && workspace.last_config.is_some() {
                parts.push("r Rerun");
            }
            parts.extend(["h Hist", "c Cmp", "t Trend"]);
        }
        BenchmarkTab::History => {
            parts.push("Tab Part");
            if let Some(puzzle) = workspace.puzzle
                && history::puzzle_has_any_records(&workspace.records, puzzle)
            {
                parts.extend(["Space Base", "Enter Cmp"]);
            } else if !busy && runnable {
                parts.push("s/Enter Start");
            }
            if !workspace.warnings.is_empty() {
                parts.push("w Warn");
            }
            parts.extend(["b Run", "c Cmp", "t Trend"]);
        }
        BenchmarkTab::Compare => {
            if let Some(puzzle) = workspace.puzzle
                && let Some(resolved) =
                    compare::resolve_comparison(&workspace.records, puzzle, &workspace.compare)
            {
                if resolved.needs_cross_env_confirm {
                    parts.push("y Confirm");
                }
                parts.push(if narrow { "d Detail" } else { "d Details" });
            }
            parts.extend(["←/→ Base", "Tab Part", "b Run", "h Hist", "t Trend"]);
        }
        BenchmarkTab::Trend => {
            parts.extend(["Tab Phase/Part", "b Run", "h Hist", "c Cmp"]);
        }
    }
    if !workspace.demo && !busy {
        if workspace.tab != BenchmarkTab::Run && workspace.window.next.is_some() {
            parts.push("m More");
        }
        parts.push("u Reload");
    }
    parts.extend(["Esc Back", "? Help", "q Quit"]);
    let sep = if narrow { " · " } else { "  ·  " };
    parts.join(sep)
}
