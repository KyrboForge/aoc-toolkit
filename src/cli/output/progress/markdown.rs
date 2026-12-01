use crate::application::progress::{
    DayAvailability, EditionProgress, ProgressDayReport, SolverRegistration, VerifiedStar,
};

/// Renders a compact Markdown table containing only editions with puzzle activity.
#[must_use]
pub fn render(reports: &[EditionProgress]) -> String {
    let mut lines = vec!["### Advent of Code progress".to_owned(), String::new()];
    let rows: Vec<_> = reports.iter().filter_map(edition_row).collect();

    if rows.is_empty() {
        lines.push("No puzzle activity yet.".to_owned());
    } else {
        lines.extend([
            "| Year | Stars | Completion | Days |".to_owned(),
            "| :--- | :---: | :---: | :--- |".to_owned(),
        ]);
        lines.extend(rows);
        lines.push(String::new());
        lines.push("⭐ earned · ☆ not earned · ? not verified · ≥ partial snapshot".to_owned());
    }

    lines.push(String::new());
    lines.join("\n")
}

fn edition_row(report: &EditionProgress) -> Option<String> {
    let year = report.year;
    let days: Vec<_> = report
        .days
        .iter()
        .filter(|day| has_activity(day))
        .map(|day| day_label(year, day))
        .collect();

    if days.is_empty() {
        return None;
    }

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

    Some(format!(
        "| **[{year}](https://adventofcode.com/{year})** | {stars} | {completion} | {} |",
        days.join(" · "),
    ))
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
        "[{number:02}](https://adventofcode.com/{year}/day/{number}) {}{}",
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
        assert!(markdown.contains("[01](https://adventofcode.com/2025/day/1) ⭐⭐"));
        assert!(markdown.contains("[03](https://adventofcode.com/2025/day/3) ⭐☆"));
        assert!(markdown.contains("[05](https://adventofcode.com/2025/day/5) ??"));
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
        assert!(markdown.contains("[01](https://adventofcode.com/2025/day/1) ☆☆"));
        assert!(markdown.contains("| — | — | [03](https://adventofcode.com/2024/day/3) ??"));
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
