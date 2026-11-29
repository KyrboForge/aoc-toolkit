use super::*;

fn frame(payload: &[u8]) -> Vec<u8> {
    let length = u32::try_from(payload.len()).unwrap();

    let mut frame = length.to_ne_bytes().to_vec();

    frame.extend_from_slice(payload);

    frame
}

#[test]
fn responds_to_ping() {
    let input = frame(br#"{"type":"ping"}"#);
    let mut output = Vec::new();

    exchange(input.as_slice(), &mut output).unwrap();

    assert_eq!(output, frame(br#"{"type":"pong","protocol_version":1}"#));
}

#[test]
fn rejects_empty_message() {
    let input = frame(b"");

    assert!(matches!(
        exchange(input.as_slice(), Vec::new()),
        Err(ProtocolError::InvalidLength(0))
    ));
}

#[test]
fn rejects_oversized_message() {
    let input = (MAX_MESSAGE_SIZE + 1).to_ne_bytes();

    assert!(matches!(
        exchange(input.as_slice(), Vec::new()),
        Err(ProtocolError::InvalidLength(_))
    ));
}

#[test]
fn rejects_truncated_header() {
    let input = [0_u8; 2];

    assert!(matches!(
        exchange(input.as_slice(), Vec::new()),
        Err(ProtocolError::Io(_))
    ));
}

#[test]
fn rejects_truncated_payload() {
    let mut input = frame(br#"{"type":"ping"}"#);

    input.pop();

    assert!(matches!(
        exchange(input.as_slice(), Vec::new()),
        Err(ProtocolError::Io(_))
    ));
}

#[test]
fn rejects_invalid_json() {
    let input = frame(b"invalid");

    assert!(matches!(
        exchange(input.as_slice(), Vec::new()),
        Err(ProtocolError::Json(_))
    ));
}

#[test]
fn rejects_unknown_message_type() {
    let input = frame(br#"{"type":"unknown"}"#);

    assert!(matches!(
        exchange(input.as_slice(), Vec::new()),
        Err(ProtocolError::Json(_))
    ));
}

#[test]
fn rejects_unknown_fields() {
    let input = frame(br#"{"type":"ping","extra":true}"#);

    assert!(matches!(
        exchange(input.as_slice(), Vec::new()),
        Err(ProtocolError::Json(_))
    ));
}
