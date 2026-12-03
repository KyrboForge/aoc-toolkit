use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::clock::unix_timestamp;
use super::policy::RequestKind;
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
        let _guard = cache::lock(&self.root.join("request.lock"))?;

        let path = self.root.join("state.json");
        let mut state = Self::load(&path)?;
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

        if matches!(
            &result,
            Err(ClientError::RateLimited | ClientError::Forbidden)
        ) {
            let response_time = clock().unwrap_or(now).max(now);

            state.record_rate_limit(response_time, retry_after);

            Self::save(&path, &state)?;
        }

        result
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
