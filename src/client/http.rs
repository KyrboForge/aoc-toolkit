use std::path::Path;
use std::time::Duration;

use super::error::ClientError;
use crate::client::cache;
use reqwest::{
    StatusCode,
    blocking::{Client, ClientBuilder},
    header::{CONTENT_TYPE, COOKIE, HeaderValue},
    redirect::Policy,
};
use scraper::{Html, Selector};

const BASE_URL: &str = "https://adventofcode.com";

const USER_AGENT: &str = concat!(
    "aoc-toolkit/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/KyrboForge/aoc-toolkit/issues)"
);

pub(crate) struct AocHttpClient {
    client: Client,
    base_url: String,
}

impl AocHttpClient {
    pub(crate) fn new() -> Result<Self, ClientError> {
        Self::build(
            BASE_URL,
            Client::builder(),
            HeaderValue::from_static(USER_AGENT),
        )
    }

    #[cfg(feature = "cli")]
    pub(crate) fn for_star_sync(contact: Option<&str>) -> Result<Self, ClientError> {
        Self::build(BASE_URL, Client::builder(), star_sync_user_agent(contact)?)
    }

    fn build(
        base_url: &str,
        builder: ClientBuilder,
        user_agent: HeaderValue,
    ) -> Result<Self, ClientError> {
        let client = builder
            .user_agent(user_agent)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .redirect(Policy::none())
            .build()?;

        Ok(Self {
            client,
            base_url: base_url.to_owned(),
        })
    }

    #[cfg(test)]
    pub(super) fn for_test(base_url: &str) -> Result<Self, ClientError> {
        Self::build(
            base_url,
            Client::builder().no_proxy(),
            HeaderValue::from_static(USER_AGENT),
        )
    }

    pub(super) fn fetch_input(
        &self,
        year: usize,
        day: usize,
        session: &str,
    ) -> Result<String, ClientError> {
        let cookie = session_cookie(session)?;

        let url = format!("{}/{year}/day/{day}/input", self.base_url);

        let response = self.client.get(url).header(COOKIE, cookie).send()?;

        validate_status(response.status())?;

        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok());

        validate_content_type(content_type)?;

        let bytes = response.bytes()?;

        let input = String::from_utf8(bytes.to_vec()).map_err(|_| ClientError::InvalidResponse)?;

        if input.trim().is_empty() {
            return Err(ClientError::InvalidResponse);
        }

        Ok(input)
    }

    fn verify_session_response(&self, session: &str) -> Result<u64, ClientError> {
        let document = self.authenticated_html("/settings", session)?;
        parse_account_id(&document).ok_or(ClientError::AccountIdentityUnavailable)
    }

    fn authenticated_html(&self, path: &str, session: &str) -> Result<Html, ClientError> {
        let cookie = session_cookie(session)?;
        let url = format!("{}{path}", self.base_url);

        let response = self.client.get(url).header(COOKIE, cookie).send()?;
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

        cache::with_request_cooldown(|| self.authenticated_html(&path, session))
    }

    pub(crate) fn verify_session_at(&self, root: &Path, session: &str) -> Result<u64, ClientError> {
        let _guard = cache::lock(&root.join("download.lock"))?;

        cache::with_request_cooldown(|| self.verify_session_response(session))
    }

    #[cfg(feature = "cli")]
    pub(crate) fn verify_session(&self, session: &str) -> Result<u64, ClientError> {
        self.verify_session_at(&cache::root()?, session)
    }
}

#[cfg(feature = "cli")]
fn star_sync_user_agent(contact: Option<&str>) -> Result<HeaderValue, ClientError> {
    let Some(contact) = contact else {
        return Ok(HeaderValue::from_static(USER_AGENT));
    };

    let contact = contact.trim();
    if contact.is_empty() || !contact.is_ascii() {
        return Err(ClientError::InvalidSyncContact);
    }

    HeaderValue::from_str(&format!("{USER_AGENT} contact: {contact}"))
        .map_err(|_| ClientError::InvalidSyncContact)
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

        StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            Err(ClientError::Unauthorized)
        }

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
