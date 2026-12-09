use serde::{Deserialize, Serialize};

use super::policy::{
    MAX_RATE_LIMIT_BACKOFF, PROGRESS_INTERVAL, RATE_LIMIT_BACKOFF, REQUEST_INTERVAL, RequestKind,
};

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RequestState {
    pub(super) next_request_at: u64,
    pub(super) next_progress_at: u64,
    pub(super) blocked_until: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) unsettled_since: Option<u64>,
}

impl RequestState {
    pub(super) fn next_allowed_at(&self, kind: RequestKind) -> u64 {
        match kind {
            #[cfg(feature = "cli")]
            RequestKind::Progress => self
                .next_request_at
                .max(self.blocked_until)
                .max(self.next_progress_at),

            _ => self.next_request_at.max(self.blocked_until),
        }
    }

    pub(super) fn record_attempt(&mut self, kind: RequestKind, now: u64) {
        self.unsettled_since = Some(now);
        self.next_request_at = self
            .next_request_at
            .max(now.saturating_add(REQUEST_INTERVAL.as_secs()));

        #[cfg(feature = "cli")]
        if kind == RequestKind::Progress {
            self.next_progress_at = self
                .next_progress_at
                .max(now.saturating_add(PROGRESS_INTERVAL.as_secs()));
        }

        #[cfg(not(feature = "cli"))]
        let _ = (kind, PROGRESS_INTERVAL);
    }

    pub(super) fn retry_after(&self, kind: RequestKind, now: u64) -> u64 {
        self.next_allowed_at(kind).saturating_sub(now)
    }

    pub(super) fn record_rate_limit(&mut self, now: u64, retry_after_seconds: Option<u64>) -> u64 {
        let duration = retry_after_seconds.unwrap_or_default().clamp(
            RATE_LIMIT_BACKOFF.as_secs(),
            MAX_RATE_LIMIT_BACKOFF.as_secs(),
        );

        self.blocked_until = self.blocked_until.max(now.saturating_add(duration));
        duration
    }
}
