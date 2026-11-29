use super::*;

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
