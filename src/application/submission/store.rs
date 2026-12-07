use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::ErrorKind;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    Answer, CalendarDate, DayAvailability, MIN_COOLDOWN_SECONDS, PendingSubmission, PuzzlePart,
    SubmissionAttempt, SubmissionError, SubmissionOutcome, UNCERTAIN_COOLDOWN_SECONDS,
    VerifiedStar,
};
use crate::ClientError;
use crate::client::cache;

const SCHEMA_VERSION: u32 = 1;

#[derive(Debug)]
pub struct SubmissionStore {
    root: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum SubmissionStoreError {
    #[error("The platform local data directory is unavailable")]
    DirectoryUnavailable,
    #[error(transparent)]
    Io(#[from] ClientError),
    #[error("The local submission state is invalid or uses an unsupported version")]
    InvalidState,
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
    pub fn at_root(root: PathBuf) -> Self {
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
        let path = self.root.join(format!("{account}.lock"));
        if create {
            fs::create_dir_all(&self.root).map_err(|source| io_error(&self.root, source))?;
        }
        let file = match OpenOptions::new()
            .read(true)
            .write(true)
            .create(create)
            .truncate(false)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if !create && error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(io_error(&path, source).into()),
        };
        match file.try_lock() {
            Ok(()) => Ok(Some(LockGuard(file))),
            Err(TryLockError::WouldBlock) => Err(SubmissionError::InProgress),
            Err(TryLockError::Error(source)) => Err(io_error(&path, source).into()),
        }
    }

    pub(super) fn load(&self, account: NonZeroU64) -> Result<State, SubmissionStoreError> {
        let path = self.state_path(account);
        let raw = match fs::read(&path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(State::new(account)),
            Err(source) => return Err(io_error(&path, source)),
        };
        let state: State =
            serde_json::from_slice(&raw).map_err(|_| SubmissionStoreError::InvalidState)?;
        if state.schema_version != SCHEMA_VERSION
            || state.account_id != account
            || !state.has_valid_cooldown()
            || !state.attempts.iter().all(StoredAttempt::valid)
        {
            return Err(SubmissionStoreError::InvalidState);
        }
        Ok(state)
    }

    pub(super) fn save(&self, state: &State) -> Result<(), SubmissionStoreError> {
        let json = serde_json::to_string(state).map_err(|_| SubmissionStoreError::InvalidState)?;
        cache::store(&self.state_path(state.account_id), &json)?;
        Ok(())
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

fn io_error(path: &Path, source: std::io::Error) -> SubmissionStoreError {
    ClientError::Io {
        path: path.to_path_buf(),
        source,
    }
    .into()
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct State {
    schema_version: u32,
    account_id: NonZeroU64,
    pub(super) cooldown_until: u64,
    attempts: Vec<StoredAttempt>,
}

impl State {
    fn new(account_id: NonZeroU64) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            account_id,
            cooldown_until: 0,
            attempts: Vec::new(),
        }
    }

    fn has_valid_cooldown(&self) -> bool {
        let Some(record) = self.attempts.last() else {
            return self.cooldown_until == 0;
        };
        let minimum = match record.attempt.outcome {
            SubmissionOutcome::Unknown | SubmissionOutcome::NetworkError => {
                UNCERTAIN_COOLDOWN_SECONDS
            }
            _ => MIN_COOLDOWN_SECONDS,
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
        let fingerprint = fingerprint(target, &pending.answer);
        let rejections = || matching().filter_map(|record| record.rejected.as_ref());
        if rejections().any(|rejected| rejected.fingerprint == fingerprint) {
            return Err(SubmissionError::DuplicateAnswer);
        }
        if let Some(value) = pending.answer.integer()
            && rejections()
                .filter_map(|rejected| rejected.bound)
                .any(|bound| !bound.allows(value))
        {
            return Err(SubmissionError::OutsideBounds);
        }
        Ok(())
    }

    pub(super) fn reserve(&mut self, target: PuzzlePart, now: u64) {
        self.attempts.push(StoredAttempt {
            attempt: SubmissionAttempt {
                timestamp_unix_seconds: now,
                target,
                outcome: SubmissionOutcome::Unknown,
            },
            rejected: None,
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
            reserved.rejected = Some(RejectedAnswer {
                fingerprint: fingerprint(pending.target, &pending.answer),
                bound: pending
                    .answer
                    .integer()
                    .and_then(|value| Bound::from_rejection(outcome, value)),
            });
        }
        self.cooldown_until = cooldown_until;
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredAttempt {
    attempt: SubmissionAttempt,
    rejected: Option<RejectedAnswer>,
}

impl StoredAttempt {
    fn valid(&self) -> bool {
        !self.attempt.target.is_final_day_part_two()
            && match &self.rejected {
                None => !is_rejection(self.attempt.outcome),
                Some(rejected) => {
                    is_rejection(self.attempt.outcome)
                        && rejected.fingerprint.len() == 64
                        && rejected
                            .fingerprint
                            .bytes()
                            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
                        && match rejected.bound {
                            None => true,
                            Some(Bound::AtMost(_)) => {
                                self.attempt.outcome == SubmissionOutcome::TooHigh
                            }
                            Some(Bound::AtLeast(_)) => {
                                self.attempt.outcome == SubmissionOutcome::TooLow
                            }
                            Some(Bound::NoInteger) => matches!(
                                self.attempt.outcome,
                                SubmissionOutcome::TooHigh | SubmissionOutcome::TooLow
                            ),
                        }
                }
            }
    }
}

fn is_rejection(outcome: SubmissionOutcome) -> bool {
    matches!(
        outcome,
        SubmissionOutcome::Incorrect | SubmissionOutcome::TooHigh | SubmissionOutcome::TooLow
    )
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RejectedAnswer {
    fingerprint: String,
    bound: Option<Bound>,
}

fn fingerprint(target: PuzzlePart, answer: &Answer) -> String {
    // shortcut: Unsalted fingerprints permit guessing low-entropy rejects offline.
    let mut digest = Sha256::new();
    digest.update(format!(
        "aoc-toolkit/submission/v1/{}/{}/{}/",
        target.year, target.day, target.part
    ));
    digest.update(answer.as_str());
    hex::encode(digest.finalize())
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
