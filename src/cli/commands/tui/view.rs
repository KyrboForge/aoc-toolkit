use crossterm::event::KeyCode;
use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style, Stylize},
    text::Line,
    widgets::{Block, BorderType, List, Paragraph, Wrap},
};

use crate::application::{
    progress::{DayAvailability, SolverRegistration, VerifiedStar},
    run::{DayFailure, PartStatus, RunExecution},
};

use super::{
    dashboard,
    picker::{Panel, Picker, Puzzle},
    result,
    work::{Account, Task},
};

const SPLIT_WIDTH: u16 = 80;
const SELECTED: Style = Style::new().add_modifier(Modifier::REVERSED);

pub(super) fn draw(frame: &mut Frame<'_>, picker: &mut Picker, task: Option<&Task>) {
    let area = frame.area();
    if area.width < 28 || area.height < 10 {
        frame.render_widget(wrapped("Resize terminal · q Quit"), area);
        return;
    }

    let keys = shortcut_lines(&shortcuts(picker, task), area.width);
    let footer_height = u16::try_from(keys.len())
        .unwrap_or(u16::MAX)
        .min(4)
        .min(area.height - 7);
    let [header, body, notice, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(3),
        Constraint::Length(2),
        Constraint::Length(footer_height),
    ])
    .areas(area);

    frame.render_widget(
        Paragraph::new(vec![
            Line::from(vec![
                "Advent of Code".bold(),
                if picker.demo { "  /  Demo" } else { "" }.into(),
            ]),
            Line::from(account_label(picker)),
        ]),
        header,
    );

    if picker.show_help {
        let help = if picker.demo {
            "←/→  Change year\n↑/↓  Select day or part\nEnter  Open details\nEsc  Back\nq / Ctrl+C  Quit"
        } else {
            concat!(
                "←/→  Change year    ↑/↓  Select day or part\n",
                "Enter  Details / run selected part\n",
                "r  Run both parts on the day list, or the selected part in details\n",
                "t  Test selected day / part    T  Last test result\n",
                "n  Create solver    o  Open puzzle\n",
                "f  Fetch input    F  Force refresh input\n",
                "Tab  Dashboard / puzzles    t  Latest puzzle (dashboard)\n",
                "R  Rerun last selection    d  Result or diagnostics\n",
                "c  Copy answer    1 / 2  Copy a specific part\n",
                "u  Reload project    s  Sync verified stars\n",
                "x  Cancel runner    Esc  Back    q / Ctrl+C  Quit"
            )
        };
        frame.render_widget(wrapped(help).block(panel(" Keyboard shortcuts ")), body);
    } else if let Some(result_view) = picker.result_view {
        result::draw(frame, picker, result_view, body);
    } else if picker.confirm_create {
        if let Some((year, day)) = picker.puzzle() {
            frame.render_widget(
                wrapped(format!("Create solver for {year} / Day {day:02}?\nThe scaffold creates starter files for you to edit."))
                    .block(panel(" New solver ")),
                body,
            );
        }
    } else if picker.is_dashboard() {
        dashboard::draw(frame, picker, body, task.is_some());
    } else if picker.days.is_empty() {
        let text = if task.is_some() {
            "Reading the configured runner’s registry. The first build can take a moment."
        } else {
            "The project registry is unavailable. Press u to try again."
        };
        frame.render_widget(wrapped(text).block(panel(" Project ")), body);
    } else if area.width >= SPLIT_WIDTH {
        let [days, parts] =
            Layout::horizontal([Constraint::Length(29), Constraint::Min(0)]).areas(body);
        draw_days(frame, picker, days);
        draw_parts(frame, picker, parts);
    } else {
        match picker.panel {
            Panel::Days => draw_days(frame, picker, body),
            Panel::Parts => draw_parts(frame, picker, body),
        }
    }

    let status = task.map_or(picker.notice.as_str(), |task| {
        if task.is_cancelled() {
            "Cancelling…"
        } else {
            task.request.label()
        }
    });
    frame.render_widget(wrapped(status), notice);
    frame.render_widget(Paragraph::new(keys), footer);
}

fn shortcuts(picker: &Picker, task: Option<&Task>) -> String {
    if picker.show_help {
        return "? / Esc Close help  ·  q Quit".into();
    }
    if picker.confirm_create {
        return "y Create  ·  Esc Back".into();
    }

    let navigation = if picker.result_view.is_some() {
        "↑/↓ Scroll  ·  Esc Back"
    } else if picker.is_dashboard() {
        if !picker.demo && picker.latest_current_puzzle().is_some() {
            "Enter Browse  ·  t Latest"
        } else {
            "Enter Browse"
        }
    } else {
        match picker.panel {
            Panel::Days if picker.days.is_empty() => "Tab Dashboard",
            Panel::Days => "←/→ Year  ·  ↑/↓ Day  ·  Enter Details  ·  Tab Dashboard",
            Panel::Parts => "↑/↓ Part  ·  Esc Back  ·  Tab Dashboard",
        }
    };

    // Keep global controls visible even when the remaining shortcuts overflow.
    let mut actions = vec!["? Help", "q Quit"];
    if let Some(task) = task {
        if task.request.can_cancel() && !task.is_cancelled() {
            actions.push("x Cancel");
        }
    } else if !picker.demo && picker.result_view.is_none() && !picker.is_dashboard() {
        if picker.runnable() {
            actions.push("t Test");
            if picker.puzzle().is_some_and(|puzzle| {
                picker
                    .tests
                    .contains_key(&(puzzle, picker.selected_test_part()))
            }) {
                actions.push("T Test result");
            }
            actions.push(if picker.panel == Panel::Days {
                "r Run both"
            } else {
                "Enter Run part"
            });
        }
        if picker.creatable() {
            actions.push("n New");
        }
        if picker.openable() {
            actions.extend(["f Fetch", "F Refresh input", "o Puzzle"]);
        }
        actions.push("u Reload");
        if picker.data.is_some() {
            actions.push("s Sync stars");
        }
    }
    if task.is_none() && picker.result_view.is_none() && picker.is_dashboard() && !picker.demo {
        actions.push("u Reload");
        if picker.data.is_some() {
            actions.push("s Sync stars");
        }
    }
    if task.is_none()
        && (picker.last_run.is_some()
            || matches!(
                picker.result_view,
                Some(super::picker::ResultView::Test(..))
            ))
    {
        actions.push("R Rerun");
    }
    if task.is_none()
        && let Some((part, _)) = picker.copy_target(KeyCode::Char('c'))
    {
        actions.push(if part == 1 {
            "c Copy part 1"
        } else {
            "c Copy part 2"
        });
        if picker.copy_target(KeyCode::Char('1')).is_some()
            && picker.copy_target(KeyCode::Char('2')).is_some()
        {
            actions.push("1/2 Copy part");
        }
    }
    let result_puzzle = if picker.is_dashboard() {
        picker.last_run.map(|(puzzle, _)| puzzle)
    } else {
        picker.puzzle()
    };
    if picker.result_view.is_none()
        && (result_puzzle.is_some_and(|puzzle| picker.recent.contains_key(&puzzle))
            || picker.registry_diagnostics.is_some())
    {
        actions.push("d Result");
    }
    actions.extend(navigation.split("  ·  "));
    actions.join("  ·  ")
}

fn shortcut_lines(keys: &str, width: u16) -> Vec<Line<'static>> {
    let separator = "  ·  ";
    let mut lines = Vec::new();
    let mut current = String::new();
    for label in keys.split(separator) {
        let required = current.chars().count() + separator.chars().count() + label.chars().count();
        if !current.is_empty() && required > usize::from(width) {
            lines.push(Line::from(std::mem::take(&mut current)));
        }
        if !current.is_empty() {
            current.push_str(separator);
        }
        current.push_str(label);
    }
    if !current.is_empty() {
        lines.push(Line::from(current));
    }
    lines
}

fn account_label(picker: &Picker) -> &'static str {
    match picker.account() {
        Some(Account::Missing) => "Session missing · aoc auth login",
        Some(Account::Unverified) => "Session configured · not verified locally",
        Some(Account::Known { .. }) => "Session recognized from local cache",
        Some(Account::Unavailable) => "Session status unavailable · aoc auth status",
        None if picker.demo => "Puzzle picker · sample data",
        None => "Project puzzle picker",
    }
}

fn draw_days(frame: &mut Frame<'_>, picker: &mut Picker, area: Rect) {
    let list = List::new(picker.days.iter().map(|day| {
        let status = match (day.availability, day.registration) {
            (DayAvailability::Locked, _) => "Locked",
            (_, SolverRegistration::Registered) => "Registered",
            _ => "No solver",
        };
        format!("Day {:02}   {status}", day.day)
    }))
    .block(panel(format!(" {} · Days ", picker.year)))
    .highlight_symbol(if picker.panel == Panel::Days {
        "› "
    } else {
        "  "
    })
    .highlight_style(if picker.panel == Panel::Days {
        SELECTED
    } else {
        Style::new().bold()
    });
    frame.render_stateful_widget(list, area, &mut picker.day);
}

fn draw_parts(frame: &mut Frame<'_>, picker: &mut Picker, area: Rect) {
    let Some(day) = picker.selected().copied() else {
        return;
    };
    let puzzle = (picker.year, day.day);
    let recent_run = picker.recent.get(&puzzle);
    let lines = [
        part_line(picker, puzzle, 1, day.part_one, recent_run),
        part_line(picker, puzzle, 2, day.part_two, recent_run),
    ];
    let block = panel(format!(" Day {:02} · Parts ", day.day));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [parts, details] =
        Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inner);
    let list = List::new(lines)
        .highlight_symbol("› ")
        .highlight_style(SELECTED);
    if picker.panel == Panel::Parts {
        frame.render_stateful_widget(list, parts, &mut picker.part);
    } else {
        frame.render_widget(list, parts);
    }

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
    frame.render_widget(
        Paragraph::new(vec![Line::from(cache), Line::from(detail)]).wrap(Wrap { trim: true }),
        details,
    );
}

fn part_line(
    picker: &Picker,
    (year, day): Puzzle,
    part: u8,
    local: Option<PartStatus>,
    last: Option<&RunExecution>,
) -> String {
    let timing = last
        .and_then(|run| run.execution_report.as_ref()?.days.first())
        .and_then(|report| report.parts.iter().find(|result| result.part == part))
        .and_then(|result| result.duration.as_ref())
        .map(|elapsed| Duration::new(elapsed.seconds, elapsed.nanoseconds));
    let local = match local {
        Some(PartStatus::Succeeded) => "Passed",
        Some(PartStatus::Panicked) => "Panicked",
        None => "Not run",
    };
    let star = match picker.account() {
        Some(Account::Known { stars, .. }) => stars.get(&year).map(|s| s.star(day, part)),
        _ => None,
    };
    let star = match star {
        Some(VerifiedStar::Earned) => " · Star earned",
        Some(VerifiedStar::Missing) => " · No star",
        _ => "",
    };
    timing.map_or_else(
        || format!("Part {part}   {local}{star}"),
        |time| format!("Part {part}   {local}  {time:.2?}{star}"),
    )
}

fn run_detail(run: &RunExecution) -> &'static str {
    let day = run
        .progress_report
        .as_ref()
        .and_then(|report| report.days.first());
    match day.and_then(|day| day.day_error) {
        Some(DayFailure::Input) => "Runner could not read prepared input",
        Some(DayFailure::Panic) => "Solver panicked outside a part",
        None if day.is_none() && !run.status.success() => {
            "Runner failed before reporting results. Press d for diagnostics."
        }
        None if run.execution_report.is_none() => "No timing report from this runner",
        None => "",
    }
}

pub(super) fn panel<'a>(title: impl Into<Line<'a>>) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .title(title)
}

fn wrapped<'a>(text: impl Into<ratatui::text::Text<'a>>) -> Paragraph<'a> {
    Paragraph::new(text).wrap(Wrap { trim: true })
}
