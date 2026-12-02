use std::fmt::Write as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SECONDS_PER_DAY: i64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UtcComponents {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millis: u16,
}

impl UtcComponents {
    pub(crate) fn now() -> Self {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO);
        Self::from_unix_millis(u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
    }

    pub(crate) fn from_unix_millis(unix_millis: u64) -> Self {
        let total_secs = i64::try_from(unix_millis / 1_000).unwrap_or(i64::MAX);
        let millis = u16::try_from(unix_millis % 1_000).expect("millis < 1000");
        let days = total_secs.div_euclid(SECONDS_PER_DAY);
        let secs_of_day = u32::try_from(total_secs.rem_euclid(SECONDS_PER_DAY))
            .expect("seconds of day fits in u32");

        let (year, month, day) = days_to_civil(days);
        let hour = u8::try_from(secs_of_day / 3_600).expect("hour < 24");
        let minute = u8::try_from((secs_of_day % 3_600) / 60).expect("minute < 60");
        let second = u8::try_from(secs_of_day % 60).expect("second < 60");

        let clamped_year = u16::try_from(year.clamp(1970, 9999)).expect("clamped year fits u16");
        Self {
            year: clamped_year,
            month,
            day,
            hour,
            minute,
            second,
            millis,
        }
    }

    pub(crate) fn format_rfc3339(self) -> String {
        let mut out = String::with_capacity(24);
        let _ = write!(
            out,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.millis
        );
        out
    }

    pub(crate) fn format_compact_utc(self) -> String {
        let mut out = String::with_capacity(20);
        let _ = write!(
            out,
            "{:04}{:02}{:02}T{:02}{:02}{:02}{:03}Z",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.millis
        );
        out
    }
}

pub(crate) const fn is_leap_year(year: u16) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

pub(crate) const fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

pub(crate) fn is_valid_calendar_hms(
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> bool {
    (1970..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60
}

/// Parses a strict UTC RFC 3339 timestamp (`YYYY-MM-DDTHH:MM:SS[.f{1,9}](Z|+00:00|-00:00)`)
/// into nanoseconds since `1970-01-01T00:00:00Z`.
pub(crate) fn parse_rfc3339_utc_nanos(input: &str) -> Option<u128> {
    let bytes = input.as_bytes();
    if bytes.len() < 20 {
        return None;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }

    let year = parse_u16(&bytes[0..4])?;
    let month = parse_u8(&bytes[5..7])?;
    let day = parse_u8(&bytes[8..10])?;
    let hour = parse_u8(&bytes[11..13])?;
    let minute = parse_u8(&bytes[14..16])?;
    let second = parse_u8(&bytes[17..19])?;

    if !is_valid_calendar_hms(year, month, day, hour, minute, second) {
        return None;
    }

    let mut rest = &bytes[19..];
    let mut nanos: u32 = 0;
    if let Some(after_dot) = rest.strip_prefix(b".") {
        let frac_len = after_dot
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if !(1..=9).contains(&frac_len) {
            return None;
        }
        let mut scale = 100_000_000_u32;
        for &digit in &after_dot[..frac_len] {
            nanos += u32::from(digit - b'0') * scale;
            scale /= 10;
        }
        rest = &after_dot[frac_len..];
    }

    if !matches!(rest, b"Z" | b"+00:00" | b"-00:00") {
        return None;
    }

    let days = civil_to_days(i32::from(year), month, day);
    let secs_of_day = i64::from(hour) * 3_600 + i64::from(minute) * 60 + i64::from(second);
    let total_secs = days
        .checked_mul(SECONDS_PER_DAY)?
        .checked_add(secs_of_day)?;
    let total_secs = u64::try_from(total_secs).ok()?;

    Some(u128::from(total_secs) * 1_000_000_000 + u128::from(nanos))
}

pub(crate) fn parse_ascii_digits_u16(bytes: &[u8]) -> Option<u16> {
    parse_u16(bytes)
}

pub(crate) fn parse_ascii_digits_u8(bytes: &[u8]) -> Option<u8> {
    parse_u8(bytes)
}

fn parse_u16(bytes: &[u8]) -> Option<u16> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut value: u16 = 0;
    for &byte in bytes {
        value = value.checked_mul(10)?.checked_add(u16::from(byte - b'0'))?;
    }
    Some(value)
}

fn parse_u8(bytes: &[u8]) -> Option<u8> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut value: u8 = 0;
    for &byte in bytes {
        value = value.checked_mul(10)?.checked_add(byte - b'0')?;
    }
    Some(value)
}

// Howard Hinnant's civil-from-days algorithm (proleptic Gregorian calendar).
fn days_to_civil(days_since_epoch: i64) -> (i64, u8, u8) {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = u64::try_from(z.rem_euclid(146_097)).expect("rem_euclid is non-negative");
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).expect("yoe < 400") + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = u8::try_from(doy - (153 * mp + 2) / 5 + 1).expect("day in 1..=31");
    let month = u8::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).expect("month in 1..=12");
    let year = y + i64::from(month <= 2);
    (year, month, day)
}

// Howard Hinnant's days-from-civil algorithm.
fn civil_to_days(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = u64::try_from(y.rem_euclid(400)).expect("rem_euclid is non-negative");
    let m = u64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + u64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let doe = i64::try_from(doe).expect("doe < 146097");
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_and_known_dates_round_trip() {
        let epoch = UtcComponents::from_unix_millis(0);
        assert_eq!(epoch.format_rfc3339(), "1970-01-01T00:00:00.000Z");
        assert_eq!(epoch.format_compact_utc(), "19700101T000000000Z");
        assert_eq!(parse_rfc3339_utc_nanos(&epoch.format_rfc3339()), Some(0));

        for (year, month, day) in [
            (1970, 1, 1),
            (1999, 12, 31),
            (2000, 2, 29),
            (2024, 2, 29),
            (2026, 12, 2),
            (2100, 2, 28),
            (9999, 12, 31),
        ] {
            let days = civil_to_days(year, month, day);
            let (rt_year, rt_month, rt_day) = days_to_civil(days);
            assert_eq!((rt_year, rt_month, rt_day), (i64::from(year), month, day));
        }
    }

    #[test]
    fn parses_valid_utc_rfc3339_and_rejects_invalid_timestamps() {
        let a = parse_rfc3339_utc_nanos("2026-12-02T00:37:10Z").unwrap();
        let b = parse_rfc3339_utc_nanos("2026-12-02T00:37:10.000Z").unwrap();
        let c = parse_rfc3339_utc_nanos("2026-12-02T00:37:10.5Z").unwrap();
        let d = parse_rfc3339_utc_nanos("2026-12-02T00:37:10+00:00").unwrap();
        assert_eq!(a, b);
        assert_eq!(a, d);
        assert_eq!(c - a, 500_000_000);

        for invalid in [
            "",
            "2026-12-02",
            "1969-12-31T23:59:59Z",
            "2025-02-29T00:00:00Z",
            "2100-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-12-32T00:00:00Z",
            "2026-12-02T24:00:00Z",
            "2026-12-02T00:60:00Z",
            "2026-12-02T00:00:60Z",
            "2026-12-02T00:00:00+02:00",
            "2026-12-02T00:00:00.Z",
            "2026-12-02T00:00:00.1234567890Z",
            "2026-12-02t00:00:00z",
            "2026-12-02T00:00:00Z\n",
        ] {
            assert_eq!(parse_rfc3339_utc_nanos(invalid), None, "for {invalid:?}");
        }
    }
}
