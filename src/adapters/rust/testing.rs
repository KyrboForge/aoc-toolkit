use std::collections::BTreeSet;
use std::io;
use std::process::{Command, Output};
use std::sync::atomic::AtomicBool;

use crate::adapters::process::{output_cancellable, scrub_runner_env};
use crate::application::testing::{DayTestReport, TestCounts};
use crate::project::Project;

fn day_module(year: usize, day: usize) -> String {
    format!("registry::y{year}::day{day}::")
}

fn matches_part(name: &str, part: u8) -> bool {
    let name = name.rsplit("::").next().unwrap_or(name);
    [
        format!("test_part{part}"),
        format!("test_part_{part}"),
        format!("task_{part}"),
        format!("task{part}"),
        format!("part_{part}"),
        format!("part{part}"),
        format!("test_task_{part}"),
        format!("test_task{part}"),
    ]
    .iter()
    .any(|prefix| {
        name.strip_prefix(prefix)
            .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('_'))
    })
}

fn discover_part_tests(stdout: &str, module: &str, part: u8) -> BTreeSet<String> {
    stdout
        .lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .filter(|name| name.starts_with(module) && matches_part(name, part))
        .map(str::to_owned)
        .collect()
}

fn command(project: &Project) -> Command {
    let mut command = Command::new("cargo");
    scrub_runner_env(&mut command);
    command
        .current_dir(&project.root)
        .arg("test")
        .arg("--manifest-path")
        .arg(project.manifest_path())
        .arg("--tests")
        .arg("--no-fail-fast")
        .arg("--")
        .arg("--color")
        .arg("never");
    command
}

pub(crate) fn test_day(
    project: &Project,
    year: usize,
    day: usize,
    part: Option<u8>,
    cancelled: &AtomicBool,
) -> io::Result<Option<DayTestReport>> {
    let module = day_module(year, day);
    let mut run = command(project);
    if let Some(part) = part {
        // Discover native names first so older task_1/task_2 tests work and
        // neither task_10 nor a different day's tests are selected.
        let mut list = command(project);
        list.arg(&module).arg("--list");
        let Some(output) = output_cancellable(list, cancelled)? else {
            return Ok(None);
        };
        if !output.status.success() {
            return Ok(Some(report(year, day, &output)));
        }
        let names = discover_part_tests(&String::from_utf8_lossy(&output.stdout), &module, part);
        if names.is_empty() {
            return Ok(Some(DayTestReport {
                year,
                day,
                counts: TestCounts::default(),
                process_success: true,
                diagnostics: format!(
                    "No tests found for part {part} in {module}.\n\
                     Use task_{part}, test_part{part}_example, or run the entire day.\n"
                ),
            }));
        }
        run.arg("--exact").args(names);
    } else {
        run.arg(&module);
    }
    let Some(output) = output_cancellable(run, cancelled)? else {
        return Ok(None);
    };
    let mut report = report(year, day, &output);
    if report.process_success
        && report.counts.passed == 0
        && report.counts.failed == 0
        && report.counts.ignored == 0
    {
        report.diagnostics.push_str(
            "\nNo matching tests. Check that the solver contains #[test] functions.\n\
             New solvers include example tests; existing files are not regenerated.\n",
        );
    }
    Ok(Some(report))
}

fn report(year: usize, day: usize, output: &Output) -> DayTestReport {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let counts = counts(&stdout);
    let diagnostics = format!("{stdout}{}", String::from_utf8_lossy(&output.stderr));
    DayTestReport {
        year,
        day,
        counts,
        process_success: output.status.success(),
        diagnostics,
    }
}

fn counts(stdout: &str) -> TestCounts {
    let mut result = TestCounts::default();
    for line in stdout
        .lines()
        .filter(|line| line.starts_with("test result: "))
    {
        let Some((_, summary)) = line.split_once(". ") else {
            continue;
        };
        for field in summary.split(';') {
            let Some((number, label)) = field.trim().split_once(' ') else {
                continue;
            };
            let Ok(number) = number.parse::<usize>() else {
                continue;
            };
            match label {
                "passed" => result.passed += number,
                "failed" => result.failed += number,
                "ignored" => result.ignored += number,
                _ => {}
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_day_boundary_and_part_names() {
        let module = day_module(2026, 1);
        assert_eq!(module, "registry::y2026::day1::");
        assert!(!day_module(2026, 10).contains(&module));
        for name in ["task_1", "task1", "part_1", "test_part1_example"] {
            assert!(matches_part(name, 1));
            assert!(!matches_part(name, 2));
        }
        for name in ["task_10", "test_part10_example", "task_2", "helper"] {
            assert!(!matches_part(name, 1));
        }
        let names = discover_part_tests(
            concat!(
                "registry::y2026::day1::tests::task_1: test\n",
                "registry::y2026::day10::tests::task_1: test\n",
                "registry::y2026::day1::tests::task_10: test\n",
                "registry::y2026::day1::tests::test_part1_example: test\n",
            ),
            &module,
            1,
        );
        assert_eq!(names.len(), 2);
    }

    #[test]
    fn native_test_execution_filters_parts_and_days() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"synthetic-puzzle-tests\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/lib.rs"),
            r#"
#[cfg(test)]
mod registry {
    mod y2026 {
        mod day1 {
            mod tests {
                #[test]
                fn test_part1_example() {}

                #[test]
                fn task_1() {}

                #[test]
                fn task_10() {}

                #[test]
                #[ignore]
                fn test_part1_pending() {}

                #[test]
                fn task_2() {
                    panic!("synthetic failure");
                }
            }
        }
        mod day10 {
            #[test]
            fn must_not_run() {
                panic!("wrong day");
            }
        }
    }
}
"#,
        )
        .unwrap();
        let config = toml::from_str(
            r#"
schema_version = 1

[project]
language = "rust"
solutions = "src"

[runner]
manifest = "Cargo.toml"
profile = "release"
"#,
        )
        .unwrap();
        let project = Project {
            root: root.to_path_buf(),
            config,
        };
        let report = test_day(&project, 2026, 1, Some(1), &AtomicBool::new(false))
            .unwrap()
            .unwrap();
        assert!(report.process_success, "{}", report.diagnostics);
        assert_eq!(
            (
                report.counts.passed,
                report.counts.failed,
                report.counts.ignored
            ),
            (2, 0, 1)
        );
        let report = test_day(&project, 2026, 1, Some(2), &AtomicBool::new(false))
            .unwrap()
            .unwrap();
        assert_eq!(report.counts.failed, 1);
        assert_eq!(report.counts.passed, 0);
        let report = test_day(&project, 2026, 1, None, &AtomicBool::new(false))
            .unwrap()
            .unwrap();
        assert!(!report.process_success);
        assert_eq!(
            (
                report.counts.passed,
                report.counts.failed,
                report.counts.ignored
            ),
            (3, 1, 1)
        );
        assert!(report.diagnostics.contains("synthetic failure"));
        assert!(!report.diagnostics.contains("wrong day"));

        let report = test_day(&project, 2026, 2, Some(1), &AtomicBool::new(false))
            .unwrap()
            .unwrap();
        assert!(report.process_success);
        assert_eq!(report.counts.passed, 0);
        assert!(report.diagnostics.contains("No tests found for part 1"));
    }

    #[test]
    fn aggregates_native_harness_summaries() {
        let counts = counts(concat!(
            "test result: FAILED. 1 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out\n",
            "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out\n",
        ));
        assert_eq!((counts.passed, counts.failed, counts.ignored), (3, 1, 2));
    }
}
