use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Stylize,
    text::Line,
    widgets::{Paragraph, Wrap},
};

use crate::application::progress::{
    DayAvailability, SolverRegistration, VerifiedStar, current_edition_year,
};

use super::{picker::Picker, view::panel, work::Account};

pub(super) fn draw(frame: &mut Frame<'_>, picker: &Picker, area: Rect, loading: bool) {
    let year = if picker.demo {
        picker.year
    } else {
        current_edition_year()
    };
    let days = picker.days_for(year);
    let unlocked = days
        .iter()
        .filter(|day| day.availability == DayAvailability::Unlocked)
        .count();
    let registered = days
        .iter()
        .filter(|day| day.registration == SolverRegistration::Registered)
        .count();
    let snapshot = match picker.account() {
        Some(Account::Known { stars, .. }) => stars.get(&year),
        _ => None,
    };
    let stars = snapshot.map(|snapshot| {
        days.iter()
            .flat_map(|day| [snapshot.star(day.day, 1), snapshot.star(day.day, 2)])
            .filter(|star| *star == VerifiedStar::Earned)
            .count()
    });

    let [overview, last] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(4)]).areas(area);
    let latest = days
        .iter()
        .rfind(|day| day.availability == DayAvailability::Unlocked);
    let mut lines = vec![
        Line::from(format!("Advent of Code {year}").bold()),
        Line::from(latest.map_or_else(
            || "No puzzle unlocked yet".into(),
            |day| {
                let solver = if day.registration == SolverRegistration::Registered {
                    "Solver registered"
                } else {
                    "No solver yet"
                };
                format!("Latest puzzle   Day {:02} · {solver}", day.day)
            },
        )),
        Line::from(format!(
            "{unlocked}/{} days unlocked · {registered} registered",
            days.len()
        )),
        Line::from(stars.map_or_else(
            || "Verified stars   No cached snapshot".into(),
            |count| format!("Verified stars   {count}/{}", days.len() * 2),
        )),
    ];
    if days.is_empty() {
        lines.truncate(1);
        lines.push(Line::from(if loading {
            "Reading the configured runner’s registry"
        } else {
            "Project registry is unavailable. Press u to try again."
        }));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(panel(" Dashboard ")),
        overview,
    );

    if last.is_empty() {
        return;
    }

    let summary = picker.last_run.map_or_else(
        || "No solver run in this session".into(),
        |((year, day), part)| {
            let selection = part.map_or_else(|| "Both parts".into(), |part| format!("Part {part}"));
            format!("{year} / Day {day:02} · {selection}")
        },
    );
    frame.render_widget(
        Paragraph::new(summary)
            .wrap(Wrap { trim: true })
            .block(panel(" Last run ")),
        last,
    );
}
