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
            retry_after_seconds: 30,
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
        .execute_with_clock(RequestKind::Input, || Ok(1_060), |_| Ok(()))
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
            retry_after_seconds: 59,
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

    coordinator
        .execute_with_clock(RequestKind::Input, || Ok(1_100), |_| Ok(()))
        .unwrap();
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
            retry_after_seconds: 160,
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
            retry_after_seconds: 50,
        })
    ));
}
