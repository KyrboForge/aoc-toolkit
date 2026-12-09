mod contact_headers;

use super::*;
use crate::client::test_support::serve_once;

const ANONYMOUS_ACCOUNT: &str = r#"
<div>
    <label>
        <input type="radio"
               name="display_name"
               onchange="anon(true)"
               value="anonymous">
        <span>(anonymous user #123456)</span>
    </label>
</div>
"#;

fn account_id(body: &str) -> Option<u64> {
    parse_account_id(&Html::parse_document(body))
}

#[test]
fn creates_sensitive_session_cookie() {
    let cookie = session_cookie("abc123").unwrap();

    assert_eq!(cookie.to_str().unwrap(), "session=abc123");

    assert!(cookie.is_sensitive());
}

#[test]
fn rejects_invalid_session_tokens() {
    for token in ["", "invalid token", "abc\n123", "abc;other=123", "abc,123"] {
        assert!(matches!(
            session_cookie(token),
            Err(ClientError::InvalidSession)
        ));
    }
}

#[test]
fn accepts_successful_response() {
    assert!(validate_status(StatusCode::OK).is_ok());
}

#[test]
fn rejects_unauthorized_response() {
    assert!(matches!(
        validate_status(StatusCode::BAD_REQUEST),
        Err(ClientError::Unauthorized)
    ));
}

#[test]
fn rejects_rate_limited_response() {
    assert!(matches!(
        validate_status(StatusCode::TOO_MANY_REQUESTS),
        Err(ClientError::RateLimited)
    ));
}

#[test]
fn rejects_redirects() {
    assert!(matches!(
        validate_status(StatusCode::FOUND),
        Err(ClientError::UnexpectedStatus(_))
    ));
}

#[test]
fn accepts_plain_text_response() {
    for value in ["text/plain", "text/plain; charset=utf-8"] {
        assert!(validate_content_type(Some(value)).is_ok());
    }
}

#[test]
fn rejects_html_response() {
    assert!(matches!(
        validate_content_type(Some("text/html")),
        Err(ClientError::InvalidResponse)
    ));
}

#[test]
fn rejects_missing_content_type() {
    assert!(matches!(
        validate_content_type(None),
        Err(ClientError::InvalidResponse)
    ));
}

#[test]
fn detects_logout_link() {
    for path in [
        "/auth/logout",
        "/2025/auth/logout",
        "/2026/auth/logout",
        "/2027/auth/logout",
    ] {
        assert!(has_logout_link(&Html::parse_document(&format!(
            r#"<a href="{path}">Log Out</a>"#
        ))));
    }
}

#[test]
fn rejects_missing_logout_link() {
    for body in [
        "",
        r#"<a href="/auth/login">Log In</a>"#,
        r#"<a href="/invalid/auth/logout">Log Out</a>"#,
        r#"<a href="https://example.com/auth/logout">Log Out</a>"#,
    ] {
        assert!(!has_logout_link(&Html::parse_document(body)));
    }
}

#[test]
fn ignores_logout_link_inside_comment() {
    let body = r#"
        <!-- <a href="/auth/logout">Log Out</a> -->
    "#;

    assert!(!has_logout_link(&Html::parse_document(body)));
}

#[test]
fn extracts_account_identity() {
    assert_eq!(account_id(ANONYMOUS_ACCOUNT), Some(123_456),);
}

#[test]
fn rejects_missing_account_identity() {
    assert_eq!(account_id("<html></html>"), None);
}

#[test]
fn rejects_invalid_account_identity() {
    for value in ["", "abc", "0", "../123", "-123", "18446744073709551616"] {
        let body = ANONYMOUS_ACCOUNT.replace("123456", value);

        assert_eq!(account_id(&body), None);
    }
}

#[test]
fn rejects_ambiguous_account_identity() {
    let body = format!(
        "{ANONYMOUS_ACCOUNT}{}",
        ANONYMOUS_ACCOUNT.replace("123456", "456"),
    );

    assert_eq!(account_id(&body), None);
}

#[test]
fn rejects_duplicate_anonymous_options() {
    let body = format!("{ANONYMOUS_ACCOUNT}{ANONYMOUS_ACCOUNT}");

    assert_eq!(account_id(&body), None);
}

#[test]
fn ignores_unrelated_account_identity_text() {
    let body = format!(
        r"
        <header>
            <span>(anonymous user #999)</span>
        </header>

        {ANONYMOUS_ACCOUNT}

        <div>(anonymous user #888)</div>
        "
    );

    assert_eq!(account_id(&body), Some(123_456));
}

#[test]
fn rejects_unrelated_account_identity_text() {
    let body = r"
        <span>(anonymous user #999)</span>
    ";

    assert_eq!(account_id(body), None);
}

#[test]
fn rejects_identity_from_different_display_option() {
    let body = ANONYMOUS_ACCOUNT.replace(r#"value="anonymous""#, r#"value="custom""#);

    assert_eq!(account_id(&body), None);
}

#[test]
fn accepts_reordered_attributes() {
    let body = r#"
        <label>
            <input value="anonymous"
                   checked
                   name="display_name"
                   type="radio">

            <span>
                (anonymous user #123456)
            </span>
        </label>
    "#;

    assert_eq!(account_id(body), Some(123_456));
}

#[test]
fn downloads_input_with_expected_headers() {
    let (url, server) = serve_once(
        "200 OK",
        "Content-Type: text/plain\r\n",
        b"synthetic-input\n",
    );

    let client = AocHttpClient::for_test(&url).unwrap();

    let input = client.fetch_input(2025, 1, "test-session").unwrap();

    assert_eq!(input, "synthetic-input\n");

    let request = server.join().unwrap();

    assert_eq!(
        request.lines().next(),
        Some("GET /2025/day/1/input HTTP/1.1"),
    );

    assert!(
        request
            .lines()
            .any(|line| { line.eq_ignore_ascii_case("cookie: session=test-session",) })
    );

    assert!(
        request
            .lines()
            .any(|line| { line.eq_ignore_ascii_case(&format!("user-agent: {USER_AGENT}"),) })
    );
}

#[test]
fn rejects_http_error_responses() {
    for (status, expected) in [
        ("403 Forbidden", ClientError::Forbidden),
        ("404 Not Found", ClientError::InputUnavailable),
        ("429 Too Many Requests", ClientError::RateLimited),
    ] {
        let (url, server) = serve_once(status, "Content-Type: text/plain\r\n", b"error");

        let client = AocHttpClient::for_test(&url).unwrap();

        let error = client.fetch_input(2025, 1, "test-session").unwrap_err();

        assert_eq!(
            std::mem::discriminant(&error),
            std::mem::discriminant(&expected),
        );

        server.join().unwrap();
    }
}

#[test]
fn rejects_invalid_input_responses() {
    let cases: [(&str, &[u8]); 4] = [
        ("text/html", b"<html>Login required</html>"),
        ("text/plain", b""),
        ("text/plain", b" \n"),
        ("text/plain", &[0xff]),
    ];

    for (content_type, body) in cases {
        let headers = match content_type {
            "text/html" => "Content-Type: text/html\r\n",
            _ => "Content-Type: text/plain\r\n",
        };

        let (url, server) = serve_once("200 OK", headers, body);

        let client = AocHttpClient::for_test(&url).unwrap();

        assert!(matches!(
            client.fetch_input(2025, 1, "test-session"),
            Err(ClientError::InvalidResponse)
        ));

        server.join().unwrap();
    }
}

#[test]
fn does_not_follow_input_redirects() {
    let (url, server) = serve_once("302 Found", "Location: /redirected\r\n", b"");

    let client = AocHttpClient::for_test(&url).unwrap();

    assert!(matches!(
        client.fetch_input(2025, 1, "test-session"),
        Err(ClientError::UnexpectedStatus(StatusCode::FOUND))
    ));

    server.join().unwrap();
}

#[test]
fn verifies_authenticated_session() {
    let (url, server) = serve_once(
        "200 OK",
        "Content-Type: text/html\r\n",
        br#"
            <html>
                <a href="/2026/auth/logout">Log Out</a>

                <div>
                    <label>
                        <input type="radio"
                               name="display_name"
                               onchange="anon(true)"
                               value="anonymous">
                        <span>(anonymous user #123456)</span>
                    </label>
                </div>
            </html>
        "#,
    );

    let client = AocHttpClient::for_test(&url).unwrap();

    assert_eq!(
        client.verify_session_response("test-session").unwrap(),
        123_456,
    );

    let request = server.join().unwrap();

    assert_eq!(request.lines().next(), Some("GET /settings HTTP/1.1"),);
}

#[test]
fn rejects_expired_session_redirect() {
    let (url, server) = serve_once("302 Found", "Location: /auth/login\r\n", b"");

    let client = AocHttpClient::for_test(&url).unwrap();

    assert!(matches!(
        client.verify_session_response("test-session"),
        Err(ClientError::Unauthorized)
    ));

    server.join().unwrap();
}

#[test]
fn reports_session_verification_rate_limit() {
    let (url, server) = serve_once(
        "429 Too Many Requests",
        "Content-Type: text/plain\r\n",
        b"rate-limited",
    );

    let client = AocHttpClient::for_test(&url).unwrap();

    assert!(matches!(
        client.verify_session_response("test-session"),
        Err(ClientError::RateLimited)
    ));

    server.join().unwrap();
}

#[test]
fn rejects_unauthenticated_settings_page() {
    let (url, server) = serve_once(
        "200 OK",
        "Content-Type: text/html\r\n",
        br#"
            <html>
                <a href="/auth/login">Log In</a>
            </html>
        "#,
    );

    let client = AocHttpClient::for_test(&url).unwrap();

    assert!(matches!(
        client.verify_session_response("test-session"),
        Err(ClientError::InvalidResponse)
    ));

    server.join().unwrap();
}

#[test]
fn rejects_settings_without_account_identity() {
    let (url, server) = serve_once(
        "200 OK",
        "Content-Type: text/html\r\n",
        br#"
            <html>
                <a href="/auth/logout">Log Out</a>
            </html>
        "#,
    );

    let client = AocHttpClient::for_test(&url).unwrap();

    assert!(matches!(
        client.verify_session_response("test-session"),
        Err(ClientError::AccountIdentityUnavailable)
    ));

    server.join().unwrap();
}

#[test]
fn rejects_settings_with_invalid_content_type() {
    for headers in [
        "",
        "Content-Type: text/plain\r\n",
        "Content-Type: application/json\r\n",
    ] {
        let (url, server) = serve_once(
            "200 OK",
            headers,
            br#"
                <a href="/auth/logout">Log Out</a>
                <label>(anonymous user #123)</label>
            "#,
        );

        let client = AocHttpClient::for_test(&url).unwrap();

        assert!(matches!(
            client.verify_session_response("test-session"),
            Err(ClientError::InvalidResponse)
        ));

        server.join().unwrap();
    }
}

#[test]
fn rejects_settings_with_invalid_utf8() {
    let (url, server) = serve_once("200 OK", "Content-Type: text/html\r\n", &[0xff]);

    let client = AocHttpClient::for_test(&url).unwrap();

    assert!(matches!(
        client.verify_session_response("test-session"),
        Err(ClientError::InvalidResponse)
    ));

    server.join().unwrap();
}

#[test]
fn session_verification_uses_shared_request_lock() {
    let directory = tempfile::tempdir().unwrap();

    let (url, server) = serve_once(
        "200 OK",
        "Content-Type: text/html\r\n",
        br#"
            <a href="/auth/logout">Log Out</a>

            <label>
                <input type="radio"
                       name="display_name"
                       value="anonymous">
                <span>(anonymous user #123456)</span>
            </label>
        "#,
    );

    let client = AocHttpClient::for_test(&url).unwrap();

    assert_eq!(
        client
            .verify_session_at(directory.path(), "test-session",)
            .unwrap(),
        123_456,
    );

    assert!(directory.path().join("download.lock").is_file());

    server.join().unwrap();
}

#[cfg(feature = "cli")]
#[test]
fn fetches_signed_in_edition_calendar() {
    let (url, server) = serve_once(
        "200 OK",
        "Content-Type: text/html\r\n",
        br#"<a href="/2025/auth/logout">Log Out</a><pre class="calendar"></pre>"#,
    );
    let root = tempfile::tempdir().unwrap();
    let client = AocHttpClient::for_test(&url).unwrap();

    let document = client
        .fetch_calendar_at(root.path(), 2025, "test-session")
        .unwrap();

    assert!(has_logout_link(&document));
    let request = server.join().unwrap();
    assert!(request.starts_with("GET /2025 HTTP/1.1\r\n"));
    assert!(
        request
            .lines()
            .any(|line| line.eq_ignore_ascii_case("cookie: session=test-session")),
    );
}

#[cfg(feature = "cli")]
#[test]
fn rejects_a_logged_out_calendar_even_with_http_200() {
    let (url, server) = serve_once(
        "200 OK",
        "Content-Type: text/html\r\n",
        br#"<a href="/2025/auth/login">Log In</a><pre class="calendar"></pre>"#,
    );
    let root = tempfile::tempdir().unwrap();
    let client = AocHttpClient::for_test(&url).unwrap();

    assert!(matches!(
        client.fetch_calendar_at(root.path(), 2025, "test-session"),
        Err(ClientError::InvalidResponse),
    ));

    server.join().unwrap();
}

// Synthetic syntax fixtures, never used as a configured maintainer contact.
const CONTACT_EMAIL: &str = "maintainer+fixture@toolkit-fixture.net";
const CONTACT_URL: &str = "https://toolkit-fixture.net/contact";

#[test]
fn user_agent_preserves_product_version_and_repository_with_or_without_contact() {
    let stock = concat!(
        "aoc-toolkit/",
        env!("CARGO_PKG_VERSION"),
        " (https://github.com/KyrboForge/aoc-toolkit)"
    );
    assert_eq!(user_agent(None).unwrap(), stock);
    for contact in [CONTACT_EMAIL, CONTACT_URL] {
        assert_eq!(
            user_agent(Some(contact)).unwrap(),
            format!("{stock} contact: {contact}"),
        );
    }
}

#[test]
fn user_agent_rejects_invalid_contact_values() {
    let too_long = format!("https://toolkit-fixture.net/{}", "a".repeat(255));
    for contact in [
        "",
        "maintainer",
        " maintainer@toolkit-fixture.net",
        "user@example.invalid\r\nX-Injected: yes",
        "maintainer@toolkit-fixture.net\u{7f}",
        "<maintainer@toolkit-fixture.net>",
        "https://toolkit-fixture.net/(contact)",
        "https://toolkit-fixture.net/żółć",
        "http://toolkit-fixture.net",
        "https:///toolkit-fixture.net",
        r"https://toolkit-fixture.net\contact",
        "https://user:password@toolkit-fixture.net/contact",
        "https://127.0.0.1/contact",
        "https://localhost/contact",
        "https://example.com/contact",
        "https://sub.EXAMPLE.ORG/contact",
        "maintainer@work.internal",
        "maintainer@toolkit.invalid",
        "no-reply@toolkit-fixture.net",
        "user@@toolkit-fixture.net",
        ".user@toolkit-fixture.net",
        "user..fixture@toolkit-fixture.net",
        "user@-toolkit-fixture.net",
        &too_long,
    ] {
        assert!(
            matches!(
                user_agent(Some(contact)),
                Err(ClientError::InvalidSyncContact)
            ),
            "accepted invalid contact {contact:?}",
        );
    }
}

#[test]
fn selects_a_valid_override_before_the_approved_source_contact() {
    assert_eq!(
        select_contact(Some(CONTACT_EMAIL), Some(CONTACT_URL)),
        Some(CONTACT_EMAIL),
    );
    assert_eq!(select_contact(None, Some(CONTACT_URL)), Some(CONTACT_URL));
    assert_eq!(
        select_contact(Some("invalid"), Some(CONTACT_URL)),
        Some(CONTACT_URL),
    );
    assert_eq!(select_contact(Some("invalid"), Some("invalid")), None);
    assert_eq!(select_contact(None, None), None);
}

#[test]
fn release_contact() {
    // Release-qualification guard: the source default must stay a valid public contact.
    assert_eq!(
        select_contact(None, APPROVED_MAINTAINER_CONTACT),
        Some("https://github.com/KyrboForge/aoc-toolkit/issues"),
    );
}

#[test]
fn default_user_agent_names_repository_and_maintainer_contact() {
    assert_eq!(
        user_agent(APPROVED_MAINTAINER_CONTACT).unwrap(),
        concat!(
            "aoc-toolkit/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/KyrboForge/aoc-toolkit)",
            " contact: https://github.com/KyrboForge/aoc-toolkit/issues"
        ),
    );
}

#[test]
fn retry_after_is_applied_to_subsequent_requests() {
    let (url, server) = serve_once(
        "429 Too Many Requests",
        "Content-Type: text/plain\r\n\
         Retry-After: 3600\r\n",
        b"rate-limited",
    );

    let client = AocHttpClient::for_test(&url).unwrap();

    let result = client.fetch_input(2025, 1, "test-session");

    assert!(matches!(result, Err(ClientError::RateLimited)));

    server.join().unwrap();

    let result = client.fetch_input(2025, 2, "test-session");

    let Err(ClientError::RequestDeferred {
        retry_after_seconds,
    }) = result
    else {
        panic!("Expected persisted server cooldown");
    };

    assert!((3_590..=3_600).contains(&retry_after_seconds,));
}

#[test]
fn malformed_retry_after_falls_back_to_the_minimum_backoff() {
    let (url, server) = serve_once(
        "429 Too Many Requests",
        "Content-Type: text/plain\r\n\
         Retry-After: soon\r\n",
        b"rate-limited",
    );

    let client = AocHttpClient::for_test(&url).unwrap();

    assert!(matches!(
        client.fetch_input(2025, 1, "test-session"),
        Err(ClientError::RateLimited)
    ));

    server.join().unwrap();

    let Err(ClientError::RequestDeferred {
        retry_after_seconds,
    }) = client.fetch_input(2025, 2, "test-session")
    else {
        panic!("A malformed Retry-After must still defer");
    };

    assert!((890..=900).contains(&retry_after_seconds));
}

#[test]
fn parses_retry_after_seconds() {
    assert_eq!(parse_retry_after("3600"), Some(3600));
    assert_eq!(parse_retry_after(" 60 "), Some(60));
    assert_eq!(parse_retry_after("invalid"), None);
    assert_eq!(parse_retry_after("-1"), None);
}

#[test]
fn parses_retry_after_http_date() {
    let future = std::time::SystemTime::now() + Duration::from_secs(3_600);

    let value = httpdate::fmt_http_date(future);

    let seconds = parse_retry_after(&value).unwrap();

    assert!((3_590..=3_600).contains(&seconds));
}

#[test]
fn get_reports_unsaved_server_backoff_and_holds_followup_requests() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let path = root.join("state.json");
    let state_path = path.clone();
    let reserved = root.join("reserved.json");
    let saved_reservation = reserved.clone();
    let (url, server) = crate::client::test_support::serve_once_before_response(
        "429 Too Many Requests",
        "Content-Type: text/plain\r\nRetry-After: 3600\r\n",
        b"rate-limited",
        move || {
            std::fs::rename(&state_path, saved_reservation).unwrap();
            std::fs::create_dir(&state_path).unwrap();
        },
    );
    let client = AocHttpClient::build(
        &url,
        Client::builder().no_proxy(),
        HeaderValue::from_static(USER_AGENT),
        RequestCoordinator::at_root(root.to_owned()),
    )
    .unwrap();
    assert!(matches!(
        client.fetch_input(2025, 1, "test-session"),
        Err(ClientError::BackoffNotRecorded {
            retry_after_seconds: 3_600
        })
    ));
    assert!(server.join().unwrap().starts_with("GET "));
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(reserved, path).unwrap();
    let reopened = AocHttpClient::build(
        &url,
        Client::builder().no_proxy(),
        HeaderValue::from_static(USER_AGENT),
        RequestCoordinator::at_root(root.to_owned()),
    )
    .unwrap();
    assert!(matches!(
        reopened.fetch_input(2025, 2, "test-session"),
        Err(ClientError::RequestUnsettled)
    ));
}
