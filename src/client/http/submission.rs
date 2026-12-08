use std::io::Read;

use reqwest::{StatusCode, Url};

use super::{AocHttpClient, CONTENT_TYPE, COOKIE, RETRY_AFTER, parse_retry_after, session_cookie};
use crate::application::submission::{Answer, PuzzlePart, TransportError, TransportResponse};
use crate::client::{error::ClientError, request::RequestKind};

const MAX_RESPONSE_BYTES: u64 = 128 * 1024;
const NOT_SENT: TransportError = TransportError::NotSent {
    retry_after_seconds: None,
};

impl AocHttpClient {
    pub(in crate::client) fn post_answer(
        &self,
        session: &str,
        target: PuzzlePart,
        answer: &Answer,
    ) -> Result<TransportResponse, TransportError> {
        let cookie = session_cookie(session).map_err(|_| NOT_SENT)?;
        let mut url = Url::parse(&format!(
            "{}/{}/day/{}/answer",
            self.base_url,
            target.year(),
            target.day()
        ))
        .map_err(|_| NOT_SENT)?;
        url.query_pairs_mut()
            .append_pair("level", &target.part().to_string())
            .append_pair("answer", answer.as_str());
        // Use the URL form encoder. The answer only travels in the POST body.
        let form = url.query().ok_or(NOT_SENT)?.to_owned();
        url.set_query(None);
        let request = self
            .client
            .post(url)
            .header(COOKIE, cookie)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form)
            .build()
            .map_err(|_| NOT_SENT)?;

        let mut backoff_response = None;
        let mut reached_execute = false;
        let result = self
            .coordinator
            .execute(RequestKind::Submission, |retry_after| {
                reached_execute = true;
                let response = self.client.execute(request)?;
                let status = response.status();
                let server_wait = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|value| value.to_str().ok())
                    .and_then(parse_retry_after);
                let mut body = String::new();
                let received = response
                    .take(MAX_RESPONSE_BYTES + 1)
                    .read_to_string(&mut body)
                    .ok()
                    .filter(|&bytes| {
                        u64::try_from(bytes).is_ok_and(|bytes| bytes <= MAX_RESPONSE_BYTES)
                    })
                    .map_or(Err(TransportError::Ambiguous), |_| {
                        Ok(TransportResponse {
                            status: status.as_u16(),
                            body,
                            retry_after_seconds: server_wait,
                        })
                    });
                let limit = match status {
                    StatusCode::TOO_MANY_REQUESTS => ClientError::RateLimited,
                    StatusCode::FORBIDDEN => ClientError::Forbidden,
                    _ => return Ok(received),
                };
                *retry_after = server_wait;
                // Keep the response even if persisting shared backoff fails.
                // The status and header classify these denials even if the body is unusable.
                backoff_response = Some(received.unwrap_or_else(|_| TransportResponse {
                    status: status.as_u16(),
                    body: String::new(),
                    retry_after_seconds: server_wait,
                }));
                Err(limit)
            });
        if let Some(response) = backoff_response {
            return Ok(response);
        }
        match result {
            Ok(response) => response,
            Err(ClientError::RequestDeferred {
                retry_after_seconds,
            }) if !reached_execute => Err(TransportError::NotSent {
                retry_after_seconds: Some(retry_after_seconds),
            }),
            Err(_) if !reached_execute => Err(NOT_SENT),
            // Redirects and reqwest retries are disabled. Hyper only retries a
            // pooled send when it returns the original, unsent request.
            Err(ClientError::Http(error)) if error.is_connect() || error.is_builder() => {
                Err(NOT_SENT)
            }
            Err(_) => Err(TransportError::Ambiguous),
        }
    }
}

#[cfg(test)]
mod tests;
