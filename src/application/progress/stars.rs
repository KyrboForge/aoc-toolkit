use std::fs;
use std::io::ErrorKind;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ClientError;
use crate::application::calendar::CalendarDate;
use crate::application::submission::{SubmissionStore, SubmissionStoreError};
use crate::client::cache;
use crate::client::error::redact_cache_paths;

const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifiedStar {
    Unknown,
    Missing,
    Earned,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StarSnapshot {
    schema_version: u32,
    year: usize,
    synced_at_unix_seconds: Option<u64>,
    stars_by_day: Vec<u8>,
    #[serde(skip)]
    confirmed: Vec<(usize, u8)>,
    #[serde(skip)]
    confirmations_unavailable: bool,
}

impl StarSnapshot {
    /// Creates a snapshot for consecutive days starting with day one.
    ///
    /// # Errors
    ///
    /// Returns an error if the edition or star counts are invalid.
    pub fn new(
        year: usize,
        synced_at_unix_seconds: u64,
        stars_by_day: Vec<u8>,
    ) -> Result<Self, StarStoreError> {
        let snapshot = Self {
            schema_version: SCHEMA_VERSION,
            year,
            synced_at_unix_seconds: Some(synced_at_unix_seconds),
            stars_by_day,
            confirmed: Vec::new(),
            confirmations_unavailable: false,
        };
        snapshot.validate(year)?;
        Ok(snapshot)
    }

    pub(super) fn year(&self) -> usize {
        self.year
    }

    /// Returns zero when only local submission confirmations are available.
    #[must_use]
    pub fn synced_at_unix_seconds(&self) -> u64 {
        self.synced_at_unix_seconds.unwrap_or_default()
    }

    pub(super) fn calendar_synced_at(&self) -> Option<u64> {
        self.synced_at_unix_seconds
    }

    pub(super) fn confirmed(&self) -> &[(usize, u8)] {
        &self.confirmed
    }

    /// Returns whether local submission confirmations could not be read.
    #[must_use]
    pub fn confirmations_unavailable(&self) -> bool {
        self.confirmations_unavailable
    }

    #[cfg(all(test, feature = "tui"))]
    pub(crate) fn without_confirmations(mut self) -> Self {
        self.set_confirmed(None);
        self
    }

    fn set_confirmed(&mut self, confirmed: Option<Vec<(usize, u8)>>) {
        self.confirmations_unavailable = confirmed.is_none();
        self.confirmed = confirmed.unwrap_or_default();
    }

    #[must_use]
    pub fn star(&self, day: usize, part: u8) -> VerifiedStar {
        if self.confirmed.contains(&(day, part)) {
            VerifiedStar::Earned
        } else {
            self.calendar_star(day, part)
        }
    }

    pub(super) fn calendar_star(&self, day: usize, part: u8) -> VerifiedStar {
        if !(1..=2).contains(&part) {
            return VerifiedStar::Unknown;
        }

        let Some(count) = day
            .checked_sub(1)
            .and_then(|index| self.stars_by_day.get(index))
        else {
            return VerifiedStar::Unknown;
        };

        if part <= *count {
            VerifiedStar::Earned
        } else if self.confirmations_unavailable {
            VerifiedStar::Unknown
        } else {
            VerifiedStar::Missing
        }
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        !self.confirmations_unavailable
            && self.stars_by_day.len() == CalendarDate::edition_days(self.year)
            && self.stars_by_day.iter().all(|&count| count == 2)
    }

    fn validate(&self, year: usize) -> Result<(), StarStoreError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(StarStoreError::UnsupportedVersion(self.schema_version));
        }

        if self.synced_at_unix_seconds.is_none()
            || self.year != year
            || !(2015..=9999).contains(&year)
            || self.stars_by_day.len() > CalendarDate::edition_days(year)
            || self.stars_by_day.iter().any(|&count| count > 2)
        {
            return Err(StarStoreError::InvalidSnapshot);
        }

        Ok(())
    }
}

pub struct StarStore {
    root: PathBuf,
    submissions: Option<Result<SubmissionStore, SubmissionStoreError>>,
}

#[derive(Debug, thiserror::Error)]
pub enum StarStoreError {
    #[error(transparent)]
    Cache(#[from] ClientError),

    #[error(
        "Cannot read star snapshot at {}: {source}",
        redact_cache_paths(&.path.to_string_lossy())
    )]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Invalid star snapshot JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Unsupported star snapshot schema version: {0}")]
    UnsupportedVersion(u32),

    #[error("Invalid star snapshot edition or star counts")]
    InvalidSnapshot,
    #[error("Local submission confirmations could not be read")]
    SubmissionConfirmationsUnavailable,
}

impl StarStore {
    /// Opens the global star snapshot store.
    ///
    /// # Errors
    ///
    /// Returns an error if the toolkit cache directory cannot be resolved.
    pub fn global() -> Result<Self, StarStoreError> {
        Ok(Self::at_cache_root(&cache::root()?).with_global_submissions())
    }

    pub(crate) fn at_cache_root(root: &Path) -> Self {
        Self {
            root: root.join("stars"),
            submissions: None,
        }
    }

    pub(super) fn with_global_submissions(mut self) -> Self {
        self.submissions = Some(SubmissionStore::global());
        self
    }

    #[cfg(test)]
    pub(crate) fn with_submissions(mut self, store: SubmissionStore) -> Self {
        self.submissions = Some(Ok(store));
        self
    }

    pub(super) fn with_confirmed(
        &self,
        account_id: NonZeroU64,
        year: usize,
        snapshot: Option<StarSnapshot>,
    ) -> Option<StarSnapshot> {
        let confirmed = self.confirmed(account_id, year);
        if confirmed.as_ref().is_some_and(Vec::is_empty) {
            return snapshot;
        }
        let mut snapshot = snapshot.unwrap_or_else(|| StarSnapshot {
            schema_version: SCHEMA_VERSION,
            year,
            synced_at_unix_seconds: None,
            stars_by_day: Vec::new(),
            confirmed: Vec::new(),
            confirmations_unavailable: false,
        });
        snapshot.set_confirmed(confirmed);
        Some(snapshot)
    }

    pub(super) fn apply_confirmed(&self, account_id: NonZeroU64, snapshot: &mut StarSnapshot) {
        snapshot.set_confirmed(self.confirmed(account_id, snapshot.year));
    }

    fn confirmed(&self, account_id: NonZeroU64, year: usize) -> Option<Vec<(usize, u8)>> {
        match &self.submissions {
            None => Some(Vec::new()),
            Some(Ok(store)) => store.confirmed(account_id, year).ok(),
            Some(Err(_)) => None,
        }
    }

    /// Loads the last successful calendar snapshot and overlays saved confirmations.
    ///
    /// # Errors
    ///
    /// Returns an error if an existing snapshot cannot be read or validated.
    pub fn load(
        &self,
        account_id: NonZeroU64,
        year: usize,
    ) -> Result<Option<StarSnapshot>, StarStoreError> {
        let snapshot = self.load_calendar(account_id, year)?;
        Ok(self.with_confirmed(account_id, year, snapshot))
    }

    pub(super) fn load_calendar(
        &self,
        account_id: NonZeroU64,
        year: usize,
    ) -> Result<Option<StarSnapshot>, StarStoreError> {
        #[derive(Deserialize)]
        struct Header {
            schema_version: u32,
        }

        let path = self.snapshot_path(account_id, year);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(StarStoreError::Read { path, source }),
        };

        let header: Header = serde_json::from_slice(&bytes)?;
        if header.schema_version != SCHEMA_VERSION {
            return Err(StarStoreError::UnsupportedVersion(header.schema_version));
        }

        let snapshot: StarSnapshot = serde_json::from_slice(&bytes)?;
        snapshot.validate(year)?;
        Ok(Some(snapshot))
    }

    /// Atomically replaces the stored snapshot for a verified account and edition.
    ///
    /// # Errors
    ///
    /// Returns an error if the snapshot cannot be validated, encoded, or saved.
    pub fn save(
        &self,
        account_id: NonZeroU64,
        snapshot: &StarSnapshot,
    ) -> Result<(), StarStoreError> {
        snapshot.validate(snapshot.year)?;
        let json = serde_json::to_string_pretty(snapshot)?;
        cache::store(&self.snapshot_path(account_id, snapshot.year), &json)?;
        Ok(())
    }

    pub(super) fn snapshot_path(&self, account_id: NonZeroU64, year: usize) -> PathBuf {
        Path::new(&self.root)
            .join(account_id.to_string())
            .join(format!("{year}.json"))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::num::NonZeroU64;

    use tempfile::tempdir;

    use super::{StarSnapshot, StarStore, StarStoreError, VerifiedStar};

    #[test]
    fn read_error_redacts_account_id() {
        let directory = tempdir().unwrap();
        let store = StarStore::at_cache_root(directory.path());
        let account = NonZeroU64::new(90_123_456).unwrap();
        fs::create_dir_all(store.snapshot_path(account, 2025)).unwrap();
        let rendered = store.load(account, 2025).unwrap_err().to_string();
        assert!(
            rendered.starts_with("Cannot read star snapshot"),
            "{rendered}"
        );
        assert!(!rendered.contains("90123456"), "{rendered}");
    }

    #[test]
    fn distinguishes_earned_missing_and_unknown_stars() {
        let snapshot = StarSnapshot::new(2025, 100, vec![2, 0, 1]).unwrap();

        assert_eq!(snapshot.star(1, 2), VerifiedStar::Earned);
        assert_eq!(snapshot.star(2, 1), VerifiedStar::Missing);
        assert_eq!(snapshot.star(3, 1), VerifiedStar::Earned);
        assert_eq!(snapshot.star(3, 2), VerifiedStar::Missing);
        assert_eq!(snapshot.star(4, 1), VerifiedStar::Unknown);
        assert_eq!(snapshot.synced_at_unix_seconds(), 100);
    }

    #[test]
    fn keeps_snapshots_isolated_when_switching_accounts() {
        let directory = tempdir().unwrap();
        let store = StarStore::at_cache_root(directory.path());
        let first = NonZeroU64::new(123).unwrap();
        let second = NonZeroU64::new(456).unwrap();

        let first_snapshot = StarSnapshot::new(2025, 100, vec![2]).unwrap();
        store.save(first, &first_snapshot).unwrap();

        assert_eq!(store.load(second, 2025).unwrap(), None);
        assert_eq!(store.load(first, 2024).unwrap(), None);

        let second_snapshot = StarSnapshot::new(2025, 200, vec![0]).unwrap();
        store.save(second, &second_snapshot).unwrap();

        assert_eq!(store.load(second, 2025).unwrap(), Some(second_snapshot));
        assert_eq!(store.load(first, 2025).unwrap(), Some(first_snapshot));
    }

    #[test]
    fn validates_edition_lengths_and_star_counts() {
        assert!(StarSnapshot::new(2024, 100, vec![0; 25]).is_ok());
        assert!(matches!(
            StarSnapshot::new(2025, 100, vec![0; 13]),
            Err(StarStoreError::InvalidSnapshot),
        ));
        assert!(matches!(
            StarSnapshot::new(2025, 100, vec![3]),
            Err(StarStoreError::InvalidSnapshot),
        ));
    }

    #[test]
    fn rejects_unknown_snapshot_versions() {
        let directory = tempdir().unwrap();
        let store = StarStore::at_cache_root(directory.path());
        let account = NonZeroU64::new(123).unwrap();
        let path = store.snapshot_path(account, 2025);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, br#"{"schema_version":2}"#).unwrap();

        assert!(matches!(
            store.load(account, 2025),
            Err(StarStoreError::UnsupportedVersion(2)),
        ));
    }
}

#[cfg(test)]
mod submission_tests {
    use super::*;
    use crate::application::progress::{EditionProgress, LocalProgress};
    use crate::application::submission::{
        Answer, PuzzlePart, SubmissionError, SubmissionOutcome, SubmissionService,
        SubmissionTransport, TransportError, TransportResponse,
    };

    struct MockTransport(NonZeroU64);

    impl SubmissionTransport for MockTransport {
        fn account_id(&self) -> NonZeroU64 {
            self.0
        }

        fn post(&self, _: PuzzlePart, _: &Answer) -> Result<TransportResponse, TransportError> {
            Ok(TransportResponse {
                status: 200,
                body: "<main><article>That's the right answer!</article></main>".into(),
                retry_after_seconds: None,
            })
        }
    }

    #[test]
    fn cached_progress_shows_only_this_accounts_confirmed_stars_without_syncing() {
        let directory = tempfile::tempdir().unwrap();
        let submissions = directory.path().join("submissions");
        let account = NonZeroU64::MIN;
        let other = NonZeroU64::new(2).unwrap();
        let store = StarStore {
            root: directory.path().join("stars"),
            submissions: Some(Ok(SubmissionStore::at_root(submissions.clone()))),
        };
        let local = LocalProgress::default();

        assert!(store.load(account, 2025).unwrap().is_none());
        assert!(!store.root.exists());
        assert!(!submissions.exists());

        let now = 1_767_225_600;
        let unknown = [VerifiedStar::Unknown; 2];
        let submission = SubmissionStore::at_root(submissions);
        let pending = submission
            .prepare(
                account,
                PuzzlePart::new(2025, 1, 1).unwrap(),
                Answer::new("synthetic-answer").unwrap(),
                unknown,
                now,
            )
            .unwrap();
        assert_eq!(
            submission
                .submit(pending.confirm(), unknown, &MockTransport(account), || now)
                .unwrap(),
            SubmissionOutcome::Correct
        );

        let sparse = store.load(account, 2025).unwrap().unwrap();
        assert_eq!(sparse.star(1, 1), VerifiedStar::Earned);
        assert_eq!(sparse.star(1, 2), VerifiedStar::Unknown);
        let report = EditionProgress::new(2025, None, &local, Some(&sparse));
        assert_eq!(report.synced_at_unix_seconds, None);
        assert_eq!(report.earned_stars(), 1);
        assert!(!store.root.exists());
        assert!(store.load(other, 2025).unwrap().is_none());

        let stale = StarSnapshot::new(2025, 100, vec![0]).unwrap();
        store.save(account, &stale).unwrap();
        let merged = store.load(account, 2025).unwrap().unwrap();
        let report = EditionProgress::new(2025, None, &local, Some(&merged));
        assert_eq!(report.synced_at_unix_seconds, Some(100));
        assert_eq!(report.days[0].star_one, VerifiedStar::Earned);
        assert_eq!(report.days[0].star_two, VerifiedStar::Missing);
        assert_eq!(store.load_calendar(account, 2025).unwrap(), Some(stale));
    }

    #[test]
    fn invalid_submission_overlay_does_not_break_calendar_progress() {
        let directory = tempfile::tempdir().unwrap();
        let submissions = directory.path().join("submissions");
        fs::create_dir(&submissions).unwrap();
        fs::write(submissions.join("1.json"), "synthetic-invalid-state").unwrap();
        let store = StarStore {
            root: directory.path().join("stars"),
            submissions: Some(Ok(SubmissionStore::at_root(submissions))),
        };
        let account = NonZeroU64::MIN;
        let snapshot = StarSnapshot::new(2025, 100, vec![1]).unwrap();
        store.save(account, &snapshot).unwrap();
        let incomplete = store.load(account, 2025).unwrap().unwrap();
        let report = crate::application::progress::EditionProgress::new(
            2025,
            None,
            &crate::application::progress::LocalProgress::default(),
            Some(&incomplete),
        );
        assert_eq!(incomplete.star(1, 1), VerifiedStar::Earned);
        assert_eq!(incomplete.star(1, 2), VerifiedStar::Unknown);
        assert!(report.confirmations_unavailable);
        assert_eq!(report.synced_at_unix_seconds, Some(100));
        assert_eq!(report.earned_stars(), 1);
        assert_eq!(report.completion_percent(), None);
        assert!(!report.has_complete_star_coverage());
        assert_eq!(store.load_calendar(account, 2025).unwrap(), Some(snapshot));

        let sparse = store.load(account, 2024).unwrap().unwrap();
        let report = crate::application::progress::EditionProgress::new(
            2024,
            None,
            &crate::application::progress::LocalProgress::default(),
            Some(&sparse),
        );
        assert_eq!(report.synced_at_unix_seconds, None);
        assert!(report.confirmations_unavailable);
        assert_eq!(report.completion_percent(), None);
        assert!(!report.has_complete_star_coverage());
    }

    #[test]
    fn unavailable_submission_store_reaches_progress_and_blocks_submission() {
        let directory = tempfile::tempdir().unwrap();
        let stars = StarStore {
            root: directory.path().join("stars"),
            submissions: Some(Err(SubmissionStoreError::DirectoryUnavailable)),
        };
        let account = NonZeroU64::MIN;
        let sparse = stars.load(account, 2025).unwrap().unwrap();
        assert!(sparse.confirmations_unavailable());
        assert_eq!(sparse.star(1, 1), VerifiedStar::Unknown);

        let service = SubmissionService::new(
            SubmissionStore::at_root(directory.path().join("submissions")),
            stars,
            MockTransport(account),
            || 1_767_225_600,
        );
        assert!(matches!(
            service.prepare(
                PuzzlePart::new(2025, 1, 1).unwrap(),
                Answer::new("synthetic-answer").unwrap()
            ),
            Err(SubmissionError::Stars(
                StarStoreError::SubmissionConfirmationsUnavailable
            ))
        ));
    }
}
