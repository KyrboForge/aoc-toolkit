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
    let (url, server) = serve_once("200 OK", response_headers, response_body);
    let directory = tempfile::tempdir().unwrap();
    let client = AocHttpClient::build(
        &url,
        Client::builder().no_proxy(),
        user_agent(Some(CONTACT_EMAIL)).unwrap(),
        RequestCoordinator::at_root(directory.path().join("network")),
    )
    .unwrap();

    send(&client, directory.path());
    let request = server.join().unwrap();
    let mut lines = request.lines();
    assert_eq!(lines.next(), Some(request_line));
    let expected = concat!(
        "aoc-toolkit/",
        env!("CARGO_PKG_VERSION"),
        " (https://github.com/KyrboForge/aoc-toolkit/issues)",
        " contact: maintainer+fixture@toolkit-fixture.net"
    );
    let mut agents = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("user-agent")
            .then(|| value.trim())
    });
    assert_eq!(agents.next(), Some(expected), "{request_line}");
    assert_eq!(agents.next(), None, "{request_line}");
}
