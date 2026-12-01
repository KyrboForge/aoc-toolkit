use std::collections::BTreeSet;

use crate::application::progress::{
    DayAvailability, EditionProgress, ProgressDayReport, SolverRegistration, VerifiedStar,
};

/// Renders summary and daily progress tables for editions with puzzle activity.
#[must_use]
pub fn render(reports: &[EditionProgress]) -> String {
    let mut lines = vec!["### Advent of Code progress".to_owned(), String::new()];
    let active: Vec<_> = reports
        .iter()
        .filter(|report| report.days.iter().any(has_activity))
        .collect();

    if active.is_empty() {
        lines.push("No puzzle activity yet.".to_owned());
    } else {
        lines.extend([
            "| Year | Stars | Completion |".to_owned(),
            "| :--- | :---: | :---: |".to_owned(),
        ]);
        lines.extend(active.iter().map(|report| summary_row(report)));
        lines.push(String::new());
        lines.push("#### Daily progress".to_owned());
        lines.push(String::new());
        append_daily_table(&mut lines, &active);
        lines.push(String::new());
        lines.push(
            "⭐ earned · ☆ not earned · ? not verified · — no activity · ≥ partial snapshot"
                .to_owned(),
        );
    }

    lines.push(String::new());
    lines.join("\n")
}

fn summary_row(report: &EditionProgress) -> String {
    let year = report.year;
    let (stars, completion) = match report.completion_percent() {
        Some(percent) => {
            let prefix = if report.has_complete_star_coverage() {
                ""
            } else {
                "≥"
            };
            (
                format!(
                    "⭐ {prefix}{}/{}",
                    report.earned_stars(),
                    report.possible_stars()
                ),
                format!("{prefix}{percent}%"),
            )
        }
        None => ("—".to_owned(), "—".to_owned()),
    };

    format!("| {} | {stars} | {completion} |", year_link(year))
}

fn year_link(year: usize) -> String {
    format!("**[{year}](https://adventofcode.com/{year})**")
}

fn append_daily_table(lines: &mut Vec<String>, reports: &[&EditionProgress]) {
    let days: BTreeSet<_> = reports
        .iter()
        .flat_map(|report| &report.days)
        .filter(|day| has_activity(day))
        .map(|day| day.local.day)
        .collect();

    let mut header = vec!["Year".to_owned()];
    header.extend(days.iter().map(|day| format!("{day:02}")));
    lines.push(format!("| {} |", header.join(" | ")));
    lines.push(format!("| :--- |{}", " :---: |".repeat(days.len())));
    lines.extend(reports.iter().map(|report| daily_row(report, &days)));
}

fn daily_row(report: &EditionProgress, days: &BTreeSet<usize>) -> String {
    let mut cells = vec![year_link(report.year)];
    cells.extend(days.iter().map(|number| {
        report
            .days
            .iter()
            .find(|day| day.local.day == *number && has_activity(day))
            .map_or_else(|| "—".to_owned(), |day| day_label(report.year, day))
    }));
    format!("| {} |", cells.join(" | "))
}

fn has_activity(day: &ProgressDayReport) -> bool {
    day.local.availability == DayAvailability::Unlocked
        && (day.local.registration == SolverRegistration::Registered
            || day.local.part_one.is_some()
            || day.local.part_two.is_some()
            || day.star_one == VerifiedStar::Earned
            || day.star_two == VerifiedStar::Earned)
}

fn day_label(year: usize, day: &ProgressDayReport) -> String {
    let number = day.local.day;
    format!(
        "[{}{}](https://adventofcode.com/{year}/day/{number})",
        star_symbol(day.star_one),
        star_symbol(day.star_two),
    )
}

const fn star_symbol(star: VerifiedStar) -> &'static str {
    match star {
        VerifiedStar::Earned => "⭐",
        VerifiedStar::Missing => "☆",
        VerifiedStar::Unknown => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::render;
    use crate::application::progress::{EditionProgress, LocalProgress, StarSnapshot};

    #[test]
    fn shows_only_active_days_and_editions_with_verified_star_symbols() {
        let local = LocalProgress::default();
        let snapshot = StarSnapshot::new(2025, 1_000, vec![2, 0, 1]).unwrap();
        let reports = [
            EditionProgress::new(2025, Some(&[(2025, 5)]), &local, Some(&snapshot)),
            EditionProgress::new(2024, None, &local, None),
        ];

        let markdown = render(&reports);
        assert!(markdown.contains("⭐ ≥3/24 | ≥13%"));
        assert!(markdown.contains("| Year | Stars | Completion |"));
        assert!(markdown.contains("| Year | 01 | 03 | 05 |"));
        assert!(markdown.contains("[⭐⭐](https://adventofcode.com/2025/day/1)"));
        assert!(markdown.contains("[⭐☆](https://adventofcode.com/2025/day/3)"));
        assert!(markdown.contains("[??](https://adventofcode.com/2025/day/5)"));
        assert!(!markdown.contains("/day/2)"));
        assert!(!markdown.contains("/day/12)"));
        assert!(!markdown.contains("2024"));
    }

    #[test]
    fn distinguishes_registered_unsolved_days_from_unknown_stars() {
        let local = LocalProgress::default();
        let snapshot = StarSnapshot::new(2025, 1_000, vec![0; 12]).unwrap();
        let reports = [
            EditionProgress::new(2025, Some(&[(2025, 1)]), &local, Some(&snapshot)),
            EditionProgress::new(2024, Some(&[(2024, 3)]), &local, None),
        ];

        let markdown = render(&reports);
        assert!(markdown.contains("⭐ 0/24 | 0%"));
        assert!(markdown.contains("| Year | 01 | 03 |"));
        assert!(markdown.contains("[☆☆](https://adventofcode.com/2025/day/1) | — |"));
        assert!(markdown.contains("| — | [??](https://adventofcode.com/2024/day/3) |"));
        assert!(markdown.contains("| — | — |"));
    }

    #[test]
    fn omits_empty_editions_even_when_they_have_been_synced() {
        let local = LocalProgress::default();
        let snapshot = StarSnapshot::new(2025, 1_000, vec![0; 12]).unwrap();
        let report = EditionProgress::new(2025, None, &local, Some(&snapshot));
        let markdown = render(&[report]);

        assert!(markdown.contains("No puzzle activity yet."));
        assert!(!markdown.contains("2025"));
        assert!(!markdown.contains("| Year |"));
    }
}
