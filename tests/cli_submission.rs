#![cfg(feature = "cli")]

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    // Release test runs build an `aoc` that can submit: keep it off real state and the network.
    Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(dir.path())
        .env("HOME", dir.path())
        .env("USERPROFILE", dir.path())
        .env("XDG_DATA_HOME", dir.path())
        .env("XDG_CACHE_HOME", dir.path())
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env("NO_PROXY", "")
        .env("no_proxy", "")
        .env("SESSION_ID", "synthetic-invalid;session")
        .env("AOC_TOOLKIT_CACHE_DIR", dir.path())
        .args(args)
        .output()
        .unwrap()
}

// Release builds are covered by `tests/submission_process.rs`.
#[cfg(debug_assertions)]
#[test]
fn live_commands_fail_before_project_discovery_session_resolution_or_prompting() {
    for lead in [
        &["submit"][..],
        &["run", "--submit"][..],
        &["submit", "--prompt"][..],
    ] {
        let args = [lead, &["--year", "2024", "--day", "1", "--part", "2"]].concat();
        let result = run(&args);
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success());
        assert_eq!(result.stdout, [0u8; 0]);
        assert!(
            error.contains("Live submission is unavailable in this build"),
            "{error}"
        );
        assert!(
            error.contains("https://adventofcode.com/2024/day/1"),
            "{error}"
        );
    }
}

#[test]
fn rejects_ambiguous_submission_selection() {
    for args in [
        &["submit", "--year", "2024", "--day", "1"][..],
        &["run", "--submit", "--all"],
        &["run", "--submit", "--day", "1"],
        &["test", "--submit"],
        &[
            "submit",
            "--year",
            "2024",
            "--day",
            "1",
            "--part",
            "1",
            "--answer",
            "synthetic",
            "--prompt",
        ],
    ] {
        let result = run(args);
        let error = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(2), "{error}");
    }
}

#[test]
fn reconcile_requires_terminal_before_loading_session() {
    let result = run(&[
        "submit",
        "reconcile",
        "--year",
        "2024",
        "--day",
        "1",
        "--part",
        "1",
    ]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("interactive stdin and stdout"));
}

/// Records one synthetic attempt for account 1 without any network access.
#[cfg(unix)]
fn record_attempt(
    store: &aoc_toolkit::application::submission::SubmissionStore,
    day: usize,
    answer: &str,
    article: &'static str,
    now: u64,
) {
    use std::num::NonZeroU64;

    use aoc_toolkit::application::progress::VerifiedStar;
    use aoc_toolkit::application::submission::{
        Answer, PuzzlePart, SubmissionTransport, TransportError, TransportResponse,
    };

    struct SyntheticPost(&'static str);

    impl SubmissionTransport for SyntheticPost {
        fn account_id(&self) -> NonZeroU64 {
            NonZeroU64::MIN
        }

        fn post(&self, _: PuzzlePart, _: &Answer) -> Result<TransportResponse, TransportError> {
            Ok(TransportResponse {
                status: 200,
                body: format!("<main><article>{}</article></main>", self.0),
                retry_after_seconds: None,
            })
        }
    }

    let stars = [VerifiedStar::Unknown; 2];
    let pending = store
        .prepare(
            NonZeroU64::MIN,
            PuzzlePart::new(2025, day, 1).unwrap(),
            Answer::new(answer).unwrap(),
            stars,
            now,
        )
        .unwrap();
    store
        .submit(pending.confirm(), stars, &SyntheticPost(article), || now)
        .unwrap();
}

#[cfg(unix)]
#[test]
fn history_uses_only_the_locally_bound_account_and_never_prints_the_answer() {
    use std::fs;

    use aoc_toolkit::application::submission::SubmissionStore;
    use sha2::{Digest, Sha256};

    let dir = tempfile::tempdir().unwrap();
    let run_aoc = |token: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_aoc"))
            .current_dir(dir.path())
            .env("HOME", dir.path())
            .env("XDG_DATA_HOME", dir.path().join("data"))
            .env("XDG_CACHE_HOME", dir.path().join("xdg-cache"))
            .env("AOC_TOOLKIT_CACHE_DIR", dir.path().join("cache"))
            .env("SESSION_ID", token)
            .env("HTTPS_PROXY", "http://127.0.0.1:1")
            .env("https_proxy", "http://127.0.0.1:1")
            .env("NO_PROXY", "")
            .env("no_proxy", "")
            .args(args)
            .output()
            .unwrap()
    };
    let run_history = |token| run_aoc(token, &["submit", "history", "--year", "2025"]);

    let token = "synthetic-history-session";
    let unbound = run_history(token);
    assert!(!unbound.status.success());
    assert!(String::from_utf8_lossy(&unbound.stderr).contains("aoc auth status --verify"));
    assert!(!dir.path().join("cache").exists());

    let sessions = dir.path().join("cache/sessions");
    fs::create_dir_all(&sessions).unwrap();
    for (token, account) in [(token, "1"), ("other-test-session", "2")] {
        let fingerprint = hex::encode(Sha256::digest(token.as_bytes()));
        fs::write(sessions.join(format!("{fingerprint}.txt")), account).unwrap();
    }

    let data = if cfg!(target_os = "macos") {
        dir.path().join("Library/Application Support")
    } else {
        dir.path().join("data")
    };
    let store = SubmissionStore::at_root(data.join("kyrboforge/aoc-toolkit/submissions"));
    let now = 1_767_225_600;
    record_attempt(
        &store,
        1,
        "hidden-synthetic-answer",
        "That's not the right answer.",
        now,
    );

    let result = run_history(token);
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(stdout.contains("1767225600 | 01 | 1 | Incorrect."));
    assert!(stdout.contains("Remaining submission cooldown"));
    assert!(!stdout.contains("hidden-synthetic-answer"));
    let other = run_history("other-test-session");
    assert!(other.status.success());
    assert!(!String::from_utf8_lossy(&other.stdout).contains("Incorrect"));

    record_attempt(
        &store,
        2,
        "correct-synthetic-answer",
        "That's the right answer!",
        now + 60,
    );
    let progress = run_aoc(token, &["progress", "--year", "2025"]);
    let stdout = String::from_utf8_lossy(&progress.stdout);
    assert!(progress.status.success());
    assert!(stdout.contains("Earned"), "{stdout}");
    assert_eq!(String::from_utf8_lossy(&progress.stderr), "");
    // No request state or calendar snapshot: nothing was fetched.
    let platform_cache = if cfg!(target_os = "macos") {
        dir.path().join("Library/Caches")
    } else {
        dir.path().join("xdg-cache")
    };
    assert!(
        !platform_cache
            .join("kyrboforge/aoc-toolkit/network")
            .exists()
    );
    assert!(!dir.path().join("cache/stars").exists());

    assert_history_shared_backoff(
        &platform_cache.join("kyrboforge/aoc-toolkit/network"),
        || run_history("other-test-session"),
    );
}

#[cfg(unix)]
fn assert_history_shared_backoff(
    network: &std::path::Path,
    run_history: impl FnOnce() -> std::process::Output,
) {
    use std::fs;
    fs::create_dir_all(network).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::write(network.join("state.json"), format!(
        r#"{{"schema_version":1,"state":{{"next_request_at":0,"next_progress_at":0,"blocked_until":{}}}}}"#,
        now + 900
    )).unwrap();
    let result = run_history();
    assert!(result.status.success());
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(
        output.contains("Remaining submission cooldown 0s"),
        "{output}"
    );
    let remaining = output
        .lines()
        .find_map(|line| {
            line.strip_prefix("Shared request cooldown ")?
                .strip_suffix('s')?
                .parse::<u64>()
                .ok()
        })
        .unwrap();
    assert!((850..=900).contains(&remaining));
    assert!(!network.join("request.lock").exists());
}

#[test]
fn request_recovery_requires_interactive_stdin_and_stdout() {
    let result = run(&["recover-requests"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("interactive stdin and stdout"));
}
