use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Margin, Rect},
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::application::progress::{
    DayAvailability, ProgressDay, SolverRegistration, StarSnapshot, VerifiedStar,
};
use crate::application::run::PartStatus;

use super::{
    calendar,
    components::{
        Status, action_chip, filled_panel, metric_card, outcome_badge, status_chip, take_top,
        warning_panel,
    },
    mouse::Hit,
    picker::Picker,
    theme::Theme,
    work::{Operation, Task},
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
    let loading = task.is_some();
    let theme = picker.theme;
    let spacious_terminal = area.width >= 96 && area.height >= 25 || area.height >= 29;
    let wide = area.width >= 78;
    let compact = area.width < 58 || area.height < 17;
    if area.width >= 36 {
        area = area.inner(Margin::new(if wide { 2 } else { 1 }, 0));
    }
    if wide {
        take_top(&mut area, 1);
    }
    let snapshot = calendar::snapshot(picker, picker.year);
    let metrics = Metrics::new(&picker.days, snapshot);
    let heading = take_top(&mut area, 1);
    let title = if compact {
        format!("AoC / {}", picker.year)
    } else {
        format!("ADVENT OF CODE / {}", picker.year)
    };
    let mut title = Line::from(Span::styled(title, theme.text().bold()));
    if !picker.days.is_empty() {
        let unlocks = format!("{}/{} unlocked", metrics.unlocked, metrics.days);
        let sep = theme.icons.separator;
        let counts = format!(
            "{} unfinished{sep}{} unregistered{sep}{unlocks}",
            metrics.unfinished, metrics.unregistered
        );
        let right = if !compact
            && title.width() + Span::raw(&counts).width() + 2 <= usize::from(heading.width)
        {
            counts
        } else {
            unlocks
        };
        super::view::append_right(
            &mut title,
            Line::from(Span::styled(right, theme.muted)),
            usize::from(heading.width),
        );
    }
    frame.render_widget(title, heading);
    area = draw_warnings(frame, picker, snapshot, area);
    let roomy = spacious_terminal && area.height >= 23;
    let tall = roomy && area.height >= 27;
    if picker.days.is_empty() {
        let notice = if loading {
            "Reading configured runner registry"
        } else {
            "Project registry unavailable. Press u to try again."
        };
        frame.render_widget(warning_panel(theme, notice), area);
        return;
    }
    if tall {
        take_top(&mut area, 1);
    }
    draw_metrics(
        frame,
        theme,
        &metrics,
        take_top(
            &mut area,
            if compact {
                2
            } else if tall {
                5
            } else if roomy {
                4
            } else {
                3
            },
        ),
        compact,
    );
    if roomy {
        take_top(&mut area, 1);
    }
    let recent = recent_lines(picker);
    let recent_rows = u16::try_from(recent.len()).unwrap_or_default();
    let progress_height = if area.height <= 3 && recent_rows == 2 {
        0
    } else if compact {
        1
    } else {
        2
    };
    draw_progress(
        frame,
        theme,
        &metrics,
        snapshot.is_some(),
        take_top(&mut area, progress_height),
    );
    if wide {
        take_top(&mut area, 1);
    }

    draw_sections(frame, picker, task, area, roomy, wide, recent);
}

fn draw_sections(
    frame: &mut Frame<'_>,
    picker: &Picker,
    task: Option<&Task>,
    mut area: Rect,
    roomy: bool,
    wide: bool,
    recent: Vec<Line<'static>>,
) {
    let recent_rows = u16::try_from(recent.len()).unwrap_or_default();
    let loading = task.is_some();
    let tile_height = if roomy {
        3
    } else if area.height >= 10 {
        2
    } else {
        1
    };
    if wide {
        let [season, side] = Layout::horizontal([Constraint::Percentage(64), Constraint::Fill(1)])
            .spacing(2)
            .areas(area);
        let calendar_height = wanted_calendar(season.width, picker.days.len(), tile_height);
        let selected_height = if roomy { 11 } else { 8 };
        let show_recent_inline = !roomy && area.height < 18 && recent_rows > 0;
        let reserve = if roomy {
            5
        } else if show_recent_inline {
            recent_rows
        } else {
            0
        };
        let row_height = calendar_height
            .max(selected_height)
            .min(area.height.saturating_sub(reserve));
        draw_calendar(
            frame,
            picker,
            Rect {
                height: row_height.min(season.height),
                ..season
            },
            tile_height,
        );
        draw_selected(
            frame,
            picker,
            Rect {
                height: selected_height.min(row_height).min(side.height),
                ..side
            },
            false,
            loading,
        );
        let used = row_height.min(area.height);
        let gap = u16::from(roomy && area.height > used + reserve);
        take_top(&mut area, used + gap);
        if show_recent_inline {
            frame.render_widget(Paragraph::new(recent), area);
        } else {
            draw_bottom(frame, picker, area, roomy, task);
        }
    } else {
        let detail = if area.height >= 10 {
            5
        } else if area.height >= 4 {
            2
        } else {
            0
        };
        let reserve = if recent_rows > 0 {
            recent_rows + u16::from(area.height >= 8) * detail
        } else {
            detail
        };
        let height = wanted_calendar(area.width, picker.days.len(), tile_height).min(
            area.height
                .saturating_sub(reserve)
                .max(u16::from(area.height > 0)),
        );
        draw_calendar(frame, picker, take_top(&mut area, height), tile_height);
        let selected_rows = if recent_rows == 0 {
            detail
        } else {
            area.height.saturating_sub(recent_rows).min(detail)
        };
        draw_selected(
            frame,
            picker,
            take_top(&mut area, selected_rows),
            true,
            loading,
        );
        if recent_rows > 0 {
            frame.render_widget(Paragraph::new(recent), take_top(&mut area, recent_rows));
        }
        if area.height >= 3 {
            draw_bottom(frame, picker, area, false, task);
        }
    }
}

fn draw_metrics(frame: &mut Frame<'_>, theme: Theme, metrics: &Metrics, area: Rect, compact: bool) {
    if compact {
        let lines = vec![
            Line::from_iter([
                Span::styled(format!("Stars {}  ", metrics.star_count()), theme.star),
                Span::styled(format!("Done {}", metrics.completed_count()), theme.success),
                Span::styled(
                    format!(
                        "{}{n} unfinished",
                        theme.icons.separator,
                        n = metrics.unfinished
                    ),
                    theme.muted,
                ),
            ]),
            Line::from_iter([
                Span::styled(format!("Days run {}  ", metrics.ran), theme.info),
                Span::styled(format!("Solvers {}", metrics.registered), theme.accent),
                Span::styled(
                    format!(
                        "{}{n} unregistered",
                        theme.icons.separator,
                        n = metrics.unregistered
                    ),
                    theme.muted,
                ),
            ]),
        ];
        frame.render_widget(Paragraph::new(lines).style(theme.surfaces.surface), area);
        return;
    }
    let cards: [Rect; 4] = Layout::horizontal([Constraint::Fill(1); 4])
        .spacing(1)
        .areas(area);
    let star_detail = if metrics.unknown_stars == 0 {
        format!("{}% of season", metrics.percent())
    } else {
        "Verified snapshot".into()
    };
    for (area, (label, value, detail, tone)) in cards.into_iter().zip([
        (
            "★ VERIFIED STARS",
            metrics.star_count(),
            star_detail,
            theme.star,
        ),
        (
            "◆ COMPLETED DAYS",
            metrics.completed_count(),
            "Verified both parts".into(),
            theme.success,
        ),
        (
            "▶ DAYS RUN",
            metrics.ran.to_string(),
            "Local execution only".into(),
            theme.info,
        ),
        (
            "◇ SOLVERS",
            metrics.registered.to_string(),
            "Registered solvers".into(),
            theme.accent,
        ),
    ]) {
        let label = if area.width < 19 {
            label.split_once(' ').map_or(label, |(_, label)| label)
        } else {
            label
        };
        metric_card(frame, area, theme, theme.chrome(label), value, detail, tone);
    }
}

fn draw_progress(
    frame: &mut Frame<'_>,
    theme: Theme,
    metrics: &Metrics,
    cached: bool,
    mut area: Rect,
) {
    if area.is_empty() {
        return;
    }
    let caption = if metrics.unknown_stars == 0 {
        format!("{} stars  /  {}%", metrics.star_count(), metrics.percent())
    } else if metrics.unknown_stars < 2 * metrics.days {
        format!("Partial snapshot  /  {} stars", metrics.star_count())
    } else if cached {
        "Unknown / Incomplete snapshot".into()
    } else {
        "Unknown / No cached snapshot".into()
    };
    let label = take_top(&mut area, 1);
    if usize::from(label.width) >= caption.len() + 17 {
        frame.render_widget(Line::styled("SEASON PROGRESS", theme.muted.bold()), label);
        frame.render_widget(
            Line::styled(caption, theme.star.bold()).right_aligned(),
            label,
        );
    } else {
        frame.render_widget(Line::styled(caption, theme.star), label);
    }
    if metrics.unknown_stars == 0 {
        let cells = usize::from(area.width);
        let total = 2 * metrics.days;
        let filled = (cells * metrics.stars + total / 2) / total;
        let fill = if theme.is_ascii() {
            Span::styled("#".repeat(filled), theme.star)
        } else if let Some(color) = theme
            .star
            .fg
            .filter(|_| theme.surfaces.surface.bg.is_some())
        {
            Span::styled(" ".repeat(filled), Style::new().bg(color))
        } else {
            Span::styled("█".repeat(filled), theme.star)
        };
        frame.render_widget(
            Line::from(vec![
                fill,
                Span::styled(" ".repeat(cells - filled), theme.surfaces.elevated),
            ]),
            area,
        );
    }
}

fn wanted_calendar(width: u16, count: usize, tile_height: u16) -> u16 {
    calendar::height(width.saturating_sub(4), count, tile_height) + 4
}

fn draw_calendar(frame: &mut Frame<'_>, picker: &Picker, area: Rect, tile_height: u16) {
    let mut inner = area;
    if area.height >= 4 {
        let block = filled_panel(picker.theme, format!(" DECEMBER {} ", picker.year), false);
        inner = block.inner(area);
        frame.render_widget(block, area);
    }
    let needed = calendar::height(inner.width, picker.days.len(), tile_height);
    if inner.height >= needed + 2 && tile_height == 3 {
        take_top(&mut inner, 1);
    }
    let tile_room = if inner.height >= 5 {
        inner.height - 1
    } else {
        inner.height
    };
    let tiles = take_top(&mut inner, needed.min(tile_room));
    calendar::draw(frame, picker, tiles, tile_height);
    if inner.height > 0 {
        frame.render_widget(
            calendar::legend(picker.theme, inner.width),
            take_top(&mut inner, 1),
        );
    }
}

fn draw_selected(frame: &mut Frame<'_>, picker: &Picker, area: Rect, compact: bool, busy: bool) {
    let theme = picker.theme;
    let Some(day) = picker.selected() else {
        return;
    };
    let mut inner = area;
    if !compact {
        let block = filled_panel(theme, " SELECTED PUZZLE ", true);
        inner = block.inner(area);
        frame.render_widget(block, area);
        if inner.height >= 8 {
            take_top(&mut inner, 1);
        }
    }
    let puzzle = (picker.year, day.day);
    let cache = match calendar::input_cache(picker, puzzle) {
        Some(true) => ("Input cached", theme.success),
        Some(false) => ("Input not cached", theme.muted),
        None => ("Input unknown", theme.muted),
    };
    let mut title = Line::styled(format!("Day {:02}", day.day), theme.accent);
    if compact {
        title
            .spans
            .push(Span::styled(format!("  {}", cache.0), cache.1));
    } else {
        let locked = day.availability == DayAvailability::Locked;
        let availability = status_chip(
            theme,
            if locked {
                Status::Warning
            } else {
                Status::Info
            },
            if locked { "LOCKED" } else { "AVAILABLE" },
        );
        title.spans.extend([Span::raw("  "), availability]);
    }
    frame.render_widget(title, take_top(&mut inner, 1));

    if !compact {
        if inner.height >= 6 {
            take_top(&mut inner, 1);
        }
        let solver = match day.registration {
            SolverRegistration::Registered => ("Solver registered", theme.success),
            SolverRegistration::Unregistered => ("No solver yet", theme.muted),
            SolverRegistration::Unknown => ("Solver status unknown", theme.muted),
        };
        frame.render_widget(Line::styled(solver.0, solver.1), take_top(&mut inner, 1));
        frame.render_widget(Line::styled(cache.0, cache.1), take_top(&mut inner, 1));
    }
    if inner.height > 1 {
        let [one, two] =
            calendar::star_markers(day.day, calendar::snapshot(picker, picker.year), theme);
        frame.render_widget(
            Line::from_iter([one, Span::raw(" Part 1    "), two, Span::raw(" Part 2")]),
            take_top(&mut inner, 1),
        );
    }
    if inner.height > 1 && !compact {
        take_top(&mut inner, 1);
    }
    let mut chips = vec![(
        action_chip(theme, "Enter", "Open", true),
        Some(Hit::Key(KeyCode::Enter)),
    )];
    for (show, key, label) in [
        (!busy && picker.openable(), 'o', "Puzzle"),
        (!busy && picker.creatable(), 'n', "New"),
        (!busy && picker.openable(), 'f', "Fetch"),
    ] {
        if show {
            chips.push((
                action_chip(theme, &key.to_string(), label, false),
                Some(Hit::Key(KeyCode::Char(key))),
            ));
        }
    }
    let actions = take_top(&mut inner, 1);
    frame.render_widget(picker.mouse.chips(actions, chips), actions);
    if !compact && inner.height > 0 && picker.openable() {
        frame.render_widget(
            Line::styled("Open statement in browser", theme.muted),
            take_top(&mut inner, 1),
        );
    }
}

fn draw_bottom(
    frame: &mut Frame<'_>,
    picker: &Picker,
    area: Rect,
    roomy: bool,
    task: Option<&Task>,
) {
    let theme = picker.theme;
    let show_support = area.width >= 76 && area.height >= 3;
    let (activity, support) = if show_support {
        let [activity, support] =
            Layout::horizontal([Constraint::Percentage(64), Constraint::Fill(1)])
                .spacing(2)
                .areas(area);
        (activity, Some(support))
    } else {
        (area, None)
    };
    let mut lines: Vec<_> = picker
        .history
        .iter()
        .filter(|(target, _)| target.puzzle.0 == picker.year)
        .take(3)
        .map(|(target, outcome)| {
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
            ])
        })
        .collect();
    if lines.is_empty() {
        lines = recent_lines(picker);
    }
    if lines.is_empty() {
        lines.push(Line::styled("No executions this session", theme.muted));
    }
    if let Some(watch) = &picker.watch {
        lines.insert(
            0,
            Line::styled(watch.marked_status(theme, task), theme.success),
        );
    }
    if roomy && activity.height >= 7 {
        lines.insert(0, Line::default());
        lines.push(Line::default());
        lines.push(Line::styled(
            "Stars are verified independently of local runs.",
            theme.muted,
        ));
    }
    let activity = Rect {
        height: (u16::try_from(lines.len()).unwrap_or_default() + 2).min(activity.height),
        ..activity
    };
    frame.render_widget(
        Paragraph::new(lines).block(filled_panel(theme, " RECENT ACTIVITY ", false)),
        activity,
    );

    if let Some(support) = support {
        let desired = if roomy { 8 } else { 5 };
        let support = Rect {
            height: desired.min(support.height),
            ..support
        };
        let block = filled_panel(theme, " SUPPORT ADVENT OF CODE ", false);
        let mut inner = block.inner(support);
        frame.render_widget(block, support);
        if inner.height >= 5 {
            take_top(&mut inner, 1);
        }
        if inner.height >= 3 {
            frame.render_widget(
                Line::styled("We build the tools.", theme.text().bold()),
                take_top(&mut inner, 1),
            );
            frame.render_widget(
                Line::styled("Eric makes the magic happen.", theme.success.bold()),
                take_top(&mut inner, 1),
            );
        }
        if inner.height >= 3 {
            frame.render_widget(
                Line::styled("Support Eric Wastl and AoC", theme.muted),
                take_top(&mut inner, 1),
            );
            take_top(&mut inner, 1);
        }
        let actions = take_top(&mut inner, 1);
        frame.render_widget(
            picker.mouse.chips(
                actions,
                [(
                    action_chip(theme, "a", "Support AoC", false),
                    Some(Hit::Key(KeyCode::Char('a'))),
                )],
            ),
            actions,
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
    let settings = picker.settings.warning.as_deref();
    let lines: Vec<_> = project
        .map(String::as_str)
        .into_iter()
        .chain(confirmations)
        .chain(settings)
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
