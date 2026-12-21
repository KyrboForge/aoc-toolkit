//! Offline policy and persistence for explicitly confirmed answer submissions.

mod response;
mod service;
mod store;
#[cfg(test)]
mod tests;

use std::fmt;
use std::num::NonZeroU64;

use serde::{Deserialize, Serialize};

use super::calendar::{CalendarDate, DayAvailability};
use super::progress::VerifiedStar;

pub use response::parse_response;
pub use service::{SubmissionService, answer_from_run};
pub use store::{SubmissionStore, SubmissionStoreError};

/// Whether this build contains live POST.
///
/// Builds of the `cli` feature with debug assertions off do: every official
/// distribution (GitHub archives, Homebrew, the shell installer and
/// `cargo install`), and also `cargo test --release`. Debug builds and the
/// library's unit tests do not, except that maintainer validation adds it to a
/// debug build with `RUSTFLAGS="--cfg aoc_live_submission"`.
/// See `docs/submission-activation.md`.
pub const LIVE_SUBMISSION_ENABLED: bool = cfg!(all(
    feature = "cli",
    not(test),
    any(not(debug_assertions), aoc_live_submission)
));

#[cfg(all(aoc_live_submission, test))]
compile_error!("aoc_live_submission must not be used in test builds");

const MIN_COOLDOWN_SECONDS: u64 = 60;
const UNCERTAIN_COOLDOWN_SECONDS: u64 = 300;
const MAX_ANSWER_BYTES: usize = 1024;

/// Line/paragraph separators plus invisible or bidirectional formatting characters
/// that would make the confirmed answer differ visually from what is sent.
fn is_invisible_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// A validated edition, day and part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "TargetFields")]
pub struct PuzzlePart {
    year: usize,
    day: usize,
    part: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetFields {
    year: usize,
    day: usize,
    part: u8,
}

impl TryFrom<TargetFields> for PuzzlePart {
    type Error = SubmissionError;

    fn try_from(fields: TargetFields) -> Result<Self, Self::Error> {
        Self::new(fields.year, fields.day, fields.part)
    }
}

impl PuzzlePart {
    /// Validates the puzzle selector against the edition calendar.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid edition, day or part.
    pub fn new(year: usize, day: usize, part: u8) -> Result<Self, SubmissionError> {
        if !(1..=CalendarDate::edition_days(year)).contains(&day) || !(1..=2).contains(&part) {
            return Err(SubmissionError::InvalidTarget);
        }
        Ok(Self { year, day, part })
    }

    #[must_use]
    pub fn year(self) -> usize {
        self.year
    }

    #[must_use]
    pub fn day(self) -> usize {
        self.day
    }

    #[must_use]
    pub fn part(self) -> u8 {
        self.part
    }

    fn is_final_day_part_two(self) -> bool {
        self.part == 2 && self.day == CalendarDate::edition_days(self.year)
    }
}

/// Trimmed answer text with redacted debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer(String);

impl Answer {
    /// Validates and trims an answer for confirmation and submission.
    ///
    /// # Errors
    ///
    /// Returns an error for an empty answer, more than 1024 bytes after
    /// trimming, or any control, line-break, zero-width or bidirectional
    /// formatting character.
    pub fn new(input: &str) -> Result<Self, SubmissionError> {
        let trimmed = input.trim();
        if trimmed.is_empty()
            || trimmed.len() > MAX_ANSWER_BYTES
            || trimmed
                .chars()
                .any(|c| c.is_control() || is_invisible_format(c))
        {
            return Err(SubmissionError::InvalidAnswer);
        }
        Ok(Self(trimmed.to_owned()))
    }

    /// Returns the exact value to display for confirmation and send to Advent of Code.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn integer(&self) -> Option<i128> {
        let digits = self.0.strip_prefix('-').unwrap_or(&self.0);
        if digits.starts_with('0') && digits.len() > 1 {
            return None;
        }
        if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        self.0.parse().ok()
    }
}

impl fmt::Debug for Answer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Answer([redacted])")
    }
}

/// Classification of a response or of an ambiguous transport failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmissionOutcome {
    Correct,
    Incorrect,
    TooHigh,
    TooLow,
    AlreadySolved,
    Locked,
    Cooldown,
    AuthenticationRequired,
    NetworkError,
    Unknown,
}

/// HTTP response data. The body may contain the answer.
pub struct TransportResponse {
    pub status: u16,
    pub body: String,
    pub retry_after_seconds: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportError {
    /// The transport can establish that no POST was sent.
    NotSent { retry_after_seconds: Option<u64> },
    /// The transport cannot establish whether Advent of Code received the POST.
    Ambiguous,
}

/// A single authenticated POST for the verified account.
pub trait SubmissionTransport {
    /// Returns the verified identity of the account that will send the POST.
    fn account_id(&self) -> NonZeroU64;

    /// Sends one answer using the shared request coordinator.
    ///
    /// Implementations must never retry the POST or follow redirects.
    ///
    /// # Errors
    ///
    /// Returns `NotSent` if no POST was sent and `Ambiguous` if delivery is uncertain.
    fn post(
        &self,
        target: PuzzlePart,
        answer: &Answer,
    ) -> Result<TransportResponse, TransportError>;
}

/// Exact account, target and answer selected for a user's review.
pub struct PendingSubmission {
    account: NonZeroU64,
    target: PuzzlePart,
    answer: Answer,
}

impl fmt::Debug for PendingSubmission {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PendingSubmission")
            .field("target", &self.target)
            .finish_non_exhaustive()
    }
}

impl PendingSubmission {
    #[must_use]
    pub fn account_id(&self) -> NonZeroU64 {
        self.account
    }

    #[must_use]
    pub fn target(&self) -> PuzzlePart {
        self.target
    }

    #[must_use]
    pub fn answer(&self) -> &Answer {
        &self.answer
    }

    /// Consumes the pending selection after the user deliberately confirms it.
    #[must_use]
    pub fn confirm(self) -> ConfirmedSubmission {
        ConfirmedSubmission(self)
    }
}

/// Single-use authorization to submit the exact reviewed selection.
#[derive(Debug)]
pub struct ConfirmedSubmission(PendingSubmission);

/// An attempt recorded in offline history, including any unresolved reservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SubmissionAttempt {
    pub timestamp_unix_seconds: u64,
    pub target: PuzzlePart,
    pub outcome: SubmissionOutcome,
}

#[derive(Debug, thiserror::Error)]
pub enum SubmissionError {
    #[error("Invalid submission edition, day or part")]
    InvalidTarget,
    #[error(
        "An answer must be a non-empty single line of at most 1024 bytes without control characters"
    )]
    InvalidAnswer,
    #[error(
        "The solver did not return a successful answer for the requested edition, day and part"
    )]
    NoRunnerAnswer,
    #[error(transparent)]
    Stars(#[from] crate::application::progress::StarStoreError),
    #[error("The submission clock returned an invalid timestamp")]
    InvalidClock,
    #[error("The puzzle has not unlocked")]
    Locked,
    #[error("The final star is not an answer submission")]
    FinalDayPartTwo,
    #[error("Part 1 is known to be unsolved; refresh progress if you solved it since")]
    PartOneMissing,
    #[error("This part already has a verified star")]
    AlreadyConfirmed,
    #[error("This answer was previously rejected")]
    DuplicateAnswer,
    #[error("An earlier attempt for this answer must be reconciled before submitting it again")]
    Unreconciled,
    #[error("This answer is outside the bounds established by previous attempts")]
    OutsideBounds,
    #[error("Wait {retry_after_seconds} seconds before submitting another answer")]
    Cooldown { retry_after_seconds: u64 },
    #[error("Another submission for this account is in progress")]
    InProgress,
    #[error("The transport account differs from the confirmed account")]
    AccountChanged,
    #[error(
        "The POST was not sent (retry delay in seconds: {retry_after_seconds:?}, rollback error: {restore_error:?})"
    )]
    NotSent {
        retry_after_seconds: Option<u64>,
        restore_error: Option<SubmissionStoreError>,
    },
    #[error("Could not save submission outcome {outcome:?}: {source}")]
    PersistAfterPost {
        outcome: SubmissionOutcome,
        #[source]
        source: SubmissionStoreError,
    },
    #[error(transparent)]
    Store(#[from] SubmissionStoreError),
}

impl SubmissionStore {
    /// Checks local eligibility and returns the selection to display for confirmation.
    ///
    /// Pass this account's verified `[part 1, part 2]` stars for the day, using
    /// `Unknown` where nothing is known.
    ///
    /// # Errors
    ///
    /// Returns an error if policy rejects the selection or the local state cannot be read.
    pub fn prepare(
        &self,
        account: NonZeroU64,
        target: PuzzlePart,
        answer: Answer,
        day_stars: [VerifiedStar; 2],
        now: u64,
    ) -> Result<PendingSubmission, SubmissionError> {
        let _guard = self.lock(account, false)?;
        let pending = PendingSubmission {
            account,
            target,
            answer,
        };
        let state = self.load(account)?;
        let key = self.key_for_state(&state)?;
        state.check(&pending, key.as_ref(), day_stars, now)?;
        Ok(pending)
    }

    /// Releases the hold on an uncertain attempt for this exact account, part and answer.
    ///
    /// Returns whether a hold was released. The attempt stays in history, and
    /// reconciliation leaves cooldowns and star confirmations untouched.
    ///
    /// # Errors
    ///
    /// Returns an error if another submission holds the account lock or local
    /// state or its fingerprint key cannot be read, validated or saved.
    pub fn reconcile(
        &self,
        account: NonZeroU64,
        target: PuzzlePart,
        answer: &Answer,
    ) -> Result<bool, SubmissionError> {
        let _guard = self.lock(account, true)?;
        let mut state = self.load(account)?;
        let Some(key) = self.key_for_state(&state)? else {
            return Ok(false);
        };
        let released = state.reconcile(&key, target, answer);
        if released {
            self.save(&state)?;
        }
        Ok(released)
    }

    /// Rechecks policy under the account lock and sends one confirmed answer.
    ///
    /// Pass the latest verified `[part 1, part 2]` stars for the day, as for
    /// `prepare`.
    /// The clock supplies Unix seconds before and after the POST.
    ///
    /// # Errors
    ///
    /// Returns an error for policy, storage, account mismatch or a transport
    /// deferral. If recording fails after a POST, the error carries its outcome.
    pub fn submit(
        &self,
        confirmed: ConfirmedSubmission,
        day_stars: [VerifiedStar; 2],
        transport: &dyn SubmissionTransport,
        clock: impl Fn() -> u64,
    ) -> Result<SubmissionOutcome, SubmissionError> {
        let ConfirmedSubmission(pending) = confirmed;
        let account = pending.account;
        if transport.account_id() != account {
            return Err(SubmissionError::AccountChanged);
        }

        let _guard = self.lock(account, true)?;
        let mut state = self.load(account)?;
        let key = self.key_for_state(&state)?;
        let now = clock();
        state.check(&pending, key.as_ref(), day_stars, now)?;
        let key = match key {
            Some(key) => key,
            None => self.get_or_create_key()?,
        };

        let previous_cooldown = state.cooldown_until;
        state.cooldown_until = now.saturating_add(UNCERTAIN_COOLDOWN_SECONDS);
        state.reserve(&pending, &key, now);
        self.save(&state)?;

        let (outcome, cooldown) = match transport.post(pending.target, &pending.answer) {
            Ok(response) => parse_response(&response),
            Err(TransportError::Ambiguous) => {
                (SubmissionOutcome::NetworkError, UNCERTAIN_COOLDOWN_SECONDS)
            }
            Err(TransportError::NotSent {
                retry_after_seconds,
            }) => {
                state.rollback(previous_cooldown);
                return Err(SubmissionError::NotSent {
                    retry_after_seconds,
                    restore_error: self.save(&state).err(),
                });
            }
        };
        state.record(&pending, outcome, clock().max(now).saturating_add(cooldown));
        self.save(&state)
            .map_err(|source| SubmissionError::PersistAfterPost { outcome, source })?;
        Ok(outcome)
    }
}
