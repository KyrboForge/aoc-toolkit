use std::time::{SystemTime, UNIX_EPOCH};

use crate::client::error::ClientError;

pub(in crate::client) fn unix_timestamp() -> Result<u64, ClientError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|_| ClientError::InvalidClock)
}
