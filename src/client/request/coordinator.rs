use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::clock::unix_timestamp;
use super::policy::{RATE_LIMIT_BACKOFF, RequestKind};
use super::state::RequestState;

use crate::client::{cache, error::ClientError};

const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersistedState {
    schema_version: u32,
    state: RequestState,
}

pub(in crate::client) struct RequestCoordinator {
    root: PathBuf,
}

impl RequestCoordinator {
    pub(in crate::client) fn global() -> Result<Self, ClientError> {
        Ok(Self::at_root(cache::platform_root()?.join("network")))
    }

    pub(in crate::client) fn at_root(root: PathBuf) -> Self {
        Self { root }
    }

    pub(in crate::client) fn execute<T>(
        &self,
        kind: RequestKind,
        operation: impl FnOnce(&mut Option<u64>) -> Result<T, ClientError>,
    ) -> Result<T, ClientError> {
        self.execute_with_clock(kind, unix_timestamp, operation)
    }

    pub(super) fn execute_with_clock<T>(
        &self,
        kind: RequestKind,
        clock: impl Fn() -> Result<u64, ClientError>,
        operation: impl FnOnce(&mut Option<u64>) -> Result<T, ClientError>,
    ) -> Result<T, ClientError> {
        let lock = self.root.join("request.lock");
        let _guard = match kind {
            #[cfg(feature = "cli")]
            RequestKind::Submission => cache::try_lock(&lock)?,
            _ => cache::lock(&lock)?,
        };

        let path = self.root.join("state.json");
        let mut state = Self::load(&path)?;
        if state.unsettled_since.is_some() {
            return Err(ClientError::RequestUnsettled);
        }
        let now = clock()?;

        let retry_after = state.retry_after(kind, now);

        if retry_after > 0 {
            return Err(ClientError::RequestDeferred {
                retry_after_seconds: retry_after,
            });
        }

        // Reserve the request before touching the network.
        state.record_attempt(kind, now);

        Self::save(&path, &state)?;

        let mut retry_after = None;

        let result = operation(&mut retry_after);

        let backoff = if matches!(
            &result,
            Err(ClientError::RateLimited | ClientError::Forbidden)
        ) {
            let response_time = clock().unwrap_or(now).max(now);
            Some(state.record_rate_limit(response_time, retry_after))
        } else {
            None
        };
        state.unsettled_since = None;
        // A failed settlement leaves the reservation and marker on disk.
        if Self::save(&path, &state).is_err()
            && let Some(retry_after_seconds) = backoff
        {
            return Err(ClientError::BackoffNotRecorded {
                retry_after_seconds,
            });
        }

        result
    }

    #[cfg(feature = "cli")]
    pub(in crate::client) fn submission_retry_after(&self) -> Result<u64, ClientError> {
        let state = Self::load(&self.root.join("state.json"))?;
        if state.unsettled_since.is_some() {
            return Err(ClientError::RequestUnsettled);
        }
        Ok(state.retry_after(RequestKind::Submission, unix_timestamp()?))
    }

    pub(super) fn recover_with_clock(
        &self,
        clock: impl FnOnce() -> Result<u64, ClientError>,
    ) -> Result<bool, ClientError> {
        let _guard = cache::lock(&self.root.join("request.lock"))?;
        let path = self.root.join("state.json");
        let mut state = Self::load(&path)?;
        let Some(since) = state.unsettled_since else {
            return Ok(false);
        };
        let elapsed = clock()?.saturating_sub(since);
        let retry_after_seconds = RATE_LIMIT_BACKOFF.as_secs().saturating_sub(elapsed);
        if retry_after_seconds > 0 {
            return Err(ClientError::RequestDeferred {
                retry_after_seconds,
            });
        }
        state.unsettled_since = None;
        Self::save(&path, &state)?;
        Ok(true)
    }

    fn load(path: &Path) -> Result<RequestState, ClientError> {
        let content = match fs::read_to_string(path) {
            Ok(content) => content,

            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(RequestState::default());
            }

            Err(source) => {
                return Err(cache::io_error(path, source));
            }
        };

        let persisted: PersistedState =
            serde_json::from_str(&content).map_err(|_| ClientError::InvalidRequestState)?;

        if persisted.schema_version != SCHEMA_VERSION {
            return Err(ClientError::InvalidRequestState);
        }

        Ok(persisted.state)
    }

    fn save(path: &Path, state: &RequestState) -> Result<(), ClientError> {
        #[derive(Serialize)]
        struct Envelope<'a> {
            schema_version: u32,
            state: &'a RequestState,
        }

        let content = serde_json::to_string_pretty(&Envelope {
            schema_version: SCHEMA_VERSION,
            state,
        })
        .map_err(|_| ClientError::InvalidRequestState)?;

        cache::store(path, &content)
    }
}
