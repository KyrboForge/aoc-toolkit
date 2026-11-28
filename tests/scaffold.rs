use tempfile::tempdir;

#[cfg(unix)]
#[test]
fn rejects_symbolic_link_as_parent_directory() {
    use std::os::unix::fs::symlink;

    let directory = tempdir().unwrap();
    let outside = tempdir().unwrap();

    symlink(
        outside.path(),
        directory.path().join("linked"),
    )
        .unwrap();

    let mut plan = ScaffoldPlan::default();

    plan.add_file("linked/file.txt", "content")
        .unwrap();

    let result = plan.apply(directory.path());

    assert!(matches!(
        result,
        Err(ScaffoldError::SymbolicLink(_))
    ));

    assert!(!outside.path().join("file.txt").exists());
}