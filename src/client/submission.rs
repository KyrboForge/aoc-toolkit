use std::fmt;
use std::num::NonZeroU64;

use sha2::{Digest, Sha256};

use super::error::ClientError;
use super::http::AocHttpClient;
use super::request::RequestCoordinator;
use super::session::{SessionStore, get_session};
use crate::application::submission::{
    Answer, LIVE_SUBMISSION_ENABLED, PuzzlePart, SubmissionTransport, TransportError,
    TransportResponse,
};

/// Non-reversible fingerprint of the reviewed token and its verified account.
/// It is what a review carries to the send; the token itself never leaves the
/// session that read it, and Debug output shows no part of either value.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ReviewedBinding([u8; 32]);

impl ReviewedBinding {
    pub(crate) fn of(account: NonZeroU64, token: &str) -> Self {
        let mut digest = Sha256::new();
        digest.update(b"aoc-toolkit submission review binding v1\0");
        digest.update(account.get().to_le_bytes());
        digest.update(token.as_bytes());
        Self(digest.finalize().into())
    }
}

impl fmt::Debug for ReviewedBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReviewedBinding(<redacted>)")
    }
}

pub(crate) struct SubmissionSession {
    account: NonZeroU64,
    token: String,
}

impl SubmissionSession {
    pub(crate) fn resolve() -> Result<Self, ClientError> {
        let token = get_session()?;
        let root = super::cache::root()?;
        let account = SessionStore::known_account(&root, &token)?
            .and_then(NonZeroU64::new)
            .ok_or(ClientError::SubmissionAccountUnknown)?;
        Ok(Self { account, token })
    }

    pub(crate) fn binding(&self) -> ReviewedBinding {
        ReviewedBinding::of(self.account, &self.token)
    }

    /// The one check of a reviewed binding, shared by the CLI POST and the TUI
    /// Send. Resolves the session again and fails closed if the token, its
    /// locally verified account or its readability changed since the review.
    pub(crate) fn ensure_current(reviewed: &ReviewedBinding) -> Result<Self, ClientError> {
        let current = Self::resolve()?;
        if current.binding() == *reviewed {
            Ok(current)
        } else {
            Err(ClientError::SubmissionSessionChanged)
        }
    }

    fn post_if_current(
        &self,
        post: impl FnOnce(&str) -> Result<TransportResponse, TransportError>,
    ) -> Result<TransportResponse, TransportError> {
        // Never send using a replacement session.
        if Self::ensure_current(&self.binding()).is_err() {
            return Err(TransportError::NotSent {
                retry_after_seconds: None,
            });
        }
        post(&self.token)
    }

    pub(crate) fn request_retry_after() -> Result<u64, ClientError> {
        RequestCoordinator::global()?.submission_retry_after()
    }

    pub(crate) fn account_id(&self) -> NonZeroU64 {
        self.account
    }

    pub(crate) fn transport(self) -> Result<AuthenticatedSubmission, ClientError> {
        Ok(AuthenticatedSubmission {
            session: self,
            http: AocHttpClient::new()?,
        })
    }
}

pub(crate) struct AuthenticatedSubmission {
    session: SubmissionSession,
    http: AocHttpClient,
}

impl SubmissionTransport for AuthenticatedSubmission {
    fn account_id(&self) -> NonZeroU64 {
        self.session.account
    }

    fn post(
        &self,
        target: PuzzlePart,
        answer: &Answer,
    ) -> Result<TransportResponse, TransportError> {
        if !LIVE_SUBMISSION_ENABLED {
            return Err(TransportError::NotSent {
                retry_after_seconds: None,
            });
        }
        self.session
            .post_if_current(|token| self.http.post_answer(token, target, answer))
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, fs, process::Command};

    use super::*;
    use sha2::Digest;

    #[test]
    fn changed_session_or_account_binding_after_review_sends_zero_requests() {
        const CHILD: &str = "AOC_SUBMISSION_ROTATION_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let directory = tempfile::tempdir().unwrap();
            let output = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "client::submission::tests::changed_session_or_account_binding_after_review_sends_zero_requests",
                ])
                .current_dir(directory.path())
                .env(CHILD, "1")
                .env("AOC_TOOLKIT_CACHE_DIR", directory.path().join("cache"))
                .env_remove("SESSION_ID")
                .output()
                .unwrap();
            assert!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let root = super::super::cache::root().unwrap();
        let original = "synthetic-review-original";
        let rotated = "synthetic-review-rotated";
        SessionStore::remember_account_at(&root, original, 1).unwrap();
        SessionStore::remember_account_at(&root, rotated, 1).unwrap();
        fs::write(".env", format!("SESSION_ID={original}\n")).unwrap();
        let reviewed = SubmissionSession::resolve().unwrap();
        let sends = Cell::new(0);
        let post = |_: &str| {
            sends.set(sends.get() + 1);
            Ok(TransportResponse {
                status: 200,
                body: String::new(),
                retry_after_seconds: None,
            })
        };

        assert!(reviewed.post_if_current(post).is_ok());
        let original_binding = root.join("sessions").join(format!(
            "{}.txt",
            hex::encode(sha2::Sha256::digest(original.as_bytes()))
        ));
        assert!(SubmissionSession::ensure_current(&reviewed.binding()).is_ok());
        let assert_blocked = || {
            assert!(SubmissionSession::ensure_current(&reviewed.binding()).is_err());
            sends.set(0);
            assert!(matches!(
                reviewed.post_if_current(post),
                Err(TransportError::NotSent {
                    retry_after_seconds: None
                })
            ));
            assert_eq!(sends.get(), 0);
        };
        fs::write(".env", format!("SESSION_ID={rotated}\n")).unwrap();
        assert_blocked();
        fs::write(".env", format!("SESSION_ID={original}\n")).unwrap();
        fs::write(&original_binding, "2").unwrap();
        assert_blocked();
        fs::remove_file(original_binding).unwrap();
        assert_blocked();
    }

    #[test]
    fn reviewed_binding_debug_reveals_no_token_or_account() {
        let token = "synthetic-debug-token";
        let binding = ReviewedBinding::of(NonZeroU64::new(424_242).unwrap(), token);
        let shown = format!("{binding:?} {:#?}", Some(&binding));
        assert!(!shown.contains(token) && !shown.contains("424242"));
        assert!(!shown.contains(&hex::encode(binding.0)));
        assert_ne!(binding, ReviewedBinding::of(NonZeroU64::MIN, token));
        assert_ne!(
            binding,
            ReviewedBinding::of(NonZeroU64::new(424_242).unwrap(), "synthetic-other-token")
        );
    }
}
