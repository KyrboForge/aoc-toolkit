use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Margin, Rect},
    text::{Line, Span},
};

use crate::application::progress::{
    DayAvailability, ProgressDay, SolverRegistration, StarSnapshot, VerifiedStar,
};
use crate::application::run::PartStatus;

use super::{
    actions, calendar,
    components::{action_chip, outcome_badge, take_top, warning_panel},
    mouse::Hit,
    picker::Picker,
    work::{Account, Operation, Task},
};

struct Metrics {
    stars: usize,
    unknown_stars: usize,
    unfinished: usize,
    unregistered: usize,
    days: usize,
}

impl Metrics {
    fn new(days: &[ProgressDay], snapshot: Option<&StarSnapshot>) -> Self {
        let mut metrics = Self {
            stars: 0,
            unknown_stars: 0,
            unfinished: 0,
            unregistered: 0,
            days: days.len(),
        };
        for day in days {
            let stars = [1, 2].map(|part| calendar::verified(snapshot, day.day, part));
            metrics.stars += stars
                .iter()
                .filter(|&&star| star == VerifiedStar::Earned)
                .count();
            metrics.unknown_stars += stars
                .iter()
                .filter(|&&star| star == VerifiedStar::Unknown)
                .count();
            if day.availability == DayAvailability::Unlocked {
                if day.registration == SolverRegistration::Registered {
                    let done = |local, star| {
                        local == Some(PartStatus::Succeeded) || star == VerifiedStar::Earned
                    };
                    metrics.unfinished += usize::from(
                        !(done(day.part_one, stars[0]) && done(day.part_two, stars[1])),
                    );
                } else {
                    metrics.unregistered += 1;
                }
            }
        }
        metrics
    }

    /// Never claims more than the snapshot proves.
    fn star_summary(&self) -> String {
        let total = 2 * self.days;
        match self.unknown_stars {
            0 => format!("{}/{total} stars verified", self.stars),
            unknown if unknown == total => "Stars unknown".into(),
            _ => format!("At least {}/{total} stars verified", self.stars),
        }
    }
}

pub(super) fn draw(frame: &mut Frame<'_>, picker: &Picker, mut area: Rect, task: Option<&Task>) {
    let theme = picker.theme;
    if area.width >= 36 {
        area = area.inner(Margin::new(if area.width >= 80 { 2 } else { 1 }, 0));
    }
    if picker.days.is_empty() {
        let notice = if task.is_some() {
            "Reading configured runner registry"
        } else {
            "Project registry unavailable. Press u to try again."
        };
        frame.render_widget(warning_panel(theme, notice), area);
        return;
    }
    let snapshot = calendar::snapshot(picker, picker.year);
    let metrics = Metrics::new(&picker.days, snapshot);
    let wide = area.width >= 72;
    let gap = u16::from(area.width >= 88 && area.height >= 25);
    take_top(&mut area, gap);
    let selected_height = if area.height >= 10 { 2 } else { 1 };
    draw_selected(frame, picker, take_top(&mut area, selected_height), task);
    take_top(&mut area, gap);
    draw_summary(frame, picker, &metrics, take_top(&mut area, 2));
    area = draw_warnings(frame, picker, snapshot, area);
    take_top(&mut area, gap);

    let has_activity = picker.watch.is_some()
        || picker.last_target.is_some()
        || picker
            .history
            .iter()
            .any(|(target, _)| target.puzzle.0 == picker.year);
    if wide && has_activity {
        let calendar_width = (area.width.saturating_mul(3) / 5).min(104);
        let [season, activity] =
            Layout::horizontal([Constraint::Length(calendar_width), Constraint::Fill(1)])
                .spacing(2)
                .areas(area);
        draw_calendar(frame, picker, season, true);
        draw_activity(frame, picker, activity, task, true);
    } else if wide {
        area.width = area.width.min(104);
        let used = draw_calendar(frame, picker, area, true);
        take_top(&mut area, used + 1);
        draw_support(frame, picker, take_top(&mut area, 1));
    } else {
        let recent = recent_lines(picker);
        let activity_height = if has_activity {
            u16::from(picker.watch.is_some()) + if recent.len() > 1 { 2 } else { 1 }
        } else {
            0
        };
        let activity_height = activity_height.min(area.height.saturating_sub(1));
        let hint_rows = if area.height >= 8 { 2 } else { 0 };
        let calendar_room = area.height.saturating_sub(activity_height);
        let ideal = calendar::height(area.width, picker.days.len(), 2) + hint_rows;
        draw_calendar(
            frame,
            picker,
            take_top(&mut area, ideal.min(calendar_room)),
            false,
        );
        draw_activity(frame, picker, area, task, false);
    }
}

fn draw_selected(frame: &mut Frame<'_>, picker: &Picker, mut area: Rect, task: Option<&Task>) {
    let Some(day) = picker.selected() else {
        return;
    };
    let theme = picker.theme;
    let row = take_top(&mut area, 1);
    let title = if area.width < 72 {
        format!("{}{}Day {:02}", picker.year, theme.icons.separator, day.day)
    } else {
        format!("Day {:02}", day.day)
    };
    let action = actions::dashboard_primary(picker, task);
    let mut line = Line::styled(&title, theme.accent.bold());
    if let Some((key, label)) = action {
        let x = row.x + u16::try_from(line.width()).unwrap_or_default() + 2;
        let chips = Rect::new(x, row.y, row.right().saturating_sub(x), row.height);
        let key_name = actions::key_name(key);
        let short = label.split_whitespace().next().unwrap_or(&label);
        let chip = action_chip(
            theme,
            &key_name,
            if area.width < 36 { short } else { &label },
            true,
        );
        line.spans.push(Span::raw("  "));
        line.spans.extend(
            picker
                .mouse
                .chips(chips, [(chip, Some(Hit::Key(key)))])
                .spans,
        );
    }
    frame.render_widget(line, row);

    let state = match (day.availability, day.registration) {
        (DayAvailability::Locked, _) => "Locked",
        (_, SolverRegistration::Registered) => "Solver registered",
        (_, SolverRegistration::Unregistered) => "No solver yet",
        (_, SolverRegistration::Unknown) => "Solver status unknown",
    };
    let cache = match calendar::input_cache(picker, (picker.year, day.day)) {
        Some(true) => "Input cached",
        Some(false) => "Input not cached",
        None => "Input cache unknown",
    };
    let separator = theme.icons.separator;
    let detail = if day.availability == DayAvailability::Locked {
        state.to_owned()
    } else {
        format!("{state}{separator}{cache}")
    };
    frame.render_widget(Line::styled(detail, theme.muted), take_top(&mut area, 1));
}

fn draw_summary(frame: &mut Frame<'_>, picker: &Picker, metrics: &Metrics, mut area: Rect) {
    let theme = picker.theme;
    let sep = theme.icons.separator;
    let mut stars = Line::styled(
        format!("{} {}", theme.icons.earned, metrics.star_summary()),
        theme.star.bold(),
    );
    if metrics.unknown_stars > 0 && !picker.demo {
        for hint in ["s Sync verified stars", "s Sync"] {
            let hint = Span::styled(format!("{sep}{hint}"), theme.muted);
            if stars.width() + hint.width() <= usize::from(area.width) {
                stars.spans.push(hint);
                break;
            }
        }
    }
    frame.render_widget(stars, take_top(&mut area, 1));
    let counts = format!(
        "{} unfinished{sep}{} unregistered",
        metrics.unfinished, metrics.unregistered
    );
    frame.render_widget(Line::styled(counts, theme.muted), take_top(&mut area, 1));
}

/// Draws the month and returns the rows it used.
fn draw_calendar(frame: &mut Frame<'_>, picker: &Picker, mut area: Rect, wide: bool) -> u16 {
    if area.is_empty() {
        return 0;
    }
    let top = area.y;
    let theme = picker.theme;
    let count = picker.days.len();
    let headed = wide && area.height >= 7;
    // Leave room for the heading and legend before choosing a tile size.
    let reserved = if headed {
        2
    } else {
        u16::from(area.height >= 6)
    };
    let room = area.height.saturating_sub(reserved);
    let tile_height = if wide && calendar::height(area.width, count, 3) <= room {
        3
    } else if calendar::height(area.width, count, 2) <= room {
        2
    } else {
        1
    };
    let tile_rows = calendar::height(area.width, count, tile_height).min(room);
    if headed {
        frame.render_widget(
            Line::styled(format!("DECEMBER {}", picker.year), theme.muted.bold()),
            take_top(&mut area, 1),
        );
    }
    calendar::draw(frame, picker, take_top(&mut area, tile_rows), tile_height);
    if area.height > 0 && area.width >= 36 {
        frame.render_widget(calendar::legend(theme, area.width), take_top(&mut area, 1));
    }
    area.y - top
}

fn draw_support(frame: &mut Frame<'_>, picker: &Picker, row: Rect) {
    let chip = action_chip(picker.theme, "a", "Support AoC", false);
    frame.render_widget(
        picker
            .mouse
            .chips(row, [(chip, Some(Hit::Key(KeyCode::Char('a'))))]),
        row,
    );
}

fn draw_activity(
    frame: &mut Frame<'_>,
    picker: &Picker,
    mut area: Rect,
    task: Option<&Task>,
    wide: bool,
) {
    let theme = picker.theme;
    if let Some(watch) = &picker.watch {
        frame.render_widget(
            Line::styled(watch.marked_status(theme, task), theme.success.bold()),
            take_top(&mut area, 1),
        );
    }
    let mut recent = recent_lines(picker);
    let mut history = picker
        .history
        .iter()
        .filter(|(target, _)| target.puzzle.0 == picker.year);
    let listed = history.next();
    if wide && area.height >= 5 && (listed.is_some() || !recent.is_empty()) {
        frame.render_widget(
            Line::styled("Recent executions", theme.text().bold()),
            take_top(&mut area, 1),
        );
    }
    if recent.len() > 1
        && area.width >= 36
        && let Some((target, outcome)) = picker
            .last_target
            .and_then(|last| picker.history.iter().find(|(target, _)| *target == last))
    {
        recent[0] = Line::from(vec![
            Span::styled(
                format!(
                    "{}{}",
                    activity_target(*target, picker.year),
                    theme.icons.separator
                ),
                theme.muted,
            ),
            outcome_badge(theme, *outcome),
        ]);
    }

    if recent.len() > 1 {
        for line in recent {
            frame.render_widget(line, take_top(&mut area, 1));
        }
    } else if let Some(first) = listed {
        for (target, outcome) in
            std::iter::once(first)
                .chain(history)
                .take(if wide { 3 } else { 1 })
        {
            frame.render_widget(
                Line::from(vec![
                    Span::styled(
                        format!(
                            "{}{}",
                            activity_target(*target, picker.year),
                            theme.icons.separator
                        ),
                        theme.muted,
                    ),
                    outcome_badge(theme, *outcome),
                ]),
                take_top(&mut area, 1),
            );
        }
    } else if let Some(line) = recent.pop() {
        frame.render_widget(line, take_top(&mut area, 1));
    }
    if wide && area.height > 0 {
        if area.height > 1 {
            take_top(&mut area, 1);
        }
        draw_support(frame, picker, take_top(&mut area, 1));
    }
}

fn activity_target(target: super::work::Target, selected_year: usize) -> String {
    let (year, day) = target.puzzle;
    let part = target
        .part
        .map_or_else(|| "P1+2".into(), |part| format!("P{part}"));
    if year == selected_year {
        format!("Day {day:02} / {part}")
    } else {
        format!("{year} / Day {day:02} / {part}")
    }
}

fn recent_lines(picker: &Picker) -> Vec<Line<'static>> {
    let Some(target) = picker.last_target else {
        return Vec::new();
    };
    let theme = picker.theme;
    let action = match target.operation {
        Operation::Run => "Last run",
        Operation::Test => "Last test",
    };
    let sep = theme.icons.separator;
    let title = format!("{}{sep}{action}", activity_target(target, picker.year));
    let mut lines = vec![Line::styled(title, theme.muted)];
    if target.operation == Operation::Run {
        let mut spans = Vec::new();
        for part in [1, 2]
            .into_iter()
            .filter(|part| target.part.is_none_or(|only| only == *part))
        {
            if let Some((success, false)) = picker.run_part(target.puzzle, part, Some(target.part))
                && let Some(elapsed) = success.elapsed()
            {
                if !spans.is_empty() {
                    spans.push(Span::raw(sep));
                }
                spans.push(Span::styled(
                    format!("P{part} {}", theme.elapsed(elapsed)),
                    theme.info,
                ));
            }
        }
        if !spans.is_empty() {
            lines.push(Line::from(spans));
        }
    }
    lines
}

fn draw_warnings(
    frame: &mut Frame<'_>,
    picker: &Picker,
    snapshot: Option<&StarSnapshot>,
    mut area: Rect,
) -> Rect {
    let theme = picker.theme;
    let project = picker.data.as_ref().and_then(|data| data.warning.as_ref());
    let confirmations = snapshot
        .is_some_and(StarSnapshot::confirmations_unavailable)
        .then_some("Star confirmations unavailable. Some stars may be unknown.");
    let session = match picker.account() {
        Some(Account::Missing) => Some("Session missing. Run aoc auth login."),
        Some(Account::Unavailable) => Some("Session status unavailable. Run aoc auth status."),
        _ => None,
    };
    let watch = picker
        .watch
        .as_ref()
        .and_then(|watch| watch.warning.as_deref());
    let lines: Vec<_> = project
        .map(String::as_str)
        .into_iter()
        .chain(confirmations)
        .chain(session)
        .chain(watch)
        .chain(picker.settings.warning.as_deref())
        .map(|warning| {
            let clean: String = warning
                .chars()
                .map(|ch| if ch.is_control() { ' ' } else { ch })
                .collect();
            Line::raw(format!("! {clean}"))
        })
        .collect();
    let paragraph = warning_panel(theme, lines);
    let count = paragraph.line_count(area.width);
    let height = u16::try_from(count)
        .unwrap_or(u16::MAX)
        .min((area.height / 4).max(1));
    let scroll = picker
        .dashboard_warning_scroll
        .get()
        .min(u16::try_from(count.saturating_sub(usize::from(height))).unwrap_or(u16::MAX));
    picker.dashboard_warning_scroll.set(scroll);
    frame.render_widget(paragraph.scroll((scroll, 0)), take_top(&mut area, height));
    area
}
