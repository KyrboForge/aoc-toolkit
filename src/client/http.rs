#[cfg(feature = "cli")]
mod submission;

use std::path::Path;
use std::time::Duration;

use super::request::{RequestCoordinator, RequestKind, unix_timestamp};

use reqwest::blocking::Response;
use reqwest::header::RETRY_AFTER;

use super::error::ClientError;
use crate::client::cache;
use reqwest::{
    StatusCode,
    blocking::{Client, ClientBuilder},
    header::{CONTENT_TYPE, COOKIE, HeaderValue},
    redirect::Policy,
};
use scraper::{Html, Selector};
use std::time::UNIX_EPOCH;

const BASE_URL: &str = "https://adventofcode.com";

const USER_AGENT: &str = concat!(
    "aoc-toolkit/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/KyrboForge/aoc-toolkit)"
);

// Maintainer decision for 0.1.0 (#107): GitHub Issues is the public, monitored contact.
// This is not an Advent of Code approval. A dedicated address may replace it later.
const APPROVED_MAINTAINER_CONTACT: Option<&str> =
    Some("https://github.com/KyrboForge/aoc-toolkit/issues");
const MAINTAINER_CONTACT: Option<&str> = select_contact(
    option_env!("AOC_TOOLKIT_MAINTAINER_CONTACT"),
    APPROVED_MAINTAINER_CONTACT,
);

#[cfg(feature = "cli")]
const _: () = assert!(
    !crate::application::submission::LIVE_SUBMISSION_ENABLED || MAINTAINER_CONTACT.is_some(),
    "live submission requires a valid AOC_TOOLKIT_MAINTAINER_CONTACT at build time or an approved source contact"
);

pub(crate) struct AocHttpClient {
    client: Client,
    base_url: String,
    coordinator: RequestCoordinator,

    #[cfg(test)]
    _test_directory: Option<tempfile::TempDir>,
}

impl AocHttpClient {
    pub(crate) fn new() -> Result<Self, ClientError> {
        Self::build(
            BASE_URL,
            Client::builder(),
            user_agent(MAINTAINER_CONTACT)?,
            RequestCoordinator::global()?,
        )
    }

    fn build(
        base_url: &str,
        builder: ClientBuilder,
        user_agent: HeaderValue,
        coordinator: RequestCoordinator,
    ) -> Result<Self, ClientError> {
        let client = builder
            .user_agent(user_agent)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .build()?;

        Ok(Self {
            client,
            base_url: base_url.to_owned(),
            coordinator,

            #[cfg(test)]
            _test_directory: None,
        })
    }

    #[cfg(test)]
    pub(super) fn for_test(base_url: &str) -> Result<Self, ClientError> {
        let directory = tempfile::tempdir()
            .map_err(|source| cache::io_error(Path::new("test-network"), source))?;

        let coordinator = RequestCoordinator::at_root(directory.path().join("network"));

        let client = Self::build(
            base_url,
            Client::builder().no_proxy(),
            HeaderValue::from_static(USER_AGENT),
            coordinator,
        )?;

        Ok(Self {
            _test_directory: Some(directory),
            ..client
        })
    }

    pub(super) fn fetch_input(
        &self,
        year: usize,
        day: usize,
        session: &str,
    ) -> Result<String, ClientError> {
        let path = format!("/{year}/day/{day}/input");

        self.request(RequestKind::Input, &path, session, |response| {
            let content_type = response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok());

            if response.status() == StatusCode::NOT_FOUND {
                use std::io::Read as _;

                const UNLOCK_MESSAGE: &str =
                    "Please don't repeatedly request this endpoint before it unlocks!";
                const COUNTDOWN_PREFIX: &str =
                    "The calendar countdown is synchronized with the server time";

                if validate_content_type(content_type).is_ok() {
                    let mut body = String::new();
                    if response
                        .take(256)
                        .read_to_string(&mut body)
                        .is_ok_and(|bytes| bytes < 256)
                    {
                        // The message may be one line or two; anything else is ambiguous.
                        let rest = body.trim().strip_prefix(UNLOCK_MESSAGE).map(str::trim);
                        if rest.is_some_and(|rest| {
                            rest.is_empty() || rest.starts_with(COUNTDOWN_PREFIX)
                        }) {
                            return Err(ClientError::InputNotUnlocked);
                        }
                    }
                }
                return Err(ClientError::InputUnavailable);
            }

            validate_status(response.status())?;
            validate_content_type(content_type)?;

            let bytes = response.bytes()?;

            let input =
                String::from_utf8(bytes.to_vec()).map_err(|_| ClientError::InvalidResponse)?;

            if input.trim().is_empty() {
                return Err(ClientError::InvalidResponse);
            }

            Ok(input)
        })
    }

    fn verify_session_response(&self, session: &str) -> Result<u64, ClientError> {
        let document =
            self.authenticated_html(RequestKind::Authentication, "/settings", session)?;

        parse_account_id(&document).ok_or(ClientError::AccountIdentityUnavailable)
    }

    fn authenticated_html(
        &self,
        kind: RequestKind,
        path: &str,
        session: &str,
    ) -> Result<Html, ClientError> {
        self.request(kind, path, session, |response| {
            let status = response.status();

            if status.is_redirection() {
                return Err(ClientError::Unauthorized);
            }

            validate_status(status)?;

            let content_type = response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok());

            validate_mime_type(content_type, "text/html")?;

            let bytes = response.bytes()?;

            let body = std::str::from_utf8(&bytes).map_err(|_| ClientError::InvalidResponse)?;

            let document = Html::parse_document(body);

            if !has_logout_link(&document) {
                return Err(ClientError::InvalidResponse);
            }

            Ok(document)
        })
    }

    #[cfg(feature = "cli")]
    pub(crate) fn fetch_calendar_at(
        &self,
        root: &Path,
        year: usize,
        session: &str,
    ) -> Result<Html, ClientError> {
        let path = format!("/{year}");

        let _guard = cache::lock(&root.join("download.lock"))?;

        self.authenticated_html(RequestKind::Progress, &path, session)
    }

    pub(crate) fn verify_session_at(&self, root: &Path, session: &str) -> Result<u64, ClientError> {
        let _guard = cache::lock(&root.join("download.lock"))?;

        self.verify_session_response(session)
    }

    #[cfg(feature = "cli")]
    pub(crate) fn verify_session(&self, session: &str) -> Result<u64, ClientError> {
        self.verify_session_at(&cache::root()?, session)
    }

    fn request<T>(
        &self,
        kind: RequestKind,
        path: &str,
        session: &str,
        consume: impl FnOnce(Response) -> Result<T, ClientError>,
    ) -> Result<T, ClientError> {
        let cookie = session_cookie(session)?;
        let url = format!("{}{path}", self.base_url);

        self.coordinator.execute(kind, |retry_after| {
            let response = self.client.get(url).header(COOKIE, cookie).send()?;

            if matches!(
                response.status(),
                StatusCode::TOO_MANY_REQUESTS | StatusCode::FORBIDDEN
            ) {
                *retry_after = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|value| value.to_str().ok())
                    .and_then(parse_retry_after);
            }

            consume(response)
        })
    }
}

fn parse_retry_after(value: &str) -> Option<u64> {
    let value = value.trim();

    if let Ok(seconds) = value.parse::<u64>() {
        return Some(seconds);
    }

    let timestamp = httpdate::parse_http_date(value)
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();

    let now = unix_timestamp().ok()?;

    Some(timestamp.saturating_sub(now))
}

fn user_agent(contact: Option<&str>) -> Result<HeaderValue, ClientError> {
    let Some(contact) = contact else {
        return Ok(HeaderValue::from_static(USER_AGENT));
    };

    if !valid_contact(contact) {
        return Err(ClientError::InvalidSyncContact);
    }

    HeaderValue::from_str(&format!("{USER_AGENT} contact: {contact}"))
        .map_err(|_| ClientError::InvalidSyncContact)
}

const fn select_contact<'a>(
    override_contact: Option<&'a str>,
    source: Option<&'a str>,
) -> Option<&'a str> {
    match override_contact {
        Some(contact) if valid_contact(contact) => Some(contact),
        _ => match source {
            Some(contact) if valid_contact(contact) => Some(contact),
            _ => None,
        },
    }
}

// Use the same syntax check in the HTTP builder and the build-time live guard.
const fn valid_contact(contact: &str) -> bool {
    const HTTPS_PREFIX: &[u8] = b"https://";

    let bytes = contact.as_bytes();
    if bytes.is_empty() || bytes.len() > 254 {
        return false;
    }

    let mut index = 0;
    while index < bytes.len() {
        if !matches!(bytes[index], b'!'..=b'~')
            || matches!(bytes[index], b'<' | b'>' | b'(' | b')' | b'\\' | b'"')
        {
            return false;
        }
        index += 1;
    }

    if bytes.len() > HTTPS_PREFIX.len() {
        let (scheme, rest) = bytes.split_at(HTTPS_PREFIX.len());
        if scheme.eq_ignore_ascii_case(HTTPS_PREFIX) {
            let mut end = 0;
            while end < rest.len() && !matches!(rest[end], b'/' | b'?' | b'#') {
                end += 1;
            }
            return public_domain(rest.split_at(end).0);
        }
    }

    let mut at = 0;
    while at < bytes.len() && bytes[at] != b'@' {
        let byte = bytes[at];
        if !(byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b'-'))
            || (byte == b'.' && (at == 0 || bytes[at - 1] == b'.'))
        {
            return false;
        }
        at += 1;
    }
    if at == 0 || at > 64 || at == bytes.len() || bytes[at - 1] == b'.' {
        return false;
    }
    let (mailbox, domain) = bytes.split_at(at + 1);
    !mailbox.eq_ignore_ascii_case(b"noreply@")
        && !mailbox.eq_ignore_ascii_case(b"no-reply@")
        && !mailbox.eq_ignore_ascii_case(b"no_reply@")
        && !mailbox.eq_ignore_ascii_case(b"do-not-reply@")
        && public_domain(domain)
}

const fn public_domain(host: &[u8]) -> bool {
    let mut start = 0;
    let mut end = 0;
    while end <= host.len() {
        if end == host.len() || host[end] == b'.' {
            let rest = host.split_at(start).1;
            if end == start
                || end - start > 63
                || host[start] == b'-'
                || host[end - 1] == b'-'
                || rest.eq_ignore_ascii_case(b"example.com")
                || rest.eq_ignore_ascii_case(b"example.net")
                || rest.eq_ignore_ascii_case(b"example.org")
            {
                return false;
            }
            if end == host.len() {
                // A public DNS name has a suffix. This also rejects IP literals.
                return start > 0
                    && host[start].is_ascii_alphabetic()
                    && !rest.eq_ignore_ascii_case(b"localhost")
                    && !rest.eq_ignore_ascii_case(b"local")
                    && !rest.eq_ignore_ascii_case(b"internal")
                    && !rest.eq_ignore_ascii_case(b"lan")
                    && !rest.eq_ignore_ascii_case(b"arpa")
                    && !rest.eq_ignore_ascii_case(b"example")
                    && !rest.eq_ignore_ascii_case(b"invalid")
                    && !rest.eq_ignore_ascii_case(b"test");
            }
            start = end + 1;
        } else if !(host[end].is_ascii_alphanumeric() || host[end] == b'-') {
            return false;
        }
        end += 1;
    }
    false
}

fn validate_mime_type(content_type: Option<&str>, expected: &str) -> Result<(), ClientError> {
    let mime = content_type
        .and_then(|value| value.split(';').next())
        .map(str::trim);

    if mime.is_some_and(|value| value.eq_ignore_ascii_case(expected)) {
        Ok(())
    } else {
        Err(ClientError::InvalidResponse)
    }
}

fn parse_account_id(document: &Html) -> Option<u64> {
    let input_selector =
        Selector::parse(r#"label > input[type="radio"][name="display_name"][value="anonymous"]"#)
            .expect("Valid anonymous account selector");

    if document.select(&input_selector).count() != 1 {
        return None;
    }

    let span_selector = Selector::parse(
        r#"label > input[type="radio"][name="display_name"][value="anonymous"] + span"#,
    )
    .expect("Valid anonymous account label selector");

    let mut spans = document.select(&span_selector);

    let span = spans.next()?;

    if spans.next().is_some() {
        return None;
    }

    let text = span.text().collect::<String>();

    let value = text
        .trim()
        .strip_prefix("(anonymous user #")?
        .strip_suffix(')')?;

    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    value.parse::<u64>().ok().filter(|id| *id != 0)
}

pub(crate) fn has_logout_link(document: &Html) -> bool {
    let selector = Selector::parse("a[href]").expect("Valid logout link selector");

    document
        .select(&selector)
        .filter_map(|element| element.value().attr("href"))
        .any(|path| {
            path == "/auth/logout"
                || path
                    .strip_prefix('/')
                    .and_then(|path| path.strip_suffix("/auth/logout"))
                    .is_some_and(|year| {
                        year.len() == 4 && year.bytes().all(|byte| byte.is_ascii_digit())
                    })
        })
}

pub(super) fn session_cookie(session: &str) -> Result<HeaderValue, ClientError> {
    if session.is_empty()
        || !session.bytes().all(|byte| {
            matches!(
                byte,
                b'!'
                    | b'#'..=b'+'
                    | b'-'..=b':'
                    | b'<'..=b'['
                    | b']'..=b'~'
            )
        })
    {
        return Err(ClientError::InvalidSession);
    }

    let mut value = HeaderValue::from_str(&format!("session={session}"))
        .map_err(|_| ClientError::InvalidSession)?;

    value.set_sensitive(true);

    Ok(value)
}

fn validate_status(status: StatusCode) -> Result<(), ClientError> {
    match status {
        StatusCode::OK => Ok(()),

        StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED => Err(ClientError::Unauthorized),

        StatusCode::FORBIDDEN => Err(ClientError::Forbidden),

        StatusCode::NOT_FOUND => Err(ClientError::InputUnavailable),

        StatusCode::TOO_MANY_REQUESTS => Err(ClientError::RateLimited),

        status => Err(ClientError::UnexpectedStatus(status)),
    }
}

fn validate_content_type(content_type: Option<&str>) -> Result<(), ClientError> {
    validate_mime_type(content_type, "text/plain")
}

#[cfg(test)]
mod tests;
