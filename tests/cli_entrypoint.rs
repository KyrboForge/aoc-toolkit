#![cfg(feature = "cli")]

use std::process::Command;

fn aoc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_aoc"))
}

#[test]
fn no_arguments_in_noninteractive_terminal_prints_help() {
    let output = aoc().output().unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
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
    assert!(
        String::from_utf8_lossy(&version.stdout).contains(env!("CARGO_PKG_VERSION"))
    );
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
