use super::*;

fn december(year: usize, day: usize) -> CalendarDate {
    CalendarDate {
        year,
        month: 12,
        day,
    }
}

#[test]
fn defaults_to_latest_unlocked_puzzle() {
    let options = FetchOptions::default();

    assert_eq!(options.resolve(december(2026, 5)).unwrap(), vec![(2026, 5)],);
}

#[test]
fn defaults_to_final_day_after_event() {
    let options = FetchOptions::default();

    assert_eq!(
        options.resolve(december(2026, 24)).unwrap(),
        vec![(2026, 12)],
    );
}

#[test]
fn resolves_complete_historical_edition() {
    let options = FetchOptions {
        year: Some(2024),
        all: true,
        ..Default::default()
    };

    let days = options.resolve(december(2026, 1)).unwrap();

    assert_eq!(days.len(), 25);
    assert_eq!(days.first(), Some(&(2024, 1)));
    assert_eq!(days.last(), Some(&(2024, 25)));
}

#[test]
fn resolves_shortened_edition() {
    let options = FetchOptions {
        year: Some(2025),
        all: true,
        ..Default::default()
    };

    let days = options.resolve(december(2026, 1)).unwrap();

    assert_eq!(days.len(), 12);
    assert_eq!(days.last(), Some(&(2025, 12)));
}

#[test]
fn only_selects_unlocked_days() {
    let options = FetchOptions {
        all: true,
        ..Default::default()
    };

    let days = options.resolve(december(2026, 3)).unwrap();

    assert_eq!(days, vec![(2026, 1), (2026, 2), (2026, 3)],);
}

#[test]
fn rejects_locked_day() {
    let options = FetchOptions {
        day: Some(5),
        ..Default::default()
    };

    assert!(matches!(
        options.resolve(december(2026, 3)),
        Err(FetchError::PuzzleLocked { year: 2026, day: 5 }),
    ));
}

#[test]
fn rejects_future_edition() {
    let options = FetchOptions {
        year: Some(2027),
        ..Default::default()
    };

    assert!(matches!(
        options.resolve(december(2026, 1)),
        Err(FetchError::InvalidYear(2027)),
    ));
}

#[test]
fn rejects_day_outside_edition() {
    let options = FetchOptions {
        day: Some(13),
        ..Default::default()
    };

    assert!(matches!(
        options.resolve(december(2026, 15)),
        Err(FetchError::InvalidDay(13)),
    ));
}

#[test]
fn rejects_current_edition_before_december() {
    let today = CalendarDate {
        year: 2026,
        month: 11,
        day: 30,
    };

    assert!(matches!(
        FetchOptions::default().resolve(today),
        Err(FetchError::NoUnlockedPuzzles(2026)),
    ));
}

#[test]
fn rejects_conflicting_options() {
    let options = FetchOptions {
        day: Some(1),
        all: true,
        ..Default::default()
    };

    assert!(matches!(
        options.resolve(december(2026, 5)),
        Err(FetchError::AllConflict),
    ));
}

#[test]
fn rejects_forced_bulk_fetch() {
    let options = FetchOptions {
        all: true,
        force: true,
        ..Default::default()
    };

    assert!(matches!(
        options.resolve(december(2026, 5)),
        Err(FetchError::BulkForceNotAllowed),
    ));
}
