use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::application::{
    progress::{DayAvailability, ProgressDay, SolverRegistration, StarSnapshot, VerifiedStar},
    run::PartStatus,
};

use super::{
    calendar,
    components::{Size, badge, outcome_badge, panel, progress_bar, stat_card},
    mouse::Hit,
    picker::Picker,
    theme::Theme,
    work::{Account, Operation, Target},
};

struct Metrics {
    /// `None` when no part is known.
    stars: Option<usize>,
    /// Some parts are unknown, so `stars` is a lower bound.
    partial: bool,
    cached: bool,
    ran: usize,
    registered: usize,
    unlocked: usize,
    days: usize,
}

impl Metrics {
    fn new(days: &[ProgressDay], snapshot: Option<&StarSnapshot>) -> Self {
        let stars: Vec<VerifiedStar> = days
            .iter()
            .flat_map(|day| [1, 2].map(|part| calendar::verified(snapshot, day.day, part)))
            .collect();
        let known = |star: &VerifiedStar| *star != VerifiedStar::Unknown;
        Self {
            stars: stars.iter().any(known).then(|| {
                stars
                    .iter()
                    .filter(|star| **star == VerifiedStar::Earned)
                    .count()
            }),
            partial: !stars.iter().all(known),
            cached: snapshot.is_some(),
            ran: days.iter().filter(|day| calendar::has_run(day)).count(),
            registered: days
                .iter()
                .filter(|day| day.registration == SolverRegistration::Registered)
                .count(),
            unlocked: days
                .iter()
                .filter(|day| day.availability == DayAvailability::Unlocked)
                .count(),
            days: days.len(),
        }
    }

    fn star_count(&self) -> String {
        let earned = self.stars.map_or_else(
            || "?".into(),
            |count| format!("{count}{}", if self.partial { "+" } else { "" }),
        );
        format!("{earned}/{}", self.days * 2)
    }

    fn unlocked_count(&self) -> String {
        format!("{}/{}", self.unlocked, self.days)
    }
}

fn draw_heading(frame: &mut Frame<'_>, theme: Theme, year: usize, area: Rect) {
    let mut heading = Line::from(badge(format!("{year} Dashboard"), theme.accent));
    let width = usize::from(area.width);
    if let Some(pointer) = ["a Support Advent of Code", "a Support AoC"]
        .into_iter()
        .find(|pointer| heading.width() + pointer.len() < width)
    {
        let padding = width - heading.width() - pointer.len();
        heading.spans.push(Span::raw(" ".repeat(padding.min(4))));
        heading.spans.push(Span::styled(pointer, theme.muted));
    }
    frame.render_widget(Paragraph::new(heading), area);
}

pub(super) fn draw(frame: &mut Frame<'_>, picker: &Picker, mut area: Rect, loading: bool) {
    // The calendar shares its year and day with the puzzles screen.
    let year = picker.year;
    let days = &picker.days;
    picker.calendar_columns.set(1);
    let theme = picker.theme;
    // Keep the content and its cards at readable widths on very wide terminals.
    area.width = area.width.min(116);
    let [title, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    draw_heading(frame, theme, year, title);

    let snapshot = calendar::snapshot(picker, year);
    let body = draw_warnings(frame, picker, snapshot, body);
    let latest = days
        .iter()
        .rfind(|day| day.availability == DayAvailability::Unlocked);
    if days.is_empty() {
        let message = theme.chrome(if loading {
            "Reading configured runner’s registry"
        } else {
            "Project registry unavailable. Press u to try again."
        });
        let mut lines = vec![Line::styled(
            message,
            if loading { theme.info } else { theme.warning },
        )];
        if !loading {
            lines.extend(
                activity_lines(picker, None, false, body.width)
                    .into_iter()
                    .skip(1),
            );
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), body);
        return;
    }

    let metrics = Metrics::new(days, snapshot);
    let selected = picker.selected();
    let is_latest = selected.map(|day| day.day) == latest.map(|day| day.day);
    let notes = status_lines(picker, days, snapshot);
    let day = selected.map(|day| day.day);
    let size = Size::for_dashboard(area);
    let wide = size == Size::Wide;
    if size != Size::Compact {
        let calendar_width = if wide {
            body.width - 1 - ACTIVITY_WIDTH
        } else {
            body.width
        };
        let activity_width = if wide { ACTIVITY_WIDTH } else { body.width };
        let grid = calendar::grid(days, snapshot, theme, calendar_width - 2, day);
        let activity = activity_lines(picker, selected, is_latest, activity_width - 2);
        let activity = Activity {
            lines: activity,
            notes: notes.clone(),
        };
        if let Some(grid) = draw_expanded(frame, body, theme, &metrics, grid, activity, wide) {
            record_calendar(picker, grid, calendar_width - 2);
            return;
        }
    }

    let grid = calendar::grid(days, snapshot, theme, body.width, day);
    let mut activity = activity_lines(picker, selected, is_latest, body.width);
    if usize::from(body.height) < 2 + activity.len() + grid.len()
        && let Some(day) = selected
        && activity[0].width() + 4 <= usize::from(body.width)
    {
        activity[0].spans.push(Span::raw(" "));
        activity[0]
            .spans
            .extend(calendar::markers(day, snapshot, theme));
    }
    let activity = Activity {
        lines: activity,
        notes,
    };
    if let Some(grid) = draw_compact(frame, body, theme, &metrics, grid, activity) {
        record_calendar(picker, grid, body.width);
    }
}

/// Remembers the drawn calendar for Up/Down and clicks; `area` holds its rows.
fn record_calendar(picker: &Picker, area: Rect, width: u16) {
    let columns = calendar::columns(width, picker.days.len());
    picker.calendar_columns.set(columns);
    for index in 0..picker.days.len() {
        let cell = calendar::cell(area, index, columns);
        picker.mouse.region(cell, Hit::Day(index));
    }
}

struct Activity {
    lines: Vec<Line<'static>>,
    /// Counts, input cache and history shown while there is room.
    notes: Vec<Line<'static>>,
}

const ACTIVITY_WIDTH: u16 = 42;

fn draw_expanded(
    frame: &mut Frame<'_>,
    body: Rect,
    theme: Theme,
    metrics: &Metrics,
    mut grid: Vec<Line<'static>>,
    mut activity: Activity,
    wide: bool,
) -> Option<Rect> {
    let grid_height = u16::try_from(grid.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let base_height = if activity.lines.len() == 3 { 5 } else { 4 };
    let content_height = if wide {
        grid_height.max(base_height)
    } else {
        grid_height.saturating_add(base_height)
    };
    if body.height < content_height.saturating_add(4) {
        return None;
    }

    let [cards, progress_area, content] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(body);
    draw_stats(frame, cards, theme, metrics);
    let label = if metrics.cached {
        format!(" Verified stars {}", metrics.star_count())
    } else {
        theme
            .chrome(" Verified stars · No cached snapshot")
            .into_owned()
    };
    let progress = Paragraph::new(Line::from_iter(
        progress_bar(theme, metrics.stars, metrics.days * 2, 18)
            .into_iter()
            .chain([Span::styled(label, theme.muted)]),
    ));
    frame.render_widget(progress, progress_area);

    let calendar_width = if wide {
        body.width - 1 - ACTIVITY_WIDTH
    } else {
        body.width
    };
    let legend = calendar::legend(theme);
    let show_legend = content.height >= content_height.saturating_add(2)
        && legend
            .iter()
            .all(|line| line.width() <= usize::from(calendar_width - 2));
    let calendar_height = grid_height.saturating_add(2 * u16::from(show_legend));
    let room = if wide {
        content.height
    } else {
        content.height.saturating_sub(calendar_height)
    };
    let extra = usize::from(room.saturating_sub(base_height)).min(activity.notes.len());
    activity.lines.extend(activity.notes.drain(..extra));
    let activity_height = base_height + u16::try_from(extra).unwrap_or_default();
    let (season_area, activity_area) = if wide {
        let [season, _, activity] = Layout::horizontal([
            Constraint::Length(calendar_width),
            Constraint::Length(1),
            Constraint::Length(ACTIVITY_WIDTH),
        ])
        .areas(content);
        (
            Rect {
                height: calendar_height,
                ..season
            },
            Rect {
                height: activity_height,
                ..activity
            },
        )
    } else {
        let [season, activity, _] = Layout::vertical([
            Constraint::Length(calendar_height),
            Constraint::Length(activity_height),
            Constraint::Min(0),
        ])
        .areas(content);
        (season, activity)
    };
    let block = panel(theme, " Season calendar ", false);
    let mut rows = block.inner(season_area);
    rows.height = rows.height.min(grid_height - 2);
    if show_legend {
        grid.extend(legend);
    }
    frame.render_widget(Paragraph::new(grid).block(block), season_area);
    frame.render_widget(
        Paragraph::new(activity.lines).block(panel(theme, " Activity ", false)),
        activity_area,
    );
    Some(rows)
}

fn draw_stats(frame: &mut Frame<'_>, area: Rect, theme: Theme, metrics: &Metrics) {
    let cards: [Rect; 4] = Layout::horizontal([Constraint::Fill(1); 4])
        .spacing(1)
        .areas(area);
    for (area, (label, value, tone)) in cards.into_iter().zip([
        ("Stars", metrics.star_count(), theme.star),
        ("Days run", metrics.ran.to_string(), theme.success),
        ("Solvers", metrics.registered.to_string(), theme.accent),
        ("Unlocked", metrics.unlocked_count(), theme.info),
    ]) {
        stat_card(frame, area, theme, label, value, tone);
    }
}

fn draw_compact(
    frame: &mut Frame<'_>,
    area: Rect,
    theme: Theme,
    metrics: &Metrics,
    grid: Vec<Line<'static>>,
    mut activity: Activity,
) -> Option<Rect> {
    let star_label = if area.width >= 42 {
        "Verified stars"
    } else {
        "Stars"
    };
    let unlocked_label = if area.width >= 36 { "unlocked" } else { "open" };
    let mut lines = vec![
        Line::from_iter(
            [badge(
                format!("{star_label} {} ", metrics.star_count()),
                theme.star,
            )]
            .into_iter()
            .chain(progress_bar(theme, metrics.stars, metrics.days * 2, 4))
            .chain([badge(
                format!(" {} {unlocked_label}", metrics.unlocked_count()),
                theme.info,
            )]),
        ),
        Line::from(vec![
            badge(format!("{} days run", metrics.ran), theme.success),
            Span::raw(theme.icons.separator),
            badge(format!("{} solvers", metrics.registered), theme.accent),
        ]),
    ];
    let height = usize::from(area.height);
    let show_grid = height >= lines.len() + activity.lines.len() + grid.len();
    let rows = show_grid.then(|| Rect {
        y: area.y + u16::try_from(lines.len()).unwrap_or_default(),
        height: u16::try_from(grid.len()).unwrap_or_default(),
        ..area
    });
    if show_grid {
        lines.extend(grid);
    }
    lines.append(&mut activity.lines);
    let extra = height.saturating_sub(lines.len()).min(activity.notes.len());
    lines.extend(activity.notes.drain(..extra));
    frame.render_widget(Paragraph::new(lines), area);
    rows
}

fn draw_warnings(
    frame: &mut Frame<'_>,
    picker: &Picker,
    snapshot: Option<&StarSnapshot>,
    area: Rect,
) -> Rect {
    let paragraph = Paragraph::new(warnings(picker, snapshot)).wrap(Wrap { trim: true });
    let count = paragraph.line_count(area.width);
    let height = u16::try_from(count)
        .unwrap_or(u16::MAX)
        .min((area.height / 3).max(1));
    let [warning_area, body] =
        Layout::vertical([Constraint::Length(height), Constraint::Min(0)]).areas(area);
    let max = count.saturating_sub(usize::from(warning_area.height));
    let scroll = picker
        .dashboard_warning_scroll
        .get()
        .min(u16::try_from(max).unwrap_or(u16::MAX));
    picker.dashboard_warning_scroll.set(scroll);
    frame.render_widget(paragraph.scroll((scroll, 0)), warning_area);
    body
}

fn warnings(picker: &Picker, snapshot: Option<&StarSnapshot>) -> Vec<Line<'static>> {
    let theme = picker.theme;
    let project = picker.data.as_ref().and_then(|data| data.warning.as_ref());
    let project = project.map(|warning| {
        warning
            .chars()
            .map(|ch| if ch.is_control() { ' ' } else { ch })
            .collect::<String>()
    });
    let confirmations = snapshot
        .is_some_and(StarSnapshot::confirmations_unavailable)
        .then(|| "Star confirmations unavailable".to_owned());
    let registry = picker
        .registry_diagnostics
        .is_some()
        .then(|| "Registry did not load: u Reload".to_owned());
    [project, confirmations, registry]
        .into_iter()
        .flatten()
        .map(|warning| Line::styled(format!("! {warning}"), theme.warning))
        .collect()
}

/// Puzzle counts, input cache of the selection and this session's executions.
fn status_lines(
    picker: &Picker,
    days: &[ProgressDay],
    snapshot: Option<&StarSnapshot>,
) -> Vec<Line<'static>> {
    let theme = picker.theme;
    let sep = theme.icons.separator;
    let unlocked = || {
        days.iter()
            .filter(|day| day.availability == DayAvailability::Unlocked)
    };
    let registered = |day: &&ProgressDay| day.registration == SolverRegistration::Registered;
    let done = |day: &ProgressDay, part, local| {
        local == Some(PartStatus::Succeeded)
            || calendar::verified(snapshot, day.day, part) == VerifiedStar::Earned
    };
    let unfinished = unlocked()
        .filter(registered)
        .filter(|day| !(done(day, 1, day.part_one) && done(day, 2, day.part_two)))
        .count();
    let cache = match (picker.account(), picker.puzzle()) {
        (Some(Account::Known { inputs, .. }), Some(puzzle)) => match inputs.get(&puzzle) {
            Some(true) => "Input cached",
            Some(false) => "Input not cached",
            None => "Input unknown",
        },
        _ => "Input unknown",
    };
    let mut lines = vec![
        Line::from(format!(
            "Registered {}{sep}Unregistered {}",
            unlocked().filter(registered).count(),
            unlocked().filter(|day| !registered(day)).count()
        )),
        Line::from(format!("Unfinished {unfinished}{sep}{cache}")),
    ];
    lines.extend(picker.history.iter().map(|&(target, outcome)| {
        let (year, day) = target.puzzle;
        let part = target
            .part
            .map_or_else(|| "P1+2".into(), |part| format!("P{part}"));
        Line::from(vec![
            Span::styled(format!("{year}-{day:02} {part}{sep}"), theme.muted),
            outcome_badge(theme, outcome),
        ])
    }));
    lines
}

fn activity_lines(
    picker: &Picker,
    selected: Option<&ProgressDay>,
    is_latest: bool,
    width: u16,
) -> Vec<Line<'static>> {
    let theme = picker.theme;
    let heading = selected.map_or_else(
        || "No puzzle unlocked yet".into(),
        |day| {
            let suffix = if width < 40 {
                ""
            } else if day.availability == DayAvailability::Locked {
                " · Locked"
            } else if day.registration == SolverRegistration::Registered {
                " · Solver registered"
            } else {
                " · No solver yet"
            };
            let label = if is_latest {
                "Latest puzzle Day"
            } else {
                "Selected Day"
            };
            format!("{label} {:02}{}", day.day, theme.chrome(suffix))
        },
    );
    let mut lines = vec![Line::from(badge(heading, theme.info))];
    let Some(Target {
        operation,
        puzzle: (year, day),
        part,
    }) = picker.last_target
    else {
        lines.push(Line::styled(
            theme.chrome(if width < 35 {
                "Last run · None"
            } else {
                "Last run · No solver run in session"
            }),
            theme.muted,
        ));
        return lines;
    };
    let selection = part.map_or_else(|| "Both parts".into(), |part| format!("Part {part}"));
    let sep = theme.icons.separator;
    let verb = match operation {
        Operation::Run => "Last run",
        Operation::Test => "Last test",
    };
    let last = if width < 38 {
        let part = part.map_or_else(|| "P1+2".into(), |part| format!("P{part}"));
        format!("{verb}{sep}{year}-{day:02} {part}")
    } else {
        format!("{verb}{sep}{year} / Day {day:02}{sep}{selection}")
    };
    lines.push(Line::from(badge(last, theme.accent)));
    if operation == Operation::Run {
        let times = [1, 2].into_iter().filter_map(|number| {
            if part.is_some_and(|only| only != number) {
                return None;
            }
            let (success, stale) = picker.run_part((year, day), number, Some(part))?;
            (!stale).then_some((number, success.elapsed()?))
        });
        let mut spans = Vec::new();
        for (part, elapsed) in times {
            if !spans.is_empty() {
                spans.push(Span::raw(theme.icons.separator));
            }
            spans.push(Span::styled(
                format!("P{part} {}", theme.elapsed(elapsed)),
                theme.info,
            ));
        }
        if !spans.is_empty() {
            lines.push(Line::from(spans));
        }
    }
    lines
}
