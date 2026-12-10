use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Margin, Rect},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};

use crate::application::progress::{DayAvailability, SolverRegistration};

use super::{
    actions, benchmark, calendar, cards,
    components::{
        self, Status, action_chip, dialog, outcome_chip, status_chip, tab_chip, table_selected,
        take_top,
    },
    dashboard,
    mouse::{self, Hit},
    palette,
    picker::{Outcome, Overlay, Panel, Picker, Puzzle},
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
    let plain = !picker.show_help
        && !console_visible
        && !covered
        && !picker.benchmark.open
        && picker.result_view.is_none();
    let dashboard_visible = picker.is_dashboard() && plain;
    let workspace_visible = !picker.is_dashboard() && plain;
    let main_screen = (dashboard_visible || workspace_visible)
        && picker.overlay.is_none()
        && !picker.confirm_create;
    let header_height = if console_visible && area.height <= 11 {
        1
    } else if main_screen && !dashboard_visible && area.height >= 24 {
        3
    } else {
        2
    };
    let quiet =
        (dashboard_visible || workspace_visible) && task.is_none() && !status_needed(picker);
    let notice_height = if console_visible || quiet {
        0
    } else if main_screen || picker.show_help || area.height <= 14 {
        1
    } else {
        2
    };
    let max_footer = if main_screen {
        1
    } else {
        area.height
            .saturating_sub(header_height + if console_visible { 6 } else { 5 })
            .clamp(1, 5)
    };
    let hints = if main_screen {
        shell_hints(picker, task, components::shell_content(area).width)
    } else {
        shortcuts(picker, task, area.width)
    };
    let keys = shortcut_lines(&hints, components::shell_content(area).width, theme);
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
    mouse::footer(picker, components::shell_content(footer), &keys);
    components::footer(frame, footer, theme, keys);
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
        let can_start = task.is_none()
            && picker
                .benchmark
                .puzzle
                .is_some_and(|puzzle| picker.is_puzzle_runnable(puzzle));
        benchmark::view::draw(
            theme,
            frame,
            &mut picker.benchmark,
            task_cancelling,
            can_start,
            body,
            &picker.mouse,
        );
    } else if let Some(result_view) = picker.result_view {
        result::draw(frame, picker, result_view, body);
    } else if picker.is_dashboard() {
        dashboard::draw(frame, picker, body, task);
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
    } else {
        draw_workspace(frame, picker, task, body);
    }
}

/// Whether the idle status row says something the screen above it does not.
fn status_needed(picker: &Picker) -> bool {
    let watch_warning = !picker.is_dashboard()
        && picker
            .watch
            .as_ref()
            .is_some_and(|watch| watch.warning.is_some());
    if watch_warning || picker.benchmark.in_flight.is_some() {
        return true;
    }
    let notice = picker.notice.as_str();
    if notice.is_empty()
        || notice == "Project loaded"
        || picker
            .data
            .as_ref()
            .and_then(|data| data.warning.as_deref())
            == Some(notice)
    {
        return false;
    }
    !picker.last_target.is_some_and(|target| {
        let (year, day) = target.puzzle;
        notice == format!("Finished {year} / Day {day:02}")
            || notice == format!("Failed {year} / Day {day:02}")
    })
}

/// The failure chip for the latest execution; success needs no extra label.
fn idle_status<'a>(picker: &Picker, notice: &'a str) -> (Option<Span<'static>>, &'a str) {
    let theme = picker.theme;
    match picker.history.front().map(|&(_, outcome)| outcome) {
        Some(
            outcome @ (Outcome::Panicked
            | Outcome::RunFailed
            | Outcome::TestsFailed
            | Outcome::Cancelled),
        ) => {
            // The chip already names the outcome; drop the notice's repeated leading label.
            let rest = ["Run failed", "Test failed", "Cancelled"]
                .iter()
                .find_map(|label| {
                    notice.strip_prefix(theme.chrome(&format!("{label} · ")).as_ref())
                })
                .unwrap_or(notice);
            (Some(outcome_chip(theme, outcome)), rest)
        }
        _ => (None, notice),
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
        Cow::Borrowed(
            if picker.is_dashboard() && picker.notice.starts_with("No registered solvers yet.") {
                "No registered solvers yet"
            } else {
                picker.notice.as_str()
            },
        )
    };
    let busy = task.is_some() || picker.benchmark.in_flight.is_some();
    let mut line = if busy {
        let glyph = task
            .filter(|_| !picker.settings.reduced_motion())
            .map_or(theme.icons.busy, |task| {
                theme.spinner(task.started.elapsed())
            });
        Line::from(vec![Span::styled(
            format!(" {glyph} {status} "),
            theme.surfaces.info_fill.bold(),
        )])
    } else if picker.is_dashboard() && picker.result_view.is_none() && !picker.benchmark.open {
        Line::styled(status, theme.muted)
    } else {
        let (chip, status) = idle_status(picker, &status);
        match chip {
            Some(chip) => Line::from(vec![chip, Span::styled(format!("  {status}"), theme.muted)]),
            None => Line::styled(status.to_owned(), theme.muted),
        }
    };
    let warning = picker
        .watch
        .as_ref()
        .filter(|_| !picker.is_dashboard() || picker.result_view.is_some() || picker.benchmark.open)
        .and_then(|watch| watch.warning.as_ref())
        .map(|warning| {
            let warning: String = warning
                .chars()
                .map(|ch| if ch.is_control() { ' ' } else { ch })
                .collect();
            Line::from(vec![
                status_chip(theme, Status::Warning, "Watch warning"),
                Span::raw(format!("  {warning}")),
            ])
        });
    let mut lines = Vec::new();
    if let Some(warning) = warning {
        if area.height > 1 {
            lines.push(line);
            line = warning;
        } else if !busy {
            line = warning;
        }
    }
    lines.push(line);
    components::footer(frame, area, theme, lines);
}

fn draw_header(frame: &mut Frame<'_>, picker: &Picker, task: Option<&Task>, area: Rect) {
    let theme = picker.theme;
    let content = components::shell_content(area);
    let width = usize::from(content.width);
    let active = if picker.benchmark.open {
        2
    } else {
        usize::from(!picker.is_dashboard())
    };
    let mut identity = header_identity(picker, content.width);
    if area.height == 1 {
        if let Some(watch) = &picker.watch {
            identity = Line::styled(watch.marked_status(theme, task), theme.success);
        }
        components::header(frame, area, theme, vec![identity]);
        return;
    }
    let mut lines = vec![identity];
    if area.height == 3 {
        lines.push(Line::default());
    }
    let visible_tabs = area.width >= 37;
    let row = Rect::new(content.x, content.bottom() - 1, content.width, 1);
    let full = ["▥ Dashboard", "◆ Puzzles", "▥ b Benchmark"];
    let labels = if area.width >= 56 {
        full
    } else {
        ["Dashboard", "Puzzles", "Bench"]
    };
    let tabs_enabled = tab_switches_screen(picker);
    let mut tabs = picker.mouse.chips(
        row,
        labels
            .into_iter()
            .enumerate()
            .filter(|(index, _)| visible_tabs || *index == active)
            .map(|(index, label)| {
                let enabled =
                    tabs_enabled && index != active && (index < 2 || picker.can_open_benchmark());
                let code = if index == 2 {
                    KeyCode::Char('b')
                } else {
                    KeyCode::Tab
                };
                (
                    tab_chip(theme, label, active == index),
                    enabled.then_some(Hit::Key(code)),
                )
            }),
    );
    let overlay_open = picker.overlay.is_some() || picker.show_help || picker.confirm_create;
    let settings = if area.width >= 70 {
        action_chip(theme, ",", "Settings", false)
    } else {
        tab_chip(theme, ",", false)
    };
    let right_start = width.saturating_sub(settings.width());
    let breadcrumb = picker.puzzle().map_or_else(
        || picker.year.to_string(),
        |(year, day)| format!("{year} / Day {day:02}"),
    );
    if !picker.is_dashboard()
        && area.width >= 80
        && tabs.width() + breadcrumb.len() + 4 < right_start
    {
        let center = (width.saturating_sub(breadcrumb.len())) / 2;
        let start = center.max(tabs.width() + 2);
        tabs.spans.extend([
            Span::raw(" ".repeat(start.saturating_sub(tabs.width()))),
            Span::styled(breadcrumb, theme.muted),
        ]);
    }

    if tabs.width() < right_start {
        let row = Rect::new(
            row.x + u16::try_from(right_start).unwrap_or_default(),
            row.y,
            u16::try_from(settings.width()).unwrap_or_default(),
            1,
        );
        let settings = picker.mouse.chips(
            row,
            [(
                settings,
                (!overlay_open).then_some(Hit::Key(KeyCode::Char(','))),
            )],
        );
        append_right(&mut tabs, settings, width);
    }
    lines.push(tabs);
    components::header(frame, area, theme, lines);
}

fn header_identity(picker: &Picker, columns: u16) -> Line<'static> {
    let theme = picker.theme;
    let width = usize::from(columns);
    let mut identity = Line::from(vec![
        Span::styled(
            format!("{} AoC Toolkit ", theme.icons.identity),
            theme.success.bold(),
        ),
        Span::styled(concat!("v", env!("CARGO_PKG_VERSION")), theme.muted),
    ]);
    if picker.demo {
        identity.spans.extend([
            Span::raw("  "),
            Span::styled(" DEMO ", theme.surfaces.warning_fill.bold()),
        ]);
    }
    if identity.width() > width {
        identity = Line::from(vec![
            Span::styled("AoC ", theme.success.bold()),
            Span::styled(concat!("v", env!("CARGO_PKG_VERSION")), theme.muted),
        ]);
        if picker.demo {
            identity
                .spans
                .push(Span::styled(" DEMO ", theme.surfaces.warning_fill.bold()));
        }
    }
    let session = if picker.is_dashboard() && !picker.benchmark.open && picker.result_view.is_none()
    {
        match picker.account() {
            Some(Account::Missing | Account::Unavailable) => "",
            _ if picker.demo => "Offline",
            _ => account_label(picker, 39),
        }
    } else {
        account_label(picker, columns)
    };
    let session = theme.chrome(session);
    let session = Line::styled(
        session,
        if matches!(picker.account(), Some(Account::Known { .. })) {
            theme.success
        } else {
            theme.muted
        },
    );
    if identity.width() + session.width() + 2 <= width {
        append_right(&mut identity, session, width.saturating_sub(2));
    }
    identity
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

pub(super) fn append_right(line: &mut Line<'static>, mut tail: Line<'static>, width: usize) {
    let padding = width.saturating_sub(line.width() + tail.width());
    line.spans.push(Span::raw(" ".repeat(padding)));
    line.spans.append(&mut tail.spans);
}

fn draw_help(frame: &mut Frame<'_>, picker: &mut Picker, area: Rect) {
    let benchmark = if picker.demo {
        "Benchmark workspace"
    } else {
        "Open benchmark workspace"
    };
    let help = format!(
        concat!(
            "? Help    Ctrl+K / : Actions    , Settings    a Support AoC\n",
            "Tab / Shift+Tab  Switch Dashboard and Puzzles\n",
            "b {benchmark} (b Run  h History  c Compare  t Trend)\n",
            "Esc / c / x Cancel running benchmark\n",
            "Dashboard: Arrows Select day  Enter Open in Puzzles  t Latest\n",
            "Dashboard: PgUp / PgDn Scroll warnings  r Run both parts\n",
            "Puzzles: ←/→ Year  ↑/↓ Day or part  Enter Details / run part\n",
            "Puzzles: r Run  t Test  T Last test result  Esc / Backspace Days\n",
            "n Review solver creation, then y Create  o Read puzzle\n",
            "f Fetch input  F Refresh input  u Reload project  s Sync stars\n",
            "R Rerun  d Result / diagnostics  c Copy answer  1 / 2 Copy part\n",
            "W Watch selected run or displayed test / stop watch\n",
            "D Open watched result or diagnostics  x Cancel task\n",
            "l Console: ↑/↓ or PgUp/PgDn Scroll  Home Top  End/f Follow\n",
            "Console: R Rerun shown target  W Watch  x Cancel\n",
            "Results / diagnostics / help: ↑/↓ or PgUp/PgDn Scroll\n",
            "Esc / Backspace Back    ? Close help    q / Ctrl+C Quit\n",
            "\n",
            "Palette: ↑/↓ or Tab/Shift+Tab Select  Enter Run  Esc/Ctrl+K Close\n",
            "Settings: ↑/↓ or Tab/Shift+Tab Select  Enter/Space/←/→ Change\n",
            "Support: ↑/↓ or Tab/Shift+Tab Link  PgUp/PgDn Scroll  Enter Open\n",
            "Settings / Support: Esc or Backspace Back  , Close Settings\n",
            "S Submit review  H History  r Review hold release (history)\n",
            "Submit: ↑/↓ or PgUp/PgDn Scroll  m Enter answer manually\n",
            "Submit: Enter Open puzzle / advance review  Esc Cancel\n",
            "\n",
            "Benchmark: s / Enter Start  r Rerun  u Reload history  m Load more\n",
            "Benchmark: ↑/↓ or PgUp/PgDn Move / scroll  d Details\n",
            "Run: Tab / p / ←/→ Part  e Edit  digits/Backspace/Delete Values\n",
            "Run: Enter/Esc Finish editing  Space Change part / record row\n",
            "History: Tab / ←/→ Filter  Space Pin  Enter Compare chosen run\n",
            "Compare: Tab Filter  ←/→ or [ / ] Baseline  y Confirm cross-env\n",
            "Trend: Tab Cycle series  p Toggle part  ←/→ Toggle phase\n",
            "w Warnings  Esc/Backspace/w Close warnings  Esc/Backspace Back\n",
            "\n",
            "Demo and current activity can limit actions. : Actions shows why."
        ),
        benchmark = benchmark
    );
    let area = components::dialog_area(area, 82, if picker.demo { 18 } else { 30 });
    let block = components::filled_panel(picker.theme, " Keyboard shortcuts ", true);
    let inner = block.inner(area);
    let paragraph = wrapped(picker.theme.chrome(&help).into_owned());
    let max_scroll = paragraph
        .line_count(inner.width)
        .saturating_sub(usize::from(inner.height));
    picker.help_scroll = picker
        .help_scroll
        .min(u16::try_from(max_scroll).unwrap_or(u16::MAX));
    frame.render_widget(paragraph.scroll((picker.help_scroll, 0)).block(block), area);
}

fn shortcuts(picker: &Picker, task: Option<&Task>, width: u16) -> String {
    match picker.overlay {
        Some(Overlay::Palette(_)) => return "↑/↓ Select · Enter Run · Esc Close".into(),
        Some(Overlay::Settings(_)) => {
            return "↑/↓ Select · ←/→ Change · Esc Back · q Quit".into();
        }
        Some(Overlay::Support(_)) => {
            return "↑/↓ Link · Enter Open · PgUp/PgDn Text · Esc Back · q Quit".into();
        }
        Some(Overlay::Submission(ref dialog)) => return dialog.hints(picker.has_prefill()).into(),
        None => {}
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

    let context = actions::context(picker, task);
    let primary = if task.is_some() {
        KeyCode::Char('x')
    } else {
        KeyCode::Char('R')
    };
    let primary = action_hint(&context, primary, width);
    if picker.console.is_some() && width < 60 {
        return format!(
            "↑/↓ PgUp/PgDn · Home End/f\nEsc Back · ? Help · q Quit\n{}",
            primary.unwrap_or(""),
        );
    }
    let mut labels = vec!["↑/↓ Scroll", "Esc Back", "? Help", ": Actions"];
    labels.extend(primary);
    if picker.console.is_some() {
        labels.push("End/f Follow");
    } else {
        labels.extend(action_hint(&context, KeyCode::Char('c'), width));
        if width >= 100 {
            labels.extend(action_hint(&context, KeyCode::Char('S'), width));
        }
    }
    labels.join(" · ")
}

fn action_hint(context: &[actions::Action], key: KeyCode, width: u16) -> Option<&'static str> {
    let action = context
        .iter()
        .find(|action| action.key == key && action.unavailable.is_none())?;
    let (wide, narrow) = action.footer?;
    Some(if width >= 80 { wide } else { narrow })
}

fn shell_hints(picker: &Picker, task: Option<&Task>, width: u16) -> String {
    let context = actions::context(picker, task);
    let cancel = action_hint(&context, KeyCode::Char('x'), width);
    let mut labels = Vec::new();
    if picker.is_dashboard() {
        if let Some((key, label)) = actions::dashboard_primary(picker, task) {
            let key = actions::key_name(key);
            let short = label.split_whitespace().next().unwrap_or(&label);
            labels.push(if width < 30 && (key == "Enter" || key == "x") {
                key
            } else if key == "Enter" && width < 52 {
                "Enter Details".into()
            } else if width < 42 {
                format!("{key} {short}")
            } else {
                format!("{key} {label}")
            });
        }
        labels.extend(["? Help".into(), ": Actions".into()]);
        if picker.selected().is_some() {
            labels.push("Arrows Day".into());
            if width >= 76 {
                labels.extend(["Enter Details".into(), "Tab Puzzles".into()]);
            }
        }
        if width >= 96 {
            labels.push("q Quit".into());
        }
    } else {
        if width >= 42 {
            let key = if picker.panel == Panel::Parts {
                KeyCode::Enter
            } else {
                KeyCode::Char('r')
            };
            let primary = cancel
                .or_else(|| action_hint(&context, key, width))
                .or_else(|| {
                    action_hint(&context, KeyCode::Char('u'), width)
                        .filter(|_| picker.data.is_none())
                });
            let secondary = action_hint(&context, KeyCode::Char('t'), width)
                .or_else(|| action_hint(&context, KeyCode::Char('F'), width));
            labels.extend(
                primary
                    .or_else(|| {
                        (width >= 56 && picker.panel == Panel::Days && picker.selected().is_some())
                            .then_some("Enter Details")
                    })
                    .map(str::to_owned),
            );
            labels.extend(secondary.map(str::to_owned));
        }
        labels.extend(["? Help".into(), ": Actions".into()]);
        if width >= 56 {
            labels.push(
                if picker.panel == Panel::Parts {
                    "Esc Back"
                } else {
                    "Arrows Browse"
                }
                .into(),
            );
            labels.push("Tab Dashboard".into());
        }
        labels.push("q Quit".into());
    }
    labels.join(" · ")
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
        None if picker.demo => "Synthetic demo · offline",
        None => "Project puzzle picker",
    }
}

fn draw_workspace(frame: &mut Frame<'_>, picker: &mut Picker, task: Option<&Task>, mut area: Rect) {
    let wide = area.width >= SPLIT_WIDTH;
    if area.width >= 36 {
        area = area.inner(Margin::new(if wide { 2 } else { 1 }, 0));
    }
    if wide {
        take_top(&mut area, 1);
        let [rail, body] = Layout::horizontal([Constraint::Length(20), Constraint::Fill(1)])
            .spacing(3)
            .areas(area);
        draw_days(frame, picker, rail);
        draw_parts(frame, picker, task, body);
    } else {
        // The season heading yields to the watch banner on tiny terminals.
        let rows = if area.height >= 7 + u16::from(picker.watch.is_some()) {
            2
        } else {
            1
        };
        draw_day_strip(frame, picker, take_top(&mut area, rows));
        if area.height >= 14 {
            take_top(&mut area, 1);
        }
        draw_parts(frame, picker, task, area);
    }
}

fn season_heading(picker: &Picker) -> Line<'static> {
    let theme = picker.theme;
    let tone = if picker.panel == Panel::Days {
        theme.accent
    } else {
        theme.muted.bold()
    };
    Line::styled(format!("SEASON / {}", picker.year), tone)
}

/// Borderless day rail of the wide workspace.
fn draw_days(frame: &mut Frame<'_>, picker: &mut Picker, mut area: Rect) {
    let theme = picker.theme;
    let count = picker.days.len();
    let step = if area.height >= 27 && count <= 12 {
        2
    } else {
        1
    };
    frame.render_widget(season_heading(picker), take_top(&mut area, 1));
    take_top(&mut area, 1);
    let capacity = usize::from(area.height / step);
    let selected = picker.day.selected();
    let offset = picker
        .day
        .offset()
        .min(selected.unwrap_or_default())
        .max((selected.unwrap_or_default() + 1).saturating_sub(capacity))
        .min(count.saturating_sub(capacity));
    *picker.day.offset_mut() = offset;
    let snapshot = calendar::snapshot(picker, picker.year);
    for (index, day) in picker.days.iter().enumerate().skip(offset).take(capacity) {
        let is_selected = selected == Some(index);
        // A ready solver is the normal case and stays blank.
        let (solver, tone) = match (day.availability, day.registration) {
            (DayAvailability::Locked, _) => ("locked", theme.surfaces.dim),
            (_, SolverRegistration::Registered) => ("", theme.muted),
            (_, SolverRegistration::Unregistered) => ("no solver", theme.muted),
            (_, SolverRegistration::Unknown) => ("unknown", theme.muted),
        };
        let row = take_top(&mut area, step);
        let prefix = if is_selected {
            theme.icons.highlight
        } else {
            "  "
        };
        let mut spans = vec![
            Span::styled(
                format!("{prefix}{:02}  ", day.day),
                if is_selected {
                    theme.accent
                } else {
                    theme.text()
                },
            ),
            Span::styled(format!("{solver:<10}"), tone),
        ];
        spans.extend(calendar::star_markers(day.day, snapshot, theme));
        let line = Line::from(spans);
        let line = if is_selected {
            frame.buffer_mut().set_style(row, theme.selection);
            table_selected(theme, line)
        } else {
            line
        };
        frame.render_widget(
            line,
            Rect {
                y: row.y + (row.height.saturating_sub(1)) / 2,
                height: row.height.min(1),
                ..row
            },
        );
        picker.mouse.region(row, Hit::Day(index));
    }
}

/// Horizontal day navigator of the narrow workspace, centred on the selection.
fn draw_day_strip(frame: &mut Frame<'_>, picker: &Picker, mut area: Rect) {
    const CELL: u16 = 7;
    let theme = picker.theme;
    if area.height > 1 {
        let mut heading = season_heading(picker);
        let keys = Line::styled(theme.chrome("↑/↓ Day · ←/→ Year").into_owned(), theme.muted);
        if picker.panel == Panel::Days && heading.width() + keys.width() < usize::from(area.width) {
            append_right(&mut heading, keys, usize::from(area.width));
        }
        frame.render_widget(heading, take_top(&mut area, 1));
    }
    let row = take_top(&mut area, 1);
    let count = picker.days.len();
    let visible = usize::from((row.width + 1) / (CELL + 1)).max(1);
    let selected = picker.day.selected().unwrap_or_default();
    let first = selected
        .saturating_sub(visible / 2)
        .min(count.saturating_sub(visible));
    let snapshot = calendar::snapshot(picker, picker.year);
    let mut x = row.x;
    for (index, day) in picker.days.iter().enumerate().skip(first).take(visible) {
        let is_selected = index == selected;
        let prefix = if is_selected {
            theme.icons.highlight
        } else {
            "  "
        };
        let mut spans = vec![Span::raw(format!("{prefix}{:02} ", day.day))];
        if day.availability == DayAvailability::Locked {
            spans.push(Span::styled(
                format!("{} ", theme.icons.locked),
                theme.surfaces.dim,
            ));
        } else {
            spans.extend(calendar::star_markers(day.day, snapshot, theme));
        }
        let cell = Rect::new(x, row.y, CELL, row.height).intersection(row);
        let line = Line::from(spans);
        let line = if is_selected {
            table_selected(theme, line)
        } else {
            line
        };
        frame.render_widget(line, cell);
        picker.mouse.region(cell, Hit::Day(index));
        x = x.saturating_add(CELL + 1);
    }
}

/// `Day NN · ● Input cached · Solver ready`, dropping the tail that does not fit.
fn draw_title(frame: &mut Frame<'_>, picker: &Picker, puzzle: Puzzle, area: Rect) {
    let theme = picker.theme;
    let width = usize::from(area.width);
    let sep = theme.icons.separator;
    let day = picker.selected();
    let (solver, solver_tone) = match day.map(|day| (day.availability, day.registration)) {
        Some((DayAvailability::Locked, _)) => ("Locked", theme.warning),
        Some((_, SolverRegistration::Registered)) => ("Solver ready", theme.muted),
        Some((_, SolverRegistration::Unregistered)) => ("No solver", theme.warning),
        _ => ("Solver unknown", theme.muted),
    };
    let (glyph, cache, tone) = match calendar::input_cache(picker, puzzle) {
        Some(true) => (theme.icons.busy, "Input cached", theme.success),
        Some(false) => (theme.icons.available, "Input not cached", theme.muted),
        None => (theme.icons.unknown, "Input unknown", theme.muted),
    };
    let mut line = Line::styled(format!("Day {:02}", puzzle.1), theme.text().bold());
    for (text, tone) in [
        (format!("{glyph} {cache}"), tone),
        (solver.to_owned(), solver_tone),
    ] {
        let part = Line::from(vec![
            Span::styled(sep, theme.muted),
            Span::styled(text, tone),
        ]);
        if line.width() + part.width() <= width {
            line.spans.extend(part.spans);
        }
    }
    if picker.watch.is_some() {
        let chip = Line::styled(
            format!(" {} WATCH ON ", theme.icons.watch),
            theme.surfaces.success_fill.bold(),
        );
        if line.width() + chip.width() < width {
            append_right(&mut line, chip, width);
        }
    }
    frame.render_widget(line, area);
}

fn draw_parts(frame: &mut Frame<'_>, picker: &Picker, task: Option<&Task>, mut area: Rect) {
    let theme = picker.theme;
    let Some(puzzle) = picker.puzzle() else {
        return;
    };
    draw_title(frame, picker, puzzle, take_top(&mut area, 1));
    let roomy = area.height >= 16;
    if roomy {
        take_top(&mut area, 1);
    }
    if picker
        .selected()
        .is_some_and(|day| day.availability == DayAvailability::Locked)
    {
        frame.render_widget(
            Line::styled("Puzzle has not unlocked", theme.warning),
            take_top(&mut area, 1),
        );
    }
    let watch = picker.watch.as_ref();
    let gap = u16::from(roomy);
    let mut pills = action_rows(picker, task, area.width);
    if area.height < 12 {
        // Tiny terminals keep the answer; the palette still lists every action.
        pills.truncate(1);
    }
    let pill_rows = u16::try_from(pills.len()).unwrap_or(1);
    let watch_rows = match watch {
        Some(_) if area.height >= 20 => 3,
        Some(_) => 1,
        None => 0,
    };
    let attempt_rows = result::attempt_rows(picker, task, puzzle, area.width);
    let reserve = pill_rows
        + gap
        + watch_rows
        + if attempt_rows > 0 {
            attempt_rows + gap
        } else {
            0
        };
    // The answer wins when space runs out: cards keep at least their minimum.
    let card_area = Rect {
        height: area
            .height
            .saturating_sub(reserve)
            .max(area.height.min(cards::MIN_CARD_HEIGHT)),
        ..area
    };
    let used = cards::draw(frame, picker, task, puzzle, card_area);
    take_top(&mut area, used);
    if attempt_rows > 0 {
        take_top(&mut area, gap);
        let room = Rect {
            height: area.height.saturating_sub(pill_rows + watch_rows + gap),
            ..area
        };
        let used = result::draw_attempt(frame, picker, task, puzzle, room);
        take_top(&mut area, used);
    }
    take_top(&mut area, gap);
    for row in pills {
        let row_area = take_top(&mut area, 1);
        frame.render_widget(picker.mouse.chips(row_area, row), row_area);
    }
    if let Some(watch) = watch {
        if area.height > watch_rows {
            take_top(&mut area, 1);
        }
        draw_watch_banner(frame, theme, watch, task, take_top(&mut area, watch_rows));
    }
}

fn draw_watch_banner(
    frame: &mut Frame<'_>,
    theme: Theme,
    watch: &super::watch::Watch,
    task: Option<&Task>,
    banner: Rect,
) {
    let status = watch.status(task);
    let marker_width = Span::raw(theme.icons.watch).width() + 1;
    let desired_padding = if banner.width >= 60 { 3 } else { 1 };
    let padding = desired_padding.min(
        banner
            .width
            .saturating_sub(u16::try_from(status.len() + marker_width).unwrap_or(u16::MAX))
            / 2,
    );
    let row = Rect::new(
        banner.x + padding,
        banner.y + banner.height / 2,
        banner.width.saturating_sub(2 * padding),
        u16::from(!banner.is_empty()),
    );
    // Tone follows the last watched outcome so a failing watch never looks healthy.
    let (fill, tone) = match watch.last {
        Some("Run failed" | "Tests failed") => (theme.surfaces.error_fill, theme.error),
        Some("Cancelled") => (theme.surfaces.warning_fill, theme.warning),
        _ => (theme.surfaces.success_fill, theme.success),
    };
    frame.buffer_mut().set_style(banner, fill);
    let width = usize::from(row.width);
    let marker = if status.len() + marker_width <= width {
        format!("{} ", theme.icons.watch)
    } else {
        String::new()
    };
    let prefix = if status.len() + marker_width + "Pinned / ".len() <= width {
        "Pinned / "
    } else {
        ""
    };
    let mut text = Line::styled(format!("{marker}{prefix}{status}"), tone.bold());
    if let Some(outcome) = watch.last {
        let tail = Line::styled(format!("Last: {outcome}"), tone);
        if text.width() + tail.width() + 2 < usize::from(row.width) {
            append_right(&mut text, tail, usize::from(row.width));
        }
    }
    frame.render_widget(text, row);
}

/// The action pills, wrapped so none is dropped.
fn action_rows(
    picker: &Picker,
    task: Option<&Task>,
    width: u16,
) -> Vec<Vec<(Span<'static>, Option<Hit>)>> {
    let theme = picker.theme;
    let context = actions::context(picker, task);
    let globals = actions::global(picker, task);
    let enabled = |code| {
        context
            .iter()
            .chain(&globals)
            .any(|action| action.key == code && action.unavailable.is_none())
    };
    let run = if picker.panel == Panel::Days && width >= 62 {
        "Run both"
    } else {
        "Run"
    };
    let watch = if picker.watch.is_some() {
        "Stop watch"
    } else {
        "Watch"
    };
    let submit = enabled(KeyCode::Char('S')).then_some(('S', "Submit"));
    let mut rows = vec![Vec::new()];
    let mut used = 0;
    for (key, label) in [
        ('r', run),
        ('t', "Tests"),
        ('W', watch),
        ('b', "Bench"),
        ('o', "Puzzle"),
    ]
    .into_iter()
    .chain(submit)
    {
        let code = KeyCode::Char(key);
        let enabled = enabled(code);
        let mut chip = action_chip(theme, &key.to_string(), label, key == 'r' && enabled);
        if !enabled {
            chip.style = chip.style.patch(theme.surfaces.dim);
        }
        if used > 0 && used + 1 + chip.width() > usize::from(width) {
            rows.push(Vec::new());
            used = 0;
        }
        used += usize::from(used > 0) + chip.width();
        if let Some(row) = rows.last_mut() {
            row.push((chip, enabled.then_some(Hit::Key(code))));
        }
    }
    rows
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
