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
        self.http.post_answer(&self.session.token, target, answer)
    }
}
