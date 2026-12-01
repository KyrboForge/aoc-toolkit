use chrono::Utc;

use super::{CalendarHtmlError, StarSnapshot};
use crate::ClientError;
use crate::application::calendar::CalendarDate;
use crate::client::{cache, http::AocHttpClient};

#[derive(Debug, thiserror::Error)]
pub enum StarFetchError {
    #[error("No puzzles are unlocked for Advent of Code {0}")]
    NoUnlockedPuzzles(usize),

    #[error("Cannot determine the current Unix timestamp")]
    InvalidClock,

    #[error(transparent)]
    Client(#[from] ClientError),

    #[error(transparent)]
    Calendar(#[from] CalendarHtmlError),
}

/// Fetches a signed-in edition calendar and validates its star snapshot.
///
/// # Errors
///
/// Returns an error if no puzzle has unlocked, the calendar cannot be
/// fetched with the supplied session, or the response is invalid.
pub fn fetch_star_snapshot(year: usize, session: &str) -> Result<StarSnapshot, StarFetchError> {
    let unlocked_days = CalendarDate::today().unlocked_days(year);
    if unlocked_days == 0 {
        return Err(StarFetchError::NoUnlockedPuzzles(year));
    }

    let root = cache::root()?;
    let document = AocHttpClient::new()?.fetch_calendar_at(&root, year, session)?;
    let timestamp =
        u64::try_from(Utc::now().timestamp()).map_err(|_| StarFetchError::InvalidClock)?;

    Ok(StarSnapshot::from_calendar_html(
        &document,
        year,
        unlocked_days,
        timestamp,
    )?)
}
