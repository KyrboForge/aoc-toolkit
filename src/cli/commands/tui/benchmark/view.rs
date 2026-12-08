use super::super::components;
use crate::cli::commands::tui::theme::Theme;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Style, Stylize},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::application::benchmark::BenchmarkSummary;
use crate::application::benchmark_history::{NotRecordedReason, RecordMode, SkipReason};

use crate::benchmark::{
    DEFAULT_ITERATIONS, DEFAULT_WARMUP, MAX_ITERATIONS, MAX_WARMUP, Statistics,
};
use crate::cli::commands::tui::view::{append_right, panel};

use super::super::mouse::{Hit, Mouse};
use super::config::{ConfigField, RunFocus};
use super::{
    BenchmarkResultView, BenchmarkTab, BenchmarkWorkspace, RecordingStatusView, RunOutcomeBanner,
    compare, format, history, results, trend,
};

pub(crate) fn draw(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &mut BenchmarkWorkspace,
    task_cancelling: bool,
    can_start: bool,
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

    let inner = draw_workspace_header(theme, frame, workspace, puzzle, area, mouse);
    if inner.is_empty() {
        return;
    }

    if workspace.warnings_modal.is_some() {
        draw_warnings(theme, frame, workspace, inner);
        return;
    }

    if workspace.tab == BenchmarkTab::Run {
        if results::draw(theme, frame, workspace, can_start, inner, mouse) {
            return;
        }
        draw_run_tab(
            theme,
            frame,
            workspace,
            task_cancelling,
            can_start,
            inner,
            mouse,
        );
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

fn draw_workspace_header(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &BenchmarkWorkspace,
    puzzle: (usize, usize),
    area: Rect,
    mouse: &Mouse,
) -> Rect {
    let width = usize::from(area.width);
    let rich = area.width >= 64 && area.height >= 15;
    let can_switch = !workspace.is_editing()
        && workspace.in_flight.is_none()
        && workspace.warnings_modal.is_none();
    let mut inner;
    if rich {
        inner = components::shell_content(area);
        components::take_top(&mut inner, 1);
        let mut title = Line::from(Span::styled(
            format!("BENCHMARK LAB / {} / Day {:02}", puzzle.0, puzzle.1),
            theme.text().bold(),
        ));
        let heading = components::take_top(&mut inner, 1);
        if workspace.tab == BenchmarkTab::Run
            && let Some(result) = &workspace.last_result
        {
            let metadata = Line::from(Span::styled(
                format!(
                    "{} iterations{}{}",
                    result.iterations,
                    theme.icons.separator,
                    format::sanitize_single_line(&result.profile)
                ),
                theme.muted,
            ));
            if title.width() + metadata.width() + 2 <= usize::from(heading.width) {
                append_right(&mut title, metadata, usize::from(heading.width));
            }
        }
        frame.render_widget(title, heading);
        let chips = tab_labels(width).map(|(tab, name, key)| {
            let selected = workspace.tab == tab;
            let name = if tab == BenchmarkTab::Run && workspace.last_result.is_some() {
                "Results"
            } else {
                name
            };
            (
                components::tab_chip(theme, name, selected),
                (can_switch && !selected).then_some(Hit::Key(crossterm::event::KeyCode::Char(key))),
            )
        });
        let tabs = components::take_top(&mut inner, 1);
        frame.render_widget(mouse.chips(tabs, chips), tabs);
        components::take_top(&mut inner, 1);
    } else {
        let title = workspace_title(theme, puzzle, workspace.tab, width);
        if can_switch {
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
        inner = block.inner(area);
        frame.render_widget(block, area);
    }
    inner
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
    can_start: bool,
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
        let body_lines = build_run_body_lines(theme, workspace, task_cancelling, width, false);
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

    let mut result_area = draw_run_form(
        theme,
        frame,
        workspace,
        area,
        mouse,
        compact_config,
        has_output,
    );
    if result_area.height >= 2
        && can_start
        && (!has_output || result_area.height >= 17)
        && workspace.in_flight.is_none()
        && !workspace.is_editing()
    {
        let action = components::action_chip(theme, "Enter", "Run benchmark", true);
        let row = components::take_top(&mut result_area, 1);
        frame.render_widget(
            mouse.chips(
                row,
                [(action, Some(Hit::Key(crossterm::event::KeyCode::Enter)))],
            ),
            row,
        );
    }
    let metrics_in_cards = result_area.width >= 84
        && result_area.height >= 12
        && workspace.in_flight.is_none()
        && workspace.config.editing.is_none()
        && matches!(
            workspace.last_outcome_banner,
            None | Some(RunOutcomeBanner::Completed)
        )
        && !workspace.result_details
        && workspace
            .last_result
            .as_ref()
            .is_some_and(|result| draw_result_cards(theme, frame, result, &mut result_area, false));
    if workspace.last_result.is_none()
        && workspace.last_outcome_banner.is_none()
        && workspace.in_flight.is_none()
        && !workspace.is_editing()
    {
        draw_latest_record(theme, frame, workspace, &mut result_area);
    }
    let body_lines = build_run_body_lines(
        theme,
        workspace,
        task_cancelling,
        usize::from(result_area.width),
        metrics_in_cards,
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

fn draw_run_form(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &BenchmarkWorkspace,
    area: Rect,
    mouse: &Mouse,
    compact_config: bool,
    has_output: bool,
) -> Rect {
    let width = usize::from(area.width);
    let mut result_area = area;
    if compact_config {
        let row = components::take_top(&mut result_area, 1);
        frame.render_widget(compact_config_line(theme, workspace, width), row);
        if !workspace.is_editing() && workspace.in_flight.is_none() {
            mouse.region(row, Hit::BenchmarkFocus(RunFocus::Part));
        }
    } else {
        let roomy = area.width >= 64 && area.height >= 15 && (!has_output || area.height >= 23);
        let config_height = 4
            + u16::from(workspace.config.iterations_error.is_some())
            + u16::from(workspace.config.warmup_error.is_some());
        let form_width = area.width.min(64);
        let form = Rect::new(area.x, area.y, form_width, area.height);
        let form = if roomy {
            let outer = Rect {
                height: config_height + 2,
                ..form
            };
            let block = components::filled_panel(theme, " RUN OPTIONS ", true);
            let inner = block.inner(outer);
            frame.render_widget(block, outer);
            components::take_top(&mut result_area, outer.height + 1);
            inner
        } else {
            components::take_top(&mut result_area, config_height);
            Rect {
                height: config_height.min(form.height),
                ..form
            }
        };
        draw_run_options(theme, frame, workspace, form, mouse);
    }
    result_area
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

pub(super) fn draw_compact_result_config(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &BenchmarkWorkspace,
    can_start: bool,
    area: Rect,
    mouse: &Mouse,
) {
    let config = &workspace.config;
    let numeric = |text: &str, default: u32, field| {
        let value = if text.is_empty() {
            default.to_string()
        } else {
            text.to_owned()
        };
        if config.editing == Some(field) {
            format!("[{value}_]")
        } else {
            format!("[{value}]")
        }
    };
    let part = theme.chrome(config.part.label());
    let iterations = numeric(
        &config.iterations_text,
        DEFAULT_ITERATIONS,
        ConfigField::Iterations,
    );
    let warmup = numeric(&config.warmup_text, DEFAULT_WARMUP, ConfigField::Warmup);
    let record = if workspace.demo {
        "Demo"
    } else if config.record == RecordMode::Skip {
        "No"
    } else {
        "Yes"
    };
    let fields = [
        (RunFocus::Part, part.into_owned()),
        (RunFocus::Iterations, format!("Iterations {iterations}")),
        (RunFocus::Warmup, format!("Warmup {warmup}")),
        (RunFocus::Record, format!("Record {record}")),
    ];
    let editable = !workspace.is_editing();
    let mut chips: Vec<_> = fields
        .into_iter()
        .map(|(field, text)| {
            let (marker, tone) = if workspace.run_focus == field {
                (theme.icons.highlight, theme.selection)
            } else {
                ("", theme.surfaces.elevated)
            };
            (
                Span::styled(format!(" {marker}{text} "), tone.bold()),
                editable.then_some(Hit::BenchmarkFocus(field)),
            )
        })
        .collect();
    if can_start && editable {
        chips.push((
            components::action_chip(theme, "Enter", "Run benchmark", true),
            Some(Hit::Key(crossterm::event::KeyCode::Enter)),
        ));
    }
    frame.render_widget(mouse.chips(area, chips), area);
}

fn draw_run_options(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &BenchmarkWorkspace,
    mut area: Rect,
    mouse: &Mouse,
) {
    let config = &workspace.config;
    let (left, right) = if theme.is_ascii() {
        ("<", ">")
    } else {
        ("◀", "▶")
    };
    let part = format!("{left} {} {right}", config.part.label());
    let iter = format!("[{}]", config.iterations_text);
    let warm = format!("[{}]", config.warmup_text);
    let record = if workspace.demo || config.record == RecordMode::Skip {
        "[No]"
    } else {
        "[Yes]"
    };
    let wide = area.width >= 52;
    let numeric_hint = |field, text: &str, default, min, max| {
        if config.editing == Some(field) {
            "[editing]".to_owned()
        } else if text.trim().is_empty() {
            format!("(default {default})")
        } else if wide {
            format!("({min}..={max}, e edit)")
        } else {
            "(e edit)".to_owned()
        }
    };
    let rows = [
        (
            RunFocus::Part,
            "Part:",
            part.as_str(),
            theme
                .chrome(if wide {
                    "(←/→ or Tab)"
                } else {
                    "(←/→)"
                })
                .into_owned(),
            None,
        ),
        (
            RunFocus::Iterations,
            "Iterations:",
            iter.as_str(),
            numeric_hint(
                ConfigField::Iterations,
                &config.iterations_text,
                DEFAULT_ITERATIONS,
                1,
                MAX_ITERATIONS,
            ),
            config.iterations_error.as_deref(),
        ),
        (
            RunFocus::Warmup,
            "Warmup:",
            warm.as_str(),
            numeric_hint(
                ConfigField::Warmup,
                &config.warmup_text,
                DEFAULT_WARMUP,
                0,
                MAX_WARMUP,
            ),
            config.warmup_error.as_deref(),
        ),
        (
            RunFocus::Record,
            "Record:",
            record,
            theme
                .chrome(if workspace.demo {
                    "(demo: not recorded)"
                } else if wide {
                    "(Space/←/→ toggle)"
                } else {
                    "(Space/←/→)"
                })
                .into_owned(),
            None,
        ),
    ];
    for (field, label, value, hint, error) in rows {
        let row = components::take_top(&mut area, 1);
        let focused = workspace.run_focus == field;
        if focused {
            frame.buffer_mut().set_style(row, theme.selection);
        }
        frame.render_widget(run_option_line(theme, label, value, &hint, focused), row);
        if !workspace.is_editing() && workspace.in_flight.is_none() {
            mouse.region(row, Hit::BenchmarkFocus(field));
        }
        if let Some(error) = error {
            let line = Line::styled(format!("  ! {error}"), theme.warning);
            frame.render_widget(line, components::take_top(&mut area, 1));
        }
    }
}

fn run_option_line<'a>(
    theme: Theme,
    label: &str,
    value: &'a str,
    hint: &str,
    focused: bool,
) -> Line<'a> {
    let marker = if focused { theme.icons.highlight } else { "  " };
    let value_style = if focused {
        theme.surfaces.info_fill
    } else {
        theme.surfaces.elevated
    };
    Line::from(vec![
        Span::styled(marker, theme.accent),
        Span::styled(format!("{label:<12}"), theme.text().bold()),
        Span::styled(value, value_style.bold()),
        Span::styled(format!(" {hint}"), theme.muted),
    ])
}

pub(super) fn draw_result_cards(
    theme: Theme,
    frame: &mut Frame<'_>,
    result: &BenchmarkResultView,
    area: &mut Rect,
    rich: bool,
) -> bool {
    let [day] = result.days.as_slice() else {
        return false;
    };
    let single = rich && day.parts.len() == 1;
    let mut metrics = Vec::new();
    for part in &day.parts {
        if let super::BenchmarkPartOutcomeView::Completed { parse, execute } = part.outcome {
            let prefix = if single {
                String::new()
            } else {
                format!("P{} ", part.part)
            };
            metrics.push(stat_card(
                format!("{prefix}PARSE MEDIAN"),
                parse,
                theme.info,
            ));
            metrics.push(stat_card(
                format!("{prefix}EXEC MEDIAN"),
                execute,
                theme.success,
            ));
            if single {
                metrics.extend(
                    results::baseline_cards(result, part.part, theme)
                        .map(|(label, value, detail, tone)| (label.into(), value, detail, tone)),
                );
            }
        } else if rich && !single {
            for phase in ["PARSE", "EXEC"] {
                metrics.push((
                    format!("P{} {phase} MEDIAN", part.part),
                    "n/a".into(),
                    "Part failed".into(),
                    theme.muted,
                ));
            }
        }
    }
    if metrics.is_empty() {
        return false;
    }
    components::take_top(area, 1);
    draw_metric_cards(theme, frame, area, metrics);
    true
}

fn draw_latest_record(
    theme: Theme,
    frame: &mut Frame<'_>,
    workspace: &BenchmarkWorkspace,
    area: &mut Rect,
) {
    if area.height < 6 {
        return;
    }
    let Some((year, day)) = workspace.puzzle else {
        return;
    };
    let year = u16::try_from(year).unwrap_or_default();
    let day = u8::try_from(day).unwrap_or_default();
    let part = workspace.config.part.as_option_u8();
    let Some(record) = workspace
        .records
        .iter()
        .filter(|record| {
            record.parts.iter().any(|entry| {
                entry.year == year && entry.day == day && part.is_none_or(|part| part == entry.part)
            })
        })
        .max_by(|a, b| a.cmp_chronological(b))
    else {
        return;
    };

    let metrics: Vec<_> = record
        .parts
        .iter()
        .filter(|entry| {
            entry.year == year && entry.day == day && part.is_none_or(|part| part == entry.part)
        })
        .flat_map(|entry| {
            [
                ("PARSE", entry.parse.measured(), theme.info),
                ("EXEC", entry.execute.measured(), theme.success),
            ]
            .into_iter()
            .filter_map(|(phase, stats, tone)| {
                stats.map(|stats| (format!("P{} {phase} MEDIAN", entry.part), *stats, tone))
            })
        })
        .collect();
    if metrics.is_empty() {
        return;
    }
    let title = format!(
        "LATEST RECORDED RUN  {}",
        format::timestamp_compact(&record.recorded_at)
    );
    components::take_top(area, 1);
    let heading = components::take_top(area, 1);
    frame.render_widget(Line::styled(title, theme.muted.bold()), heading);
    if area.width >= 84 {
        draw_metric_cards(
            theme,
            frame,
            area,
            metrics
                .into_iter()
                .map(|(label, stats, tone)| stat_card(label, stats, tone))
                .collect(),
        );
    } else {
        for (label, stats, tone) in metrics {
            let text = format!(
                "{label}  {}{}{} samples",
                format::duration(stats.median_ns),
                theme.icons.separator,
                stats.samples
            );
            frame.render_widget(Line::styled(text, tone), components::take_top(area, 1));
        }
    }
}

fn stat_card(label: String, stats: Statistics, tone: Style) -> (String, String, String, Style) {
    (
        label,
        format::duration(stats.median_ns),
        format!("{} samples", stats.samples),
        tone,
    )
}

fn draw_metric_cards(
    theme: Theme,
    frame: &mut Frame<'_>,
    area: &mut Rect,
    metrics: Vec<(String, String, String, Style)>,
) {
    let cards = components::take_top(area, 4);
    let columns = Layout::horizontal(vec![Constraint::Fill(1); metrics.len()])
        .spacing(1)
        .split(cards);
    for ((label, value, detail, tone), &column) in metrics.into_iter().zip(columns.iter()) {
        components::metric_card(
            frame,
            column,
            theme,
            label.into(),
            value,
            format::truncate_ellipsis(theme, &detail, usize::from(column.width.saturating_sub(2))),
            tone,
        );
    }
}

fn build_run_body_lines(
    theme: Theme,
    workspace: &BenchmarkWorkspace,
    task_cancelling: bool,
    width: usize,
    metrics_in_cards: bool,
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

    lines.extend(history::history_notices(
        theme,
        &workspace.warnings,
        workspace.history_error.as_deref(),
    ));
    if let Some(result) = &workspace.last_result {
        lines.extend(result_lines(
            theme,
            result,
            workspace.result_details,
            width,
            metrics_in_cards,
        ));
    }
    lines
}

fn result_lines(
    theme: Theme,
    result: &BenchmarkResultView,
    show_details: bool,
    width: usize,
    metrics_in_cards: bool,
) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::raw(summary_line(result.summary)).bold(),
        Line::raw(recording_line(&result.recording)),
    ];
    append_result_days(
        theme,
        &mut lines,
        result,
        show_details,
        width,
        metrics_in_cards,
    );
    if show_details && !result.diagnostics.trim().is_empty() {
        lines.push(Line::raw("Runner diagnostics:").bold());
        for line in result.diagnostics.lines() {
            lines.push(Line::raw(format::truncate_ellipsis(theme, line, width)));
        }
    }
    lines.extend(results::comparison_lines(theme, result));
    lines
}

pub(super) fn wide_result_status(
    theme: Theme,
    workspace: &BenchmarkWorkspace,
    result: &BenchmarkResultView,
) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from_iter([
        Span::styled(summary_line(result.summary), theme.text().bold()),
        Span::styled(theme.icons.separator, theme.muted),
        Span::styled(recording_line(&result.recording), theme.muted),
    ])];
    for error in [
        &workspace.config.iterations_error,
        &workspace.config.warmup_error,
    ]
    .into_iter()
    .flatten()
    {
        lines.push(Line::styled(format!("! {error}"), theme.warning));
    }
    if result.summary.failed_parts > 0 || result.summary.failed_days > 0 {
        append_result_days(theme, &mut lines, result, false, 0, true);
    }
    lines.extend(history::history_notices(
        theme,
        &workspace.warnings,
        workspace.history_error.as_deref(),
    ));
    lines
}

fn append_result_days(
    theme: Theme,
    lines: &mut Vec<Line<'static>>,
    result: &BenchmarkResultView,
    show_details: bool,
    width: usize,
    metrics_in_cards: bool,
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
                    if !metrics_in_cards {
                        append_phase_stats(theme, lines, "Parse  ", *parse, show_details, width);
                        append_phase_stats(theme, lines, "Execute", *execute, show_details, width);
                    }
                }
                super::BenchmarkPartOutcomeView::Failed(failure) => {
                    let msg = format!(
                        "Part {}  [FAILED]  {}",
                        part.part,
                        format::format_benchmark_failure(*failure)
                    );
                    lines.push(Line::raw(msg).bold());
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
    if !workspace.warnings.is_empty() {
        parts.push("w Warn");
    }
    parts.extend(["Esc Back", "? Help", "q Quit"]);
    let sep = if narrow { " · " } else { "  ·  " };
    parts.join(sep)
}
