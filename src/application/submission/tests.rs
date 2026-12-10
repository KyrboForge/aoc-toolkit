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
fn live_submission_is_disabled_in_normal_builds() {
    const { assert!(!super::LIVE_SUBMISSION_ENABLED) }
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
            (Cooldown, 3600),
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
    assert_eq!(parse_response(&malformed_wait), (Cooldown, 3600));
    malformed_wait.retry_after_seconds = Some(4000);
    assert_eq!(parse_response(&malformed_wait), (Cooldown, 4000));
    for (status, body, retry_after_seconds, expected) in [
        (302, "That's the right answer!", None, (Unknown, 300)),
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
        (
            429,
            "Please wait one hour before trying again.",
            Some(60),
            (Cooldown, 3600),
        ),
        (
            200,
            "Please wait one hour before trying again.",
            None,
            (Unknown, 3600),
        ),
        (503, "Wait times may vary.", None, (Unknown, 300)),
        (
            429,
            "Wait times may vary. Please wait one minute before trying again.",
            None,
            (Cooldown, 60),
        ),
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
    for input in [
        "",
        "  ",
        "a\nb",
        "a\rb",
        "a\0b",
        "a\u{2028}b",
        "a\tb",
        "12\u{200B}3",
        "1\u{202E}2",
        "1\u{FEFF}2",
        "1\u{2066}2",
        "1\u{00AD}2",
    ] {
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
    assert!(
        store
            .prepare(
                ACCOUNT,
                puzzle,
                Answer::new("second").unwrap(),
                [VerifiedStar::Unknown; 2],
                NOW + 60
            )
            .is_ok()
    );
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
        let raced_reconcile =
            other.reconcile(ACCOUNT, target(1, 1), &Answer::new("synthetic").unwrap());
        let history = other.history(ACCOUNT, 2025).unwrap();
        let confirmed = other.confirmed(ACCOUNT, 2025).unwrap();
        result_tx.send(()).unwrap();
        assert!(matches!(raced_prepare, Err(SubmissionError::InProgress)));
        assert!(matches!(raced_submit, Err(SubmissionError::InProgress)));
        assert!(matches!(raced_reconcile, Err(SubmissionError::InProgress)));
        assert_eq!(history.len(), 1);
        assert_eq!(confirmed, []);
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
        r#"{"schema_version":1,"account_id":1,"cooldown_until":0,"attempts":[]}"#,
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
fn attempt_without_a_fingerprint_field_is_corrupt_even_though_null_is_valid() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let path = directory.path().join("1.json");
    submit(
        &store,
        target(1, 1),
        "synthetic-guess",
        NOW,
        Ok(article("Unrecognized synthetic response")),
    );
    let mut state: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();

    state["attempts"][0]["fingerprint"] = serde_json::Value::Null;
    fs::write(&path, state.to_string()).unwrap();
    assert!(store.history(ACCOUNT, 2025).is_ok());

    state["attempts"][0]
        .as_object_mut()
        .unwrap()
        .remove("fingerprint");
    fs::write(&path, state.to_string()).unwrap();
    assert!(matches!(
        store.history(ACCOUNT, 2025),
        Err(SubmissionStoreError::InvalidState)
    ));
}

#[test]
fn failed_save_after_post_or_rollback_preserves_the_reservation_and_redacts_errors() {
    for sent in [true, false] {
        let directory = tempdir().unwrap();
        let root = directory.path().join("redaction-path-sentinel");
        let store = SubmissionStore::at_root(root.clone());
        let account = NonZeroU64::new(917_358_624).unwrap();
        let path = root.join(format!("{account}.json"));
        let reservation = path.with_extension("backup");
        let puzzle = target(1, 1);
        let guess = Answer::new("redaction-answer-sentinel").unwrap();
        let pending = store
            .prepare(account, puzzle, guess.clone(), UNKNOWN_STARS, NOW)
            .unwrap();
        let transport = Mock(account, |_, _: &Answer| {
            fs::rename(&path, &reservation).unwrap();
            fs::create_dir(&path).unwrap();
            if sent {
                Ok(article("That's the right answer!"))
            } else {
                Err(TransportError::NotSent {
                    retry_after_seconds: None,
                })
            }
        });
        let error = store
            .submit(pending.confirm(), UNKNOWN_STARS, &transport, || NOW)
            .unwrap_err();
        if sent {
            assert!(matches!(
                error,
                SubmissionError::PersistAfterPost {
                    outcome: SubmissionOutcome::Correct,
                    ..
                }
            ));
        } else {
            assert!(matches!(
                error,
                SubmissionError::NotSent {
                    restore_error: Some(_),
                    ..
                }
            ));
        }
        assert_error_redacted(&error);

        fs::remove_dir(&path).unwrap();
        fs::rename(&reservation, &path).unwrap();
        assert_eq!(
            store.history(account, 2025).unwrap()[0].outcome,
            SubmissionOutcome::Unknown
        );
        assert!(matches!(
            store.prepare(account, puzzle, guess, UNKNOWN_STARS, NOW + 300),
            Err(SubmissionError::Unreconciled)
        ));
    }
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

#[test]
fn any_unrecognized_wait_sets_a_conservative_minimum() {
    use SubmissionOutcome::{Cooldown, Incorrect};
    for (body, expected) in [
        (
            "That's not the right answer. Please wait one hour before trying again.",
            (Incorrect, 3600),
        ),
        (
            "That's not the right answer. Please wait 5 minutes before trying again. Please wait one hour before trying again.",
            (Incorrect, 3600),
        ),
        (
            "That's not the right answer. Please wait one hour before trying again. Please wait 90 minutes before trying again.",
            (Incorrect, 5400),
        ),
        (
            "You gave an answer too recently. You have 1h 5m left to wait.",
            (Cooldown, 3600),
        ),
        (
            "You gave an answer too recently. You have 5m left to wait. You have 1h left to wait.",
            (Cooldown, 3600),
        ),
        (
            "You gave an answer too recently; you have to wait after submitting an answer before trying again. You have 4m 30s left to wait.",
            (Cooldown, 270),
        ),
        ("You gave an answer too recently.", (Cooldown, 300)),
    ] {
        assert_eq!(parse_response(&article(body)), expected, "{body}");
    }
}

#[test]
fn uncertain_attempts_hold_the_exact_answer_past_cooldown() {
    for response in [
        Err(TransportError::Ambiguous),
        Ok(article("Synthetic unknown response")),
    ] {
        let directory = tempdir().unwrap();
        let store = SubmissionStore::at_root(directory.path().to_path_buf());
        let prepare = |store: &SubmissionStore, answer, now| {
            store.prepare(
                ACCOUNT,
                target(1, 1),
                Answer::new(answer).unwrap(),
                [VerifiedStar::Unknown; 2],
                now,
            )
        };
        let stale_confirmation = prepare(&store, "uncertain-guess", NOW).unwrap().confirm();
        submit(&store, target(1, 1), "uncertain-guess", NOW, response);

        let reopened = SubmissionStore::at_root(directory.path().to_path_buf());
        assert!(matches!(
            prepare(&reopened, "uncertain-guess", NOW + 300),
            Err(SubmissionError::Unreconciled)
        ));
        assert!(prepare(&reopened, "different-guess", NOW + 300).is_ok());
        let forbidden = Mock(ACCOUNT, |_, _: &Answer| panic!("unexpected POST"));
        assert!(matches!(
            reopened.submit(
                stale_confirmation,
                [VerifiedStar::Unknown; 2],
                &forbidden,
                || NOW + 300
            ),
            Err(SubmissionError::Unreconciled)
        ));
    }
}

#[test]
fn fingerprints_differ_across_stores_and_hide_answer_text() {
    let directory = tempdir().unwrap();
    let mut fingerprints = Vec::new();
    for root in [
        directory.path().join("first"),
        directory.path().join("second"),
    ] {
        let store = SubmissionStore::at_root(root.clone());
        let guess = "private-synthetic-guess";
        submit(
            &store,
            target(1, 1),
            guess,
            NOW,
            Ok(article("That's not the right answer.")),
        );
        let contents = fs::read_to_string(root.join("1.json")).unwrap();
        assert!(!contents.contains(guess));
        let state: serde_json::Value = serde_json::from_str(&contents).unwrap();
        // Compare the fingerprints themselves rather than unrelated state metadata.
        let fingerprint = state["attempts"][0]["fingerprint"].as_str().unwrap();
        assert_eq!(fingerprint.len(), 64);
        fingerprints.push(fingerprint.to_owned());
    }
    assert_ne!(fingerprints[0], fingerprints[1]);
}

#[cfg(unix)]
#[test]
fn submission_store_tightens_private_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempdir().unwrap();
    let root = directory.path().join("submissions");
    let store = SubmissionStore::at_root(root.clone());
    submit(
        &store,
        target(1, 1),
        "synthetic",
        NOW,
        Ok(article("That's not the right answer.")),
    );
    let mode = |path: &std::path::Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&root), 0o700);
    let paths = [
        root.join("1.json"),
        root.join("1.lock"),
        root.join("fingerprint.key"),
    ];
    for path in &paths {
        assert_eq!(mode(path), 0o600);
        fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
    }
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        store
            .prepare(
                ACCOUNT,
                target(1, 1),
                Answer::new("other").unwrap(),
                [VerifiedStar::Unknown; 2],
                NOW + 60
            )
            .is_ok()
    );
    assert_eq!(mode(&root), 0o700);
    for path in &paths {
        assert_eq!(mode(path), 0o600);
    }
}

#[test]
#[cfg(unix)]
fn reading_history_preserves_restrictive_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempdir().unwrap();
    let root = directory.path().join("submissions");
    let store = SubmissionStore::at_root(root.clone());
    submit(
        &store,
        target(1, 1),
        "synthetic-guess",
        NOW,
        Ok(article("That's not the right answer.")),
    );

    let state = root.join("1.json");
    fs::set_permissions(&state, fs::Permissions::from_mode(0o400)).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o500)).unwrap();
    assert_eq!(store.history(ACCOUNT, 2025).unwrap().len(), 1);
    let mode = |path: &std::path::Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let (state_mode, root_mode) = (mode(&state), mode(&root));
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(state_mode, 0o400);
    assert_eq!(root_mode, 0o500);
}

#[test]
#[cfg(unix)]
fn store_rejects_symlinks_before_following_them() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    for entry in ["root", "1.json", "fingerprint.key", "1.lock"] {
        let directory = tempdir().unwrap();
        let root = directory.path().join("submissions");
        let store = SubmissionStore::at_root(root.clone());
        let puzzle = target(1, 1);
        submit(
            &store,
            puzzle,
            "initial-synthetic-guess",
            NOW,
            Ok(article("That's not the right answer.")),
        );
        let confirmed = store
            .prepare(
                ACCOUNT,
                puzzle,
                Answer::new("other-synthetic-guess").unwrap(),
                UNKNOWN_STARS,
                NOW + 60,
            )
            .unwrap()
            .confirm();
        let source = if entry == "root" {
            root.clone()
        } else {
            root.join(entry)
        };
        let destination = directory.path().join("outside");
        fs::rename(&source, &destination).unwrap();
        let mode = if entry == "root" { 0o755 } else { 0o644 };
        fs::set_permissions(&destination, fs::Permissions::from_mode(mode)).unwrap();
        symlink(&destination, source).unwrap();

        let store = SubmissionStore::at_root(root.join("."));
        let forbidden = Mock(ACCOUNT, |_, _: &Answer| {
            panic!("unexpected POST through {entry}")
        });
        assert!(
            matches!(
                store.submit(confirmed, UNKNOWN_STARS, &forbidden, || NOW + 60),
                Err(SubmissionError::Store(_))
            ),
            "{entry}"
        );
        assert_eq!(
            fs::metadata(&destination).unwrap().permissions().mode() & 0o777,
            mode,
            "{entry}"
        );
    }

    let directory = tempdir().unwrap();
    symlink(
        directory.path().join("missing"),
        directory.path().join("1.json"),
    )
    .unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    assert!(store.history(ACCOUNT, 2025).is_err());
}

#[test]
#[cfg(unix)]
fn creates_missing_directories_below_a_symlinked_parent() {
    let directory = tempdir().unwrap();
    let destination = directory.path().join("destination");
    fs::create_dir(&destination).unwrap();
    let link = directory.path().join("parent-link");
    std::os::unix::fs::symlink(&destination, &link).unwrap();
    let store = SubmissionStore::at_root(link.join("toolkit/submissions"));
    submit(
        &store,
        target(1, 1),
        "synthetic-guess",
        NOW,
        Ok(article("That's not the right answer.")),
    );
    assert!(destination.join("toolkit/submissions/1.json").is_file());
}

#[test]
fn pending_store_and_errors_redact_paths_and_account_ids() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("redaction-path-sentinel");
    let store = SubmissionStore::at_root(root.clone());
    let account = NonZeroU64::new(917_358_624).unwrap();
    let pending = store
        .prepare(
            account,
            target(1, 1),
            Answer::new("redaction-answer-sentinel").unwrap(),
            [VerifiedStar::Unknown; 2],
            NOW,
        )
        .unwrap();
    assert_redacted(&format!("{store:?}"));
    assert_redacted(&format!("{pending:?}"));
    let confirmed = pending.confirm();
    assert_redacted(&format!("{confirmed:?}"));

    fs::write(&root, "").unwrap();
    let transport = Mock(account, |_, _: &Answer| panic!("unexpected POST"));
    let error = store
        .submit(confirmed, [VerifiedStar::Unknown; 2], &transport, || NOW)
        .unwrap_err();
    assert_error_redacted(&error);
}

fn assert_redacted(rendered: &str) {
    for secret in [
        "917358624",
        "redaction-path-sentinel",
        "redaction-answer-sentinel",
    ] {
        assert!(!rendered.contains(secret));
    }
}

fn assert_error_redacted(error: &dyn std::error::Error) {
    let mut source = Some(error);
    while let Some(error) = source {
        assert_redacted(&format!("{error} {error:?}"));
        source = error.source();
    }
}

const UNKNOWN_STARS: [VerifiedStar; 2] = [VerifiedStar::Unknown; 2];

#[test]
fn interrupted_post_leaves_a_durable_hold() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let puzzle = target(1, 1);
    let guess = Answer::new("interrupted-synthetic-answer").unwrap();
    let confirmed = store
        .prepare(ACCOUNT, puzzle, guess.clone(), UNKNOWN_STARS, NOW)
        .unwrap()
        .confirm();
    let interruption = Mock(ACCOUNT, |_, _: &Answer| panic!("simulated interruption"));
    assert!(
        std::panic::catch_unwind(|| {
            store.submit(confirmed, UNKNOWN_STARS, &interruption, || NOW)
        })
        .is_err()
    );

    let reopened = SubmissionStore::at_root(directory.path().to_path_buf());
    assert_eq!(
        reopened.history(ACCOUNT, 2025).unwrap()[0].outcome,
        SubmissionOutcome::Unknown
    );
    let state = fs::read_to_string(directory.path().join("1.json")).unwrap();
    assert!(!state.contains(guess.as_str()));
    assert!(matches!(
        reopened.prepare(ACCOUNT, puzzle, guess, UNKNOWN_STARS, NOW + 300),
        Err(SubmissionError::Unreconciled)
    ));
}

#[test]
fn reconciliation_releases_only_the_matching_hold_and_keeps_cooldown_and_history() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let puzzle = target(1, 1);
    let guess = Answer::new("first-uncertain").unwrap();
    let different = Answer::new("second-uncertain").unwrap();
    for (answer, now) in [(&guess, NOW), (&different, NOW + 300)] {
        submit(
            &store,
            puzzle,
            answer.as_str(),
            now,
            Err(TransportError::Ambiguous),
        );
    }
    let history = store.history(ACCOUNT, 2025).unwrap();
    assert!(!store.reconcile(OTHER_ACCOUNT, puzzle, &guess).unwrap());
    assert!(!store.reconcile(ACCOUNT, target(1, 2), &guess).unwrap());
    assert!(
        !store
            .reconcile(ACCOUNT, puzzle, &Answer::new("different").unwrap())
            .unwrap()
    );
    assert!(matches!(
        store.prepare(ACCOUNT, puzzle, guess.clone(), UNKNOWN_STARS, NOW + 600),
        Err(SubmissionError::Unreconciled)
    ));
    assert!(store.reconcile(ACCOUNT, puzzle, &guess).unwrap());
    assert!(!store.reconcile(ACCOUNT, puzzle, &guess).unwrap());
    assert_eq!(store.history(ACCOUNT, 2025).unwrap(), history);
    assert_eq!(
        store.confirmed(ACCOUNT, 2025).unwrap(),
        [] as [(usize, u8); 0]
    );
    assert!(matches!(
        store.prepare(ACCOUNT, puzzle, guess.clone(), UNKNOWN_STARS, NOW + 599),
        Err(SubmissionError::Cooldown {
            retry_after_seconds: 1
        })
    ));
    assert!(
        store
            .prepare(ACCOUNT, puzzle, guess, UNKNOWN_STARS, NOW + 600)
            .is_ok()
    );
    assert!(matches!(
        store.prepare(ACCOUNT, puzzle, different, UNKNOWN_STARS, NOW + 600),
        Err(SubmissionError::Unreconciled)
    ));
}

#[test]
fn responses_that_did_not_evaluate_the_guess_leave_no_hold() {
    use SubmissionOutcome::{AlreadySolved, AuthenticationRequired, Cooldown, Locked};
    for (status, body, outcome, cooldown) in [
        (429, "", Cooldown, 300),
        (401, "", AuthenticationRequired, 60),
        (
            404,
            "Request this after it unlocks, never before it unlocks.",
            Locked,
            60,
        ),
        (
            200,
            "You don't seem to be solving the right level.",
            AlreadySolved,
            60,
        ),
    ] {
        let directory = tempdir().unwrap();
        let store = SubmissionStore::at_root(directory.path().to_path_buf());
        let puzzle = target(1, 1);
        let guess = Answer::new("synthetic-answer").unwrap();
        let response = TransportResponse {
            status,
            ..article(body)
        };
        assert_eq!(
            submit(&store, puzzle, guess.as_str(), NOW, Ok(response)),
            outcome
        );
        assert!(
            store
                .prepare(ACCOUNT, puzzle, guess, UNKNOWN_STARS, NOW + cooldown)
                .is_ok()
        );
        assert_eq!(
            store.confirmed(ACCOUNT, 2025).unwrap(),
            [] as [(usize, u8); 0]
        );
    }
}

#[test]
fn missing_truncated_and_replaced_keys_block_submissions() {
    for damage in ["missing", "truncated", "replaced"] {
        let directory = tempdir().unwrap();
        let store = SubmissionStore::at_root(directory.path().to_path_buf());
        let puzzle = target(1, 1);
        let guess = Answer::new("previously-rejected").unwrap();
        submit(
            &store,
            puzzle,
            guess.as_str(),
            NOW,
            Ok(article("That's not the right answer.")),
        );
        let prepare =
            |account, answer| store.prepare(account, puzzle, answer, UNKNOWN_STARS, NOW + 60);
        let new_guess = Answer::new("different-answer").unwrap();
        let confirmed = prepare(ACCOUNT, new_guess.clone()).unwrap().confirm();
        let other_confirmed = prepare(OTHER_ACCOUNT, new_guess).unwrap().confirm();
        let key = directory.path().join("fingerprint.key");
        let original_key = fs::read(&key).unwrap();
        match damage {
            "missing" => fs::remove_file(&key).unwrap(),
            "truncated" => fs::write(&key, &original_key[..31]).unwrap(),
            "replaced" => {
                let mut replacement = original_key;
                replacement[0] ^= 1;
                fs::write(&key, replacement).unwrap();
            }
            _ => unreachable!(),
        }
        let state_path = directory.path().join("1.json");
        let before = fs::read(&state_path).unwrap();
        let forbidden = Mock(ACCOUNT, |_, _: &Answer| panic!("unexpected POST"));
        assert!(matches!(
            prepare(ACCOUNT, guess),
            Err(SubmissionError::Store(SubmissionStoreError::InvalidKey))
        ));
        assert!(matches!(
            store.submit(confirmed, UNKNOWN_STARS, &forbidden, || NOW + 60),
            Err(SubmissionError::Store(SubmissionStoreError::InvalidKey))
        ));
        let other = Mock(OTHER_ACCOUNT, |_, _: &Answer| panic!("unexpected POST"));
        assert!(matches!(
            store.submit(other_confirmed, UNKNOWN_STARS, &other, || NOW + 60),
            Err(SubmissionError::Store(SubmissionStoreError::InvalidKey))
        ));
        if damage == "missing" {
            assert!(!key.exists());
        }
        assert_eq!(fs::read(state_path).unwrap(), before);
    }
}

#[test]
fn corrupt_history_blocks_another_accounts_first_submission() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let puzzle = target(1, 1);
    submit(
        &store,
        puzzle,
        "synthetic-guess",
        NOW,
        Ok(article("That's not the right answer.")),
    );
    let pending = store
        .prepare(
            OTHER_ACCOUNT,
            puzzle,
            Answer::new("other-synthetic-guess").unwrap(),
            UNKNOWN_STARS,
            NOW,
        )
        .unwrap();
    fs::write(directory.path().join("1.json"), "corrupt").unwrap();
    let forbidden = Mock(OTHER_ACCOUNT, |_, _: &Answer| panic!("unexpected POST"));
    assert!(matches!(
        store.submit(pending.confirm(), UNKNOWN_STARS, &forbidden, || NOW),
        Err(SubmissionError::Store(SubmissionStoreError::InvalidState))
    ));
}

#[test]
fn accounts_starting_concurrently_use_the_same_key() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let barrier = std::sync::Barrier::new(2);
    let puzzle = target(1, 1);
    let guess = Answer::new("same-synthetic-answer").unwrap();
    std::thread::scope(|scope| {
        let workers = [ACCOUNT, OTHER_ACCOUNT].map(|account| {
            let (store, barrier, guess) = (&store, &barrier, &guess);
            scope.spawn(move || {
                let confirmed = store
                    .prepare(account, puzzle, guess.clone(), UNKNOWN_STARS, NOW)
                    .unwrap()
                    .confirm();
                let transport = Mock(account, |_, _: &Answer| {
                    Ok(article("That's not the right answer."))
                });
                barrier.wait();
                store.submit(confirmed, UNKNOWN_STARS, &transport, || NOW)
            })
        });
        for worker in workers {
            assert_eq!(
                worker.join().unwrap().unwrap(),
                SubmissionOutcome::Incorrect
            );
        }
    });
    for account in [ACCOUNT, OTHER_ACCOUNT] {
        assert!(matches!(
            store.prepare(account, puzzle, guess.clone(), UNKNOWN_STARS, NOW + 60),
            Err(SubmissionError::DuplicateAnswer)
        ));
    }
}

#[test]
fn each_edition_excludes_its_final_part_two_and_confirms_only_part_one() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let guess = Answer::new("synthetic-final-answer").unwrap();
    for year in 2015..=2026 {
        let now = 1_798_761_600 + 60 * (year as u64 - 2015); // After the 2026 edition.
        let day = if year <= 2024 { 25 } else { 12 };
        let final_part_two = PuzzlePart::new(year, day, 2).unwrap();
        let preceding = PuzzlePart::new(year, day - 1, 2).unwrap();
        assert!(
            store
                .prepare(ACCOUNT, preceding, guess.clone(), UNKNOWN_STARS, now)
                .is_ok()
        );
        assert!(matches!(
            store.prepare(ACCOUNT, final_part_two, guess.clone(), UNKNOWN_STARS, now),
            Err(SubmissionError::FinalDayPartTwo)
        ));
        let invalid_confirmation = ConfirmedSubmission(PendingSubmission {
            account: ACCOUNT,
            target: final_part_two,
            answer: guess.clone(),
        });
        let forbidden = Mock(ACCOUNT, |_, _: &Answer| panic!("unexpected POST"));
        assert!(matches!(
            store.submit(invalid_confirmation, UNKNOWN_STARS, &forbidden, || now),
            Err(SubmissionError::FinalDayPartTwo)
        ));
        let final_part_one = PuzzlePart::new(year, day, 1).unwrap();
        assert_eq!(
            submit(
                &store,
                final_part_one,
                guess.as_str(),
                now,
                Ok(article("That's the right answer!"))
            ),
            SubmissionOutcome::Correct
        );
        assert_eq!(store.confirmed(ACCOUNT, year).unwrap(), [(day, 1)]);
    }
}

#[test]
fn fingerprints_are_scoped_to_edition_day_and_part() {
    let directory = tempdir().unwrap();
    let store = SubmissionStore::at_root(directory.path().to_path_buf());
    let targets = [
        target(1, 1),
        PuzzlePart::new(2024, 1, 1).unwrap(),
        target(2, 1),
        target(1, 2),
    ];
    for (index, puzzle) in (0u64..).zip(targets) {
        submit(
            &store,
            puzzle,
            "same-answer-for-every-part",
            NOW + 60 * index,
            Ok(article("That's not the right answer.")),
        );
    }
    let raw = fs::read(directory.path().join("1.json")).unwrap();
    let state: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let fingerprints = state["attempts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["fingerprint"].as_str().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(fingerprints.len(), targets.len());
}

#[test]
fn wait_instruction_ignores_echoed_guess() {
    let response = article(
        "That's not the right answer. Please wait one minute before trying again.          (You guessed <code>please wait arbitrary text</code>.)",
    );
    assert_eq!(
        parse_response(&response),
        (SubmissionOutcome::Incorrect, 60)
    );
}
