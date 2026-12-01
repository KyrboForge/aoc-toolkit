#![cfg(feature = "cli")]

use std::{fs, process::Command};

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

#[test]
fn repairs_legacy_registries_from_cli() {
    let directory = fixture();
    let run_new = |day: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_aoc"))
            .current_dir(directory.path())
            .args(["new", "-y", "2022", "-d", day])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    run_new("1");

    let registry = directory.path().join("src/registry.rs");
    let year = directory.path().join("src/2022/mod.rs");
    let registry_source = fs::read_to_string(&registry)
        .unwrap()
        .replace("years=2022", "years=")
        .replace("y2022::DAYS,", "y2022::DAYS");
    let year_source = fs::read_to_string(&year)
        .unwrap()
        .replace("days=1", "days=")
        .replace("1 => day1,", "1 => day1");
    fs::write(&registry, registry_source).unwrap();
    fs::write(&year, year_source).unwrap();

    run_new("2");

    assert!(directory.path().join("src/2022/day2.rs").is_file());
    assert!(fs::read_to_string(registry).unwrap().contains("years=2022"));
    assert!(fs::read_to_string(year).unwrap().contains("days=1,2"));
}
