use std::fs;
use std::path::Path;

const NEGATIVE_TTL_SECONDS: u64 = 5 * 60;

pub(super) fn retry_after(path: &Path, now: u64, year: usize, day: usize) -> Option<u64> {
    // A marker from the future (clock skew) is treated as written now so it still defers.
    let written = fs::read_to_string(path).ok()?.parse::<u64>().ok()?.min(now);

    let unlock = unlock_at(year, day)?;
    let mut expires = written.saturating_add(NEGATIVE_TTL_SECONDS);
    if written < unlock {
        expires = expires.min(unlock);
    }
    expires.checked_sub(now).filter(|seconds| *seconds > 0)
}

fn unlock_at(year: usize, day: usize) -> Option<u64> {
    if !(2015..=9999).contains(&year) || !(1..=25).contains(&day) {
        return None;
    }
    let year = u64::try_from(year).ok()?;
    let day = u64::try_from(day).ok()?;
    let days_through_year = |year: u64| 365 * year + year / 4 - year / 100 + year / 400;
    // Count from 1970-01-01 through November. December unlocks at 05:00 UTC.
    let days_before_december = days_through_year(year) - days_through_year(1969) - 31;
    Some((days_before_december + day - 1) * 86_400 + 5 * 3_600)
}
