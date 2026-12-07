use super::build_init_plan;
use crate::application::init::InitOptions;
use crate::project::{Language, ProjectConfig};
use std::path::{Path, PathBuf};

fn options() -> InitOptions {
    InitOptions {
        destination: PathBuf::from("my-advent-of-code"),
        package_name: "my-advent-of-code".to_owned(),
        language: Language::Rust,
    }
}

#[test]
fn creates_complete_project_plan() {
    let plan = build_init_plan(&options()).unwrap();

    let expected = [
        "Cargo.toml",
        "aoc.toml",
        "README.md",
        "AGENTS.md",
        "CLAUDE.md",
        ".gitignore",
        "src/lib.rs",
        "src/registry.rs",
        "src/main.rs",
        "src/common/mod.rs",
    ];

    assert_eq!(plan.files().len(), expected.len());

    for path in expected {
        assert!(
            plan.files().iter().any(|file| file.path == Path::new(path)),
            "Missing planned file: {path}"
        );
    }
}

#[test]
fn scaffold_and_migration_use_the_same_privacy_patterns() {
    let plan = build_init_plan(&options()).unwrap();
    let ignore = plan
        .files()
        .iter()
        .find(|file| file.path == Path::new(".gitignore"))
        .unwrap();
    let patterns: Vec<_> = ignore
        .content
        .lines()
        .skip_while(|line| *line != "# Advent of Code privacy")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .collect();
    assert_eq!(patterns, crate::application::privacy::GITIGNORE_PATTERNS);
}

#[test]
fn generates_valid_project_configuration() {
    let plan = build_init_plan(&options()).unwrap();

    let file = plan
        .files()
        .iter()
        .find(|file| file.path == Path::new("aoc.toml"))
        .unwrap();

    let config: ProjectConfig = toml::from_str(&file.content).unwrap();

    assert_eq!(config.schema_version, 1);
    assert_eq!(config.project.language, Language::Rust);
    assert_eq!(config.project.solutions, Path::new("src"));
    assert_eq!(config.project.year_prefix, "");
    assert_eq!(config.runner.manifest, Path::new("Cargo.toml"));
    assert_eq!(config.runner.profile, "release");
    assert_eq!(config.runner.binary, None);
}

#[test]
fn converts_package_name_to_crate_name() {
    let plan = build_init_plan(&options()).unwrap();

    let file = plan
        .files()
        .iter()
        .find(|file| file.path == Path::new("src/main.rs"))
        .unwrap();

    assert!(file.content.contains("use my_advent_of_code::REGISTRY;"));
}

#[test]
fn generates_manifest_with_current_toolkit_version() {
    let plan = build_init_plan(&options()).unwrap();

    let file = plan
        .files()
        .iter()
        .find(|file| file.path == Path::new("Cargo.toml"))
        .unwrap();

    let manifest: toml::Value = toml::from_str(&file.content).unwrap();

    let dependency = &manifest["dependencies"]["aoc-toolkit"];

    let version = format!("={}", env!("CARGO_PKG_VERSION"));

    assert_eq!(dependency["version"].as_str(), Some(version.as_str()));

    assert_eq!(dependency["default-features"].as_bool(), Some(false));

    assert!(dependency.get("git").is_none());
}

#[test]
fn new_solver_has_ignored_examples_for_both_parts() {
    let source = super::render_day(2026, 1).unwrap();

    assert!(source.contains("#[cfg(test)]"));
    assert!(source.contains("fn task1()"));
    assert!(source.contains("fn task2()"));
    assert!(source.contains("const INPUT: &str = \"\";"));
    assert_eq!(source.matches("solver.parse(INPUT.to_owned());").count(), 2);
    assert_eq!(source.matches("const INPUT").count(), 1);
    assert_eq!(source.matches("#[ignore").count(), 2);
    assert!(source.contains("assert_eq!(solver.task1(),"));
    assert!(source.contains("assert_eq!(solver.task2(),"));
}
