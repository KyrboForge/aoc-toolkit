use reqwest::StatusCode;
use std::io;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("No Advent of Code session configured")]
    MissingSession,

    #[error("Invalid Advent of Code session token")]
    InvalidSession,

    #[error("Advent of Code rejected the session")]
    Unauthorized,

    #[error("The requested puzzle input is unavailable")]
    InputUnavailable,

    #[error("Advent of Code reports that the requested puzzle input has not unlocked")]
    InputNotUnlocked,

    #[error(
        "This input is cached as unavailable. No HTTP request for this input was sent. \
         Retry manually in {retry_after_seconds}s or use `aoc fetch --force` for a corrective refresh"
    )]
    InputNegativeCached { retry_after_seconds: u64 },

    #[cfg(feature = "cli")]
    #[error(
        "The current session has no locally verified account for bulk input access. \
         Run `aoc auth status --verify` and try again"
    )]
    BulkAccountUnknown,

    #[cfg(feature = "cli")]
    #[error(
        "Missing cached input for {year} / Day {day:02}. \
         Use `aoc fetch --year {year} --day {day}` or confirm a bulk fetch with `aoc fetch --year {year} --all`"
    )]
    BulkInputMissing { year: usize, day: usize },

    #[cfg(feature = "cli")]
    #[error(
        "Not attempted: aoc fetch --all downloads one input per invocation; \
         run it again to fetch the next missing day"
    )]
    BulkInputDeferred { year: usize, day: usize },

    #[error("Advent of Code request rate limit exceeded")]
    RateLimited,

    #[error("Unexpected HTTP status: {0}")]
    UnexpectedStatus(StatusCode),

    #[error("Unexpected response from Advent of Code")]
    InvalidResponse,

    #[error("Advent of Code HTTP request failed")]
    Http(#[from] reqwest::Error),

    #[error(
        "Filesystem operation failed for {:?}: {}",
        redact_cache_paths(&.path.to_string_lossy()),
        redact_cache_paths(&.source.to_string())
    )]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("Cannot access the system credential store")]
    CredentialStore,

    #[error("Cannot start browser login. Try `aoc auth login --manual`")]
    BrowserUnavailable,

    #[error("Cannot determine the system cache directory")]
    CacheDirectoryUnavailable,

    #[error("Cannot determine the Advent of Code account identity")]
    AccountIdentityUnavailable,
    #[cfg(feature = "cli")]
    #[error(
        "The current session has no locally verified account. Run `aoc auth status --verify` and try again."
    )]
    SubmissionAccountUnknown,
    #[cfg(feature = "cli")]
    #[error("The session or its verified account changed since the answer was reviewed")]
    SubmissionSessionChanged,

    #[error("AOC_TOOLKIT_CACHE_DIR must be an absolute path")]
    InvalidCacheDirectory,

    #[error("The verified account does not match the stored session identity")]
    AccountIdentityMismatch,

    #[error("Cannot read session configuration from .env")]
    InvalidSessionConfiguration,

    #[error("AOC_TOOLKIT_MAINTAINER_CONTACT must contain a valid HTTP header value")]
    InvalidSyncContact,

    #[error(
        "Advent of Code request deferred. No HTTP request was sent. \
         Retry manually in {retry_after_seconds}s"
    )]
    RequestDeferred { retry_after_seconds: u64 },
    #[error(
        "No HTTP request was sent. An earlier Advent of Code request did not record its outcome \
         and a server backoff may be unknown. Check the site in your browser, then run `aoc recover-requests`"
    )]
    RequestUnsettled,
    #[error(
        "Advent of Code asked you to wait {retry_after_seconds}s. The wait could not be saved. \
         After waiting, check the site in your browser, then run `aoc recover-requests`"
    )]
    BackoffNotRecorded { retry_after_seconds: u64 },

    #[error("Advent of Code request policy state is invalid")]
    InvalidRequestState,

    #[error("Cannot determine the current Unix timestamp")]
    InvalidClock,

    #[error("Advent of Code refused the request")]
    Forbidden,
}

// Error messages from tempfile can contain both source and destination paths.
// Match cache layouts as text so diagnostics from either platform are protected.
pub(crate) fn redact_cache_paths(message: &str) -> String {
    let mut redacted = String::new();
    let mut copied = 0;
    for (offset, _) in message.char_indices() {
        if offset < copied
            || (offset != 0 && !matches!(message.as_bytes()[offset - 1], b'/' | b'\\'))
        {
            continue;
        }
        for (directory, replacement) in [
            ("inputs", "[account]"),
            ("stars", "[account]"),
            ("sessions", "[session]"),
        ] {
            let Some(rest) = message[offset..].strip_prefix(directory) else {
                continue;
            };
            let separators = rest
                .bytes()
                .take_while(|byte| matches!(byte, b'/' | b'\\'))
                .count();
            if separators == 0 {
                continue;
            }
            let identity = &rest[separators..];
            let session = directory == "sessions";
            let length = if session {
                identity.bytes().take_while(u8::is_ascii_hexdigit).count()
            } else {
                identity.bytes().take_while(u8::is_ascii_digit).count()
            };
            let valid = if session {
                length == 64 && identity[length..].starts_with(".txt")
            } else {
                length != 0
                    && identity
                        .as_bytes()
                        .get(length)
                        .is_none_or(|byte| !byte.is_ascii_alphanumeric())
            };
            if valid {
                let start = offset + directory.len() + separators;
                redacted.push_str(&message[copied..start]);
                redacted.push_str(replacement);
                copied = start + length;
                break;
            }
        }
    }
    redacted.push_str(&message[copied..]);
    redacted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_display_redacts_cache_identities_in_paths_and_source_messages() {
        let account = "90123456";
        let fingerprint = "abcdef01".repeat(8);
        for separator in ["/", "\\"] {
            for private in [
                format!("inputs/{account}/2025/1.txt"),
                format!("sessions/{fingerprint}.txt"),
                format!("stars/{account}/2025.json"),
            ] {
                let private = private.replace('/', separator);
                let path = format!("{separator}synthetic-cache{separator}{private}");
                let source = io::Error::other(format!("persist failed from {path}.tmp to {path}"));
                let error = ClientError::Io {
                    path: PathBuf::from(&path),
                    source,
                };
                let rendered = error.to_string();
                assert!(!rendered.contains(account), "{rendered}");
                assert!(!rendered.contains(&fingerprint), "{rendered}");
                assert!(rendered.contains("synthetic-cache"), "{rendered}");
                assert!(rendered.contains("persist failed"), "{rendered}");
                assert!(
                    rendered.contains(".txt") || rendered.contains(".json"),
                    "{rendered}"
                );
            }
        }
    }

    #[test]
    fn io_display_redacts_debug_escaped_paths_in_source_messages() {
        let account = "90123456";
        let fingerprint = "abcdef01".repeat(8);
        let input = format!(r"C:\synthetic-cache\inputs\{account}\2025\1.txt");
        let session = format!(r"C:\synthetic-cache\sessions\{fingerprint}.txt");
        let error = ClientError::Io {
            path: PathBuf::from("synthetic-cache"),
            source: io::Error::other(format!("persist failed from {input:?} to {session:?}")),
        };
        let rendered = error.to_string();
        assert!(!rendered.contains(account), "{rendered}");
        assert!(!rendered.contains(&fingerprint), "{rendered}");
        assert!(rendered.contains("persist failed"));
        assert!(rendered.contains("2025"));
    }

    #[test]
    fn io_display_keeps_non_cache_paths_and_os_errors_useful() {
        let error = ClientError::Io {
            path: PathBuf::from("project/inputs/example.txt"),
            source: io::Error::new(
                io::ErrorKind::PermissionDenied,
                "synthetic permission denied",
            ),
        };
        let rendered = error.to_string();
        assert!(rendered.contains("project/inputs/example.txt"));
        assert!(rendered.contains("synthetic permission denied"));
    }
}
