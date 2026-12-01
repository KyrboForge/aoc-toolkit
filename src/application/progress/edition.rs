use super::{DayAvailability, LocalProgress};
use crate::application::calendar::CalendarDate;
use crate::application::run::PartStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolverRegistration {
    Registered,
    Unregistered,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressDay {
    pub day: usize,
    pub availability: DayAvailability,
    pub registration: SolverRegistration,
    pub part_one: Option<PartStatus>,
    pub part_two: Option<PartStatus>,
}

/// Returns the current edition year in the Advent of Code calendar.
#[must_use]
pub fn current_edition_year() -> usize {
    CalendarDate::today().year
}

/// Builds local progress for the calendar days of an edition.
///
/// Pass `None` when the runner registry is unavailable.
#[must_use]
pub fn edition_progress(
    year: usize,
    registered: Option<&[(usize, usize)]>,
    local: &LocalProgress,
) -> Vec<ProgressDay> {
    edition_progress_at(CalendarDate::today(), year, registered, local)
}

fn edition_progress_at(
    today: CalendarDate,
    year: usize,
    registered: Option<&[(usize, usize)]>,
    local: &LocalProgress,
) -> Vec<ProgressDay> {
    (1..=CalendarDate::edition_days(year))
        .map(|day| ProgressDay {
            day,
            availability: today.day_availability(year, day),
            registration: match registered {
                Some(days) if days.contains(&(year, day)) => SolverRegistration::Registered,
                Some(_) => SolverRegistration::Unregistered,
                None => SolverRegistration::Unknown,
            },
            part_one: local.part_status(year, day, 1),
            part_two: local.part_status(year, day, 2),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{DayAvailability, LocalProgress, SolverRegistration, edition_progress_at};
    use crate::application::calendar::CalendarDate;
    use crate::application::run::{DayProgress, PartProgress, PartStatus, ProgressReport};

    const TODAY: CalendarDate = CalendarDate {
        year: 2026,
        month: 12,
        day: 3,
    };

    #[test]
    fn combines_registration_and_execution_independently() {
        let mut local = LocalProgress::default();
        local.record(&ProgressReport {
            schema_version: 1,
            days: vec![DayProgress {
                year: 2026,
                day: 2,
                parts: vec![PartProgress {
                    part: 1,
                    status: PartStatus::Succeeded,
                }],
                day_error: None,
            }],
        });

        let days = edition_progress_at(TODAY, 2026, Some(&[(2026, 1)]), &local);

        assert_eq!(days.len(), 12);
        assert_eq!(days[0].registration, SolverRegistration::Registered);
        assert_eq!(days[0].part_one, None);
        assert_eq!(days[1].registration, SolverRegistration::Unregistered);
        assert_eq!(days[1].part_one, Some(PartStatus::Succeeded));
        assert_eq!(days[1].part_two, None);
        assert_eq!(days[2].availability, DayAvailability::Unlocked);
        assert_eq!(days[3].availability, DayAvailability::Locked);
    }

    #[test]
    fn distinguishes_an_unavailable_registry_from_an_empty_one() {
        let local = LocalProgress::default();

        let unknown = edition_progress_at(TODAY, 2024, None, &local);
        let empty = edition_progress_at(TODAY, 2024, Some(&[]), &local);

        assert_eq!(unknown.len(), 25);
        assert_eq!(unknown[24].availability, DayAvailability::Unlocked);
        assert_eq!(unknown[24].registration, SolverRegistration::Unknown);
        assert_eq!(empty[24].registration, SolverRegistration::Unregistered);
    }
}
