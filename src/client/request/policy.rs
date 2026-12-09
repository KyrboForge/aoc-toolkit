use std::time::Duration;

pub(super) const REQUEST_INTERVAL: Duration = Duration::from_secs(60);

pub(super) const PROGRESS_INTERVAL: Duration = Duration::from_mins(15);

pub(super) const RATE_LIMIT_BACKOFF: Duration = Duration::from_mins(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::client) enum RequestKind {
    Input,
    Authentication,

    #[cfg(feature = "cli")]
    Progress,
    #[cfg(feature = "cli")]
    Submission,
}
