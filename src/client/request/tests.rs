use super::{RequestCoordinator, RequestKind};
use crate::client::error::ClientError;

use tempfile::tempdir;

#[test]
fn allows_first_request() {
    let directory = tempdir().unwrap();

    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());

    let result = coordinator.execute_with_clock(RequestKind::Input, || Ok(1_000), |_| Ok(42));

    assert_eq!(result.unwrap(), 42);
}

#[test]
fn rejects_requests_during_global_cooldown() {
    let directory = tempdir().unwrap();

    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());

    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(1_000), |_| Ok(()))
        .unwrap();

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Authentication,
        || Ok(1_030),
        |_| panic!("Network operation must not execute"),
    );

    assert!(matches!(
        result,
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 150,
        })
    ));
}

#[test]
fn allows_request_after_cooldown() {
    let directory = tempdir().unwrap();

    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());

    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(1_000), |_| Ok(()))
        .unwrap();

    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(1_180), |_| Ok(()))
        .unwrap();
}

#[test]
fn persists_cooldown_between_instances() {
    let directory = tempdir().unwrap();

    let root = directory.path().to_path_buf();

    let first = RequestCoordinator::at_root(root.clone());

    first
        .execute_with_clock(RequestKind::Input, || Ok(1_000), |_| Ok(()))
        .unwrap();

    drop(first);

    let second = RequestCoordinator::at_root(root);

    let result: Result<(), ClientError> = second.execute_with_clock(
        RequestKind::Input,
        || Ok(1_001),
        |_| panic!("Cooldown must survive recreation"),
    );

    assert!(matches!(
        result,
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 179,
        })
    ));
}

#[cfg(feature = "cli")]
#[test]
fn applies_global_progress_cooldown() {
    let directory = tempdir().unwrap();

    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());

    coordinator
        .execute_with_clock(RequestKind::Progress, || Ok(1_000), |_| Ok(()))
        .unwrap();

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Progress,
        || Ok(1_100),
        |_| panic!("Progress must be throttled"),
    );

    assert!(matches!(
        result,
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 800,
        })
    ));

    // The calendar throttle does not extend to other kinds once the global spacing has elapsed.
    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(1_180), |_| Ok(()))
        .unwrap();
}

#[test]
fn honors_a_valid_wait_beyond_a_day_across_restart() {
    const THREE_DAYS: u64 = 3 * 86_400;
    let directory = tempdir().unwrap();
    let root = directory.path().to_path_buf();

    let result: Result<(), ClientError> = RequestCoordinator::at_root(root.clone())
        .execute_with_clock(
            RequestKind::Input,
            || Ok(1_000),
            |retry_after| {
                *retry_after = Some(THREE_DAYS);
                Err(ClientError::RateLimited)
            },
        );
    assert!(matches!(result, Err(ClientError::RateLimited)));

    // A new process two days later must still wait out the rest of the server's window.
    let result: Result<(), ClientError> = RequestCoordinator::at_root(root).execute_with_clock(
        RequestKind::Input,
        || Ok(1_000 + 2 * 86_400),
        |_| panic!("A valid server wait must not be shortened"),
    );
    assert!(matches!(
        result,
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 86_400,
        })
    ));
}

#[test]
fn an_overflowing_retry_after_saturates_instead_of_wrapping() {
    let directory = tempdir().unwrap();
    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Input,
        || Ok(1_000),
        |retry_after| {
            *retry_after = Some(u64::MAX);
            Err(ClientError::RateLimited)
        },
    );
    assert!(matches!(result, Err(ClientError::RateLimited)));

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Input,
        || Ok(1_100),
        |_| panic!("A saturated wait must still defer"),
    );
    assert!(matches!(
        result,
        Err(ClientError::RequestDeferred {
            retry_after_seconds,
        }) if retry_after_seconds == u64::MAX - 1_100
    ));
}

#[test]
fn persists_server_rate_limit() {
    let directory = tempdir().unwrap();

    let root = directory.path().to_path_buf();

    let coordinator = RequestCoordinator::at_root(root.clone());

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Input,
        || Ok(1_000),
        |retry_after| {
            *retry_after = Some(3_600);
            Err(ClientError::RateLimited)
        },
    );

    assert!(matches!(result, Err(ClientError::RateLimited)));

    let recreated = RequestCoordinator::at_root(root);

    let result: Result<(), ClientError> = recreated.execute_with_clock(
        RequestKind::Authentication,
        || Ok(1_100),
        |_| panic!("Server backoff must survive recreation"),
    );

    assert!(matches!(
        result,
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 3_500,
        })
    ));
}

#[test]
fn applies_minimum_backoff_without_retry_after() {
    let directory = tempdir().unwrap();

    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Input,
        || Ok(1_000),
        |_| Err(ClientError::RateLimited),
    );

    assert!(matches!(result, Err(ClientError::RateLimited)));

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Input,
        || Ok(1_100),
        |_| panic!("Minimum backoff must apply"),
    );

    assert!(matches!(
        result,
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 800,
        })
    ));
}

#[test]
fn corrupted_state_prevents_network_requests() {
    let directory = tempdir().unwrap();

    let root = directory.path().to_path_buf();

    std::fs::write(root.join("state.json"), "invalid JSON").unwrap();

    let coordinator = RequestCoordinator::at_root(root);

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Input,
        || Ok(1_000),
        |_| panic!("Invalid state must fail closed"),
    );

    assert!(matches!(result, Err(ClientError::InvalidRequestState)));
}

#[test]
fn clock_rollback_does_not_bypass_cooldown() {
    let directory = tempdir().unwrap();

    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());

    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(1_000), |_| Ok(()))
        .unwrap();

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Input,
        || Ok(900),
        |_| panic!("Clock rollback must not bypass policy"),
    );

    assert!(matches!(
        result,
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 280,
        })
    ));
}

#[test]
fn failed_request_still_reserves_cooldown() {
    let directory = tempdir().unwrap();

    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Input,
        || Ok(1_000),
        |_| Err(ClientError::InvalidResponse),
    );

    assert!(result.is_err());

    let result: Result<(), ClientError> = coordinator.execute_with_clock(
        RequestKind::Input,
        || Ok(1_010),
        |_| panic!("Failed attempts must reserve cooldown"),
    );

    assert!(matches!(
        result,
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 170,
        })
    ));
}

#[test]
fn failed_settlement_blocks_later_operations_even_after_cooldown() {
    for (outcome, wait, expected_wait) in [
        (Err(ClientError::RateLimited), Some(3_600), Some(3_600)),
        (Err(ClientError::Forbidden), None, Some(900)),
        (Ok(42), None, None),
        (Err(ClientError::InvalidResponse), None, None),
    ] {
        let directory = tempdir().unwrap();
        let root = directory.path();
        let path = root.join("state.json");
        let coordinator = RequestCoordinator::at_root(root.to_owned());
        let mut reserved = Vec::new();
        let expected_success = outcome.is_ok();
        let result = coordinator.execute_with_clock(
            RequestKind::Input,
            || Ok(1_000),
            |retry_after| {
                *retry_after = wait;
                reserved = std::fs::read(&path).unwrap();
                std::fs::remove_file(&path).unwrap();
                std::fs::create_dir(&path).unwrap();
                outcome
            },
        );
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, reserved).unwrap();
        let reopened = RequestCoordinator::at_root(root.to_owned());
        assert!(matches!(
            reopened.execute_with_clock::<()>(
                RequestKind::Input,
                || Ok(50_000),
                |_| panic!("The hold must block requests"),
            ),
            Err(ClientError::RequestUnsettled)
        ));
        if let Some(expected) = expected_wait {
            assert!(matches!(
                result,
                Err(ClientError::BackoffNotRecorded { retry_after_seconds })
                    if retry_after_seconds == expected
            ));
        } else if expected_success {
            assert_eq!(result.unwrap(), 42);
        } else {
            assert!(matches!(result, Err(ClientError::InvalidResponse)));
        }
    }
}

#[test]
fn interrupted_operation_leaves_a_persistent_hold() {
    let directory = tempdir().unwrap();
    let coordinator = RequestCoordinator::at_root(directory.path().to_owned());
    let attempt = std::panic::catch_unwind(|| {
        coordinator.execute_with_clock::<()>(
            RequestKind::Input,
            || Ok(1_000),
            |_| {
                panic!("simulated interruption");
            },
        )
    });
    assert!(attempt.is_err());
    let reopened = RequestCoordinator::at_root(directory.path().to_owned());
    let error = reopened
        .execute_with_clock(RequestKind::Input, || Ok(50_000), |_| Ok(()))
        .unwrap_err();
    assert!(error.to_string().contains("aoc recover-requests"));
}

#[test]
fn settled_state_is_readable_without_an_unsettled_field() {
    let directory = tempdir().unwrap();
    let coordinator = RequestCoordinator::at_root(directory.path().to_owned());
    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(1_000), |_| Ok(()))
        .unwrap();
    let state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(directory.path().join("state.json")).unwrap())
            .unwrap();
    assert_eq!(state["schema_version"], 1);
    assert_eq!(state["state"].as_object().unwrap().len(), 3);
}

#[test]
fn recovery_waits_fifteen_minutes_and_preserves_every_cooldown() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("state.json");
    let state = r#"{"schema_version":1,"state":{"next_request_at":1180,"next_progress_at":2500,"blocked_until":3000,"unsettled_since":1000}}"#;
    std::fs::write(&path, state).unwrap();
    let coordinator = RequestCoordinator::at_root(directory.path().to_owned());
    assert!(matches!(
        coordinator.recover_with_clock(|| Ok(1_899)),
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 1
        })
    ));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), state);
    assert!(coordinator.recover_with_clock(|| Ok(1_900)).unwrap());
    let recovered = std::fs::read(&path).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&recovered).unwrap();
    assert_eq!(
        json["state"],
        serde_json::json!({"next_request_at":1180,"next_progress_at":2500,"blocked_until":3000})
    );
    assert!(!coordinator.recover_with_clock(|| Ok(2_900)).unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), recovered);
    assert!(matches!(
        coordinator.execute_with_clock::<()>(
            RequestKind::Input,
            || Ok(2_900),
            |_| panic!("Recorded backoff must still apply"),
        ),
        Err(ClientError::RequestDeferred {
            retry_after_seconds: 100
        })
    ));
}

#[test]
fn recovery_keeps_missing_and_invalid_state_unchanged() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("state.json");
    let coordinator = RequestCoordinator::at_root(directory.path().to_owned());
    assert!(!coordinator.recover_with_clock(|| Ok(5_000)).unwrap());
    assert!(!path.exists());
    std::fs::write(&path, "invalid state").unwrap();
    assert!(matches!(
        coordinator.recover_with_clock(|| Ok(5_000)),
        Err(ClientError::InvalidRequestState)
    ));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "invalid state");
}

#[test]
fn failed_presend_write_prevents_operation() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("state.json");
    let coordinator = RequestCoordinator::at_root(directory.path().to_owned());
    let result = coordinator.execute_with_clock::<()>(
        RequestKind::Input,
        || {
            std::fs::create_dir(&path).unwrap();
            Ok(1_000)
        },
        |_| panic!("An unreserved request must not execute"),
    );
    assert!(matches!(result, Err(ClientError::Io { .. })));
}

fn write_state(directory: &std::path::Path, state: &str) {
    std::fs::write(
        directory.join("state.json"),
        format!(r#"{{"schema_version":1,"state":{state}}}"#),
    )
    .unwrap();
}

fn read_state(directory: &std::path::Path) -> serde_json::Value {
    let bytes = std::fs::read(directory.join("state.json")).unwrap();
    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["state"].clone()
}

fn deferred(retry_after_seconds: u64, coordinator: &RequestCoordinator, now: u64) -> bool {
    matches!(
        coordinator.execute_with_clock::<()>(
            RequestKind::Input,
            || Ok(now),
            |_| panic!("The request must be deferred"),
        ),
        Err(ClientError::RequestDeferred { retry_after_seconds: actual }) if actual == retry_after_seconds
    )
}

#[test]
fn spacing_is_one_hundred_eighty_seconds() {
    let directory = tempdir().unwrap();
    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());
    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(1_000), |_| Ok(()))
        .unwrap();
    assert_eq!(read_state(directory.path())["next_request_at"], 1_180);
    assert!(deferred(1, &coordinator, 1_179));
    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(1_180), |_| Ok(()))
        .unwrap();
    assert_eq!(read_state(directory.path())["next_request_at"], 1_360);
}

#[test]
fn state_saved_by_the_sixty_second_policy_still_loads_and_is_never_shortened() {
    for unsettled in ["", r#","unsettled_since":1000"#] {
        let directory = tempdir().unwrap();
        write_state(
            directory.path(),
            &format!(
                r#"{{"next_request_at":1060,"next_progress_at":0,"blocked_until":0{unsettled}}}"#
            ),
        );
        let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());
        if unsettled.is_empty() {
            assert!(deferred(1, &coordinator, 1_059));
            coordinator
                .execute_with_clock(RequestKind::Input, || Ok(1_060), |_| Ok(()))
                .unwrap();
            assert_eq!(read_state(directory.path())["next_request_at"], 1_240);
            assert!(deferred(1, &coordinator, 1_239));
        } else {
            assert!(matches!(
                coordinator.execute_with_clock::<()>(
                    RequestKind::Input,
                    || Ok(50_000),
                    |_| panic!("An unsettled attempt must block"),
                ),
                Err(ClientError::RequestUnsettled)
            ));
            assert!(coordinator.recover_with_clock(|| Ok(1_900)).unwrap());
            // The saved reservation is kept as written; recovery never extends or shortens it.
            assert_eq!(read_state(directory.path())["next_request_at"], 1_060);
            coordinator
                .execute_with_clock(RequestKind::Input, || Ok(1_900), |_| Ok(()))
                .unwrap();
            assert_eq!(read_state(directory.path())["next_request_at"], 2_080);
        }
    }
}

#[test]
fn a_saved_later_deadline_is_not_lowered_by_the_new_interval() {
    let directory = tempdir().unwrap();
    write_state(
        directory.path(),
        r#"{"next_request_at":5000,"next_progress_at":9000,"blocked_until":7000}"#,
    );
    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());
    assert!(deferred(6_000, &coordinator, 1_000));
    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(7_000), |_| Ok(()))
        .unwrap();
    // Only the request deadline advances; the later saved deadlines stay as written.
    let state = read_state(directory.path());
    assert_eq!(state["next_request_at"], 7_180);
    assert_eq!(state["next_progress_at"], 9_000);
    assert_eq!(state["blocked_until"], 7_000);

    let directory = tempdir().unwrap();
    write_state(
        directory.path(),
        r#"{"next_request_at":9000,"next_progress_at":0,"blocked_until":0}"#,
    );
    let coordinator = RequestCoordinator::at_root(directory.path().to_path_buf());
    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(9_000), |_| Ok(()))
        .unwrap();
    assert_eq!(read_state(directory.path())["next_request_at"], 9_180);
}
