mod clock;
mod coordinator;
mod policy;
mod state;

pub(super) use clock::unix_timestamp;
pub(super) use coordinator::RequestCoordinator;
pub(super) use policy::RequestKind;

use super::error::ClientError;

/// Clears an unsettled request after the minimum recovery wait.
///
/// Check Advent of Code in a browser before recovering. This operation
/// makes no HTTP requests and preserves recorded cooldowns.
/// Returns whether there was a request to recover.
///
/// # Errors
///
/// Returns an error if recovery is too early or the request state or clock
/// cannot be read, validated, or saved.
pub fn recover_requests() -> Result<bool, ClientError> {
    RequestCoordinator::global()?.recover_with_clock(unix_timestamp)
}

#[cfg(test)]
mod tests;
