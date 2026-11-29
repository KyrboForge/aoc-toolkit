use std::io::{self, Read, Write};

use serde::Deserialize;
use thiserror::Error;

const MAX_MESSAGE_SIZE: u32 = 4096;

const PONG: &[u8] = br#"{"type":"pong","protocol_version":1}"#;

#[derive(Debug, Error)]
pub(super) enum ProtocolError {
    #[error("Native messaging I/O error")]
    Io(#[from] io::Error),

    #[error("Invalid message length: {0}")]
    InvalidLength(u32),

    #[error("Invalid probe message")]
    Json(#[from] serde_json::Error),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    #[serde(rename = "type")]
    kind: RequestKind,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RequestKind {
    Ping,
}

pub(super) fn exchange(mut input: impl Read, mut output: impl Write) -> Result<(), ProtocolError> {
    let mut header = [0_u8; 4];

    input.read_exact(&mut header)?;

    let length = u32::from_ne_bytes(header);

    if length == 0 || length > MAX_MESSAGE_SIZE {
        return Err(ProtocolError::InvalidLength(length));
    }

    let mut payload = vec![0_u8; length as usize];

    input.read_exact(&mut payload)?;

    let request: Request = serde_json::from_slice(&payload)?;

    match request.kind {
        RequestKind::Ping => {
            let length = u32::try_from(PONG.len()).expect("Fixed response fits in u32");

            output.write_all(&length.to_ne_bytes())?;
            output.write_all(PONG)?;
            output.flush()?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests;
