use std::time::Duration;

pub(super) const REQUEST_INTERVAL: Duration = Duration::from_secs(60);

pub(super) const PROGRESS_INTERVAL: Duration = Duration::from_mins(15);

pub(super) const RATE_LIMIT_BACKOFF: Duration = Duration::from_mins(15);

// Bounds a hostile or malformed `Retry-After` so one response cannot lock the user out indefinitely.
pub(super) const MAX_RATE_LIMIT_BACKOFF: Duration = Duration::from_hours(24);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::client) enum RequestKind {
    Input,
    Authentication,

    #[cfg(feature = "cli")]
    Progress,
    #[cfg(feature = "cli")]
    Submission,
}
