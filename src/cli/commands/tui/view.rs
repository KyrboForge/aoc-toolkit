use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Block, List, Paragraph, Wrap},
};

use crate::application::{
    progress::{DayAvailability, SolverRegistration, VerifiedStar},
    run::{DayFailure, PartStatus},
};

use super::{
    actions, benchmark, calendar, cards,
    components::{self, badge, dialog, navigation, part_badge, status_indicator},
    dashboard,
    mouse::{self, Hit},
    palette,
    picker::{Overlay, Panel, Picker, Puzzle},
    result, settings, submission, support,
    theme::Theme,
    work::{Account, Task},
};

const SPLIT_WIDTH: u16 = 80;

pub(super) fn draw(frame: &mut Frame<'_>, picker: &mut Picker, task: Option<&Task>) {
    let area = frame.area();
    let theme = picker.theme;
    theme.begin_frame(frame);
    picker.mouse.clear();
    if area.width < 28 || area.height < 10 {
        picker.submission.details_hidden.set(true);
        frame.render_widget(wrapped(theme.chrome("Resize terminal · q Quit")), area);
        return;
    }
    // The palette floats over its context; other overlays replace the body.
    let covered = matches!(
        picker.overlay,
        Some(Overlay::Settings(_) | Overlay::Support(_) | Overlay::Submission(_))
    );
    let console_visible = picker.console.is_some() && !picker.show_help && !covered;
    let header_height = if console_visible && area.height <= 11 {
        1
    } else {
        2
    };
    let dashboard_visible = picker.is_dashboard()
        && !picker.show_help
        && !console_visible
        && !covered
        && !picker.benchmark.open
        && picker.result_view.is_none();
    let notice_height = if console_visible {
        0
    } else if area.height <= 14 {
        1
    } else {
        2
    };
    let reserved_rows = if console_visible {
        header_height + 6 // Console border, metadata, marker and one output row.
    } else if dashboard_visible {
        2 + notice_height + 6
    } else {
        7
    };
    let max_footer = area.height.saturating_sub(reserved_rows).clamp(1, 5);
    let compact_dashboard = dashboard_visible && max_footer == 1;
    let hints = shortcuts(picker, task, area.width, compact_dashboard);
    let keys = shortcut_lines(&hints, area.width, theme);
    let footer_height = u16::try_from(keys.len())
        .unwrap_or(max_footer)
        .clamp(1, max_footer);
    let [header, body, notice, footer] = Layout::vertical([
        Constraint::Length(header_height),
        Constraint::Min(3),
        Constraint::Length(notice_height),
        Constraint::Length(footer_height),
    ])
    .areas(area);
    draw_header(frame, picker, task, header);
    draw_body(frame, picker, task, body);

    if notice_height > 0 {
        draw_status(frame, picker, task, notice);
    }
    // Nothing under the palette or a confirmation is clickable.
    if picker.confirm_create || matches!(picker.overlay, Some(Overlay::Palette(_))) {
        picker.mouse.clear();
    }
    mouse::footer(picker, footer, &keys);
    frame.render_widget(Paragraph::new(keys), footer);
    if let Some(Overlay::Palette(state)) = &picker.overlay {
        let area = Rect {
            height: footer.y - body.y,
            ..body
        };
        palette::draw(frame, picker, task, state, area);
    }
    if picker.confirm_create
        && let Some((year, day)) = picker.puzzle()
    {
        let dialog_area = Rect {
            height: footer.y - body.y,
            ..body
        };
        dialog(
            frame,
            dialog_area,
            theme,
            " New solver ",
            format!(
                "Create solver for {year} / Day {day:02}?\nThe scaffold creates starter files for you to edit."
            ),
        );
    }
}

fn draw_body(frame: &mut Frame<'_>, picker: &mut Picker, task: Option<&Task>, body: Rect) {
    let theme = picker.theme;
    if let Some(Overlay::Settings(row)) = picker.overlay {
        settings::draw(frame, picker, row, body);
    } else if let Some(Overlay::Support(state)) = picker.overlay {
        support::draw(frame, picker, state, body);
    } else if let Some(Overlay::Submission(dialog)) = &picker.overlay {
        picker
            .submission
            .details_hidden
            .set(submission::draw(frame, picker, dialog, body));
    } else if picker.show_help {
        draw_help(frame, picker, body);
    } else if let Some(console) = &mut picker.console {
        console.draw(theme, frame, body);
    } else if picker.benchmark.open {
        let task_cancelling = task.is_some_and(Task::is_cancelled);
        benchmark::view::draw(
            theme,
            frame,
            &mut picker.benchmark,
            task_cancelling,
            body,
            &picker.mouse,
        );
    } else if let Some(result_view) = picker.result_view {
        result::draw(frame, picker, result_view, body);
    } else if picker.is_dashboard() {
        dashboard::draw(frame, picker, body, task.is_some());
    } else if picker.days.is_empty() {
        let text = if task.is_some() {
            "Reading the configured runner’s registry. The first build can take a moment."
        } else {
            "The project registry is unavailable. Press u to try again."
        };
        frame.render_widget(
            wrapped(theme.chrome(text)).block(components::panel(theme, " Project ", false)),
            body,
        );
    } else if body.width >= SPLIT_WIDTH {
        let [days, parts] =
            Layout::horizontal([Constraint::Length(29), Constraint::Min(0)]).areas(body);
        draw_days(frame, picker, days);
        draw_parts(frame, picker, task, parts);
    } else {
        match picker.panel {
            Panel::Days => draw_days(frame, picker, body),
            Panel::Parts => draw_parts(frame, picker, task, body),
        }
    }
}

fn draw_status(frame: &mut Frame<'_>, picker: &Picker, task: Option<&Task>, area: Rect) {
    let theme = picker.theme;
    let benchmark_status = picker.benchmark.in_flight.as_ref().map(|in_flight| {
        benchmark::format::format_phase(
            in_flight.phase,
            task.is_some_and(Task::is_cancelled) || in_flight.cancelling,
            theme,
        )
    });
    let status = if let Some(task) = task {
        if task.request.is_benchmark() {
            benchmark_status
                .as_deref()
                .map_or_else(|| theme.chrome(task.request.label()), Cow::Borrowed)
        } else if task.is_cancelled() {
            theme.chrome("Cancelling…")
        } else {
            theme.chrome(task.request.label())
        }
    } else if let Some(status) = benchmark_status.as_deref() {
        Cow::Borrowed(status)
    } else {
        Cow::Borrowed(picker.notice.as_str())
    };
    let busy = task.is_some() || picker.benchmark.in_flight.is_some();
    let mut status = status_indicator(theme, &status, busy);
    if let Some(task) = task
        && !picker.settings.reduced_motion()
    {
        status.spans[0] = badge(theme.spinner(task.started.elapsed()), theme.info);
    }
    let warning = picker
        .watch
        .as_ref()
        .and_then(|watch| watch.warning.as_ref())
        .map(|warning| {
            let warning: String = warning
                .chars()
                .map(|ch| if ch.is_control() { ' ' } else { ch })
                .collect();
            format!("{} {warning}", theme.chrome("Watch warning ·"))
        });
    let lines = match warning.as_deref() {
        Some(warning) if area.height > 1 => {
            vec![status, status_indicator(theme, warning, false)]
        }
        Some(warning) if !busy => vec![status_indicator(theme, warning, false)],
        _ => vec![status],
    };
    frame.render_widget(wrapped(lines), area);
}

fn draw_header(frame: &mut Frame<'_>, picker: &Picker, task: Option<&Task>, area: Rect) {
    let theme = picker.theme;
    let active = if picker.benchmark.open {
        2
    } else {
        usize::from(!picker.is_dashboard())
    };
    let labels = ["Dashboard", "Puzzles", "Benchmark"];
    let version = Span::styled(env!("CARGO_PKG_VERSION"), theme.muted);
    let demo = Span::styled(if picker.demo { " /  Demo" } else { "" }, theme.info);
    let compact = Line::from(vec![
        badge("AoC ", theme.accent),
        version.clone(),
        demo.clone(),
    ]);
    let mut identity = Line::from(vec![
        badge(theme.icons.identity, theme.accent),
        badge(" AOC Toolkit ", theme.accent),
        version,
        demo,
    ]);
    let width = usize::from(area.width);
    let tabs = navigation(theme, labels, active);
    let mut session = Line::from(Span::styled(
        theme.chrome(account_label(picker, area.width)),
        theme.muted,
    ));
    let tabs_width = tabs.width();
    let all_tabs = identity.width().min(compact.width()) + tabs_width <= width;
    if identity.width() + tabs.width() <= width {
        append_right(&mut identity, tabs, width);
    } else if compact.width() + tabs.width() <= width {
        identity = compact;
        append_right(&mut identity, tabs, width);
    } else {
        let tab = navigation(theme, [labels[active]], 0);
        if identity.width() + tab.width() > width {
            identity = compact;
        }
        if identity.width() + tab.width() <= width {
            append_right(&mut identity, tab, width);
        } else {
            append_right(&mut session, tab, width);
        }
    }
    if let Some(watch) = &picker.watch {
        session = Line::styled(watch.status(task), theme.info);
        if let Some(last) = watch.last {
            let last = Line::styled(format!("Last: {last}"), theme.muted);
            if session.width() + last.width() + 2 <= width {
                append_right(&mut session, last, width);
            }
        }
    }
    let lines = if area.height == 1 && picker.watch.is_some() {
        vec![session]
    } else {
        vec![identity, session]
    };
    if all_tabs && lines.len() == 2 && tab_switches_screen(picker) {
        let mut x = area.x + area.width - u16::try_from(tabs_width).unwrap_or(area.width);
        for (index, label) in labels.into_iter().enumerate() {
            let label_width = u16::try_from(label.len()).unwrap_or_default();
            if index != active && (index < 2 || picker.can_open_benchmark()) {
                let region = Rect::new(x + 1, area.y, label_width, 1);
                let key = if index == 2 {
                    KeyCode::Char('b')
                } else {
                    KeyCode::Tab
                };
                picker.mouse.region(region, Hit::Key(key));
            }
            x += 1 + label_width;
        }
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// Whether `Tab` currently switches between Dashboard and Puzzles.
// shortcut: tabs are not clickable elsewhere, close the view first.
fn tab_switches_screen(picker: &Picker) -> bool {
    picker.overlay.is_none()
        && picker.console.is_none()
        && picker.result_view.is_none()
        && !picker.show_help
        && !picker.confirm_create
        && !picker.benchmark.open
}

fn append_right(line: &mut Line<'static>, mut tail: Line<'static>, width: usize) {
    let padding = width.saturating_sub(line.width() + tail.width());
    line.spans.push(Span::raw(" ".repeat(padding)));
    line.spans.append(&mut tail.spans);
}

fn draw_help(frame: &mut Frame<'_>, picker: &mut Picker, area: Rect) {
    let help = if picker.demo {
        concat!(
            "Ctrl+K / :  Actions    ,  Settings    a  Support AoC\n",
            "←/→  Change year    ↑/↓  Select day or part\n",
            "Dashboard: arrows Select day  Enter Open\n",
            "Enter  Open details    b  Benchmark workspace\n",
            "Benchmark: s/Enter Start  h History  c Compare  t Trend\n",
            "Benchmark: d Details  r Rerun  e Edit  Tab Switch part/phase\n",
            "Benchmark: Record row is fixed off in demo (nothing is saved)\n",
            "History: Space Pin baseline  Compare: y Confirm cross-env\n",
            "l Console  ↑/↓ or PgUp/PgDn Scroll  Home Top  End/f Follow\n",
            "Console: Esc Back  ? Help\n",
            "Esc / Backspace  Back    q / Ctrl+C  Quit"
        )
    } else {
        concat!(
            "Ctrl+K / :  Actions    ,  Settings    a  Support AoC\n",
            "←/→  Change year    ↑/↓  Select day or part\n",
            "Enter  Details / run part    Dashboard: arrows Pick day\n",
            "r  Run both parts (day list) or selected part (details)\n",
            "t  Test selected day / part    T  Last test result\n",
            "b  Open benchmark workspace for selected puzzle\n",
            "n  Create solver  o  Open puzzle  f  Fetch  F  Refresh input\n",
            "Tab  Dashboard / puzzles    t  Latest puzzle (dashboard)\n",
            "R  Rerun last run or test    d  Result or diagnostics\n",
            "c  Copy answer    1 / 2  Copy a specific part (result, day)\n",
            "u  Reload project  s  Sync stars  S  Submit  H  Submissions\n",
            "Benchmark workspace:\n",
            "  s / Enter  Start benchmark    r  Rerun previous config\n",
            "  h  History    c  Compare    t  Trend    d  Details\n",
            "  Tab / p  Part/phase    e  Edit    Space  Toggle Record row\n",
            "  Space  Pin    y  Confirm cross-env    w  Warnings    m  Load more\n",
            "  Esc / c / x  Cancel running benchmark\n",
            "l Console  ↑/↓ or PgUp/PgDn Scroll  Home Top  End/f Follow\n",
            "Console: R Rerun shown target  Esc Back  ? Help\n",
            "x  Cancel runner    Esc / Backspace  Back    q / Ctrl+C  Quit\n",
            "W Watch selected run or displayed test / stop watch\n",
            "D Open watched result or diagnostics\n",
            "Dashboard PgUp/PgDn Scroll warnings"
        )
    };
    let block = components::panel(picker.theme, " Keyboard shortcuts ", true);
    let inner = block.inner(area);
    let paragraph = wrapped(picker.theme.chrome(help));
    let max_scroll = paragraph
        .line_count(inner.width)
        .saturating_sub(usize::from(inner.height));
    picker.help_scroll = picker
        .help_scroll
        .min(u16::try_from(max_scroll).unwrap_or(u16::MAX));
    frame.render_widget(paragraph.scroll((picker.help_scroll, 0)).block(block), area);
}

fn shortcuts(picker: &Picker, task: Option<&Task>, width: u16, compact_dashboard: bool) -> String {
    match picker.overlay {
        Some(Overlay::Palette(_)) => return "↑/↓ Select · Enter Run · Esc Close".into(),
        Some(Overlay::Settings(_)) => {
            return "↑/↓ Select · ←/→ Change · Esc Back · q Quit".into();
        }
        Some(Overlay::Support(_)) => {
            return "↑/↓ Link · Enter Open · PgUp/PgDn Text · Esc Back · q Quit".into();
        }
        Some(Overlay::Submission(ref dialog)) => return dialog.hints().into(),
        None => {}
    }
    if compact_dashboard {
        let primary = if picker.watch.is_some() {
            "W Stop"
        } else {
            "Enter"
        };
        return format!("{primary} · l Console · ? · q");
    }
    if picker.show_help {
        return if picker.watch.is_some() {
            "W Stop watch · ↑/↓ Scroll · ? / Esc Close help · q Quit".into()
        } else {
            "↑/↓ Scroll  ·  ? / Esc Close help  ·  q Quit".into()
        };
    }
    if picker.benchmark.open {
        let runnable = picker
            .benchmark
            .puzzle
            .is_some_and(|puzzle| picker.is_puzzle_runnable(puzzle));
        let shortcuts =
            benchmark::view::shortcuts(&picker.benchmark, runnable, task.is_some(), width);
        let editing = picker.benchmark.is_editing() || picker.benchmark.warnings_modal.is_some();
        let shortcuts = if editing {
            shortcuts
        } else {
            format!("{shortcuts} · : Actions")
        };
        return if picker.watch.is_some() {
            format!("W Stop watch · {shortcuts}")
        } else {
            shortcuts
        };
    }
    if picker.confirm_create {
        return "y Create  ·  Esc Back".into();
    }

    let narrow = width < 60;
    let hints = |actions: Vec<actions::Action>| {
        actions
            .into_iter()
            .filter(|action| action.unavailable.is_none())
            .filter_map(|action| action.footer)
            .map(|(wide, short)| if narrow { short } else { wide })
            .collect::<Vec<_>>()
    };
    if picker.console.is_some() {
        let mut actions = hints(actions::context(picker, task));
        // The console footer lists its own navigation; only watch comes from globals.
        actions.extend(
            hints(actions::global(picker, task))
                .into_iter()
                .filter(|hint| hint.starts_with('W')),
        );
        if narrow {
            return format!(
                "↑/↓ PgUp/PgDn · Home End/f\nEsc Back · ? Help · q Quit\n{}",
                actions.join(" · ")
            );
        }
        actions.extend([
            "↑/↓ Scroll",
            "PgUp/PgDn Page",
            "Home Top",
            "End/f Follow",
            "Esc Back",
            "? Help",
            "q Quit",
            ": Actions",
        ]);
        return actions.join(" · ");
    }
    let navigation = navigation_hint(picker, narrow);
    // Keep global controls first so they stay visible if the footer overflows.
    let mut actions = hints(actions::global(picker, task));
    actions.extend(hints(actions::context(picker, task)));
    let sep = if narrow { " · " } else { "  ·  " };
    if navigation.is_empty() {
        actions.join(sep)
    } else {
        format!("{navigation}\n{}", actions.join(sep))
    }
}

fn navigation_hint(picker: &Picker, narrow: bool) -> &'static str {
    if picker.result_view.is_some() {
        return "↑/↓ Scroll  ·  Esc Back";
    }
    if picker.is_dashboard() {
        return if !picker.demo && picker.latest_current_puzzle().is_some() {
            "←/→ Day  ·  ↑/↓ Row  ·  Enter Open  ·  t Latest"
        } else {
            "←/→ Day  ·  ↑/↓ Row  ·  Enter Open"
        };
    }
    match picker.panel {
        Panel::Days if picker.days.is_empty() => "Tab Dashboard",
        Panel::Days if narrow => "←/→ Year · ↑/↓ Day · Enter Details · Tab Dash",
        Panel::Days => "←/→ Year  ·  ↑/↓ Day  ·  Enter Details  ·  Tab Dashboard",
        Panel::Parts if narrow => "↑/↓ Part · Esc Back · Tab Dash",
        Panel::Parts => "↑/↓ Part  ·  Esc Back  ·  Tab Dashboard",
    }
}

/// Wraps `·`-separated labels at label boundaries so no shortcut is split across rows.
fn shortcut_lines(keys: &str, width: u16, theme: Theme) -> Vec<Line<'static>> {
    let separator = Span::styled(theme.icons.separator, theme.muted);
    let width = usize::from(width);
    let mut lines = Vec::new();
    for segment in keys.split('\n') {
        let mut current = Line::default();
        for label in segment
            .split('·')
            .map(str::trim)
            .filter(|label| !label.is_empty())
        {
            let required = current.width() + separator.width() + Span::raw(label).width();
            if !current.spans.is_empty() && required > width {
                lines.push(std::mem::take(&mut current));
            }
            if !current.spans.is_empty() {
                current.spans.push(separator.clone());
            }
            let key_width = label.find(' ').unwrap_or(label.len());
            let (key, action) = label.split_at(key_width);
            let key = match key {
                "←/→" => theme.chrome("←/→"),
                "↑/↓" => theme.chrome("↑/↓"),
                _ => Cow::Owned(key.to_owned()),
            };
            current.spans.push(Span::styled(key, theme.key_hint));
            current.spans.push(Span::raw(action.to_owned()));
        }
        if !current.spans.is_empty() {
            lines.push(current);
        }
    }
    lines
}

fn account_label(picker: &Picker, width: u16) -> &'static str {
    let short = width < 40;
    match picker.account() {
        Some(Account::Missing) if short => "Session missing",
        Some(Account::Missing) => "Session missing · aoc auth login",
        Some(Account::Unverified) if short => "Session unverified",
        Some(Account::Unverified) => "Session configured · not verified locally",
        Some(Account::Known { .. }) if short => "Session recognized",
        Some(Account::Known { .. }) => "Session recognized from local cache",
        Some(Account::Unavailable) if short => "Session status unavailable",
        Some(Account::Unavailable) => "Session status unavailable · aoc auth status",
        None if picker.demo && short => "Sample data",
        None if picker.demo => "Puzzle picker · sample data",
        None => "Project puzzle picker",
    }
}

fn draw_days(frame: &mut Frame<'_>, picker: &mut Picker, area: Rect) {
    let theme = picker.theme;
    let focused = picker.panel == Panel::Days;
    let snapshot = calendar::snapshot(picker, picker.year);
    let list = List::new(picker.days.iter().map(|day| {
        let status = match (day.availability, day.registration) {
            (DayAvailability::Locked, _) => "Locked",
            (_, SolverRegistration::Registered) => "Registered",
            _ => "No solver",
        };
        let [local, one, two] = calendar::markers(day, snapshot, theme);
        Line::from(vec![
            Span::raw(format!("Day {:02}   {status:<10} ", day.day)),
            local,
            one,
            two,
        ])
    }))
    .block(components::panel(
        theme,
        format!(" {}{}Days ", picker.year, theme.icons.separator),
        focused,
    ))
    .highlight_symbol(if picker.panel == Panel::Days {
        theme.icons.highlight
    } else {
        "  "
    })
    .highlight_style(if focused {
        theme.selection
    } else {
        theme.accent
    });
    frame.render_stateful_widget(list, area, &mut picker.day);
    let inner = Block::bordered().inner(area);
    let (offset, len) = (picker.day.offset(), picker.days.len());
    picker
        .mouse
        .rows(inner, offset, len, |index| Some(Hit::Day(index)));
}

fn draw_parts(frame: &mut Frame<'_>, picker: &mut Picker, task: Option<&Task>, area: Rect) {
    let theme = picker.theme;
    let Some(day) = picker.selected().copied() else {
        return;
    };
    let puzzle = (picker.year, day.day);
    let recent_run = picker.recent_run(puzzle);
    let lines = [
        part_line(picker, puzzle, 1, day.part_one),
        part_line(picker, puzzle, 2, day.part_two),
    ];
    let block = components::panel(
        picker.theme,
        format!(" Day {:02}{}Parts ", day.day, theme.icons.separator),
        picker.panel == Panel::Parts,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [parts, details] =
        Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inner);
    let list = List::new(lines)
        .highlight_symbol(theme.icons.highlight)
        .highlight_style(picker.theme.selection);
    let cache = match picker.account() {
        Some(Account::Known { inputs, .. }) => match inputs.get(&puzzle) {
            Some(true) => "Input cached",
            Some(false) => "Input not cached",
            None => "Input cache status unavailable",
        },
        _ if picker.demo => "Sample input status",
        _ => "Input cache status unknown",
    };
    let detail = recent_run.map_or_else(
        || {
            if day.availability == DayAvailability::Locked {
                "Puzzle has not unlocked"
            } else {
                ""
            }
        },
        run_detail,
    );
    if picker.panel == Panel::Parts {
        frame.render_stateful_widget(list, parts, &mut picker.part);
    } else {
        frame.render_widget(list, parts);
    }
    picker
        .mouse
        .rows(parts, 0, 2, |index| Some(Hit::Part(index)));
    let info = wrapped(vec![Line::from(cache), Line::from(detail)]);
    let height = u16::try_from(info.line_count(details.width)).unwrap_or(u16::MAX);
    let [info_area, cards_area] =
        Layout::vertical([Constraint::Length(height), Constraint::Min(0)]).areas(details);
    frame.render_widget(info, info_area);
    cards::draw(frame, picker, task, puzzle, cards_area);
}

fn part_line(
    picker: &Picker,
    (year, day): Puzzle,
    part: u8,
    local: Option<PartStatus>,
) -> Line<'static> {
    let theme = picker.theme;
    let mut spans = vec![
        Span::raw(format!("Part {part}   ")),
        part_badge(theme, local),
    ];
    if let Some((success, stale)) = picker.run_part((year, day), part, None) {
        if stale {
            spans.push(Span::styled(" Stale", theme.warning));
        }
        if let Some(time) = success.elapsed() {
            spans.push(Span::styled(format!(" {time:.2?}"), theme.info));
        }
    }
    let snapshot = calendar::snapshot(picker, year);
    match calendar::verified(snapshot, day, part) {
        VerifiedStar::Earned => {
            spans.push(Span::styled(theme.chrome(" · Star earned"), theme.star));
        }
        VerifiedStar::Missing => spans.push(Span::styled(theme.chrome(" · No star"), theme.muted)),
        VerifiedStar::Unknown => {}
    }
    Line::from(spans)
}

fn run_detail(run: &super::picker::RunReport) -> &'static str {
    let day = run.progress.as_ref().and_then(|report| report.days.first());
    match day.and_then(|day| day.day_error) {
        Some(DayFailure::Input) => "Runner could not read prepared input",
        Some(DayFailure::Panic) => "Solver panicked outside a part",
        None if day.is_none() && !run.status.success() => {
            // One line at 48 cells, so the retained result card still fits on compact screens.
            "Runner failed. Press d for diagnostics."
        }
        None if !run.has_timings => "No timing report from this runner",
        None => "",
    }
}

pub(super) fn panel<'a>(theme: Theme, title: impl Into<Line<'a>>) -> Block<'a> {
    Block::bordered()
        .border_set(theme.panel_border())
        .title(title)
}

fn wrapped<'a>(text: impl Into<ratatui::text::Text<'a>>) -> Paragraph<'a> {
    Paragraph::new(text).wrap(Wrap { trim: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_wrapping_counts_emoji_as_two_cells() {
        let theme = Theme::default();
        let lines = shortcut_lines("x 🎄 · q Quit", 12, theme);
        assert_eq!(lines.iter().map(Line::width).collect::<Vec<_>>(), [4, 6]);
        assert_eq!(lines[0].spans[0].style, theme.key_hint);
        assert_eq!(shortcut_lines("x 🎄 · q Quit", 13, theme)[0].width(), 13);
    }
}
