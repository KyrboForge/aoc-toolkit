use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::num::NonZeroU64;
use std::path::Path;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use reqwest::{blocking::Client, header::HeaderValue};

use super::*;
use crate::application::progress::{StarStore, VerifiedStar};
use crate::application::submission::{
    SubmissionError, SubmissionOutcome, SubmissionStore, SubmissionTransport, parse_response,
};
use crate::client::http::USER_AGENT;
use crate::client::request::RequestCoordinator;

const ACCOUNT: NonZeroU64 = NonZeroU64::MIN;
const NOW: u64 = 1_767_225_600;
const SESSION: &str = "synthetic-session";

fn target() -> PuzzlePart {
    PuzzlePart::new(2025, 1, 1).unwrap()
}

fn answer() -> Answer {
    Answer::new("synthetic &+=é").unwrap()
}

fn serve(
    respond: impl FnOnce(&mut TcpStream) + Send + 'static,
) -> (String, JoinHandle<(String, Vec<u8>)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let worker = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        let (mut stream, _) = loop {
            match listener.accept() {
                Ok(connection) => break connection,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "Expected submission POST");
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("Local listener failed: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&mut stream);
        let mut headers = String::new();
        loop {
            assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
            if headers.ends_with("\r\n\r\n") {
                break;
            }
        }
        let length: usize = headers
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length: ")?
                    .parse()
                    .ok()
            })
            .unwrap();
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        respond(&mut stream);
        drop(stream);
        thread::sleep(Duration::from_millis(30));
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        (headers, body)
    });
    (base, worker)
}

fn http(base: &str, root: &Path) -> AocHttpClient {
    AocHttpClient::build(
        base,
        Client::builder().no_proxy(),
        HeaderValue::from_static(USER_AGENT),
        RequestCoordinator::at_root(root.to_owned()),
    )
    .unwrap()
}

fn write_response(stream: &mut TcpStream, status: &str, headers: &str, body: &str) {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
        body.len()
    )
    .unwrap();
}

struct LocalTransport(AocHttpClient);

impl SubmissionTransport for LocalTransport {
    fn account_id(&self) -> NonZeroU64 {
        ACCOUNT
    }

    fn post(
        &self,
        target: PuzzlePart,
        answer: &Answer,
    ) -> Result<TransportResponse, TransportError> {
        self.0.post_answer(SESSION, target, answer)
    }
}

#[test]
fn one_post_has_the_exact_form_and_redirect_is_not_followed() {
    let (base, worker) = serve(|stream| {
        write_response(stream, "302 Found", "Location: /auth/login\r\n", "");
    });
    let client = AocHttpClient::for_test(&base).unwrap();
    let received = client.post_answer(SESSION, target(), &answer()).unwrap();
    assert_eq!(parse_response(&received).0, SubmissionOutcome::Unknown);
    let (headers, body) = worker.join().unwrap();
    assert!(headers.starts_with("POST /2025/day/1/answer HTTP/1.1\r\n"));
    let headers = headers.to_ascii_lowercase();
    assert!(headers.contains("cookie: session=synthetic-session\r\n"));
    assert!(headers.contains(&format!(
        "user-agent: {}\r\n",
        USER_AGENT.to_ascii_lowercase()
    )));
    assert!(headers.contains("content-type: application/x-www-form-urlencoded\r\n"));
    assert_eq!(body, b"level=1&answer=synthetic+%26%2B%3D%C3%A9");
}

#[test]
fn peer_closing_after_receiving_the_post_leaves_an_ambiguous_attempt() {
    assert_attempt_stays_reserved(|_| {}, None);
}

#[test]
fn timeout_after_sending_the_post_leaves_an_ambiguous_attempt() {
    assert_attempt_stays_reserved(
        |_| thread::sleep(Duration::from_millis(600)),
        Some(Duration::from_millis(200)),
    );
}

fn assert_attempt_stays_reserved(
    respond: impl FnOnce(&mut TcpStream) + Send + 'static,
    timeout: Option<Duration>,
) {
    let (base, worker) = serve(respond);
    let directory = tempfile::tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().join("submissions"));
    let stars = [VerifiedStar::Unknown; 2];
    let pending = store
        .prepare(ACCOUNT, target(), answer(), stars, NOW)
        .unwrap();
    let mut client = AocHttpClient::for_test(&base).unwrap();
    if let Some(timeout) = timeout {
        // The production timeout is too long to wait out in a test.
        client.client = Client::builder()
            .no_proxy()
            .timeout(timeout)
            .build()
            .unwrap();
    }
    let transport = LocalTransport(client);
    assert_eq!(
        store
            .submit(pending.confirm(), stars, &transport, || NOW)
            .unwrap(),
        SubmissionOutcome::NetworkError
    );
    let star_store = StarStore::at_cache_root(directory.path()).with_submissions(
        SubmissionStore::at_root(directory.path().join("submissions")),
    );
    assert!(star_store.load(ACCOUNT, 2025).unwrap().is_none());
    worker.join().unwrap();
    let reopened = SubmissionStore::at_root(directory.path().join("submissions"));
    assert_eq!(reopened.cooldown_remaining(ACCOUNT, NOW).unwrap(), 300);
    assert!(matches!(
        reopened.prepare(ACCOUNT, target(), answer(), stars, NOW + 300),
        Err(SubmissionError::Unreconciled),
    ));
}

#[test]
fn coordinator_deferral_rolls_back_the_submission_reservation() {
    let directory = tempfile::tempdir().unwrap();
    let client = http("http://127.0.0.1:1", &directory.path().join("network"));
    client
        .coordinator
        .execute(RequestKind::Input, |_| Ok(()))
        .unwrap();
    let store = SubmissionStore::at_root(directory.path().join("submissions"));
    let stars = [VerifiedStar::Unknown; 2];
    let pending = store
        .prepare(ACCOUNT, target(), answer(), stars, NOW)
        .unwrap();
    assert!(matches!(
        store.submit(pending.confirm(), stars, &LocalTransport(client), || NOW),
        Err(SubmissionError::NotSent {
            retry_after_seconds: Some(1..=180),
            restore_error: None
        }),
    ));
    assert_eq!(store.history(ACCOUNT, 2025).unwrap(), []);
    assert_eq!(store.cooldown_remaining(ACCOUNT, NOW).unwrap(), 0);
}

#[test]
fn rate_limited_and_forbidden_responses_are_classified_and_backoff_is_shared() {
    for (status, outcome) in [
        ("429 Too Many Requests", SubmissionOutcome::Cooldown),
        ("403 Forbidden", SubmissionOutcome::AuthenticationRequired),
    ] {
        let (base, worker) = serve(move |stream| {
            write_response(stream, status, "Retry-After: 1200\r\n", "");
        });
        let directory = tempfile::tempdir().unwrap();
        let received = http(&base, directory.path())
            .post_answer(SESSION, target(), &answer())
            .unwrap();
        assert_eq!(parse_response(&received), (outcome, 1200));
        worker.join().unwrap();
        let result = http(&base, directory.path())
            .coordinator
            .execute(RequestKind::Input, |_| {
                panic!("Shared backoff must block input requests")
            });
        assert!(matches!(
            result,
            Err::<(), _>(ClientError::RequestDeferred {
                retry_after_seconds: 1100..=1200
            })
        ));
    }
}

#[test]
fn backoff_write_failure_does_not_discard_the_response() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("state.json");
    let reserved = directory.path().join("reserved.json");
    let state_path = path.clone();
    let saved_reservation = reserved.clone();
    let (base, worker) = serve(move |stream| {
        std::fs::rename(&state_path, saved_reservation).unwrap();
        std::fs::create_dir(&state_path).unwrap();
        write_response(stream, "429 Too Many Requests", "Retry-After: 1000\r\n", "");
    });
    let response = http(&base, directory.path())
        .post_answer(SESSION, target(), &answer())
        .unwrap();
    assert_eq!(
        parse_response(&response),
        (SubmissionOutcome::Cooldown, 1000)
    );
    worker.join().unwrap();
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(reserved, path).unwrap();
    let reopened = RequestCoordinator::at_root(directory.path().to_owned());
    assert!(matches!(
        reopened.execute::<()>(RequestKind::Input, |_| panic!(
            "The hold must block requests"
        )),
        Err(ClientError::RequestUnsettled)
    ));
}

#[test]
fn oversized_response_is_ambiguous() {
    let (base, worker) = serve(|stream| {
        write_response(stream, "200 OK", "", &"x".repeat(129 * 1024));
    });
    let result = AocHttpClient::for_test(&base)
        .unwrap()
        .post_answer(SESSION, target(), &answer());
    assert_eq!(result.err(), Some(TransportError::Ambiguous));
    worker.join().unwrap();
}

#[test]
fn bound_service_records_correct_and_incorrect_responses_without_raw_data() {
    for (article, outcome) in [
        ("That's the right answer!", SubmissionOutcome::Correct),
        ("That's not the right answer.", SubmissionOutcome::Incorrect),
        (
            "That's not the right answer; your answer is too high.",
            SubmissionOutcome::TooHigh,
        ),
        (
            "That's not the right answer; your answer is too low.",
            SubmissionOutcome::TooLow,
        ),
        ("Unrecognized response.", SubmissionOutcome::Unknown),
    ] {
        let (base, worker) = serve(move |stream| {
            let body = format!("<main><article>{article}</article></main>");
            write_response(stream, "200 OK", "", &body);
        });
        let directory = tempfile::tempdir().unwrap();
        let service = crate::application::submission::SubmissionService::new(
            SubmissionStore::at_root(directory.path().join("submissions")),
            StarStore::at_cache_root(directory.path()).with_submissions(SubmissionStore::at_root(
                directory.path().join("submissions"),
            )),
            LocalTransport(http(&base, &directory.path().join("network"))),
            || NOW,
        );
        let pending = service.prepare(target(), answer()).unwrap();
        assert_eq!(service.submit(pending.confirm()).unwrap(), outcome);
        worker.join().unwrap();
        let snapshot = service.stars().load(ACCOUNT, target().year()).unwrap();
        if outcome == SubmissionOutcome::Correct {
            let snapshot = snapshot.unwrap();
            assert_eq!(
                snapshot.star(target().day(), target().part()),
                VerifiedStar::Earned
            );
            assert_eq!(snapshot.star(target().day(), 2), VerifiedStar::Unknown);
            assert_eq!(snapshot.synced_at_unix_seconds(), 0);
        } else {
            assert!(snapshot.is_none());
        }
        let reopened = SubmissionStore::at_root(directory.path().join("submissions"));
        assert_eq!(reopened.history(ACCOUNT, 2025).unwrap()[0].outcome, outcome);
        let persisted =
            std::fs::read_to_string(directory.path().join("submissions/1.json")).unwrap();
        assert!(!persisted.contains(answer().as_str()));
        assert!(!persisted.contains(article));
        assert!(!persisted.contains(SESSION));
        let network = std::fs::read_to_string(directory.path().join("network/state.json")).unwrap();
        assert!(network.contains(r#""next_progress_at": 0,"#), "{network}");
    }
}

#[test]
fn server_errors_send_once_even_with_a_success_shaped_body() {
    for status in [
        "500 Internal Server Error",
        "502 Bad Gateway",
        "503 Service Unavailable",
        "504 Gateway Timeout",
    ] {
        let (base, worker) = serve(move |stream| {
            write_response(
                stream,
                status,
                "Retry-After: 360\r\n",
                "<main><article>That's the right answer!</article></main>",
            );
        });
        let directory = tempfile::tempdir().unwrap();
        let submissions = directory.path().join("submissions");
        let service = crate::application::submission::SubmissionService::new(
            SubmissionStore::at_root(submissions.clone()),
            StarStore::at_cache_root(directory.path())
                .with_submissions(SubmissionStore::at_root(submissions.clone())),
            LocalTransport(http(&base, &directory.path().join("network"))),
            || NOW,
        );
        let pending = service.prepare(target(), answer()).unwrap();
        assert_eq!(
            service.submit(pending.confirm()).unwrap(),
            SubmissionOutcome::Unknown
        );
        worker.join().unwrap();
        assert!(
            service
                .stars()
                .load(ACCOUNT, target().year())
                .unwrap()
                .is_none()
        );

        let reopened = SubmissionStore::at_root(submissions);
        assert_eq!(reopened.cooldown_remaining(ACCOUNT, NOW).unwrap(), 360);
        assert!(matches!(
            reopened.prepare(
                ACCOUNT,
                target(),
                answer(),
                [VerifiedStar::Unknown; 2],
                NOW + 360
            ),
            Err(SubmissionError::Unreconciled)
        ));
    }
}

#[test]
fn failed_connection_is_not_sent() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let response =
        AocHttpClient::for_test(&base)
            .unwrap()
            .post_answer(SESSION, target(), &answer());
    assert_eq!(response.err(), Some(NOT_SENT));
}

#[test]
fn retry_after_is_usable_when_rate_limit_body_is_truncated() {
    let (base, worker) = serve(|stream| {
        stream
            .write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1200\r\nContent-Length: 42\r\nConnection: close\r\n\r\n")
            .unwrap();
    });
    let directory = tempfile::tempdir().unwrap();
    let response = http(&base, directory.path())
        .post_answer(SESSION, target(), &answer())
        .unwrap();
    assert_eq!(
        parse_response(&response),
        (SubmissionOutcome::Cooldown, 1200)
    );
    worker.join().unwrap();
}

#[test]
fn invalid_response_after_sending_is_ambiguous() {
    for reply in [
        &b"not an HTTP response\r\n\r\n"[..],
        &b"HTTP/1.1 200 OK\r\nContent-Length: 42\r\nConnection: close\r\n\r\nshort"[..],
    ] {
        let (base, worker) = serve(move |stream| stream.write_all(reply).unwrap());
        let client = AocHttpClient::for_test(&base).unwrap();
        assert_eq!(
            client.post_answer(SESSION, target(), &answer()).err(),
            Some(TransportError::Ambiguous)
        );
        worker.join().unwrap();
    }
}

#[test]
fn unsettled_request_prevents_even_connecting_for_submission() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("state.json"),
        r#"{"schema_version":1,"state":{"next_request_at":1060,"next_progress_at":0,"blocked_until":0,"unsettled_since":1000}}"#,
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    assert_eq!(
        http(&base, directory.path())
            .post_answer(SESSION, target(), &answer())
            .err(),
        Some(NOT_SENT)
    );
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
fn concurrent_submission_processes_do_not_queue_and_backoff_survives() {
    use std::process::{Command, Stdio};
    use std::sync::mpsc;

    const ROLE: &str = "AOC_SUBMISSION_PROCESS_ROLE";
    const BASE: &str = "AOC_SUBMISSION_PROCESS_BASE";
    const NAME: &str = "client::http::submission::tests::concurrent_submission_processes_do_not_queue_and_backoff_survives";
    if let Ok(role) = std::env::var(ROLE) {
        run_submission_process(&role, &std::env::var(BASE).unwrap());
        return;
    }

    let root = tempfile::tempdir().unwrap();
    let (arrived, wait_for_post) = mpsc::channel();
    let (release, wait_for_release) = mpsc::channel();
    let (base, server) = serve(move |stream| {
        arrived.send(()).unwrap();
        wait_for_release
            .recv_timeout(Duration::from_secs(8))
            .unwrap();
        write_response(stream, "429 Too Many Requests", "Retry-After: 1200\r\n", "");
    });
    let child = |role: &str| {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", NAME, "--nocapture"])
            .current_dir(root.path())
            .env(ROLE, role)
            .env(BASE, &base)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let assert_passed = |output: std::process::Output| {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{stderr}"
        );
    };

    let first = child("send");
    wait_for_post.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut second = child("blocked");
    let deadline = Instant::now() + Duration::from_secs(5);
    while second.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            release.send(()).unwrap();
            let output = second.wait_with_output().unwrap();
            let first_output = first.wait_with_output().unwrap();
            server.join().unwrap();
            panic!(
                "Concurrent submission waited for the pending POST:\n{}\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
                String::from_utf8_lossy(&first_output.stderr),
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
    let blocked = second.wait_with_output().unwrap();
    release.send(()).unwrap();
    assert_passed(first.wait_with_output().unwrap());
    assert_passed(blocked);
    let (headers, _) = server.join().unwrap();
    assert!(headers.starts_with("POST "));
    assert_passed(child("read").wait_with_output().unwrap());
}

fn run_submission_process(role: &str, base: &str) {
    let root = std::env::current_dir().unwrap();
    let client = http(base, &root.join("network"));
    let store = SubmissionStore::at_root(root.join("submissions"));
    let second = NonZeroU64::new(2).unwrap();
    let stars = [VerifiedStar::Unknown; 2];
    if role == "read" {
        assert!(matches!(
            client.coordinator.submission_retry_after(),
            Ok(1100..=1200)
        ));
        assert_eq!(store.history(ACCOUNT, 2025).unwrap().len(), 1);
        assert_eq!(store.cooldown_remaining(ACCOUNT, NOW).unwrap(), 1200);
        assert_eq!(store.history(second, 2025).unwrap(), []);
        assert_eq!(store.cooldown_remaining(second, NOW).unwrap(), 0);
    } else if role == "send" {
        let pending = store
            .prepare(ACCOUNT, target(), answer(), stars, NOW)
            .unwrap();
        assert_eq!(
            store
                .submit(pending.confirm(), stars, &LocalTransport(client), || NOW)
                .unwrap(),
            SubmissionOutcome::Cooldown
        );
    } else {
        struct OtherAccount(AocHttpClient);
        impl SubmissionTransport for OtherAccount {
            fn account_id(&self) -> NonZeroU64 {
                NonZeroU64::new(2).unwrap()
            }

            fn post(
                &self,
                target: PuzzlePart,
                answer: &Answer,
            ) -> Result<TransportResponse, TransportError> {
                self.0.post_answer(SESSION, target, answer)
            }
        }

        assert!(matches!(
            store.prepare(ACCOUNT, target(), answer(), stars, NOW),
            Err(SubmissionError::InProgress)
        ));
        let pending = store
            .prepare(second, target(), answer(), stars, NOW)
            .unwrap();
        let sent = store.submit(pending.confirm(), stars, &OtherAccount(client), || NOW);
        assert!(
            matches!(
                sent,
                Err(SubmissionError::NotSent {
                    retry_after_seconds: None,
                    restore_error: None
                })
            ),
            "{sent:?}"
        );
    }
}
