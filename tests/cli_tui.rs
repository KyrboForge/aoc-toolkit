#![cfg(feature = "tui")]

use std::process::Command;

#[test]
fn tui_exposes_demo_and_rejects_non_interactive_sessions() {
    let help = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .args(["tui", "--help"])
        .output()
        .unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--demo"));

    let output = Command::new(env!("CARGO_BIN_EXE_aoc"))
        .args(["tui", "--demo"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(output.stdout, [] as [u8; 0]);
    assert!(String::from_utf8_lossy(&output.stderr).contains("requires an interactive terminal"));
}
