use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;

use reqwest::StatusCode;
use reqwest::blocking::Client;

#[test]
fn accepts_correct_pairing_code() {
    let bridge = BrowserBridge::start().unwrap();

    let url = format!("http://127.0.0.1:{}/probe", bridge.port());

    let code = bridge.pairing_code().to_owned();

    let worker = std::thread::spawn(move || bridge.wait(Duration::from_secs(10)));

    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();

    let response = client
        .post(&url)
        .header("X-Aoc-Pairing", code)
        .send()
        .unwrap();

    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    worker.join().unwrap().unwrap();
}

#[test]
fn rejects_incorrect_pairing_code() {
    let bridge = BrowserBridge::start().unwrap();

    let url = format!("http://127.0.0.1:{}/probe", bridge.port());

    let code = bridge.pairing_code().to_owned();

    let worker = std::thread::spawn(move || bridge.wait(Duration::from_secs(10)));

    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();

    let response = client
        .post(&url)
        .header("X-Aoc-Pairing", "incorrect")
        .send()
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let response = client
        .post(&url)
        .header("X-Aoc-Pairing", code)
        .send()
        .unwrap();

    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    worker.join().unwrap().unwrap();
}

#[test]
fn times_out_without_connection() {
    let bridge = BrowserBridge::start().unwrap();

    assert!(matches!(
        bridge.wait(Duration::from_millis(50)),
        Err(ClientError::BridgeTimeout)
    ));
}

#[test]
fn generates_pairing_url() {
    let bridge = BrowserBridge::start().unwrap();

    assert_eq!(
        bridge.pairing_url(),
        format!(
            "http://127.0.0.1:{}/pair#{}",
            bridge.port(),
            bridge.pairing_code()
        )
    );
}

#[test]
fn rejects_non_empty_body() {
    let bridge = BrowserBridge::start().unwrap();

    let url = format!("http://127.0.0.1:{}/probe", bridge.port());

    let code = bridge.pairing_code().to_owned();

    let worker = std::thread::spawn(move || bridge.wait(Duration::from_secs(10)));

    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();

    let response = client
        .post(&url)
        .header("X-Aoc-Pairing", &code)
        .body("unexpected-body")
        .send()
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let response = client
        .post(&url)
        .header("X-Aoc-Pairing", &code)
        .header("Content-Length", "0")
        .send()
        .unwrap();

    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    worker.join().unwrap().unwrap();
}

#[test]
fn serves_pairing_page() {
    let bridge = BrowserBridge::start().unwrap();

    let url = format!("http://127.0.0.1:{}/pair", bridge.port());

    let worker = std::thread::spawn(move || bridge.wait(Duration::from_secs(2)));

    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(1))
        .build()
        .unwrap();

    let response = client.get(&url).send().unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    assert_eq!(
        response.headers()["content-type"],
        "text/html; charset=utf-8"
    );

    assert_eq!(response.headers()["cache-control"], "no-store");

    assert_eq!(response.headers()["referrer-policy"], "no-referrer");

    assert!(response.text().unwrap().contains("AOC Toolkit"));

    assert!(matches!(
        worker.join().unwrap(),
        Err(ClientError::BridgeTimeout)
    ));
}

#[test]
fn rejects_get_probe() {
    let bridge = BrowserBridge::start().unwrap();

    let url = format!("http://127.0.0.1:{}/probe", bridge.port());

    let code = bridge.pairing_code().to_owned();

    let worker = std::thread::spawn(move || bridge.wait(Duration::from_secs(10)));

    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();

    let response = client
        .get(&url)
        .header("X-Aoc-Pairing", &code)
        .send()
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let response = client
        .post(&url)
        .header("X-Aoc-Pairing", &code)
        .send()
        .unwrap();

    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    worker.join().unwrap().unwrap();
}

fn send_raw_request(port: u16, request: &str) -> StatusCode {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();

    let timeout = Some(Duration::from_secs(5));

    stream.set_read_timeout(timeout).unwrap();
    stream.set_write_timeout(timeout).unwrap();

    stream.write_all(request.as_bytes()).unwrap();
    stream.flush().unwrap();

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();

    reader.read_line(&mut status_line).unwrap();

    let status = status_line
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();

    StatusCode::from_u16(status).unwrap()
}

#[test]
fn accepts_empty_body_variants() {
    for content_length in ["", "Content-Length: 0\r\n"] {
        let bridge = BrowserBridge::start().unwrap();

        let port = bridge.port();
        let code = bridge.pairing_code().to_owned();

        let worker = std::thread::spawn(move || bridge.wait(Duration::from_secs(10)));

        let request = format!(
            "POST /probe HTTP/1.1\r\n\
             Host: 127.0.0.1:{port}\r\n\
             X-Aoc-Pairing: {code}\r\n\
             {content_length}\
             Connection: close\r\n\
             \r\n"
        );

        assert_eq!(send_raw_request(port, &request), StatusCode::NO_CONTENT);

        worker.join().unwrap().unwrap();
    }
}

#[test]
fn rejects_invalid_probe_requests() {
    let bridge = BrowserBridge::start().unwrap();

    let port = bridge.port();
    let code = bridge.pairing_code().to_owned();

    let worker = std::thread::spawn(move || bridge.wait(Duration::from_secs(30)));

    let valid_host = format!("Host: 127.0.0.1:{port}\r\n");
    let valid_pairing = format!("X-Aoc-Pairing: {code}\r\n");

    let cases = [
        (
            "missing pairing header",
            "/probe",
            valid_host.clone(),
            String::new(),
            String::new(),
            "",
        ),
        (
            "duplicate pairing header",
            "/probe",
            valid_host.clone(),
            format!("{valid_pairing}{valid_pairing}"),
            String::new(),
            "",
        ),
        (
            "invalid host",
            "/probe",
            "Host: example.com\r\n".to_owned(),
            valid_pairing.clone(),
            String::new(),
            "",
        ),
        (
            "unknown path",
            "/unknown",
            valid_host.clone(),
            valid_pairing.clone(),
            String::new(),
            "",
        ),
        (
            "duplicate content length",
            "/probe",
            valid_host.clone(),
            valid_pairing.clone(),
            "Content-Length: 0\r\nContent-Length: 0\r\n".to_owned(),
            "",
        ),
        (
            "invalid content length",
            "/probe",
            valid_host.clone(),
            valid_pairing.clone(),
            "Content-Length: invalid\r\n".to_owned(),
            "",
        ),
        (
            "transfer encoding",
            "/probe",
            valid_host.clone(),
            valid_pairing.clone(),
            "Transfer-Encoding: chunked\r\n".to_owned(),
            "0\r\n\r\n",
        ),
    ];

    for (name, path, host, pairing, headers, body) in cases {
        let request = format!(
            "POST {path} HTTP/1.1\r\n\
             {host}\
             {pairing}\
             {headers}\
             Connection: close\r\n\
             \r\n\
             {body}"
        );

        let status = send_raw_request(port, &request);

        assert!(
            matches!(status, StatusCode::FORBIDDEN | StatusCode::BAD_REQUEST),
            "Unexpected response for {name}: {status}"
        );
    }

    let valid_request = format!(
        "POST /probe HTTP/1.1\r\n\
         {valid_host}\
         {valid_pairing}\
         Content-Length: 0\r\n\
         Connection: close\r\n\
         \r\n"
    );

    assert_eq!(
        send_raw_request(port, &valid_request),
        StatusCode::NO_CONTENT
    );

    worker.join().unwrap().unwrap();
}
