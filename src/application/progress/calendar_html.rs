use scraper::{Html, Selector};

use super::{StarSnapshot, StarStoreError};
use crate::application::calendar::CalendarDate;
use crate::client::http::has_logout_link;

#[derive(Debug, thiserror::Error)]
pub enum CalendarHtmlError {
    #[error("The Advent of Code calendar does not show a signed-in session")]
    NotAuthenticated,

    #[error("Unexpected Advent of Code calendar structure")]
    InvalidCalendar,

    #[error("Expected {expected} unlocked calendar days, found {actual}")]
    UnexpectedDays { expected: usize, actual: usize },

    #[error(transparent)]
    Snapshot(#[from] StarStoreError),
}

impl StarSnapshot {
    /// Builds a snapshot from a signed-in edition calendar.
    ///
    /// `unlocked_days` is the expected number of unlocked days at sync time.
    ///
    /// # Errors
    ///
    /// Returns an error if authentication or calendar coverage cannot be
    /// established, or if the resulting snapshot is invalid.
    pub fn from_calendar_html(
        document: &Html,
        year: usize,
        unlocked_days: usize,
        synced_at_unix_seconds: u64,
    ) -> Result<Self, CalendarHtmlError> {
        if !has_logout_link(document) {
            return Err(CalendarHtmlError::NotAuthenticated);
        }

        if !(1..=CalendarDate::edition_days(year)).contains(&unlocked_days) {
            return Err(CalendarHtmlError::InvalidCalendar);
        }

        let calendar_selector =
            Selector::parse("pre.calendar").map_err(|_| CalendarHtmlError::InvalidCalendar)?;
        let link_selector = Selector::parse("a").map_err(|_| CalendarHtmlError::InvalidCalendar)?;

        let mut calendars = document.select(&calendar_selector);
        let calendar = calendars.next().ok_or(CalendarHtmlError::InvalidCalendar)?;
        if calendars.next().is_some() {
            return Err(CalendarHtmlError::InvalidCalendar);
        }

        let mut stars = vec![None; unlocked_days];
        let href_prefix = format!("/{year}/day/");

        // Calendar artwork can arrange day links in any DOM order.
        for link in calendar.select(&link_selector) {
            let element = link.value();
            let href = element
                .attr("href")
                .ok_or(CalendarHtmlError::InvalidCalendar)?;
            let day = href
                .strip_prefix(&href_prefix)
                .and_then(|value| value.parse::<usize>().ok())
                .filter(|day| (1..=unlocked_days).contains(day))
                .ok_or(CalendarHtmlError::InvalidCalendar)?;
            let day_class = format!("calendar-day{day}");

            if href != format!("{href_prefix}{day}")
                || !element.classes().any(|class| class == day_class)
            {
                return Err(CalendarHtmlError::InvalidCalendar);
            }

            let count = if element
                .classes()
                .any(|class| class == "calendar-verycomplete")
            {
                2
            } else {
                element
                    .classes()
                    .any(|class| class == "calendar-complete")
                    .into()
            };

            if stars[day - 1].replace(count).is_some() {
                return Err(CalendarHtmlError::InvalidCalendar);
            }
        }

        let stars: Vec<_> = stars.into_iter().flatten().collect();
        if stars.len() != unlocked_days {
            return Err(CalendarHtmlError::UnexpectedDays {
                expected: unlocked_days,
                actual: stars.len(),
            });
        }

        Ok(Self::new(year, synced_at_unix_seconds, stars)?)
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use scraper::Html;

    use super::{CalendarHtmlError, StarSnapshot};
    use crate::application::progress::VerifiedStar;

    const SIGNED_IN_CALENDAR: &str = r#"
        <header><a href="/2025/auth/logout">Log Out</a></header>
        <pre class="calendar">
            <a href="/2025/day/1" class="calendar-day1 calendar-complete calendar-verycomplete">
                <span class="calendar-mark-verycomplete">*</span>
            </a>
            <a href="/2025/day/2" class="calendar-day2 calendar-complete">
                <span class="calendar-mark-complete">*</span>
            </a>
            <a href="/2025/day/3" class="calendar-day3">
                <span class="calendar-mark-complete">*</span>
                <span class="calendar-mark-verycomplete">*</span>
            </a>
            <span class="calendar-day4">4</span>
        </pre>
    "#;

    #[test]
    fn reads_star_classes_from_day_links_and_ignores_child_markers() {
        let document = Html::parse_document(SIGNED_IN_CALENDAR);
        let snapshot = StarSnapshot::from_calendar_html(&document, 2025, 3, 100).unwrap();

        assert_eq!(snapshot.star(1, 2), VerifiedStar::Earned);
        assert_eq!(snapshot.star(2, 1), VerifiedStar::Earned);
        assert_eq!(snapshot.star(2, 2), VerifiedStar::Missing);
        assert_eq!(snapshot.star(3, 1), VerifiedStar::Missing);
        assert_eq!(snapshot.star(4, 1), VerifiedStar::Unknown);
        assert_eq!(snapshot.synced_at_unix_seconds(), 100);
    }

    fn calendar_in_order(year: usize, order: &[usize]) -> Html {
        let mut html = format!(
            r#"<header><a href="/{year}/auth/logout">Log Out</a></header><pre class="calendar">"#
        );

        for &day in order {
            let classes = match day % 3 {
                1 => " calendar-complete",
                2 => " calendar-complete calendar-verycomplete",
                _ => "",
            };
            write!(
                html,
                r#"<a href="/{year}/day/{day}" class="calendar-day{day}{classes}">{day}</a>"#
            )
            .unwrap();
        }

        html.push_str("</pre>");
        Html::parse_document(&html)
    }

    fn assert_calendar_order(year: usize, order: &[usize]) {
        let document = calendar_in_order(year, order);
        let snapshot = StarSnapshot::from_calendar_html(&document, year, order.len(), 100).unwrap();

        for day in 1..=order.len() {
            for part in 1..=2 {
                let expected = if usize::from(part) <= day % 3 {
                    VerifiedStar::Earned
                } else {
                    VerifiedStar::Missing
                };
                assert_eq!(snapshot.star(day, part), expected, "day {day}, part {part}");
            }
        }

        assert_eq!(snapshot.star(order.len() + 1, 1), VerifiedStar::Unknown);
    }

    #[test]
    fn reads_every_historical_edition_in_different_dom_orders() {
        for year in 2015..=2026 {
            let days = if year >= 2025 { 12 } else { 25 };
            let ascending: Vec<_> = (1..=days).collect();
            let descending: Vec<_> = ascending.iter().rev().copied().collect();
            let interleaved: Vec<_> = (1..=days)
                .step_by(2)
                .chain((2..=days).step_by(2))
                .collect();

            assert_calendar_order(year, &ascending);
            assert_calendar_order(year, &descending);
            assert_calendar_order(year, &interleaved);
        }
    }

    #[test]
    fn reads_nonsequential_calendar_days() {
        assert_calendar_order(
            2023,
            &[
                14, 15, 16, 13, 17, 12, 18, 11, 19, 10, 20, 9, 21, 8, 22, 7, 23, 6, 24, 5, 25, 4,
                3, 2, 1,
            ],
        );
    }

    #[test]
    fn reads_short_and_partially_unlocked_calendars() {
        let order: Vec<_> = (1..=12).rev().collect();
        assert_calendar_order(2025, &order);
        assert_calendar_order(2025, &[3, 1, 2]);
    }

    #[test]
    fn rejects_missing_interior_day() {
        let document = calendar_in_order(2022, &[3, 1]);
        assert!(matches!(
            StarSnapshot::from_calendar_html(&document, 2022, 3, 100),
            Err(CalendarHtmlError::UnexpectedDays {
                expected: 3,
                actual: 2,
            }),
        ));
    }

    #[test]
    fn rejects_duplicate_day_with_matching_class() {
        let document = calendar_in_order(2022, &[3, 1, 3]);
        assert!(matches!(
            StarSnapshot::from_calendar_html(&document, 2022, 3, 100),
            Err(CalendarHtmlError::InvalidCalendar),
        ));
    }

    #[test]
    fn rejects_days_outside_unlocked_range() {
        for order in [[0, 1, 2], [4, 1, 2]] {
            let document = calendar_in_order(2022, &order);
            assert!(matches!(
                StarSnapshot::from_calendar_html(&document, 2022, 3, 100),
                Err(CalendarHtmlError::InvalidCalendar),
            ));
        }
    }

    #[test]
    fn accepts_a_signed_in_calendar_with_zero_stars() {
        let html = SIGNED_IN_CALENDAR
            .replace(" calendar-complete", "")
            .replace(" calendar-verycomplete", "");
        let document = Html::parse_document(&html);
        let snapshot = StarSnapshot::from_calendar_html(&document, 2025, 3, 100).unwrap();

        for day in 1..=3 {
            assert_eq!(snapshot.star(day, 1), VerifiedStar::Missing);
            assert_eq!(snapshot.star(day, 2), VerifiedStar::Missing);
        }
    }

    #[test]
    fn rejects_a_logged_out_calendar() {
        let html = SIGNED_IN_CALENDAR.replace("/2025/auth/logout", "/2025/auth/login");
        let document = Html::parse_document(&html);

        assert!(matches!(
            StarSnapshot::from_calendar_html(&document, 2025, 3, 100),
            Err(CalendarHtmlError::NotAuthenticated),
        ));
    }

    #[test]
    fn rejects_incomplete_duplicate_and_wrong_edition_links() {
        let document = Html::parse_document(SIGNED_IN_CALENDAR);
        assert!(matches!(
            StarSnapshot::from_calendar_html(&document, 2025, 4, 100),
            Err(CalendarHtmlError::UnexpectedDays {
                expected: 4,
                actual: 3,
            }),
        ));

        for href in [
            "/2025/day/1",
            "/2024/day/2",
            "/2025/day/02",
            "/2025/day/2/extra",
            "/2025/day/3",
            "/2025/day/invalid",
        ] {
            let html = SIGNED_IN_CALENDAR.replace("/2025/day/2", href);
            let document = Html::parse_document(&html);

            assert!(matches!(
                StarSnapshot::from_calendar_html(&document, 2025, 3, 100),
                Err(CalendarHtmlError::InvalidCalendar),
            ));
        }
    }
}
