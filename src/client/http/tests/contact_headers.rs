use super::*;

#[test]
fn sends_contact_on_input_and_authentication_requests() {
    check_contact_on_wire(
        "GET /2025/day/1/input HTTP/1.1",
        "Content-Type: text/plain\r\n",
        b"synthetic-input\n",
        |client, _| {
            assert_eq!(
                client.fetch_input(2025, 1, "test-session").unwrap(),
                "synthetic-input\n",
            );
        },
    );

    check_contact_on_wire(
        "GET /settings HTTP/1.1",
        "Content-Type: text/html\r\n",
        br#"<a href="/auth/logout">Log Out</a>
            <label><input type="radio" name="display_name" value="anonymous">
            <span>(anonymous user #123456)</span></label>"#,
        |client, root| {
            assert_eq!(
                client.verify_session_at(root, "test-session").unwrap(),
                123_456
            );
        },
    );
}

#[test]
fn sends_approved_github_issues_contact_on_the_wire() {
    check_contact_on_wire_with(
        APPROVED_MAINTAINER_CONTACT.unwrap(),
        "GET /2025/day/1/input HTTP/1.1",
        "Content-Type: text/plain\r\n",
        b"synthetic-input\n",
        |client, _| {
            client.fetch_input(2025, 1, "test-session").unwrap();
        },
    );
}

#[cfg(feature = "cli")]
#[test]
fn sends_contact_on_calendar_and_submission_requests() {
    use crate::application::submission::{Answer, PuzzlePart};

    check_contact_on_wire(
        "GET /2025 HTTP/1.1",
        "Content-Type: text/html\r\n",
        br#"<a href="/auth/logout">Log Out</a><pre class="calendar"></pre>"#,
        |client, root| {
            client
                .fetch_calendar_at(root, 2025, "test-session")
                .unwrap();
        },
    );

    check_contact_on_wire(
        "POST /2025/day/1/answer HTTP/1.1",
        "Content-Type: text/html\r\n",
        b"<article>Synthetic response</article>",
        |client, _| {
            let target = PuzzlePart::new(2025, 1, 1).unwrap();
            let answer = Answer::new("synthetic-answer").unwrap();
            assert!(client.post_answer("test-session", target, &answer).is_ok());
        },
    );
}

fn check_contact_on_wire(
    request_line: &str,
    response_headers: &'static str,
    response_body: &'static [u8],
    send: impl FnOnce(&AocHttpClient, &Path),
) {
    check_contact_on_wire_with(
        CONTACT_EMAIL,
        request_line,
        response_headers,
        response_body,
        send,
    );
}

fn check_contact_on_wire_with(
    contact: &str,
    request_line: &str,
    response_headers: &'static str,
    response_body: &'static [u8],
    send: impl FnOnce(&AocHttpClient, &Path),
) {
    let (url, server) = serve_once("200 OK", response_headers, response_body);
    let directory = tempfile::tempdir().unwrap();
    let client = AocHttpClient::build(
        &url,
        Client::builder().no_proxy(),
        user_agent(Some(contact)).unwrap(),
        RequestCoordinator::at_root(directory.path().join("network")),
    )
    .unwrap();

    send(&client, directory.path());
    let request = server.join().unwrap();
    let mut lines = request.lines();
    assert_eq!(lines.next(), Some(request_line));
    let expected = format!(
        "aoc-toolkit/{} (https://github.com/KyrboForge/aoc-toolkit) contact: {contact}",
        env!("CARGO_PKG_VERSION"),
    );
    let mut agents = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("user-agent")
            .then(|| value.trim())
    });
    assert_eq!(agents.next(), Some(expected.as_str()), "{request_line}");
    assert_eq!(agents.next(), None, "{request_line}");
}
