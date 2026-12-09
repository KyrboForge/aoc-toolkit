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
    components::{action_chip, filled_panel, outcome_badge, take_top, warning_panel},
    mouse::Hit,
    picker::Picker,
    work::{Account, Operation, Task},
};

struct Metrics {
    stars: usize,
    unknown_stars: usize,
    completed: usize,
    unknown_days: usize,
    ran: usize,
    registered: usize,
    unlocked: usize,
    unfinished: usize,
    unregistered: usize,
    days: usize,
}

impl Metrics {
    fn new(days: &[ProgressDay], snapshot: Option<&StarSnapshot>) -> Self {
        let mut metrics = Self {
            stars: 0,
            unknown_stars: 0,
            completed: 0,
            unknown_days: 0,
            ran: 0,
            registered: 0,
            unlocked: 0,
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
            metrics.completed += usize::from(stars == [VerifiedStar::Earned; 2]);
            metrics.unknown_days += usize::from(
                !stars.contains(&VerifiedStar::Missing) && stars.contains(&VerifiedStar::Unknown),
            );
            metrics.ran += usize::from(calendar::has_run(day));
            metrics.registered += usize::from(day.registration == SolverRegistration::Registered);
            if day.availability == DayAvailability::Unlocked {
                metrics.unlocked += 1;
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

    fn count(known: usize, unknown: usize, total: usize) -> String {
        match unknown {
            0 => format!("{known}/{total}"),
            unknown if unknown == total => format!("?/{total}"),
            _ => format!("{known}+?/{total}"),
        }
    }

    fn star_count(&self) -> String {
        Self::count(self.stars, self.unknown_stars, 2 * self.days)
    }

    fn completed_count(&self) -> String {
        Self::count(self.completed, self.unknown_days, self.days)
    }

    fn percent(&self) -> usize {
        self.stars * 100 / (2 * self.days).max(1)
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
    let summary_height = if area.width >= 44 && area.height >= 7 {
        3
    } else {
        2
    };
    draw_summary(frame, picker, &metrics, take_top(&mut area, summary_height));
    area = draw_warnings(frame, picker, snapshot, area);
    take_top(&mut area, gap);

    if wide {
        let calendar_width = (area.width.saturating_mul(3) / 5).min(104);
        let [season, activity] =
            Layout::horizontal([Constraint::Length(calendar_width), Constraint::Fill(1)])
                .spacing(2)
                .areas(area);
        draw_calendar(frame, picker, season, true);
        draw_activity(frame, picker, activity, task, true);
    } else {
        let recent = recent_lines(picker);
        let activity_height =
            u16::from(picker.watch.is_some()) + if recent.len() > 1 { 2 } else { 1 };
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
    let full = area.width >= 44;
    let stars = metrics.star_count();
    let done = metrics.completed_count();
    let mut verified = if full {
        Line::from(vec![
            Span::styled(format!("VERIFIED STARS {stars}"), theme.star.bold()),
            Span::styled(format!("{sep}{done} days done"), theme.success),
        ])
    } else {
        Line::from(vec![
            Span::styled(format!("Stars {stars}"), theme.star.bold()),
            Span::styled(format!("{sep}Done {done}"), theme.success),
        ])
    };
    if area.width >= 70 {
        let caption = if metrics.unknown_stars == 0 {
            let percent = metrics.percent();
            let filled = percent / 10;
            let block = if theme.is_ascii() { "#" } else { "█" };
            let rest = if theme.is_ascii() { "." } else { "░" };
            format!(
                "{}{}  {percent}% of season",
                block.repeat(filled),
                rest.repeat(10 - filled)
            )
        } else if metrics.unknown_stars == 2 * metrics.days {
            "Unknown / No cached snapshot".into()
        } else {
            "Partial snapshot".into()
        };
        super::view::append_right(
            &mut verified,
            Line::styled(caption, theme.star),
            usize::from(area.width),
        );
    }
    let verified = verified.style(theme.surfaces.surface);
    frame.render_widget(verified, take_top(&mut area, 1));

    let mut local = vec![Span::styled(
        format!("Days run {}", metrics.ran),
        theme.info,
    )];
    if full {
        local.push(Span::styled(
            format!("{sep}Solvers {}", metrics.registered),
            theme.muted,
        ));
    }
    local.push(Span::styled(
        format!("{sep}{}/{} unlocked", metrics.unlocked, metrics.days),
        theme.muted,
    ));
    frame.render_widget(Line::from(local), take_top(&mut area, 1));
    let counts = format!(
        "{} unfinished{sep}{} unregistered",
        metrics.unfinished, metrics.unregistered
    );
    frame.render_widget(Line::styled(counts, theme.muted), take_top(&mut area, 1));
}

fn draw_calendar(frame: &mut Frame<'_>, picker: &Picker, mut area: Rect, wide: bool) {
    if area.is_empty() {
        return;
    }
    let theme = picker.theme;
    let count = picker.days.len();
    let bordered = wide && area.height >= 7;
    // Leave room for the border and legend before choosing a tile size.
    let width = area.width.saturating_sub(if bordered { 4 } else { 0 });
    let reserved = if bordered {
        3
    } else {
        u16::from(area.height >= 6)
    };
    let room = area.height.saturating_sub(reserved);
    let tile_height = if wide && calendar::height(width, count, 3) <= room {
        3
    } else if calendar::height(width, count, 2) <= room {
        2
    } else {
        1
    };
    let tile_rows = calendar::height(width, count, tile_height).min(room);
    if bordered {
        area.height = tile_rows + reserved;
        let block = filled_panel(theme, format!(" DECEMBER {} ", picker.year), false);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        area = inner;
    }
    calendar::draw(frame, picker, take_top(&mut area, tile_rows), tile_height);
    if area.height > 0 && area.width >= 36 {
        frame.render_widget(calendar::legend(theme, area.width), take_top(&mut area, 1));
    }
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
    if wide && area.height >= 5 {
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
    } else if let Some(first) = history.next() {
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
    } else {
        let line = recent
            .pop()
            .unwrap_or_else(|| Line::styled("No executions this session", theme.muted));
        frame.render_widget(line, take_top(&mut area, 1));
    }
    if wide && area.height > 0 {
        if area.height > 1 {
            take_top(&mut area, 1);
        }
        let row = take_top(&mut area, 1);
        frame.render_widget(
            picker.mouse.chips(
                row,
                [(
                    action_chip(theme, "a", "Support AoC", false),
                    Some(Hit::Key(KeyCode::Char('a'))),
                )],
            ),
            row,
        );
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
