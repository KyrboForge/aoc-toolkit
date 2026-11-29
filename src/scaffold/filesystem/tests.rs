use crate::scaffold::error::ScaffoldError;
use crate::scaffold::filesystem::ScaffoldPlan;
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

#[test]
fn creates_file_with_expected_content() {
    let directory = tempdir().unwrap();
    let mut plan = ScaffoldPlan::default();

    plan.add_file("hello.txt", "Hello world").unwrap();

    let report = plan.apply(directory.path()).unwrap();

    let expected = directory.path().join("hello.txt");

    assert_eq!(report.created, vec![expected.clone()]);
    assert_eq!(report.updated, Vec::<PathBuf>::new());
}

#[test]
fn creates_nested_directories() {
    let directory = tempdir().unwrap();
    let mut plan = ScaffoldPlan::default();

    plan.add_file("src/common/mod.rs", "// Common utilities")
        .unwrap();

    plan.apply(directory.path()).unwrap();

    assert!(directory.path().join("src/common/mod.rs").is_file());
}

#[test]
fn rejects_existing_file_without_overwriting_it() {
    let directory = tempdir().unwrap();
    let destination = directory.path().join("existing.txt");

    fs::write(&destination, "original").unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.add_file("existing.txt", "replacement").unwrap();

    let result = plan.apply(directory.path());

    assert!(matches!(result, Err(ScaffoldError::FileExists(_))));

    assert_eq!(fs::read_to_string(destination).unwrap(), "original");
}

#[test]
fn rejects_duplicate_paths() {
    let mut plan = ScaffoldPlan::default();

    plan.add_file("hello.txt", "first").unwrap();

    let result = plan.add_file("hello.txt", "second");

    assert!(matches!(result, Err(ScaffoldError::PathConflict(_))));

    assert_eq!(plan.files().len(), 1);
}

#[test]
fn rejects_file_directory_conflicts() {
    let mut plan = ScaffoldPlan::default();

    plan.add_file("src", "not a directory").unwrap();

    let result = plan.add_file("src/main.rs", "content");

    assert!(matches!(result, Err(ScaffoldError::PathConflict(_))));
}

#[test]
fn rejects_reverse_file_directory_conflicts() {
    let mut plan = ScaffoldPlan::default();

    plan.add_file("src/main.rs", "content").unwrap();

    let result = plan.add_file("src", "not a directory");

    assert!(matches!(result, Err(ScaffoldError::PathConflict(_))));
}

#[test]
fn rejects_absolute_paths() {
    let directory = tempdir().unwrap();
    let absolute_path = directory.path().join("hello.txt");

    let mut plan = ScaffoldPlan::default();

    let result = plan.add_file(absolute_path, "content");

    assert!(matches!(result, Err(ScaffoldError::InvalidPath(_))));
}

#[test]
fn rejects_parent_directory_traversal() {
    let mut plan = ScaffoldPlan::default();

    let result = plan.add_file("../outside.txt", "content");

    assert!(matches!(result, Err(ScaffoldError::InvalidPath(_))));
}

#[test]
fn rejects_empty_paths() {
    let mut plan = ScaffoldPlan::default();

    let result = plan.add_file("", "content");

    assert!(matches!(result, Err(ScaffoldError::InvalidPath(_))));
}

#[test]
fn validation_does_not_create_files() {
    let directory = tempdir().unwrap();
    let mut plan = ScaffoldPlan::default();

    plan.add_file("src/main.rs", "content").unwrap();

    plan.validate(directory.path()).unwrap();

    assert!(!directory.path().join("src").exists());
}

#[test]
fn creates_no_files_when_preflight_fails() {
    let directory = tempdir().unwrap();

    fs::write(directory.path().join("existing.txt"), "original").unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.add_file("new.txt", "new").unwrap();
    plan.add_file("existing.txt", "replacement").unwrap();

    assert!(plan.apply(directory.path()).is_err());

    assert!(!directory.path().join("new.txt").exists());

    assert_eq!(
        fs::read_to_string(directory.path().join("existing.txt")).unwrap(),
        "original"
    );
}

#[test]
fn rejects_existing_file_as_parent_directory() {
    let directory = tempdir().unwrap();

    fs::write(directory.path().join("src"), "content").unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.add_file("src/main.rs", "content").unwrap();

    assert!(plan.apply(directory.path()).is_err());

    assert_eq!(
        fs::read_to_string(directory.path().join("src")).unwrap(),
        "content"
    );
}

#[cfg(unix)]
#[test]
fn rejects_symbolic_link_as_parent_directory() {
    use std::os::unix::fs::symlink;

    let directory = tempdir().unwrap();
    let outside = tempdir().unwrap();

    symlink(outside.path(), directory.path().join("linked")).unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.add_file("linked/file.txt", "content").unwrap();

    let result = plan.apply(directory.path());

    assert!(matches!(result, Err(ScaffoldError::SymbolicLink(_))));

    assert!(!outside.path().join("file.txt").exists());
}

#[test]
fn updates_existing_file() {
    let directory = tempdir().unwrap();
    let destination = directory.path().join("registry.rs");

    fs::write(&destination, "original").unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.update_file("registry.rs", "original", "updated")
        .unwrap();

    let report = plan.apply(directory.path()).unwrap();

    assert_eq!(report.created, Vec::<PathBuf>::new());
    assert_eq!(report.updated, vec![destination.clone()]);
    assert_eq!(fs::read_to_string(destination).unwrap(), "updated");
}

#[test]
fn rejects_update_of_missing_file() {
    let directory = tempdir().unwrap();
    let mut plan = ScaffoldPlan::default();

    plan.update_file("registry.rs", "original", "updated")
        .unwrap();

    assert!(matches!(
        plan.apply(directory.path()),
        Err(ScaffoldError::FileNotFound(_))
    ));

    assert!(!directory.path().join("registry.rs").exists());
}

#[test]
fn rejects_unexpected_file_content() {
    let directory = tempdir().unwrap();
    let destination = directory.path().join("registry.rs");

    fs::write(&destination, "modified by user").unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.update_file("registry.rs", "original", "updated")
        .unwrap();

    assert!(matches!(
        plan.apply(directory.path()),
        Err(ScaffoldError::FileChanged(_))
    ));

    assert_eq!(fs::read_to_string(destination).unwrap(), "modified by user");
}

#[test]
fn creates_and_updates_files_in_one_plan() {
    let directory = tempdir().unwrap();
    let destination = directory.path().join("registry.rs");

    fs::write(&destination, "original").unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.add_file("day1.rs", "solver").unwrap();

    plan.update_file("registry.rs", "original", "updated")
        .unwrap();

    let report = plan.apply(directory.path()).unwrap();

    assert_eq!(report.created, vec![directory.path().join("day1.rs")]);
    assert_eq!(report.updated, vec![destination]);
}

#[test]
fn rejects_entire_plan_when_update_conflicts() {
    let directory = tempdir().unwrap();
    let destination = directory.path().join("registry.rs");

    fs::write(&destination, "modified by user").unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.add_file("day1.rs", "solver").unwrap();

    plan.update_file("registry.rs", "original", "updated")
        .unwrap();

    assert!(matches!(
        plan.apply(directory.path()),
        Err(ScaffoldError::FileChanged(_))
    ));

    assert!(!directory.path().join("day1.rs").exists());

    assert_eq!(fs::read_to_string(destination).unwrap(), "modified by user");
}

#[cfg(unix)]
#[test]
fn rejects_update_of_symbolic_link() {
    use std::os::unix::fs::symlink;

    let directory = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let original = outside.path().join("original.txt");

    fs::write(&original, "original").unwrap();

    symlink(&original, directory.path().join("registry.rs")).unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.update_file("registry.rs", "original", "updated")
        .unwrap();

    assert!(matches!(
        plan.apply(directory.path()),
        Err(ScaffoldError::SymbolicLink(_))
    ));

    assert_eq!(fs::read_to_string(original).unwrap(), "original");
}
