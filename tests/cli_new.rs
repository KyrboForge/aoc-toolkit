#![cfg(feature = "cli")]

use std::process::Command;

use tempfile::{TempDir, tempdir};

fn fixture() -> TempDir {
    let directory = tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(directory.path())
        .args(["init", "--name", "test-aoc"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    directory
}

#[test]
fn creates_solver_from_cli() {
    let directory = fixture();

    let output = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(directory.path())
        .args(["new", "-y", "2026", "-d", "1"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(directory.path().join("src/2026/day1.rs").is_file());

    assert!(directory.path().join("src/2026/mod.rs").is_file());
}

#[test]
fn rejects_duplicate_solver() {
    let directory = fixture();

    for expected_success in [true, false] {
        let output = Command::new(env!("CARGO_BIN_EXE_aoc"))
            .current_dir(directory.path())
            .args(["new", "-y", "2026", "-d", "1"])
            .output()
            .unwrap();

        assert_eq!(output.status.success(), expected_success);
    }
}
