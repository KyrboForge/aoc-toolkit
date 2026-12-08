use std::fs;
use std::io::ErrorKind;
use std::num::NonZeroU64;
use std::path::Path;

use chrono::Utc;

use super::{CalendarHtmlError, StarSnapshot, StarStore, StarStoreError};
use crate::ClientError;
use crate::application::calendar::CalendarDate;
use crate::client::cache;
use crate::client::http::AocHttpClient;
use crate::client::session::{SessionStore, resolve_session};

const SYNC_INTERVAL_SECONDS: u64 = 15 * 60;

#[derive(Debug)]
pub enum StarSyncOutcome {
    Refreshed(StarSnapshot),
    Cached(StarSnapshot),
    Deferred {
        snapshot: StarSnapshot,
        retry_after_seconds: u64,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum StarSyncError {
    #[error("No puzzles are unlocked for Advent of Code {0}")]
    NoUnlockedPuzzles(usize),

    #[error("Cannot determine the current Unix timestamp")]
    InvalidClock,

    #[error("Invalid last calendar sync attempt timestamp")]
    InvalidAttemptTimestamp,

    #[error(
        "Calendar sync for {year} is in local cooldown and no snapshot is available. Retry in {retry_after_seconds}s. Previous failure: {previous_failure}"
    )]
    Throttled {
        year: usize,
        retry_after_seconds: u64,
        previous_failure: &'static str,
    },

    #[error(transparent)]
    Client(#[from] ClientError),

    #[error(transparent)]
    Calendar(#[from] CalendarHtmlError),

    #[error(transparent)]
    Store(#[from] StarStoreError),
}

/// Refreshes verified stars for the effective account and selected edition.
///
/// A recent attempt can return the previously saved snapshot without a
/// calendar request.
///
/// # Errors
///
/// Returns an error if the session, calendar, or snapshot cannot be verified,
/// or if a refresh is throttled and no cached snapshot is available.
pub fn sync_stars(year: usize) -> Result<StarSyncOutcome, StarSyncError> {
    let unlocked_days = CalendarDate::today().unlocked_days(year);
    if unlocked_days == 0 {
        return Err(StarSyncError::NoUnlockedPuzzles(year));
    }

    let (session, _) = resolve_session()?.ok_or(ClientError::MissingSession)?;
    let root = cache::root()?;
    let client = AocHttpClient::new()?;
    let account_id = if let Some(account_id) = SessionStore::known_account(&root, &session)? {
        account_id
    } else {
        let account_id = client.verify_session_at(&root, &session)?;
        SessionStore::remember_account_at(&root, &session, account_id)?;
        account_id
    };
    let account_id = NonZeroU64::new(account_id).ok_or(ClientError::AccountIdentityUnavailable)?;
    let store = StarStore::at_cache_root(&root);

    let mut outcome = sync_snapshot(&store, account_id, year, unix_timestamp()?, || {
        let document = client.fetch_calendar_at(&root, year, &session)?;
        Ok(StarSnapshot::from_calendar_html(
            &document,
            year,
            unlocked_days,
            unix_timestamp()?,
        )?)
    })?;
    let snapshot = match &mut outcome {
        StarSyncOutcome::Refreshed(snapshot)
        | StarSyncOutcome::Cached(snapshot)
        | StarSyncOutcome::Deferred { snapshot, .. } => snapshot,
    };
    store
        .with_global_submissions()
        .apply_confirmed(account_id, snapshot);
    Ok(outcome)
}

/// Loads the saved snapshot for the effective account without network access.
///
/// A missing session or an unknown local account binding returns no snapshot.
///
/// # Errors
///
/// Returns an error if session resolution, the account binding, or the
/// stored snapshot cannot be read.
pub fn cached_stars(year: usize) -> Result<Option<StarSnapshot>, StarSyncError> {
    let Some((session, _)) = resolve_session()? else {
        return Ok(None);
    };

    let root = cache::root()?;
    let Some(account_id) = SessionStore::known_account(&root, &session)? else {
        return Ok(None);
    };
    let account_id = NonZeroU64::new(account_id).ok_or(ClientError::AccountIdentityUnavailable)?;

    Ok(StarStore::at_cache_root(&root)
        .with_global_submissions()
        .load(account_id, year)?)
}

fn unix_timestamp() -> Result<u64, StarSyncError> {
    u64::try_from(Utc::now().timestamp()).map_err(|_| StarSyncError::InvalidClock)
}

// Persist only a fixed diagnostic category, never an HTTP body, token, or error chain.
fn failure_category(error: &StarSyncError) -> &'static str {
    match error {
        StarSyncError::Client(ClientError::RateLimited) => "Advent of Code rate limit",
        StarSyncError::Calendar(_) => "Calendar validation failed",
        StarSyncError::Client(_) => "Client request failed",
        StarSyncError::Store(_) => "Snapshot storage failed",
        _ => "Sync failed",
    }
}

fn previous_failure(path: &Path, last_attempt: u64) -> &'static str {
    let Ok(value) = fs::read_to_string(path) else {
        return "Unavailable";
    };
    let Some((timestamp, category)) = value.split_once('\n') else {
        return "Unavailable";
    };
    if timestamp.parse::<u64>().ok() != Some(last_attempt) {
        return "Unavailable";
    }

    match category {
        "Advent of Code rate limit" => "Advent of Code rate limit",
        "Calendar validation failed" => "Calendar validation failed",
        "Client request failed" => "Client request failed",
        "Snapshot storage failed" => "Snapshot storage failed",
        "Sync failed" => "Sync failed",
        _ => "Unavailable",
    }
}

fn sync_snapshot(
    store: &StarStore,
    account_id: NonZeroU64,
    year: usize,
    now: u64,
    fetch: impl FnOnce() -> Result<StarSnapshot, StarSyncError>,
) -> Result<StarSyncOutcome, StarSyncError> {
    let path = store.snapshot_path(account_id, year);
    let attempt_path = path.with_extension("attempt");
    let failure_path = path.with_extension("attempt.failure");

    let _guard = cache::lock(&path.with_extension("sync.lock"))?;

    if let Some(snapshot) = store.load_calendar(account_id, year)?
        && snapshot.is_complete()
    {
        return Ok(StarSyncOutcome::Cached(snapshot));
    }
    match fs::read_to_string(&attempt_path) {
        Ok(value) => {
            let last_attempt = value
                .trim()
                .parse::<u64>()
                .map_err(|_| StarSyncError::InvalidAttemptTimestamp)?;

            let elapsed = now.saturating_sub(last_attempt);
            if elapsed < SYNC_INTERVAL_SECONDS {
                if let Some(snapshot) = store.load_calendar(account_id, year)? {
                    return Ok(StarSyncOutcome::Cached(snapshot));
                }

                return Err(StarSyncError::Throttled {
                    year,
                    retry_after_seconds: SYNC_INTERVAL_SECONDS - elapsed,
                    previous_failure: previous_failure(&failure_path, last_attempt),
                });
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(source) => {
            return Err(StarStoreError::Read {
                path: attempt_path,
                source,
            }
            .into());
        }
    }

    let result = fetch();

    if let Err(StarSyncError::Client(ClientError::RequestDeferred {
        retry_after_seconds,
    })) = &result
    {
        if let Some(snapshot) = store.load_calendar(account_id, year)? {
            return Ok(StarSyncOutcome::Deferred {
                snapshot,
                retry_after_seconds: *retry_after_seconds,
            });
        }

        return result.map(StarSyncOutcome::Refreshed);
    }

    cache::store(&attempt_path, &now.to_string())?;

    let result = result.and_then(|snapshot| {
        store.save(account_id, &snapshot)?;
        Ok(snapshot)
    });

    match result {
        Ok(snapshot) => Ok(StarSyncOutcome::Refreshed(snapshot)),
        Err(error) => {
            // Diagnostics are optional: preserve the original error and the
            // already-persisted cooldown if recording the category fails.
            let category = failure_category(&error);
            let _ = cache::store(&failure_path, &format!("{now}\n{category}"));
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use tempfile::tempdir;

    use super::{StarSyncError, StarSyncOutcome, sync_snapshot};
    use crate::ClientError;
    use crate::application::progress::{CalendarHtmlError, StarSnapshot, StarStore, VerifiedStar};
    use crate::client::cache;

    #[test]
    fn reuses_the_snapshot_during_the_refresh_interval() {
        let root = tempdir().unwrap();
        let store = StarStore::at_cache_root(root.path());
        let account = NonZeroU64::new(123).unwrap();

        let outcome = sync_snapshot(&store, account, 2025, 1_000, || {
            Ok(StarSnapshot::new(2025, 1_000, vec![1]).unwrap())
        })
        .unwrap();
        assert!(matches!(outcome, StarSyncOutcome::Refreshed(_)));

        let outcome = sync_snapshot(&store, account, 2025, 1_899, || {
            panic!("Throttled sync must not fetch the calendar");
        })
        .unwrap();

        let StarSyncOutcome::Cached(snapshot) = outcome else {
            panic!("Expected a cached snapshot");
        };
        assert_eq!(snapshot.star(1, 1), VerifiedStar::Earned);
        assert_eq!(snapshot.synced_at_unix_seconds(), 1_000);
    }

    #[test]
    fn failed_first_sync_reports_cooldown_and_recovers_at_expiry() {
        let root = tempdir().unwrap();
        let store = StarStore::at_cache_root(root.path());
        let account = NonZeroU64::new(123).unwrap();

        let result = sync_snapshot(&store, account, 2023, 1_000, || {
            Err(CalendarHtmlError::InvalidCalendar.into())
        });
        assert!(matches!(
            result,
            Err(StarSyncError::Calendar(CalendarHtmlError::InvalidCalendar)),
        ));
        assert_eq!(store.load(account, 2023).unwrap(), None);

        let error = sync_snapshot(&store, account, 2023, 1_001, || {
            panic!("Cooldown must not fetch the calendar");
        })
        .unwrap_err();
        assert!(matches!(
            error,
            StarSyncError::Throttled {
                year: 2023,
                retry_after_seconds: 899,
                previous_failure: "Calendar validation failed",
            },
        ));
        assert!(error.to_string().contains("local cooldown"));

        let outcome = sync_snapshot(&store, account, 2023, 1_900, || {
            Ok(StarSnapshot::new(2023, 1_900, vec![1; 25]).unwrap())
        })
        .unwrap();
        assert!(matches!(outcome, StarSyncOutcome::Refreshed(_)));
    }

    #[test]
    fn distinguishes_server_rate_limit_from_local_cooldown() {
        let root = tempdir().unwrap();
        let store = StarStore::at_cache_root(root.path());
        let account = NonZeroU64::new(123).unwrap();

        let result = sync_snapshot(&store, account, 2022, 1_000, || {
            Err(ClientError::RateLimited.into())
        });
        assert!(matches!(
            result,
            Err(StarSyncError::Client(ClientError::RateLimited)),
        ));

        let result = sync_snapshot(&store, account, 2022, 1_899, || {
            panic!("Cooldown must not fetch the calendar");
        });
        assert!(matches!(
            result,
            Err(StarSyncError::Throttled {
                year: 2022,
                retry_after_seconds: 1,
                previous_failure: "Advent of Code rate limit",
            }),
        ));
    }

    #[test]
    fn legacy_attempts_and_invalid_diagnostics_keep_the_cooldown() {
        let root = tempdir().unwrap();
        let store = StarStore::at_cache_root(root.path());
        let account = NonZeroU64::new(123).unwrap();
        let path = store.snapshot_path(account, 2023);
        cache::store(&path.with_extension("attempt"), "1000").unwrap();

        for diagnostic in [
            None,
            Some("999\nCalendar validation failed"),
            Some("1000\nunknown"),
        ] {
            if let Some(value) = diagnostic {
                cache::store(&path.with_extension("attempt.failure"), value).unwrap();
            }
            let result = sync_snapshot(&store, account, 2023, 1_001, || {
                panic!("Cooldown must not fetch the calendar");
            });
            assert!(matches!(
                result,
                Err(StarSyncError::Throttled {
                    year: 2023,
                    retry_after_seconds: 899,
                    previous_failure: "Unavailable",
                }),
            ));
        }
    }

    #[test]
    fn cooldown_and_failure_diagnostics_are_isolated_by_account_and_year() {
        let root = tempdir().unwrap();
        let store = StarStore::at_cache_root(root.path());
        let account = NonZeroU64::new(123).unwrap();
        let other = NonZeroU64::new(456).unwrap();

        let result = sync_snapshot(&store, account, 2022, 1_000, || {
            Err(CalendarHtmlError::InvalidCalendar.into())
        });
        assert!(result.is_err());

        for (account, year) in [(account, 2023), (other, 2022)] {
            let outcome = sync_snapshot(&store, account, year, 1_001, || {
                Ok(StarSnapshot::new(year, 1_001, vec![0; 25]).unwrap())
            })
            .unwrap();
            assert!(matches!(outcome, StarSyncOutcome::Refreshed(_)));
        }
        assert_eq!(store.load(account, 2022).unwrap(), None);
    }

    #[test]
    fn failed_refresh_preserves_the_snapshot_and_throttles_retries() {
        let root = tempdir().unwrap();
        let store = StarStore::at_cache_root(root.path());
        let account = NonZeroU64::new(123).unwrap();

        let previous = StarSnapshot::new(2025, 1_000, vec![2]).unwrap();
        store.save(account, &previous).unwrap();

        let result = sync_snapshot(&store, account, 2025, 1_900, || {
            Err(ClientError::RateLimited.into())
        });
        assert!(matches!(
            result,
            Err(StarSyncError::Client(ClientError::RateLimited)),
        ));
        assert_eq!(store.load(account, 2025).unwrap(), Some(previous));

        let result = sync_snapshot(&store, account, 2025, 1_901, || {
            panic!("A failed request must still throttle retries");
        });
        assert!(matches!(result, Ok(StarSyncOutcome::Cached(_))));
    }

    #[test]
    fn deferred_refresh_returns_cached_snapshot() {
        let root = tempdir().unwrap();
        let store = StarStore::at_cache_root(root.path());
        let account = NonZeroU64::new(123).unwrap();
        let previous = StarSnapshot::new(2025, 1_000, vec![2]).unwrap();
        store.save(account, &previous).unwrap();

        let outcome = sync_snapshot(&store, account, 2025, 2_000, || {
            Err(ClientError::RequestDeferred {
                retry_after_seconds: 45,
            }
            .into())
        })
        .unwrap();

        let StarSyncOutcome::Deferred {
            snapshot,
            retry_after_seconds,
        } = outcome
        else {
            panic!("Expected deferred refresh");
        };

        assert_eq!(snapshot, previous);
        assert_eq!(retry_after_seconds, 45);

        let path = store.snapshot_path(account, 2025);
        assert!(!path.with_extension("attempt").exists());
        assert!(!path.with_extension("attempt.failure").exists());
    }

    #[test]
    fn deferred_refresh_without_snapshot_returns_error() {
        let root = tempdir().unwrap();
        let store = StarStore::at_cache_root(root.path());
        let account = NonZeroU64::new(123).unwrap();

        let result = sync_snapshot(&store, account, 2025, 1_000, || {
            Err(ClientError::RequestDeferred {
                retry_after_seconds: 30,
            }
            .into())
        });

        assert!(matches!(
            result,
            Err(StarSyncError::Client(ClientError::RequestDeferred {
                retry_after_seconds: 30,
            })),
        ));

        let path = store.snapshot_path(account, 2025);
        assert!(!path.exists());
        assert!(!path.with_extension("attempt").exists());
        assert!(!path.with_extension("attempt.failure").exists());
    }

    #[test]
    fn completed_edition_reuses_snapshot_indefinitely() {
        let root = tempdir().unwrap();
        let store = StarStore::at_cache_root(root.path());
        let account = NonZeroU64::new(123).unwrap();
        let previous = StarSnapshot::new(2025, 1_000, vec![2; 12]).unwrap();
        store.save(account, &previous).unwrap();

        let result = sync_snapshot(&store, account, 2025, 1_000_000, || {
            panic!("Completed edition must not be refreshed")
        })
        .unwrap();

        let StarSyncOutcome::Cached(snapshot) = result else {
            panic!("Expected cached completed edition");
        };

        assert_eq!(snapshot, previous);
    }
}
