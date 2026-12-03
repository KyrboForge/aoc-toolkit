use super::*;

use std::fs;

use tempfile::{TempDir, tempdir};

use crate::application::init::{self, InitOptions};

fn fixture() -> (TempDir, Project) {
    let directory = tempdir().unwrap();

    let report = init::execute(InitOptions {
        destination: directory.path().to_path_buf(),
        package_name: "test-aoc".to_owned(),
        language: Language::Rust,
    })
    .unwrap();

    let project = Project::discover(&report.root).unwrap();

    (directory, project)
}

fn add_day(project: &Project, year: usize, day: usize) -> NewReport {
    execute(project, &NewOptions { year, day }).unwrap()
}

#[test]
fn creates_first_day_of_new_year() {
    let (_directory, project) = fixture();

    let report = add_day(&project, 2026, 1);

    assert_eq!(report.created_files.len(), 2);
    assert_eq!(report.updated_files.len(), 1);

    assert!(project.year_dir(2026).join("day1.rs").is_file());
    assert!(project.year_dir(2026).join("mod.rs").is_file());

    let registry = fs::read_to_string(project.solutions_dir().join("registry.rs")).unwrap();

    assert!(registry.contains("y2026::DAYS"));
}

#[test]
fn adds_day_to_existing_year() {
    let (_directory, project) = fixture();

    add_day(&project, 2026, 1);

    let report = add_day(&project, 2026, 2);

    assert_eq!(report.created_files.len(), 1);
    assert_eq!(report.updated_files.len(), 1);

    let source = fs::read_to_string(project.year_dir(2026).join("mod.rs")).unwrap();

    assert!(source.contains("1 => day1"));
    assert!(source.contains("2 => day2"));

    let solver = fs::read_to_string(project.year_dir(2026).join("day2.rs")).unwrap();
    assert!(solver.contains("fn task1()"));
    assert!(solver.contains("fn task2()"));
    assert!(solver.contains("const INPUT: &str = \"\";"));
    assert_eq!(solver.matches("solver.parse(INPUT.to_owned());").count(), 2);
    assert_eq!(solver.matches("#[ignore").count(), 2);
}

#[test]
fn preserves_existing_solver() {
    let (_directory, project) = fixture();

    add_day(&project, 2026, 1);

    let solver = project.year_dir(2026).join("day1.rs");

    fs::write(&solver, "// User-written solution").unwrap();

    add_day(&project, 2026, 2);

    assert_eq!(
        fs::read_to_string(solver).unwrap(),
        "// User-written solution"
    );
}

#[test]
fn rejects_duplicate_day() {
    let (_directory, project) = fixture();

    add_day(&project, 2026, 1);

    let result = execute(&project, &NewOptions { year: 2026, day: 1 });

    assert!(matches!(
        result,
        Err(NewError::Scaffold(ScaffoldError::DayAlreadyRegistered {
            year: 2026,
            day: 1,
        }))
    ));
}

#[test]
fn registers_multiple_years_in_order() {
    let (_directory, project) = fixture();

    add_day(&project, 2026, 1);
    add_day(&project, 2024, 5);
    add_day(&project, 2025, 3);

    let source = fs::read_to_string(project.solutions_dir().join("registry.rs")).unwrap();

    assert!(source.contains("// aoc-toolkit: years=2024,2025,2026"));
}

#[test]
fn rejects_modified_registry_without_creating_solver() {
    let (_directory, project) = fixture();

    let registry = project.solutions_dir().join("registry.rs");

    let mut source = fs::read_to_string(&registry).unwrap();

    source.push_str("\npub mod custom;\n");

    fs::write(&registry, &source).unwrap();

    let result = execute(&project, &NewOptions { year: 2026, day: 1 });

    assert!(matches!(
        result,
        Err(NewError::Scaffold(ScaffoldError::InvalidManagedFile(_)))
    ));

    assert!(!project.year_dir(2026).exists());

    assert_eq!(fs::read_to_string(registry).unwrap(), source);
}

fn december() -> CalendarDate {
    CalendarDate {
        year: 2026,
        month: 12,
        day: 5,
    }
}

#[test]
fn resolves_current_year_and_day() {
    let options = NewOptions::resolve_at(None, None, december()).unwrap();

    assert_eq!(options.year, 2026);
    assert_eq!(options.day, 5);
}

#[test]
fn resolves_explicit_day() {
    let options = NewOptions::resolve_at(None, Some(1), december()).unwrap();

    assert_eq!(options.year, 2026);
    assert_eq!(options.day, 1);
}

#[test]
fn rejects_missing_day_for_previous_year() {
    let result = NewOptions::resolve_at(Some(2024), None, december());

    assert!(matches!(result, Err(NewError::MissingDay)));
}

#[test]
fn rejects_missing_day_outside_december() {
    let result = NewOptions::resolve_at(
        None,
        None,
        CalendarDate {
            year: 2026,
            month: 11,
            day: 29,
        },
    );

    assert!(matches!(result, Err(NewError::MissingDay)));
}

#[test]
fn repairs_both_managed_files_when_adding_to_existing_year() {
    let (_directory, project) = fixture();
    add_day(&project, 2022, 1);
    add_day(&project, 2023, 1);

    let registry = project.solutions_dir().join("registry.rs");
    let year = project.year_dir(2022).join("mod.rs");
    let solver = project.year_dir(2022).join("day1.rs");

    fs::write(&solver, "// User-written solution").unwrap();
    let registry_source = fs::read_to_string(&registry)
        .unwrap()
        .replace("years=2022,2023", "years=")
        .replace("y2023::DAYS,", "y2023::DAYS");
    fs::write(&registry, registry_source).unwrap();

    let year_source = fs::read_to_string(&year)
        .unwrap()
        .replace("days=1", "days=")
        .replace("1 => day1,", "1 => day1");
    fs::write(&year, year_source).unwrap();

    let report = add_day(&project, 2022, 2);
    assert_eq!(report.created_files.len(), 1);
    assert_eq!(report.updated_files.len(), 2);

    let repaired_registry = fs::read_to_string(&registry).unwrap();
    let repaired_year = fs::read_to_string(&year).unwrap();

    assert!(repaired_registry.contains("years=2022,2023"));
    assert!(repaired_registry.contains("y2023::DAYS,"));
    assert!(repaired_year.contains("days=1,2"));
    assert!(repaired_year.contains("1 => day1,"));
    assert!(repaired_year.contains("2 => day2,"));
    assert_eq!(
        fs::read_to_string(solver).unwrap(),
        "// User-written solution"
    );

    let next = add_day(&project, 2022, 3);
    assert_eq!(next.updated_files.len(), 1);
    assert_eq!(fs::read_to_string(registry).unwrap(), repaired_registry);
}

#[test]
fn rejects_custom_year_without_repairing_registry_or_creating_solver() {
    let (_directory, project) = fixture();
    add_day(&project, 2022, 1);

    let registry = project.solutions_dir().join("registry.rs");
    let year = project.year_dir(2022).join("mod.rs");
    let registry_source = fs::read_to_string(&registry)
        .unwrap()
        .replace("years=2022", "years=");
    fs::write(&registry, &registry_source).unwrap();

    let mut year_source = fs::read_to_string(&year).unwrap();
    year_source.push_str("\npub mod custom;\n");
    fs::write(&year, &year_source).unwrap();

    assert!(matches!(
        execute(&project, &NewOptions { year: 2022, day: 2 }),
        Err(NewError::Scaffold(ScaffoldError::InvalidManagedFile(_)))
    ));
    assert!(!project.year_dir(2022).join("day2.rs").exists());
    assert_eq!(fs::read_to_string(registry).unwrap(), registry_source);
    assert_eq!(fs::read_to_string(year).unwrap(), year_source);
}
