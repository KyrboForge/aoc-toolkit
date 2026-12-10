use std::collections::BTreeSet;
use std::fmt;
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use tempfile::NamedTempFile;

use super::{
    Answer, CalendarDate, DayAvailability, MIN_COOLDOWN_SECONDS, PendingSubmission, PuzzlePart,
    SubmissionAttempt, SubmissionError, SubmissionOutcome, UNCERTAIN_COOLDOWN_SECONDS,
    VerifiedStar,
};

const SCHEMA_VERSION: u32 = 2;
const KEY_FILE: &str = "fingerprint.key";
pub(super) type FingerprintKey = [u8; 32];

pub struct SubmissionStore {
    root: PathBuf,
}

impl fmt::Debug for SubmissionStore {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SubmissionStore")
            .finish_non_exhaustive()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SubmissionStoreError {
    #[error("The platform local data directory is unavailable")]
    DirectoryUnavailable,
    #[error("Submission storage I/O failed ({0:?})")]
    Io(ErrorKind),
    #[error("The local submission state is invalid or uses an unsupported version")]
    InvalidState,
    #[error("The submission fingerprint key is missing, invalid, or does not match local state")]
    InvalidKey,
    #[error("Could not generate the submission fingerprint key")]
    KeyGeneration,
}

impl From<io::Error> for SubmissionStoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}

impl SubmissionStore {
    /// Uses the platform local data directory for submission history and cooldowns.
    ///
    /// # Errors
    ///
    /// Returns an error when the platform local data directory is unavailable.
    pub fn global() -> Result<Self, SubmissionStoreError> {
        let root = dirs::data_local_dir().ok_or(SubmissionStoreError::DirectoryUnavailable)?;
        Ok(Self::at_root(
            root.join("kyrboforge/aoc-toolkit/submissions"),
        ))
    }

    /// Uses an explicit root for isolated callers such as tests.
    #[must_use]
    pub fn at_root(mut root: PathBuf) -> Self {
        // A trailing slash or dot would make symlink_metadata follow a root symlink.
        let trimmed = root.components().as_path();
        if trimmed.as_os_str() != root.as_os_str() {
            root = trimmed.to_path_buf();
        }
        Self { root }
    }

    /// Returns the account's attempts for this edition in recording order.
    ///
    /// # Errors
    ///
    /// Returns an error if the local state cannot be read or is invalid.
    pub fn history(
        &self,
        account: NonZeroU64,
        year: usize,
    ) -> Result<Vec<SubmissionAttempt>, SubmissionStoreError> {
        Ok(self
            .load(account)?
            .attempts
            .into_iter()
            .map(|record| record.attempt)
            .filter(|attempt| attempt.target.year == year)
            .collect())
    }

    /// Returns distinct day and part pairs confirmed by correct responses for this edition.
    ///
    /// # Errors
    ///
    /// Returns an error if the local state cannot be read or is invalid.
    pub fn confirmed(
        &self,
        account: NonZeroU64,
        year: usize,
    ) -> Result<Vec<(usize, u8)>, SubmissionStoreError> {
        Ok(self
            .history(account, year)?
            .into_iter()
            .filter(|attempt| attempt.outcome == SubmissionOutcome::Correct)
            .map(|attempt| (attempt.target.day, attempt.target.part))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect())
    }

    /// Returns seconds remaining in the account's recorded local cooldown.
    ///
    /// # Errors
    ///
    /// Returns an error if the local state cannot be read or is invalid.
    pub fn cooldown_remaining(
        &self,
        account: NonZeroU64,
        now: u64,
    ) -> Result<u64, SubmissionStoreError> {
        Ok(self.load(account)?.cooldown_until.saturating_sub(now))
    }

    pub(super) fn lock(
        &self,
        account: NonZeroU64,
        create: bool,
    ) -> Result<Option<LockGuard>, SubmissionError> {
        let root_exists = self.check_root()?;
        if !root_exists {
            if !create {
                return Ok(None);
            }
            ensure_directory(&self.root).map_err(SubmissionStoreError::from)?;
            self.check_root()?;
        } else if create {
            #[cfg(unix)]
            sync_parent(&self.root).map_err(SubmissionStoreError::from)?;
        }

        let path = self.root.join(format!("{account}.lock"));
        let exists = regular_file_exists(&path).map_err(SubmissionStoreError::from)?;
        if !create && !exists {
            return Ok(None);
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(!exists);
        #[cfg(unix)]
        options.mode(0o600);
        let file = match options.open(&path) {
            Ok(file) => {
                #[cfg(unix)]
                if !exists {
                    file.set_permissions(fs::Permissions::from_mode(0o600))
                        .map_err(SubmissionStoreError::from)?;
                }
                file
            }
            Err(error)
                if !exists
                    && error.kind() == ErrorKind::AlreadyExists
                    && regular_file_exists(&path).map_err(SubmissionStoreError::from)? =>
            {
                options
                    .create_new(false)
                    .open(&path)
                    .map_err(SubmissionStoreError::from)?
            }
            Err(error) => return Err(SubmissionStoreError::from(error).into()),
        };
        #[cfg(unix)]
        privatize_file(&file)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(LockGuard(file))),
            Err(TryLockError::WouldBlock) => Err(SubmissionError::InProgress),
            Err(TryLockError::Error(error)) => Err(SubmissionStoreError::from(error).into()),
        }
    }

    pub(super) fn load(&self, account: NonZeroU64) -> Result<State, SubmissionStoreError> {
        let path = self.state_path(account);
        if self.check_root()? && regular_file_exists(&path)? {
            return read_state(&path, account);
        }
        Ok(State::new(account))
    }

    pub(super) fn save(&self, state: &State) -> Result<(), SubmissionStoreError> {
        self.check_root()?;
        let path = self.state_path(state.account_id);
        regular_file_exists(&path)?;
        let json = serde_json::to_vec(state).map_err(|_| SubmissionStoreError::InvalidState)?;
        self.synced_tempfile(&json)?
            .persist(path)
            .map_err(|error| error.error)?;
        #[cfg(unix)]
        sync_directory(&self.root)?;
        Ok(())
    }

    pub(super) fn key_for_state(
        &self,
        state: &State,
    ) -> Result<Option<FingerprintKey>, SubmissionStoreError> {
        let Some(expected) = &state.key_id else {
            return Ok(None);
        };
        let key = self.read_key()?.ok_or(SubmissionStoreError::InvalidKey)?;
        if key_id(&key) != *expected {
            return Err(SubmissionStoreError::InvalidKey);
        }
        Ok(Some(key))
    }

    pub(super) fn get_or_create_key(&self) -> Result<FingerprintKey, SubmissionStoreError> {
        let key = match self.read_key()? {
            Some(key) => key,
            None => self.create_key()?,
        };
        let expected = key_id(&key);
        for entry in fs::read_dir(&self.root)? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                let account = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .and_then(|stem| stem.parse().ok())
                    .ok_or(SubmissionStoreError::InvalidState)?;
                if !regular_file_exists(&path)? {
                    return Err(SubmissionStoreError::InvalidState);
                }
                if read_state(&path, account)?.key_id.as_deref() != Some(&expected) {
                    return Err(SubmissionStoreError::InvalidKey);
                }
            }
        }
        Ok(key)
    }

    fn create_key(&self) -> Result<FingerprintKey, SubmissionStoreError> {
        // A missing key must never be replaced while another account has state.
        // If that account just created its key, it is now visible to this reader.
        for entry in fs::read_dir(&self.root)? {
            if entry?.path().extension().is_some_and(|ext| ext == "json") {
                return self.read_key()?.ok_or(SubmissionStoreError::InvalidKey);
            }
        }
        let mut key = FingerprintKey::default();
        getrandom::fill(&mut key).map_err(|_| SubmissionStoreError::KeyGeneration)?;
        match self
            .synced_tempfile(&key)?
            .persist_noclobber(self.root.join(KEY_FILE))
        {
            Ok(_) => {
                #[cfg(unix)]
                sync_directory(&self.root)?;
                Ok(key)
            }
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {
                self.read_key()?.ok_or(SubmissionStoreError::InvalidKey)
            }
            Err(error) => Err(error.error.into()),
        }
    }

    fn read_key(&self) -> Result<Option<FingerprintKey>, SubmissionStoreError> {
        let path = self.root.join(KEY_FILE);
        if !self.check_root()? || !regular_file_exists(&path)? {
            return Ok(None);
        }
        let file = File::open(path)?;
        #[cfg(unix)]
        privatize_file(&file)?;
        let mut bytes = Vec::new();
        file.take(33).read_to_end(&mut bytes)?;
        let key = FingerprintKey::try_from(bytes).map_err(|_| SubmissionStoreError::InvalidKey)?;
        Ok(Some(key))
    }

    fn synced_tempfile(&self, content: &[u8]) -> Result<NamedTempFile, SubmissionStoreError> {
        let mut temporary = NamedTempFile::new_in(&self.root)?;
        #[cfg(unix)]
        temporary
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))?;
        temporary.write_all(content)?;
        temporary.as_file().sync_all()?;
        Ok(temporary)
    }

    fn check_root(&self) -> Result<bool, SubmissionStoreError> {
        match fs::symlink_metadata(&self.root) {
            Ok(metadata) if metadata.is_dir() => {
                #[cfg(unix)]
                {
                    let mode = metadata.permissions().mode() & 0o7777;
                    if mode & !0o700 != 0 {
                        fs::set_permissions(&self.root, fs::Permissions::from_mode(mode & 0o700))?;
                    }
                }
                Ok(true)
            }
            Ok(_) => Err(SubmissionStoreError::Io(ErrorKind::NotADirectory)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    fn state_path(&self, account: NonZeroU64) -> PathBuf {
        self.root.join(format!("{account}.json"))
    }
}

pub(super) struct LockGuard(File);

// Closing alone is not enough: a subprocess being spawned briefly shares the
// descriptor, which would keep the lock held after this guard is gone.
impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn ensure_directory(path: &Path) -> io::Result<()> {
    if !path.try_exists()? {
        // Make the parent durable before creating an entry inside it. A concurrent
        // caller that finds this directory can then sync just its immediate parent.
        if let Some(parent) = parent_directory(path) {
            ensure_directory(parent)?;
        }
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        match builder.create(path) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    let metadata = fs::symlink_metadata(path)?;
                    if !metadata.is_dir() {
                        return Err(ErrorKind::NotADirectory.into());
                    }
                    if metadata.permissions().mode() & 0o7777 != 0o700 {
                        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
                    }
                }
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    #[cfg(unix)]
    sync_parent(path)?;
    Ok(())
}

fn parent_directory(path: &Path) -> Option<&Path> {
    path.parent().map(|parent| {
        if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        }
    })
}

#[cfg(unix)]
fn sync_parent(path: &Path) -> io::Result<()> {
    if let Some(parent) = parent_directory(path) {
        sync_directory(parent)?;
    }
    Ok(())
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

fn regular_file_exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(true),
        Ok(_) => Err(ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(unix)]
fn privatize_file(file: &File) -> Result<(), SubmissionStoreError> {
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(SubmissionStoreError::Io(ErrorKind::InvalidInput));
    }
    let mode = metadata.permissions().mode() & 0o7777;
    if mode & !0o600 != 0 {
        file.set_permissions(fs::Permissions::from_mode(mode & 0o600))?;
    }
    Ok(())
}

fn read_state(path: &Path, account: NonZeroU64) -> Result<State, SubmissionStoreError> {
    let file = File::open(path)?;
    #[cfg(unix)]
    privatize_file(&file)?;
    let state: State = serde_json::from_reader(BufReader::new(file))
        .map_err(|_| SubmissionStoreError::InvalidState)?;
    if state.schema_version != SCHEMA_VERSION
        || state.account_id != account
        || !state.key_id.as_deref().is_some_and(valid_digest)
        || !state.has_valid_cooldown()
        || !state.attempts.iter().all(StoredAttempt::valid)
    {
        return Err(SubmissionStoreError::InvalidState);
    }
    Ok(state)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct State {
    schema_version: u32,
    account_id: NonZeroU64,
    key_id: Option<String>,
    pub(super) cooldown_until: u64,
    attempts: Vec<StoredAttempt>,
}

impl State {
    fn new(account_id: NonZeroU64) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            account_id,
            key_id: None,
            cooldown_until: 0,
            attempts: Vec::new(),
        }
    }

    fn has_valid_cooldown(&self) -> bool {
        let Some(record) = self.attempts.last() else {
            return self.cooldown_until == 0;
        };
        let minimum = if is_uncertain(record.attempt.outcome) {
            UNCERTAIN_COOLDOWN_SECONDS
        } else {
            MIN_COOLDOWN_SECONDS
        };
        self.cooldown_until
            >= record
                .attempt
                .timestamp_unix_seconds
                .saturating_add(minimum)
    }

    pub(super) fn check(
        &self,
        pending: &PendingSubmission,
        key: Option<&FingerprintKey>,
        day_stars: [VerifiedStar; 2],
        now: u64,
    ) -> Result<(), SubmissionError> {
        let target = pending.target;
        let today = i64::try_from(now)
            .ok()
            .and_then(CalendarDate::at)
            .ok_or(SubmissionError::InvalidClock)?;
        if today.day_availability(target.year, target.day) != DayAvailability::Unlocked {
            return Err(SubmissionError::Locked);
        }
        if target.is_final_day_part_two() {
            return Err(SubmissionError::FinalDayPartTwo);
        }
        let matching = || {
            self.attempts
                .iter()
                .filter(|record| record.attempt.target == target)
        };
        if day_stars[usize::from(target.part - 1)] == VerifiedStar::Earned
            || matching().any(|record| record.attempt.outcome == SubmissionOutcome::Correct)
        {
            return Err(SubmissionError::AlreadyConfirmed);
        }
        if target.part == 2
            && day_stars[0] == VerifiedStar::Missing
            && !self.attempts.iter().any(|record| {
                record.attempt.target == PuzzlePart { part: 1, ..target }
                    && record.attempt.outcome == SubmissionOutcome::Correct
            })
        {
            return Err(SubmissionError::PartOneMissing);
        }
        let retry_after_seconds = self.cooldown_until.saturating_sub(now);
        if retry_after_seconds > 0 {
            return Err(SubmissionError::Cooldown {
                retry_after_seconds,
            });
        }
        if let Some(key) = key {
            let fingerprint = fingerprint(key, target, &pending.answer);
            if let Some(record) =
                matching().find(|record| record.fingerprint.as_ref() == Some(&fingerprint))
            {
                if is_uncertain(record.attempt.outcome) {
                    return Err(SubmissionError::Unreconciled);
                }
                return Err(SubmissionError::DuplicateAnswer);
            }
        }
        if let Some(value) = pending.answer.integer()
            && matching()
                .filter_map(|record| record.bound)
                .any(|bound| !bound.allows(value))
        {
            return Err(SubmissionError::OutsideBounds);
        }
        Ok(())
    }

    pub(super) fn reserve(&mut self, pending: &PendingSubmission, key: &FingerprintKey, now: u64) {
        self.key_id.get_or_insert_with(|| key_id(key));
        self.attempts.push(StoredAttempt {
            attempt: SubmissionAttempt {
                timestamp_unix_seconds: now,
                target: pending.target,
                outcome: SubmissionOutcome::Unknown,
            },
            fingerprint: Some(fingerprint(key, pending.target, &pending.answer)),
            bound: None,
        });
    }

    pub(super) fn rollback(&mut self, previous_cooldown: u64) {
        self.attempts.pop();
        self.cooldown_until = previous_cooldown;
    }

    pub(super) fn record(
        &mut self,
        pending: &PendingSubmission,
        outcome: SubmissionOutcome,
        cooldown_until: u64,
    ) {
        let reserved = self
            .attempts
            .last_mut()
            .expect("submission reserved before POST");
        reserved.attempt.outcome = outcome;
        if is_rejection(outcome) {
            reserved.bound = pending
                .answer
                .integer()
                .and_then(|value| Bound::from_rejection(outcome, value));
        } else if !is_uncertain(outcome) {
            reserved.fingerprint = None;
        }
        self.cooldown_until = cooldown_until;
    }

    pub(super) fn reconcile(
        &mut self,
        key: &FingerprintKey,
        target: PuzzlePart,
        answer: &Answer,
    ) -> bool {
        let fingerprint = fingerprint(key, target, answer);
        let mut released = false;
        for record in &mut self.attempts {
            if record.attempt.target == target
                && is_uncertain(record.attempt.outcome)
                && record.fingerprint.as_ref() == Some(&fingerprint)
            {
                record.fingerprint = None;
                released = true;
            }
        }
        released
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredAttempt {
    attempt: SubmissionAttempt,
    // Required even when null (no `serde(default)`): a record that lost its fingerprint
    // must fail closed instead of allowing the same uncertain answer to be sent again.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    fingerprint: Option<String>,
    bound: Option<Bound>,
}

impl StoredAttempt {
    fn valid(&self) -> bool {
        let outcome = self.attempt.outcome;
        !self.attempt.target.is_final_day_part_two()
            && match self.fingerprint.as_deref() {
                None => !is_rejection(outcome),
                Some(digest) => {
                    (is_rejection(outcome) || is_uncertain(outcome)) && valid_digest(digest)
                }
            }
            && match self.bound {
                None => true,
                Some(Bound::AtMost(_)) => outcome == SubmissionOutcome::TooHigh,
                Some(Bound::AtLeast(_)) => outcome == SubmissionOutcome::TooLow,
                Some(Bound::NoInteger) => matches!(
                    outcome,
                    SubmissionOutcome::TooHigh | SubmissionOutcome::TooLow
                ),
            }
    }
}

fn is_rejection(outcome: SubmissionOutcome) -> bool {
    matches!(
        outcome,
        SubmissionOutcome::Incorrect | SubmissionOutcome::TooHigh | SubmissionOutcome::TooLow
    )
}

fn is_uncertain(outcome: SubmissionOutcome) -> bool {
    matches!(
        outcome,
        SubmissionOutcome::NetworkError | SubmissionOutcome::Unknown
    )
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn key_id(key: &FingerprintKey) -> String {
    keyed_digest(key, "aoc-toolkit/submission/key-id/v2", "")
}

fn fingerprint(key: &FingerprintKey, target: PuzzlePart, answer: &Answer) -> String {
    let domain = format!(
        "aoc-toolkit/submission/answer/v2/{}/{}/{}/",
        target.year, target.day, target.part
    );
    keyed_digest(key, &domain, answer.as_str())
}

fn keyed_digest(key: &FingerprintKey, domain: &str, value: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts a 32-byte key");
    mac.update(domain.as_bytes());
    mac.update(value.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Bound {
    AtMost(i128),
    AtLeast(i128),
    NoInteger,
}

impl Bound {
    fn from_rejection(outcome: SubmissionOutcome, guess: i128) -> Option<Self> {
        match outcome {
            SubmissionOutcome::TooHigh => {
                Some(guess.checked_sub(1).map_or(Self::NoInteger, Self::AtMost))
            }
            SubmissionOutcome::TooLow => {
                Some(guess.checked_add(1).map_or(Self::NoInteger, Self::AtLeast))
            }
            _ => None,
        }
    }

    fn allows(self, value: i128) -> bool {
        match self {
            Self::AtMost(limit) => value <= limit,
            Self::AtLeast(limit) => value >= limit,
            Self::NoInteger => false,
        }
    }
}
