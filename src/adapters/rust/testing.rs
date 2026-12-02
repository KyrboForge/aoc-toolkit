use std::io;
use std::process::Command;
use std::sync::atomic::AtomicBool;

use crate::adapters::process::{output_cancellable, scrub_runner_env};
use crate::application::testing::{DayTestReport, TestCounts};
use crate::project::Project;

fn filter(year: usize, day: usize, part: Option<u8>) -> String {
    let module = format!("registry::y{year}::day{day}::");
    match part {
        Some(part) => format!("{module}tests::test_part{part}_"),
        None => module,
    }
}

pub(crate) fn test_day(
    project: &Project,
    year: usize,
    day: usize,
    part: Option<u8>,
    cancelled: &AtomicBool,
) -> io::Result<Option<DayTestReport>> {
    let mut command = Command::new("cargo");
    scrub_runner_env(&mut command);
    command
        .current_dir(&project.root)
        .arg("test")
        .arg("--manifest-path")
        .arg(project.manifest_path())
        .arg("--tests")
        .arg("--")
        .arg(filter(year, day, part))
        .arg("--color")
        .arg("never");
    let Some(output) = output_cancellable(command, cancelled)? else {
        return Ok(None);
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let counts = counts(&stdout);
    let diagnostics = format!("{stdout}{}", String::from_utf8_lossy(&output.stderr));
    Ok(Some(DayTestReport {
        year,
        day,
        counts,
        process_success: output.status.success(),
        diagnostics,
    }))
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
    fn exact_day_boundary_and_part_prefix() {
        assert_eq!(filter(2026, 1, None), "registry::y2026::day1::");
        assert!(!filter(2026, 10, None).contains(&filter(2026, 1, None)));
        assert_eq!(
            filter(2026, 1, Some(2)),
            "registry::y2026::day1::tests::test_part2_"
        );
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
