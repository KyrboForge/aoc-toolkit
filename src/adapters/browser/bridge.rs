use std::net::SocketAddr;
use std::time::{Duration, Instant};

use tiny_http::{Header, Method, Request, Response, Server};
use uuid::Uuid;

use crate::client::error::ClientError;

const PAIRING_PAGE: &str = include_str!("pairing.html");

pub(crate) struct BrowserBridge {
    server: Server,
    address: SocketAddr,
    pairing_code: String,
}

impl BrowserBridge {
    pub(crate) fn pairing_url(&self) -> String {
        format!(
            "http://127.0.0.1:{}/pair#{}",
            self.port(),
            self.pairing_code()
        )
    }

    fn is_pairing_page(&self, request: &Request) -> bool {
        let host = self.address.to_string();

        request.method() == &Method::Get
            && request.url() == "/pair"
            && header(request, "Host") == Some(host.as_str())
    }
    pub(crate) fn start() -> Result<Self, ClientError> {
        let server = Server::http(("127.0.0.1", 0)).map_err(|_| ClientError::BridgeUnavailable)?;

        let address = server
            .server_addr()
            .to_ip()
            .ok_or(ClientError::BridgeUnavailable)?;

        let pairing_code = Uuid::new_v4().simple().to_string();

        Ok(Self {
            server,
            address,
            pairing_code,
        })
    }

    pub(crate) fn port(&self) -> u16 {
        self.address.port()
    }

    pub(crate) fn pairing_code(&self) -> &str {
        &self.pairing_code
    }

    pub(crate) fn wait(self, timeout: Duration) -> Result<(), ClientError> {
        let started = Instant::now();

        loop {
            let remaining = timeout.saturating_sub(started.elapsed());

            if remaining.is_zero() {
                return Err(ClientError::BridgeTimeout);
            }

            let request = self
                .server
                .recv_timeout(remaining)
                .map_err(|_| ClientError::BridgeUnavailable)?
                .ok_or(ClientError::BridgeTimeout)?;

            if self.is_pairing_page(&request) {
                request
                    .respond(pairing_page())
                    .map_err(|_| ClientError::BridgeUnavailable)?;

                continue;
            }

            if self.accepts(&request) {
                request
                    .respond(Response::empty(204))
                    .map_err(|_| ClientError::BridgeUnavailable)?;

                return Ok(());
            }

            let _ = request.respond(Response::empty(403));
        }
    }

    fn accepts(&self, request: &Request) -> bool {
        let host = self.address.to_string();

        request.method() == &Method::Post
            && request.url() == "/probe"
            && has_empty_body(request)
            && header(request, "Host") == Some(host.as_str())
            && header(request, "X-Aoc-Pairing") == Some(self.pairing_code.as_str())
    }
}

fn header<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    let mut headers = request
        .headers()
        .iter()
        .filter(|header| header.field.equiv(name));

    let value = headers.next()?.value.as_str();

    if headers.next().is_some() {
        return None;
    }

    Some(value)
}

fn has_empty_body(request: &Request) -> bool {
    if request
        .headers()
        .iter()
        .any(|header| header.field.equiv("Transfer-Encoding"))
    {
        return false;
    }

    let mut lengths = request
        .headers()
        .iter()
        .filter(|header| header.field.equiv("Content-Length"));

    let length = lengths.next();

    if lengths.next().is_some() {
        return false;
    }

    match length {
        None => matches!(request.body_length(), None | Some(0)),
        Some(header) => {
            let value = header.value.as_str();

            !value.is_empty()
                && value.bytes().all(|byte| byte == b'0')
                && request.body_length() == Some(0)
        }
    }
}
fn pairing_page() -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(PAIRING_PAGE)
        .with_header(
            Header::from_bytes("Content-Type", "text/html; charset=utf-8")
                .expect("Valid static header"),
        )
        .with_header(Header::from_bytes("Cache-Control", "no-store").expect("Valid static header"))
        .with_header(
            Header::from_bytes("Referrer-Policy", "no-referrer").expect("Valid static header"),
        )
        .with_header(
            Header::from_bytes(
                "Content-Security-Policy",
                "default-src 'none'; frame-ancestors 'none'",
            )
            .expect("Valid static header"),
        )
}

#[cfg(test)]
mod tests;
