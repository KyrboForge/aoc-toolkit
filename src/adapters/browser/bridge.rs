use std::net::SocketAddr;
use std::time::{Duration, Instant};

use tiny_http::{Method, Request, Response, Server};
use uuid::Uuid;

use crate::client::error::ClientError;


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BridgeState {
    WaitingForPairing,
    Paired,
    Completed,
}

pub(crate) struct BrowserBridge {
    server: Server,
    address: SocketAddr,
    pairing_code: String,
    state: BridgeState,
}

impl BrowserBridge {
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
            && request.body_length() == Some(0)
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

#[cfg(test)]
mod tests;
