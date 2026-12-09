#![cfg(feature = "cli")]

use std::{fs, process::Command};

use tempfile::tempdir;

#[test]
fn initializes_project_from_cli() {
    let directory = tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(directory.path())
        .args(["init", "my-aoc"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let root = directory.path().join("my-aoc");

    assert!(root.join("Cargo.toml").is_file());
    assert!(root.join("aoc.toml").is_file());
    assert!(root.join("src/main.rs").is_file());
    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(
        agents
            .lines()
            .any(|line| line == "## Privacy and Advent of Code content")
    );
    let claude = fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert!(claude.lines().any(|line| line == "@AGENTS.md"));
}

#[test]
fn rejects_existing_project() {
    let directory = tempdir().unwrap();

    let first = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(directory.path())
        .args(["init", "my-aoc"])
        .output()
        .unwrap();

    assert!(first.status.success());

    let second = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(directory.path())
        .args(["init", "my-aoc"])
        .output()
        .unwrap();

    assert!(!second.status.success());
}

#[test]
fn initializes_current_directory() {
    let directory = tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(directory.path())
        .args(["init", "--name", "my-aoc"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(directory.path().join("aoc.toml").is_file());
}

#[test]
fn rejects_invalid_package_name() {
    let directory = tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(directory.path())
        .args(["init", "my-aoc", "--name", "123"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(!directory.path().join("my-aoc").exists());
}
