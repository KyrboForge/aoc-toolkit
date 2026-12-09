use std::num::NonZeroU64;

use super::error::ClientError;
use super::http::AocHttpClient;
use super::request::RequestCoordinator;
use super::session::{SessionStore, get_session};
use crate::application::submission::{
    Answer, LIVE_SUBMISSION_ENABLED, PuzzlePart, SubmissionTransport, TransportError,
    TransportResponse,
};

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

    fn post_if_current(
        &self,
        post: impl FnOnce(&str) -> Result<TransportResponse, TransportError>,
    ) -> Result<TransportResponse, TransportError> {
        // Resolve again after review and fail closed if either the token or its
        // locally verified account changed. Never send using the replacement.
        if !Self::resolve()
            .is_ok_and(|current| current.account == self.account && current.token == self.token)
        {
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
        let assert_blocked = || {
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
}
