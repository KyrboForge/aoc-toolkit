use std::cell::Cell;
use std::fs;
use std::num::NonZeroU64;
use std::sync::mpsc;

use tempfile::tempdir;

use super::*;
use crate::application::progress::{EditionProgress, LocalProgress, StarSnapshot};

const ACCOUNT: NonZeroU64 = NonZeroU64::MIN;
const OTHER_ACCOUNT: NonZeroU64 = NonZeroU64::new(2).unwrap();
const NOW: u64 = 1_767_225_600; // 2026-01-01 00:00 UTC

struct Mock<F>(NonZeroU64, F);

impl<F> SubmissionTransport for Mock<F>
where
    F: Fn(PuzzlePart, &Answer) -> Result<TransportResponse, TransportError>,
{
    fn account_id(&self) -> NonZeroU64 {
        self.0
    }

    fn post(
        &self,
        target: PuzzlePart,
        answer: &Answer,
    ) -> Result<TransportResponse, TransportError> {
        (self.1)(target, answer)
    }
}

fn target(day: usize, part: u8) -> PuzzlePart {
    PuzzlePart::new(2025, day, part).unwrap()
}

fn article(text: &str) -> TransportResponse {
    TransportResponse {
        status: 200,
        body: format!("<main><article>{text}</article></main>"),
        retry_after_seconds: None,
    }
}

fn submit(
    store: &SubmissionStore,
    target: PuzzlePart,
    answer: &str,
    now: u64,
    response: Result<TransportResponse, TransportError>,
) -> SubmissionOutcome {
    let pending = store
        .prepare(
            ACCOUNT,
            target,
            Answer::new(answer).unwrap(),
            [VerifiedStar::Unknown; 2],
            now,
        )
        .unwrap();
    let response = Cell::new(Some(response));
    let transport = Mock(ACCOUNT, |part, guess: &Answer| {
        assert_eq!(part, target);
        assert_eq!(guess.as_str(), answer);
        response.take().expect("only one POST")
    });
    store
        .submit(
            pending.confirm(),
            [VerifiedStar::Unknown; 2],
            &transport,
            || now,
        )
        .unwrap()
}

#[test]
fn parses_known_article_prefixes_and_waits() {
    use SubmissionOutcome::{
        AlreadySolved, Cooldown, Correct, Incorrect, TooHigh, TooLow, Unknown,
    };
    for (body, expected) in [
        (" That's <em>the right answer</em>! ", (Correct, 60)),
        (
            "That's not the right answer. Please wait one minute before trying again.",
            (Incorrect, 60),
        ),
        (
            "That's not the right answer; your answer is too high. Please wait 5 minutes before trying again.",
            (TooHigh, 300),
        ),
        (
            "That's not the right answer; your answer is too low.",
            (TooLow, 60),
        ),
        (
            "You gave an answer too recently. You have 4m 30s left to wait.",
            (Cooldown, 270),
        ),
        (
            "You gave an answer too recently. You have 30s left to wait.",
            (Cooldown, 60),
        ),
        (
            "You gave an answer too recently. You have a while left to wait.",
            (Cooldown, 300),
        ),
        (
            "You gave an answer too recently. You have 5m left to wait.",
            (Cooldown, 300),
        ),
        (
            "You don't seem to be solving the right level.",
            (AlreadySolved, 60),
        ),
        (
            "That's not the right answer. You guessed <code>That's the right answer; your answer is too high</code>.",
            (Incorrect, 60),
        ),
        (
            "You guessed <code>That's the right answer!</code>.",
            (Unknown, 300),
        ),
        ("", (Unknown, 300)),
    ] {
        assert_eq!(parse_response(&article(body)), expected, "{body}");
    }
    for body in [
        "<article>That's the right answer!</article>",
        "<main><article>That's the right answer!</article><article>Other</article></main>",
        "<main><div><article>That's the right answer!</article></div></main>",
    ] {
        let response = TransportResponse {
            body: body.into(),
            ..article("")
        };
        assert_eq!(parse_response(&response), (Unknown, 300));
    }
}

#[test]
fn classifies_status_before_body_and_honors_retry_after() {
    use SubmissionOutcome::{AuthenticationRequired, Cooldown, Locked, Unknown};
    let mut malformed_wait =
        article("You gave an answer too recently. You have a while left to wait.");
    malformed_wait.retry_after_seconds = Some(120);
    assert_eq!(parse_response(&malformed_wait), (Cooldown, 300));
    malformed_wait.retry_after_seconds = Some(600);
    assert_eq!(parse_response(&malformed_wait), (Cooldown, 600));
    for (status, body, retry_after_seconds, expected) in [
        (
            302,
            "That's the right answer!",
            None,
            (AuthenticationRequired, 60),
        ),
        (401, "", None, (AuthenticationRequired, 60)),
        (403, "", Some(180), (AuthenticationRequired, 180)),
        (
            400,
            "Please log in to continue.",
            None,
            (AuthenticationRequired, 60),
        ),
        (400, "Other error", None, (Unknown, 300)),
        (
            404,
            "Please don't repeatedly request this endpoint before it unlocks!",
            None,
            (Locked, 60),
        ),
        (429, "", Some(120), (Cooldown, 120)),
        (429, "", None, (Cooldown, 300)),
        (500, "That's the right answer!", None, (Unknown, 300)),
        (503, "", Some(600), (Unknown, 600)),
        (404, "Not found", None, (Unknown, 300)),
    ] {
        let response = TransportResponse {
            status,
            retry_after_seconds,
            ..article(body)
        };
        assert_eq!(parse_response(&response), expected, "{status}");
    }
}

#[test]
fn validates_inputs_and_hides_answers_from_debug() {
    for invalid in [(2014, 1, 1), (2025, 13, 1), (2025, 0, 1), (2024, 25, 3)] {
        assert!(PuzzlePart::new(invalid.0, invalid.1, invalid.2).is_err());
    }
    assert!(PuzzlePart::new(2024, 25, 2).is_ok());
    assert_eq!(
        Answer::new(" guessed-value ").unwrap().as_str(),
        "guessed-value"
    );
    assert!(!format!("{:?}", Answer::new("guessed-value").unwrap()).contains("guessed-value"));
    for input in ["", "  ", "a\nb", "a\rb", "a\0b", "a\u{2028}b", "a\tb"] {
        assert!(Answer::new(input).is_err(), "{input:?}");
    }
    assert_eq!(Answer::new("42\r\n").unwrap().as_str(), "42");
    assert!(Answer::new(&"a".repeat(1025)).is_err());
}

#[test]
fn rejects_locked_final_day_and_verified_parts_without_posting() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().join("submissions"));
    let answer = Answer::new("synthetic").unwrap();
    let prepare = |target, star, now| store.prepare(ACCOUNT, target, answer.clone(), star, now);
    assert!(matches!(
        prepare(target(1, 1), [VerifiedStar::Unknown; 2], 1_764_565_199),
        Err(SubmissionError::Locked)
    ));
    assert!(prepare(target(1, 1), [VerifiedStar::Unknown; 2], 1_764_565_200).is_ok());
    assert!(matches!(
        prepare(target(12, 2), [VerifiedStar::Unknown; 2], NOW),
        Err(SubmissionError::FinalDayPartTwo)
    ));
    let snapshot = StarSnapshot::new(2025, NOW, vec![1]).unwrap();
    assert!(matches!(
        prepare(
            target(1, 1),
            [snapshot.star(1, 1), snapshot.star(1, 2)],
            NOW
        ),
        Err(SubmissionError::AlreadyConfirmed)
    ));
    assert!(!directory.path().join("submissions").exists());
    let pending = prepare(target(1, 1), [VerifiedStar::Unknown; 2], NOW).unwrap();
    let transport = Mock(ACCOUNT, |_, _: &Answer| panic!("unexpected POST"));
    assert!(matches!(
        store.submit(
            pending.confirm(),
            [snapshot.star(1, 1), snapshot.star(1, 2)],
            &transport,
            || NOW
        ),
        Err(SubmissionError::AlreadyConfirmed)
    ));
}

#[test]
fn persists_duplicates_bounds_and_per_account_cooldown_without_raw_answers() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let puzzle = target(1, 1);
    let response = article(
        "That's not the right answer; your answer is too high. Please wait 2 minutes before trying again.",
    );
    assert_eq!(
        submit(&store, puzzle, "700123", NOW, Ok(response)),
        SubmissionOutcome::TooHigh
    );

    let reopened = SubmissionStore::at_root(directory.path().to_path_buf());
    let prepare = |account, part, answer, now| {
        reopened.prepare(
            account,
            part,
            Answer::new(answer).unwrap(),
            [VerifiedStar::Unknown; 2],
            now,
        )
    };
    assert_eq!(reopened.cooldown_remaining(ACCOUNT, NOW + 60).unwrap(), 60);
    assert!(matches!(
        prepare(ACCOUNT, target(2, 1), "different", NOW + 60),
        Err(SubmissionError::Cooldown {
            retry_after_seconds: 60
        })
    ));
    assert!(prepare(OTHER_ACCOUNT, puzzle, "700123", NOW).is_ok());
    assert!(matches!(
        prepare(ACCOUNT, puzzle, " 700123 ", NOW + 120),
        Err(SubmissionError::DuplicateAnswer)
    ));
    assert!(matches!(
        prepare(ACCOUNT, puzzle, "700124", NOW + 120),
        Err(SubmissionError::OutsideBounds)
    ));
    assert!(prepare(ACCOUNT, puzzle, "+700124", NOW + 120).is_ok());
    assert!(prepare(ACCOUNT, puzzle, "700122", NOW + 120).is_ok());
    assert!(prepare(ACCOUNT, target(2, 1), "700123", NOW + 120).is_ok());
    let response = article("That's not the right answer; your answer is too low.");
    assert_eq!(
        submit(&store, puzzle, "-700123", NOW + 120, Ok(response)),
        SubmissionOutcome::TooLow
    );
    assert!(matches!(
        prepare(ACCOUNT, puzzle, "-700124", NOW + 180),
        Err(SubmissionError::OutsideBounds)
    ));
    assert!(prepare(ACCOUNT, puzzle, "-700122", NOW + 180).is_ok());
    let contents = fs::read_to_string(directory.path().join("1.json")).unwrap();
    assert!(!contents.contains("700123"));
    assert_eq!(reopened.history(ACCOUNT, 2025).unwrap().len(), 2);
    assert_eq!(reopened.history(ACCOUNT, 2024).unwrap(), []);
    assert_eq!(reopened.history(OTHER_ACCOUNT, 2025).unwrap(), []);
}

#[test]
fn confirmed_stars_survive_missing_and_stale_snapshots() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let puzzle = target(12, 1);
    let answer = "synthetic-correct-secret";
    let stale_pending = store
        .prepare(
            ACCOUNT,
            puzzle,
            Answer::new(answer).unwrap(),
            [VerifiedStar::Unknown; 2],
            NOW,
        )
        .unwrap();
    assert_eq!(
        submit(
            &store,
            puzzle,
            answer,
            NOW,
            Ok(article("That's the right answer!"))
        ),
        SubmissionOutcome::Correct
    );
    assert_eq!(
        submit(
            &store,
            target(2, 2),
            "unknown-level",
            NOW + 60,
            Ok(article("You don't seem to be solving the right level."))
        ),
        SubmissionOutcome::AlreadySolved
    );
    let transport = Mock(ACCOUNT, |_, _: &Answer| panic!("unexpected POST"));
    assert!(matches!(
        store.submit(
            stale_pending.confirm(),
            [VerifiedStar::Unknown; 2],
            &transport,
            || NOW + 120
        ),
        Err(SubmissionError::AlreadyConfirmed)
    ));
    let confirmed = store.confirmed(ACCOUNT, 2025).unwrap();
    assert_eq!(confirmed, [(12, 1)]);
    assert!(
        !fs::read_to_string(directory.path().join("1.json"))
            .unwrap()
            .contains(answer)
    );
    let local = LocalProgress::default();
    let stale = StarSnapshot::new(2025, 100, vec![0; 12]).unwrap();
    for snapshot in [None, Some(&stale)] {
        let mut progress = EditionProgress::new(2025, None, &local, snapshot);
        let before = progress.days[11].star_two;
        progress.apply_confirmed(&confirmed);
        progress.apply_confirmed(&confirmed);
        assert_eq!(progress.earned_stars(), 1);
        assert_eq!(progress.days[11].star_one, VerifiedStar::Earned);
        assert_eq!(progress.days[11].star_two, before);
        assert_eq!(
            progress.synced_at_unix_seconds,
            snapshot.map(StarSnapshot::synced_at_unix_seconds)
        );
    }
}

#[test]
fn ambiguous_failure_reserves_before_post_and_keeps_cooldown_without_retry() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let pending = store
        .prepare(
            ACCOUNT,
            target(1, 1),
            Answer::new("synthetic").unwrap(),
            [VerifiedStar::Unknown; 2],
            NOW,
        )
        .unwrap();
    let posts = Cell::new(0);
    let time = Cell::new(NOW);
    let transport = Mock(ACCOUNT, |_, _: &Answer| {
        posts.set(posts.get() + 1);
        assert_eq!(
            store.history(ACCOUNT, 2025).unwrap()[0].outcome,
            SubmissionOutcome::Unknown
        );
        assert_eq!(store.cooldown_remaining(ACCOUNT, NOW).unwrap(), 300);
        time.set(NOW + 5);
        Err(TransportError::Ambiguous)
    });
    assert_eq!(
        store
            .submit(
                pending.confirm(),
                [VerifiedStar::Unknown; 2],
                &transport,
                || { time.get() }
            )
            .unwrap(),
        SubmissionOutcome::NetworkError
    );
    assert_eq!(posts.get(), 1);
    let reopened = SubmissionStore::at_root(directory.path().to_path_buf());
    assert_eq!(reopened.cooldown_remaining(ACCOUNT, NOW + 5).unwrap(), 300);
    assert_eq!(
        reopened.history(ACCOUNT, 2025).unwrap()[0].outcome,
        SubmissionOutcome::NetworkError
    );
}

#[test]
fn not_sent_restores_previous_history_and_cooldown() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let puzzle = target(1, 1);
    submit(
        &store,
        puzzle,
        "first",
        NOW,
        Ok(article("That's not the right answer.")),
    );
    let history = store.history(ACCOUNT, 2025).unwrap();
    let pending = store
        .prepare(
            ACCOUNT,
            puzzle,
            Answer::new("second").unwrap(),
            [VerifiedStar::Unknown; 2],
            NOW + 60,
        )
        .unwrap();
    let wrong_account = Mock(OTHER_ACCOUNT, |_, _: &Answer| panic!("unexpected POST"));
    assert!(matches!(
        store.submit(
            pending.confirm(),
            [VerifiedStar::Unknown; 2],
            &wrong_account,
            || NOW + 60
        ),
        Err(SubmissionError::AccountChanged)
    ));
    let pending = store
        .prepare(
            ACCOUNT,
            puzzle,
            Answer::new("second").unwrap(),
            [VerifiedStar::Unknown; 2],
            NOW + 60,
        )
        .unwrap();
    let deferred = Mock(ACCOUNT, |_, _: &Answer| {
        Err(TransportError::NotSent {
            retry_after_seconds: Some(23),
        })
    });
    assert!(matches!(
        store.submit(
            pending.confirm(),
            [VerifiedStar::Unknown; 2],
            &deferred,
            || NOW + 60
        ),
        Err(SubmissionError::NotSent {
            retry_after_seconds: Some(23),
            restore_error: None
        })
    ));
    assert_eq!(store.history(ACCOUNT, 2025).unwrap(), history);
    assert_eq!(store.cooldown_remaining(ACCOUNT, NOW).unwrap(), 60);
}

#[test]
fn concurrent_submission_rejects_without_queueing() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let other = SubmissionStore::at_root(directory.path().to_path_buf());
    let prepare = |store: &SubmissionStore| {
        store.prepare(
            ACCOUNT,
            target(1, 1),
            Answer::new("synthetic").unwrap(),
            [VerifiedStar::Unknown; 2],
            NOW,
        )
    };
    let first = prepare(&store).unwrap().confirm();
    let second = prepare(&other).unwrap().confirm();
    let (started_tx, started_rx) = mpsc::channel();
    let (result_tx, result_rx) = mpsc::channel();
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || {
            let transport = Mock(ACCOUNT, |_, _: &Answer| {
                started_tx.send(()).unwrap();
                result_rx
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
                Ok(article("That's the right answer!"))
            });
            store.submit(first, [VerifiedStar::Unknown; 2], &transport, || NOW)
        });
        started_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let forbidden = Mock(ACCOUNT, |_, _: &Answer| panic!("unexpected second POST"));
        let raced_prepare = prepare(&other);
        let raced_submit = other.submit(second, [VerifiedStar::Unknown; 2], &forbidden, || NOW);
        result_tx.send(()).unwrap();
        assert!(matches!(raced_prepare, Err(SubmissionError::InProgress)));
        assert!(matches!(raced_submit, Err(SubmissionError::InProgress)));
        assert_eq!(worker.join().unwrap().unwrap(), SubmissionOutcome::Correct);
    });
}

#[test]
fn corrupt_or_unsupported_state_blocks_even_previously_confirmed_intent() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let path = directory.path().join("1.json");
    for invalid in [
        "corrupt",
        r#"{"schema_version":2}"#,
        r#"{"schema_version":1,"account_id":1,"cooldown_until":0,"attempts":[],"extra":0}"#,
        r#"{"schema_version":1,"account_id":2,"cooldown_until":0,"attempts":[]}"#,
        r#"{"schema_version":1,"account_id":1,"cooldown_until":0,"attempts":[{"attempt":{"timestamp_unix_seconds":1767225600,"target":{"year":2025,"day":1,"part":1},"outcome":"unknown"},"rejected":null}]}"#,
    ] {
        let pending = store
            .prepare(
                ACCOUNT,
                target(1, 1),
                Answer::new("synthetic").unwrap(),
                [VerifiedStar::Unknown; 2],
                NOW,
            )
            .unwrap();
        fs::write(&path, invalid).unwrap();
        let forbidden = Mock(ACCOUNT, |_, _: &Answer| panic!("unexpected POST"));
        assert!(matches!(
            store.submit(
                pending.confirm(),
                [VerifiedStar::Unknown; 2],
                &forbidden,
                || NOW
            ),
            Err(SubmissionError::Store(_))
        ));
        assert!(store.history(ACCOUNT, 2025).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
        fs::remove_file(&path).unwrap();
    }
}

#[test]
fn persistence_error_after_post_carries_the_outcome() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let path = directory.path().join("1.json");
    let pending = store
        .prepare(
            ACCOUNT,
            target(1, 1),
            Answer::new("synthetic").unwrap(),
            [VerifiedStar::Unknown; 2],
            NOW,
        )
        .unwrap();
    let transport = Mock(ACCOUNT, |_, _: &Answer| {
        fs::rename(&path, path.with_extension("backup")).unwrap();
        fs::create_dir(&path).unwrap();
        Ok(article("That's the right answer!"))
    });
    assert!(matches!(
        store.submit(
            pending.confirm(),
            [VerifiedStar::Unknown; 2],
            &transport,
            || NOW
        ),
        Err(SubmissionError::PersistAfterPost {
            outcome: SubmissionOutcome::Correct,
            ..
        })
    ));
}

#[test]
fn rejects_part_two_while_part_one_is_known_missing() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let stale = [VerifiedStar::Missing; 2];
    let prepare = |now| {
        let answer = Answer::new("synthetic").unwrap();
        store.prepare(ACCOUNT, target(1, 2), answer, stale, now)
    };
    assert!(matches!(prepare(NOW), Err(SubmissionError::PartOneMissing)));
    let correct = Ok(article("That's the right answer!"));
    submit(&store, target(1, 1), "first", NOW, correct);
    assert!(prepare(NOW + 60).is_ok());
}

#[test]
fn extreme_integer_bounds_survive_a_reload() {
    for guess in [i128::MIN, i128::MAX] {
        for hint in ["high", "low"] {
            let directory = tempdir().unwrap();
            let store = SubmissionStore::at_root(directory.path().to_path_buf());
            let text = format!("That's not the right answer; your answer is too {hint}.");
            submit(
                &store,
                target(1, 1),
                &guess.to_string(),
                NOW,
                Ok(article(&text)),
            );
            assert_eq!(store.history(ACCOUNT, 2025).unwrap().len(), 1);
        }
    }
}
