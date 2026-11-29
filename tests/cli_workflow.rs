#![cfg(all(feature = "cli", feature = "runner"))]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::tempdir;

fn aoc(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aoc"))
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env("CARGO_NET_OFFLINE", "true")
        .env_remove("SESSION_ID")
        .args(args)
        .output()
        .unwrap()
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn use_local_toolkit(root: &Path) {
    let path = root.join("Cargo.toml");

    let source = fs::read_to_string(&path).unwrap();

    let mut manifest: toml::Value = toml::from_str(&source).unwrap();

    let dependency = manifest["dependencies"]["aoc-toolkit"]
        .as_table_mut()
        .unwrap();

    dependency.remove("version");

    dependency.insert(
        "path".to_owned(),
        toml::Value::String(env!("CARGO_MANIFEST_DIR").to_owned()),
    );

    fs::write(path, toml::to_string(&manifest).unwrap()).unwrap();

    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock"),
        root.join("Cargo.lock"),
    )
    .unwrap();
}

const TEST_SOLVER: &str = r#"
use aoc_toolkit::core::Day;

#[derive(Default)]
pub struct Solver {
    input: String,
}

impl Day for Solver {
    fn parse(&mut self, data: String) {
        self.input = data;
    }

    fn task1(&self) -> String {
        self.input.clone()
    }

    fn task2(&self) -> String {
        "test-part-two".to_owned()
    }
}
"#;

#[test]
fn initializes_registers_and_runs_solver() {
    let directory = tempdir().unwrap();
    let root = directory.path();

    assert_success(&aoc(root, &["init", "--name", "test-aoc"]));

    use_local_toolkit(root);

    assert_success(&aoc(root, &["new", "-y", "2026", "-d", "1"]));

    assert_success(&aoc(root, &["new", "-y", "2026", "-d", "2"]));

    assert_success(&aoc(root, &["new", "-y", "2025", "-d", "1"]));

    fs::write(root.join("src/2026/day1.rs"), TEST_SOLVER).unwrap();

    let inputs = root.join("inputs/2026");

    fs::create_dir_all(&inputs).unwrap();

    fs::write(inputs.join("1.txt"), "test-input").unwrap();

    let output = aoc(root, &["run", "-y", "2026", "-d", "1"]);

    assert_success(&output);

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.contains("test-input"));
    assert!(stdout.contains("test-part-two"));
}
