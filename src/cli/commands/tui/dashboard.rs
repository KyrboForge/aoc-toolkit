use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::application::progress::{
    DayAvailability, ProgressDay, SolverRegistration, VerifiedStar, current_edition_year,
};

use super::{
    calendar,
    components::{Size, badge, execution_part, panel, progress_bar, stat_card},
    picker::Picker,
    theme::Theme,
    work::{Operation, Target},
};

struct Metrics {
    stars: Option<usize>,
    ran: usize,
    registered: usize,
    unlocked: usize,
    days: usize,
}

impl Metrics {
    fn star_count(&self) -> String {
        let earned = self
            .stars
            .map_or_else(|| "?".into(), |count| count.to_string());
        format!("{earned}/{}", self.days * 2)
    }

    fn unlocked_count(&self) -> String {
        format!("{}/{}", self.unlocked, self.days)
    }
}

pub(super) fn draw(frame: &mut Frame<'_>, picker: &Picker, mut area: Rect, loading: bool) {
    let year = if picker.demo {
        picker.year
    } else {
        current_edition_year()
    };
    let days = picker.days_for(year);
    let theme = picker.theme;
    let heading = Line::from(badge(format!("{year} Dashboard"), theme.accent));
    // Keep the content and its cards at readable widths on very wide terminals.
    area.width = area.width.min(116);
    let [title, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let width = usize::from(title.width);
    let mut heading = heading;
    if let Some(pointer) = ["a Support Advent of Code", "a Support AoC"]
        .into_iter()
        .find(|pointer| heading.width() + pointer.len() < width)
    {
        let padding = width - heading.width() - pointer.len();
        heading.spans.push(Span::raw(" ".repeat(padding.min(4))));
        heading.spans.push(Span::styled(pointer, theme.muted));
    }
    frame.render_widget(Paragraph::new(heading), title);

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
            lines.extend(activity_lines(picker, None, body.width).into_iter().skip(1));
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), body);
        return;
    }

    let snapshot = calendar::snapshot(picker, year);
    let metrics = Metrics {
        stars: snapshot.map(|snapshot| {
            days.iter()
                .flat_map(|day| [snapshot.star(day.day, 1), snapshot.star(day.day, 2)])
                .filter(|star| *star == VerifiedStar::Earned)
                .count()
        }),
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
    };
    let size = Size::for_dashboard(area);
    let wide = size == Size::Wide;
    if size != Size::Compact {
        let calendar_width = if wide {
            body.width - 1 - ACTIVITY_WIDTH
        } else {
            body.width
        };
        let activity_width = if wide { ACTIVITY_WIDTH } else { body.width };
        let grid = calendar::grid(&days, snapshot, theme, calendar_width - 2);
        let activity = activity_lines(picker, latest, activity_width - 2);
        if draw_expanded(frame, body, theme, &metrics, grid, activity, wide) {
            return;
        }
    }

    let grid = calendar::grid(&days, snapshot, theme, body.width);
    let mut activity = activity_lines(picker, latest, body.width);
    if usize::from(body.height) < 2 + activity.len() + grid.len()
        && let Some(day) = latest
        && activity[0].width() + 4 <= usize::from(body.width)
    {
        activity[0].spans.push(Span::raw(" "));
        activity[0]
            .spans
            .extend(calendar::markers(day, snapshot, theme));
    }
    draw_compact(frame, body, theme, &metrics, grid, activity);
}

const ACTIVITY_WIDTH: u16 = 42;

fn draw_expanded(
    frame: &mut Frame<'_>,
    body: Rect,
    theme: Theme,
    metrics: &Metrics,
    mut grid: Vec<Line<'static>>,
    activity: Vec<Line<'static>>,
    wide: bool,
) -> bool {
    let grid_height = u16::try_from(grid.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let activity_height = if activity.len() == 3 { 5 } else { 4 };
    let content_height = if wide {
        grid_height.max(activity_height)
    } else {
        grid_height.saturating_add(activity_height)
    };
    if body.height < content_height.saturating_add(4) {
        return false;
    }

    let [cards, progress_area, content] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(body);
    draw_stats(frame, cards, theme, metrics);
    let label = if metrics.stars.is_some() {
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
    if show_legend {
        grid.extend(legend);
    }
    frame.render_widget(
        Paragraph::new(grid).block(panel(theme, " Season calendar ", false)),
        season_area,
    );
    frame.render_widget(
        Paragraph::new(activity).block(panel(theme, " Activity ", false)),
        activity_area,
    );
    true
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
    activity: Vec<Line<'static>>,
) {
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
    if height >= lines.len() + activity.len() + grid.len() {
        lines.extend(grid);
    }
    lines.extend(activity);
    frame.render_widget(Paragraph::new(lines), area);
}

fn activity_lines(picker: &Picker, latest: Option<&ProgressDay>, width: u16) -> Vec<Line<'static>> {
    let theme = picker.theme;
    let latest = latest.map_or_else(
        || "No puzzle unlocked yet".into(),
        |day| {
            let suffix = if width < 40 {
                ""
            } else if day.registration == SolverRegistration::Registered {
                " · Solver registered"
            } else {
                " · No solver yet"
            };
            format!("Latest puzzle Day {:02}{}", day.day, theme.chrome(suffix))
        },
    );
    let mut lines = vec![Line::from(badge(latest, theme.info))];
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
    if operation == Operation::Run
        && let Some(run) = picker.recent_run((year, day))
    {
        let times = [1, 2].into_iter().filter_map(|part| {
            let duration = execution_part(run, part)?.duration.as_ref()?;
            Some((part, Duration::new(duration.seconds, duration.nanoseconds)))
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
