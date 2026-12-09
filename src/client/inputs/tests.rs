use super::test_server::InputServer;
use super::*;

use crate::client::test_support::serve_once;
use std::thread;
use tempfile::tempdir;

#[test]
fn generates_expected_input_path() {
    let directory = tempdir().unwrap();

    let store = InputStore::new(directory.path(), 123, "test-session".to_owned());

    assert_eq!(
        store.input_path(2026, 1),
        directory.path().join("inputs/123/2026/1.txt"),
    );
}

#[test]
fn returns_cached_input_without_http_client() {
    let directory = tempdir().unwrap();

    let mut store = InputStore::new(directory.path(), 123, "test-session".to_owned());

    let path = store.input_path(2026, 1);

    cache::store(&path, "cached-input\n").unwrap();

    let (input, source) = store.get_with_source(2026, 1).unwrap();

    assert_eq!(input, "cached-input\n");
    assert_eq!(source, InputSource::Cached);
    assert!(store.http.is_none());
}

#[test]
fn returns_cache_miss_for_missing_file() {
    let directory = tempdir().unwrap();

    let cached = InputStore::read_cached(&directory.path().join("missing.txt")).unwrap();

    assert_eq!(cached, None);
}

#[test]
fn returns_cache_miss_for_empty_file() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("empty.txt");

    fs::write(&path, "").unwrap();

    assert_eq!(InputStore::read_cached(&path).unwrap(), None,);
}

#[test]
fn creates_cache_directories() {
    let directory = tempdir().unwrap();

    let store = InputStore::new(directory.path(), 123, "test-session".to_owned());

    let path = store.input_path(2026, 5);

    cache::store(&path, "input").unwrap();

    assert_eq!(fs::read_to_string(path).unwrap(), "input",);
}

#[test]
fn reports_invalid_cached_content() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("invalid.txt");

    fs::write(&path, [0xff]).unwrap();

    assert!(matches!(
        InputStore::read_cached(&path),
        Err(ClientError::Io { .. })
    ));
}

#[cfg(feature = "cli")]
#[test]
fn submission_reports_an_unreadable_cache_without_its_path() {
    let directory = tempfile::tempdir().unwrap();
    let store = InputStore::new(directory.path(), 123, "test-session".to_owned());
    let path = store.input_path(2025, 1);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, [0xff]).unwrap();

    assert!(matches!(
        store.require_cached(2025, 1),
        Err(crate::ClientError::InputUnavailable)
    ));
}

#[test]
fn replaces_existing_cached_input() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("2026/1.txt");

    cache::store(&path, "old-input\n").unwrap();
    cache::store(&path, "new-input\n").unwrap();

    assert_eq!(fs::read_to_string(path).unwrap(), "new-input\n");
}

#[test]
fn preserves_input_bytes() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("2026/1.txt");
    let input = "first\r\nsecond\n\n";

    cache::store(&path, input).unwrap();

    assert_eq!(fs::read(path).unwrap(), input.as_bytes());
}

#[test]
fn does_not_leave_temporary_files_after_store() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("1.txt");

    cache::store(&path, "input\n").unwrap();

    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn resolves_platform_global_cache_root() {
    match dirs::cache_dir() {
        Some(root) => {
            assert_eq!(
                InputStore::global_cache_root().unwrap(),
                root.join("kyrboforge").join("aoc-toolkit").join("inputs")
            );
        }
        None => {
            assert!(matches!(
                InputStore::global_cache_root(),
                Err(ClientError::CacheDirectoryUnavailable)
            ));
        }
    }
}

#[test]
fn isolates_inputs_between_accounts() {
    let directory = tempdir().unwrap();

    let mut first = InputStore::new(directory.path(), 123, "first-session".to_owned());

    let mut second = InputStore::new(directory.path(), 456, "second-session".to_owned());

    cache::store(&first.input_path(2026, 1), "first-input").unwrap();

    cache::store(&second.input_path(2026, 1), "second-input").unwrap();

    assert_eq!(first.get(2026, 1).unwrap(), "first-input");

    assert_eq!(second.get(2026, 1).unwrap(), "second-input");
}

#[test]
fn reuses_cache_after_session_rotation() {
    let directory = tempdir().unwrap();

    let first = InputStore::new(directory.path(), 123, "old-session".to_owned());

    cache::store(&first.input_path(2026, 1), "cached-input").unwrap();

    let mut second = InputStore::new(directory.path(), 123, "new-session".to_owned());

    assert_eq!(second.get(2026, 1).unwrap(), "cached-input");

    assert!(second.http.is_none());
}

#[test]
fn remembers_account_for_session() {
    let directory = tempdir().unwrap();
    let root = directory.path();

    session::SessionStore::remember_account_at(root, "test-session", 123).unwrap();

    assert_eq!(
        session::SessionStore::known_account(root, "test-session",).unwrap(),
        Some(123)
    );

    assert_eq!(
        session::SessionStore::known_account(root, "another-session",).unwrap(),
        None
    );
}

#[test]
fn cache_hits_do_not_acquire_download_lock() {
    let directory = tempdir().unwrap();

    let mut store = InputStore::new(directory.path(), 123, "test-session".to_owned());

    cache::store(&store.input_path(2025, 1), "cached-input").unwrap();

    let (input, source) = store.get_with_source(2025, 1).unwrap();

    assert_eq!(input, "cached-input");
    assert_eq!(source, InputSource::Cached);
    assert!(!store.download_lock.exists());
    assert!(store.http.is_none());
}

#[test]
fn shares_download_lock_between_accounts() {
    let directory = tempdir().unwrap();

    let first = InputStore::new(directory.path(), 123, "first-session".to_owned());

    let second = InputStore::new(directory.path(), 456, "second-session".to_owned());

    assert_eq!(first.download_lock, second.download_lock);
    assert_ne!(first.root, second.root);
}

#[test]
fn downloads_and_reuses_cached_input() {
    let directory = tempdir().unwrap();

    let (url, server) = serve_once(
        "200 OK",
        "Content-Type: text/plain\r\n",
        b"synthetic-input\n",
    );

    let mut store = InputStore::new(directory.path(), 123, "test-session".to_owned());

    store.http = Some(AocHttpClient::for_test(&url).unwrap());

    let (input, source) = store.get_with_source(2025, 1).unwrap();

    assert_eq!(source, InputSource::Downloaded);
    assert_eq!(input, "synthetic-input\n");

    assert_eq!(
        fs::read_to_string(store.input_path(2025, 1),).unwrap(),
        input,
    );

    server.join().unwrap();

    // The HTTP server is no longer available.
    let (cached, source) = store.get_with_source(2025, 1).unwrap();

    assert_eq!(source, InputSource::Cached);
    assert_eq!(cached, input);
}

#[test]
fn does_not_cache_failed_download() {
    let directory = tempdir().unwrap();

    let (url, server) = serve_once(
        "429 Too Many Requests",
        "Content-Type: text/plain\r\n",
        b"rate-limited",
    );

    let mut store = InputStore::new(directory.path(), 123, "test-session".to_owned());

    store.http = Some(AocHttpClient::for_test(&url).unwrap());

    assert!(matches!(
        store.get_with_source(2025, 1),
        Err(ClientError::RateLimited)
    ));

    assert!(!store.input_path(2025, 1).exists());

    server.join().unwrap();
}

#[test]
fn concurrent_stores_download_input_only_once() {
    use std::sync::Barrier;

    let directory = tempdir().unwrap();

    let (url, server) = serve_once("200 OK", "Content-Type: text/plain\r\n", b"shared-input\n");

    let mut first = InputStore::new(directory.path(), 123, "test-session".to_owned());

    let mut second = InputStore::new(directory.path(), 123, "test-session".to_owned());

    first.http = Some(AocHttpClient::for_test(&url).unwrap());

    second.http = Some(AocHttpClient::for_test(&url).unwrap());

    let barrier = Barrier::new(2);

    let (first_result, second_result) = thread::scope(|scope| {
        let first_handle = scope.spawn(|| {
            barrier.wait();

            first.get_with_source(2025, 1).unwrap()
        });

        let second_handle = scope.spawn(|| {
            barrier.wait();

            second.get_with_source(2025, 1).unwrap()
        });

        (first_handle.join().unwrap(), second_handle.join().unwrap())
    });

    assert_eq!(first_result.0, "shared-input\n");
    assert_eq!(second_result.0, "shared-input\n");

    assert!(matches!(
        (first_result.1, second_result.1),
        (InputSource::Downloaded, InputSource::Cached)
            | (InputSource::Cached, InputSource::Downloaded)
    ));

    server.join().unwrap();
}

#[test]
fn refresh_replaces_existing_input_and_preserves_other_accounts() {
    let directory = tempdir().unwrap();
    let (url, server) = serve_once("200 OK", "Content-Type: text/plain\r\n", b"fresh-input\n");
    let mut store = InputStore::new(directory.path(), 123, "test-session".to_owned());
    let other = InputStore::new(directory.path(), 456, "other-session".to_owned());
    let path = store.input_path(2025, 1);
    let other_path = other.input_path(2025, 1);
    cache::store(&path, "cached-input\n").unwrap();
    cache::store(&other_path, "other-input\n").unwrap();
    store.http = Some(AocHttpClient::for_test(&url).unwrap());

    let (input, source) = store.refresh(2025, 1).unwrap();

    assert_eq!(source, InputSource::Downloaded);
    assert_eq!(input, "fresh-input\n");
    assert_eq!(fs::read_to_string(path).unwrap(), input);
    assert_eq!(fs::read_to_string(other_path).unwrap(), "other-input\n");
    assert!(store.download_lock.exists());
    server.join().unwrap();

    assert_eq!(
        store.get_with_source(2025, 1).unwrap(),
        (input, InputSource::Cached),
    );
}

#[test]
fn failed_refresh_preserves_existing_input() {
    let directory = tempdir().unwrap();
    let mut store = InputStore::new(directory.path(), 123, "test-session".to_owned());
    let path = store.input_path(2025, 1);
    cache::store(&path, "existing-input\n").unwrap();

    for (status, body) in [
        ("429 Too Many Requests", "rate-limited"),
        ("200 OK", "  \n"),
    ] {
        let (url, server) = serve_once(status, "Content-Type: text/plain\r\n", body.as_bytes());
        store.http = Some(AocHttpClient::for_test(&url).unwrap());

        assert!(store.refresh(2025, 1).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "existing-input\n");
        server.join().unwrap();
    }
}

#[test]
fn input_stores_with_same_account_use_independent_cache_roots() {
    let first_root = tempdir().unwrap();
    let second_root = tempdir().unwrap();
    let mut first = InputStore::new(first_root.path(), 123, "test-session".to_owned());
    let mut second = InputStore::new(second_root.path(), 123, "test-session".to_owned());

    cache::store(&first.input_path(2026, 1), "fixture-one\n").unwrap();
    cache::store(&second.input_path(2026, 1), "fixture-two\n").unwrap();

    assert_eq!(first.get(2026, 1).unwrap(), "fixture-one\n");
    assert_eq!(second.get(2026, 1).unwrap(), "fixture-two\n");
}

const UNLOCK: u64 = 1_764_565_200; // 2025-12-01 at 05:00 UTC
const UNLOCK_BODY: &str = "Please don't repeatedly request this endpoint before it unlocks!\n";
const ONE_LINE_BODY: &str = "Please don't repeatedly request this endpoint before it unlocks! The calendar countdown is synchronized with the server time; synthetic tail.";
const PLAIN: &str = "Content-Type: text/plain\r\n";

#[test]
fn definite_unavailability_is_remembered_across_stores() {
    let directory = tempdir().unwrap();
    let server = InputServer::new("404 Not Found", PLAIN, UNLOCK_BODY);
    let mut store = server.store(directory.path(), 123);

    assert!(matches!(
        store.get(2025, 1),
        Err(ClientError::InputNotUnlocked)
    ));
    let mut reopened = server.store(directory.path(), 123);
    let error = reopened.get(2025, 1).unwrap_err();
    assert!(matches!(error, ClientError::InputNegativeCached { .. }));
    assert!(
        error
            .to_string()
            .contains("No HTTP request for this input was sent")
    );
    assert_eq!(server.requests(), ["GET /2025/day/1/input HTTP/1.1"]);
}

#[test]
fn remembers_the_unlock_message_on_one_line() {
    let directory = tempdir().unwrap();
    let server = InputServer::new("404 Not Found", PLAIN, ONE_LINE_BODY);
    let mut store = server.store(directory.path(), 123);
    assert!(matches!(
        store.get(2025, 1),
        Err(ClientError::InputNotUnlocked)
    ));
}

#[test]
fn does_not_remember_ambiguous_failures() {
    for (status, headers, body) in [
        ("404 Not Found", PLAIN, "Not found"),
        ("404 Not Found", "Content-Type: text/html\r\n", UNLOCK_BODY),
        (
            "404 Not Found",
            PLAIN,
            "Please don't repeatedly request this endpoint before it unlocks!\nAmbiguous extra content",
        ),
        ("401 Unauthorized", PLAIN, UNLOCK_BODY),
        ("403 Forbidden", PLAIN, "Forbidden"),
        ("302 Found", "Location: /auth/login\r\n", ""),
        ("429 Too Many Requests", PLAIN, "Rate limited"),
        ("500 Internal Server Error", PLAIN, "Server error"),
        ("200 OK", PLAIN, ""),
    ] {
        let directory = tempdir().unwrap();
        let server = InputServer::new(status, headers, body);
        let mut store = server.store(directory.path(), 123);
        assert!(store.get(2025, 1).is_err(), "{status}");
        assert_eq!(server.requests(), ["GET /2025/day/1/input HTTP/1.1"]);
        assert!(
            !store
                .input_path(2025, 1)
                .with_extension("unavailable")
                .exists()
        );

        let success = InputServer::new("200 OK", PLAIN, "synthetic input");
        let mut reopened = success.store(directory.path(), 123);
        assert_eq!(
            reopened.get(2025, 1).unwrap(),
            "synthetic input",
            "{status}"
        );
        assert_eq!(success.requests(), ["GET /2025/day/1/input HTTP/1.1"]);
    }
}

#[test]
fn isolates_negative_entries_by_account_year_and_day() {
    let directory = tempdir().unwrap();
    let server = InputServer::new("404 Not Found", PLAIN, UNLOCK_BODY);
    for (account, year, day) in [
        (123, 2025, 1),
        (456, 2025, 1),
        (123, 2024, 1),
        (123, 2025, 2),
    ] {
        let mut store = server.store(directory.path(), account);
        assert!(matches!(
            store.get(year, day),
            Err(ClientError::InputNotUnlocked)
        ));
    }
    assert_eq!(
        server.requests(),
        [
            "GET /2025/day/1/input HTTP/1.1",
            "GET /2025/day/1/input HTTP/1.1",
            "GET /2024/day/1/input HTTP/1.1",
            "GET /2025/day/2/input HTTP/1.1",
        ]
    );
}

#[test]
fn negative_entries_expire_at_ttl_or_unlock() {
    for (written, expires) in [(UNLOCK + 60, UNLOCK + 360), (UNLOCK - 120, UNLOCK)] {
        let directory = tempdir().unwrap();
        let server = InputServer::new("404 Not Found", PLAIN, UNLOCK_BODY);
        let mut store = server.store(directory.path(), 123);
        assert!(matches!(
            store.acquire_with_clock(2025, 1, false, || Ok(written)),
            Err(ClientError::InputNotUnlocked)
        ));
        let success = InputServer::new("200 OK", PLAIN, "synthetic input");
        let mut reopened = success.store(directory.path(), 123);
        assert!(matches!(
            reopened.acquire_with_clock(2025, 1, false, || Ok(expires - 1)),
            Err(ClientError::InputNegativeCached {
                retry_after_seconds: 1
            })
        ));
        assert_eq!(success.requests(), Vec::<String>::new());
        assert_eq!(
            reopened
                .acquire_with_clock(2025, 1, false, || Ok(expires))
                .unwrap(),
            ("synthetic input".to_owned(), InputSource::Downloaded)
        );
        assert_eq!(success.requests(), ["GET /2025/day/1/input HTTP/1.1"]);
        assert_eq!(server.requests(), ["GET /2025/day/1/input HTTP/1.1"]);
    }
}

#[test]
fn a_future_dated_negative_entry_still_defers_the_request() {
    let directory = tempdir().unwrap();
    let server = InputServer::new("404 Not Found", PLAIN, UNLOCK_BODY);
    let mut store = server.store(directory.path(), 123);
    assert!(matches!(
        store.acquire_with_clock(2025, 1, false, || Ok(UNLOCK + 600)),
        Err(ClientError::InputNotUnlocked)
    ));
    // The clock moved backwards after the marker was written.
    let success = InputServer::new("200 OK", PLAIN, "synthetic input");
    let mut reopened = success.store(directory.path(), 123);
    assert!(matches!(
        reopened.acquire_with_clock(2025, 1, false, || Ok(UNLOCK)),
        Err(ClientError::InputNegativeCached { .. })
    ));
    assert_eq!(success.requests(), Vec::<String>::new());
}

#[test]
fn refresh_bypasses_the_negative_entry_but_honors_the_request_coordinator() {
    let directory = tempdir().unwrap();
    let server = InputServer::new("404 Not Found", PLAIN, UNLOCK_BODY);
    let mut store = server.store(directory.path(), 123);
    assert!(matches!(
        store.get(2025, 1),
        Err(ClientError::InputNotUnlocked)
    ));
    assert!(matches!(
        store.refresh(2025, 1),
        Err(ClientError::RequestDeferred { .. })
    ));
    assert_eq!(server.requests(), ["GET /2025/day/1/input HTTP/1.1"]);

    // Model a later run eligible to send a request while the negative entry is still fresh.
    let success = InputServer::new("200 OK", PLAIN, "synthetic input");
    let mut reopened = success.store(directory.path(), 123);
    assert!(matches!(
        reopened.get(2025, 1),
        Err(ClientError::InputNegativeCached { .. })
    ));
    assert_eq!(success.requests(), Vec::<String>::new());
    assert_eq!(
        reopened.refresh(2025, 1).unwrap().1,
        InputSource::Downloaded
    );
    assert_eq!(success.requests(), ["GET /2025/day/1/input HTTP/1.1"]);
    assert!(
        !store
            .input_path(2025, 1)
            .with_extension("unavailable")
            .exists()
    );
}

#[test]
fn a_negative_response_during_refresh_preserves_the_cached_input() {
    let directory = tempdir().unwrap();
    let server = InputServer::new("404 Not Found", PLAIN, UNLOCK_BODY);
    let mut store = server.store(directory.path(), 123);
    let path = store.input_path(2025, 1);
    cache::store(&path, "cached input").unwrap();

    assert!(matches!(
        store.refresh(2025, 1),
        Err(ClientError::InputNotUnlocked)
    ));
    assert_eq!(store.get(2025, 1).unwrap(), "cached input");
    assert_eq!(fs::read_to_string(path).unwrap(), "cached input");
    assert_eq!(server.requests(), ["GET /2025/day/1/input HTTP/1.1"]);
}
