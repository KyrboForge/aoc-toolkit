#![cfg(feature = "cli")]

use std::process::Command;

fn aoc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_aoc"))
}

#[test]
fn no_arguments_in_noninteractive_terminal_prints_help() {
    let output = aoc().output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stderr, [] as [u8; 0]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Usage: aoc"));
    assert!(stdout.contains("Commands:"));
    assert!(stdout.contains("init"));
    assert_eq!(stdout.contains("tui"), cfg!(feature = "tui"));
}

#[test]
fn explicit_help_and_version_remain_available() {
    let help = aoc().arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Usage: aoc"));

    let version = aoc().arg("--version").output().unwrap();
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn unknown_commands_still_fail() {
    let output = aoc().arg("unknown-command").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown-command"));
}

#[cfg(feature = "tui")]
#[test]
fn explicit_tui_requires_an_interactive_terminal() {
    let output = aoc().arg("tui").output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("The terminal UI requires an interactive terminal")
    );
}

#[test]
fn auth_status_supports_explicit_verification() {
    let output = aoc()
        .args(["auth", "status", "--help"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("--verify"));
}

#[test]
fn auth_status_does_not_verify_session_by_default() {
    let directory = tempfile::tempdir().unwrap();

    let output = aoc()
        .args(["auth", "status"])
        .current_dir(directory.path())
        .env("SESSION_ID", "synthetic-test-session")
        .env("AOC_TOOLKIT_CACHE_DIR", directory.path())
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .unwrap();

    assert!(output.status.success());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Session configured but not verified"));
    assert!(stdout.contains("aoc auth status --verify"));
    assert!(!directory.path().join("download.lock").exists());
}

#[test]
fn auth_status_recognizes_cached_account_without_http() {
    use sha2::{Digest, Sha256};

    let directory = tempfile::tempdir().unwrap();
    let token = "synthetic-test-session";
    let sessions = directory.path().join("sessions");
    std::fs::create_dir(&sessions).unwrap();
    let fingerprint = hex::encode(Sha256::digest(token.as_bytes()));
    std::fs::write(sessions.join(format!("{fingerprint}.txt")), "123").unwrap();

    let output = aoc()
        .args(["auth", "status"])
        .current_dir(directory.path())
        .env("SESSION_ID", token)
        .env("AOC_TOOLKIT_CACHE_DIR", directory.path())
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Session recognized from local cache"));
    assert!(!directory.path().join("download.lock").exists());
}
