use thiserror::Error;

use super::calendar::{CalendarDate, DayAvailability};
use crate::client::inputs::has_input;
use crate::{ClientError, InputSource, InputStore};

#[derive(Debug, Default, Clone, Copy)]
pub struct FetchOptions {
    pub year: Option<usize>,
    pub day: Option<usize>,
    pub all: bool,
    pub force: bool,
}

#[derive(Debug)]
pub struct FetchReport {
    pub year: usize,
    pub day: usize,
    pub outcome: Result<InputSource, ClientError>,
}

#[derive(Debug, Error)]
pub enum FetchError {
    #[error("Invalid Advent of Code year: {0}")]
    InvalidYear(usize),

    #[error("Invalid Advent of Code day: {0}")]
    InvalidDay(usize),

    #[error("--all cannot be combined with --day")]
    AllConflict,

    #[error("--force cannot be combined with --all")]
    BulkForceNotAllowed,

    #[error("No puzzles are unlocked for {0}")]
    NoUnlockedPuzzles(usize),

    #[error("Puzzle {year} / Day {day:02} is not unlocked")]
    PuzzleLocked { year: usize, day: usize },

    #[error(
        "Downloading missing inputs with --all requires typed confirmation in an interactive terminal"
    )]
    BulkConfirmationRequired,

    #[error("Bulk input fetch cancelled. No HTTP request was sent")]
    BulkConfirmationDeclined,

    #[error("Cannot prompt for bulk input fetch confirmation")]
    BulkConfirmationPrompt(#[source] std::io::Error),

    #[error(transparent)]
    Client(#[from] ClientError),
}

impl FetchOptions {
    fn resolve(&self, today: CalendarDate) -> Result<Vec<(usize, usize)>, FetchError> {
        if self.all && self.force {
            return Err(FetchError::BulkForceNotAllowed);
        }

        if self.all && self.day.is_some() {
            return Err(FetchError::AllConflict);
        }

        let year = self.year.unwrap_or(today.year);

        if !(2015..=today.year).contains(&year) {
            return Err(FetchError::InvalidYear(year));
        }

        let unlocked = today.unlocked_days(year);

        if let Some(day) = self.day {
            match today.day_availability(year, day) {
                DayAvailability::OutsideEdition => return Err(FetchError::InvalidDay(day)),
                DayAvailability::Locked if unlocked > 0 => {
                    return Err(FetchError::PuzzleLocked { year, day });
                }
                DayAvailability::Locked | DayAvailability::Unlocked => {}
            }
        }

        if unlocked == 0 {
            return Err(FetchError::NoUnlockedPuzzles(year));
        }

        if self.all {
            return Ok((1..=unlocked).map(|day| (year, day)).collect());
        }

        Ok(vec![(year, self.day.unwrap_or(unlocked))])
    }
}

/// Fetches the requested puzzle inputs.
///
/// A bulk selection requires a locally verified account and uses cached inputs.
/// The CLI handles confirmation when a bulk selection includes missing inputs.
///
/// # Errors
///
/// Returns an error if the selection is invalid, the store cannot be opened, or
/// a bulk selection includes missing inputs.
pub fn execute(options: &FetchOptions) -> Result<Vec<FetchReport>, FetchError> {
    execute_with_confirmation(options, |_| Err(FetchError::BulkConfirmationRequired))
}

pub(crate) fn execute_with_confirmation(
    options: &FetchOptions,
    confirm: impl FnOnce(&[(usize, usize)]) -> Result<(), FetchError>,
) -> Result<Vec<FetchReport>, FetchError> {
    let days = options.resolve(CalendarDate::today())?;
    if options.all {
        return execute_bulk(&mut InputStore::for_bulk()?, &days, confirm);
    }

    let mut store = InputStore::global()?;
    Ok(days
        .into_iter()
        .map(|(year, day)| fetch_one(&mut store, year, day, options.force))
        .collect())
}

pub(crate) fn execute_bulk(
    store: &mut InputStore,
    days: &[(usize, usize)],
    confirm: impl FnOnce(&[(usize, usize)]) -> Result<(), FetchError>,
) -> Result<Vec<FetchReport>, FetchError> {
    let mut reports = Vec::with_capacity(days.len());
    let mut missing = Vec::new();
    for &(year, day) in days {
        if has_input(store.account_root(), year, day)? {
            reports.push(FetchReport {
                year,
                day,
                outcome: Ok(InputSource::Cached),
            });
        } else {
            missing.push((year, day));
        }
    }

    if let Some(&(year, day)) = missing.first() {
        confirm(&missing)?;
        reports.push(fetch_one(store, year, day, false));
        reports.extend(missing[1..].iter().map(|&(year, day)| FetchReport {
            year,
            day,
            outcome: Err(ClientError::BulkInputDeferred { year, day }),
        }));
        reports.sort_unstable_by_key(|report| (report.year, report.day));
    }
    Ok(reports)
}

fn fetch_one(store: &mut InputStore, year: usize, day: usize, force: bool) -> FetchReport {
    let outcome = if force {
        store.refresh(year, day)
    } else {
        store.get_with_source(year, day)
    }
    .map(|(_, source)| source);
    FetchReport { year, day, outcome }
}

#[cfg(test)]
mod tests;
