use std::collections::BTreeSet;
use std::io;
use std::process::{Command, Output};
use std::sync::atomic::AtomicBool;

use crate::adapters::process::{
    LiveStdout, live_output, live_output_observing, output_cancellable, scrub_runner_env,
};
use crate::application::output::OutputLog;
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
    log: Option<&OutputLog>,
) -> io::Result<Option<DayTestReport>> {
    let module = day_module(year, day);
    let mut run = command(project);
    if let Some(part) = part {
        // Discover native names first so older task_1/task_2 tests work and
        // neither task_10 nor a different day's tests are selected.
        let mut list = command(project);
        list.arg(&module).arg("--list");
        let output = match log {
            Some(log) => live_output(list, cancelled, log, LiveStdout::Machine)?,
            None => output_cancellable(list, cancelled)?,
        };
        let Some(output) = output else {
            return Ok(None);
        };
        if !output.status.success() {
            let counts = counts(&String::from_utf8_lossy(&output.stdout));
            return Ok(Some(report(year, day, &output, counts)));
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
                     Use task{part}, task{part}_extra, or run the entire day.\n"
                ),
            }));
        }
        run.arg("--exact").args(names);
    } else {
        run.arg(&module);
    }
    let (output, counts) = if let Some(log) = log {
        run.arg("--nocapture");
        let Some((output, summaries)) =
            live_output_observing(run, cancelled, log, LiveStdout::Human, Summaries::push)?
        else {
            return Ok(None);
        };
        (output, summaries.finish())
    } else {
        let Some(output) = output_cancellable(run, cancelled)? else {
            return Ok(None);
        };
        let counts = counts(&String::from_utf8_lossy(&output.stdout));
        (output, counts)
    };
    let mut report = report(year, day, &output, counts);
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

fn report(year: usize, day: usize, output: &Output, counts: TestCounts) -> DayTestReport {
    let stdout = String::from_utf8_lossy(&output.stdout);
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

#[derive(Default)]
struct Summaries {
    line: Vec<u8>,
    line_truncated: bool,
    counts: TestCounts,
    pending: TestCounts,
    awaiting_header: bool,
}

impl Summaries {
    fn push(&mut self, bytes: &[u8]) {
        // Retain a bounded suffix of each line independently of the diagnostics tail.
        // Uncaptured tests can put arbitrary text before the harness summary.
        for chunk in bytes.split_inclusive(|&byte| byte == b'\n') {
            const LIMIT: usize = 512;
            self.line_truncated |= self.line.len() + chunk.len() > LIMIT;
            let chunk = &chunk[chunk.len().saturating_sub(LIMIT)..];
            let omit = (self.line.len() + chunk.len()).saturating_sub(LIMIT);
            self.line.drain(..omit);
            self.line.extend_from_slice(chunk);
            if chunk.ends_with(b"\n") {
                self.end_line();
            }
        }
    }

    fn end_line(&mut self) {
        let line = String::from_utf8_lossy(&self.line);
        // Cargo runs libtest harnesses sequentially. Only blank lines separate
        // a real summary from the next harness header.
        if let Some((_, summary)) = line.rsplit_once("test result: ")
            && let Some(counts) = harness_counts(summary)
        {
            self.pending = counts;
            self.awaiting_header = true;
        } else if self.line_truncated || !line.trim_end().is_empty() {
            if self.awaiting_header
                && !self.line_truncated
                && line
                    .trim_end()
                    .strip_prefix("running ")
                    .and_then(|line| {
                        line.strip_suffix(" tests")
                            .or_else(|| line.strip_suffix(" test"))
                    })
                    .is_some_and(|count| count.parse::<usize>().is_ok())
            {
                self.finish_harness();
            }
            self.awaiting_header = false;
        }
        self.line.clear();
        self.line_truncated = false;
    }

    fn finish_harness(&mut self) {
        let counts = std::mem::take(&mut self.pending);
        self.counts.passed = self.counts.passed.saturating_add(counts.passed);
        self.counts.failed = self.counts.failed.saturating_add(counts.failed);
        self.counts.ignored = self.counts.ignored.saturating_add(counts.ignored);
    }

    fn finish(mut self) -> TestCounts {
        self.end_line();
        self.finish_harness();
        self.counts
    }
}

fn harness_counts(summary: &str) -> Option<TestCounts> {
    let summary = summary
        .strip_prefix("ok. ")
        .or_else(|| summary.strip_prefix("FAILED. "))?;
    let mut fields = summary.split("; ");
    let mut number = |name| -> Option<usize> { fields.next()?.strip_suffix(name)?.parse().ok() };
    let counts = TestCounts {
        passed: number(" passed")?,
        failed: number(" failed")?,
        ignored: number(" ignored")?,
    };
    number(" measured")?;
    fields
        .next()?
        .trim_end()
        .strip_suffix(" filtered out")?
        .parse::<usize>()
        .ok()?;
    Some(counts)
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

    fn synthetic_test_project(root: &std::path::Path) -> Project {
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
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
                fn task1() {
                    println!("test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s");
                    print!("synthetic passing output without a newline");
                }

                #[test]
                fn task_1() {}

                #[test]
                fn task_10() {}

                #[test]
                #[ignore]
                fn task1_pending() {}

                #[test]
                fn task2() {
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
        Project {
            root: root.to_path_buf(),
            config,
        }
    }

    #[test]
    fn native_test_execution_filters_parts_and_days() {
        let directory = tempfile::tempdir().unwrap();
        let project = synthetic_test_project(directory.path());
        let report = test_day(&project, 2026, 1, Some(1), &AtomicBool::new(false), None)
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
        assert!(!report.diagnostics.contains("synthetic passing output"));
        let live = OutputLog::new();
        let report = test_day(
            &project,
            2026,
            1,
            Some(1),
            &AtomicBool::new(false),
            Some(&live),
        )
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
        live.read(|view| {
            assert!(
                view.lines
                    .iter()
                    .any(|line| line.text.contains("synthetic passing output"))
            );
            assert!(!view.lines.iter().any(|line| line.text.contains(": test")));
        });
        let live = OutputLog::new();
        let report = test_day(
            &project,
            2026,
            1,
            Some(2),
            &AtomicBool::new(false),
            Some(&live),
        )
        .unwrap()
        .unwrap();
        assert_eq!(report.counts.failed, 1);
        assert_eq!(report.counts.passed, 0);
        live.read(|view| {
            assert!(
                view.lines
                    .iter()
                    .any(|line| line.text.contains("synthetic failure"))
            );
        });
        let report = test_day(&project, 2026, 1, None, &AtomicBool::new(false), None)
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

        let report = test_day(&project, 2026, 2, Some(1), &AtomicBool::new(false), None)
            .unwrap()
            .unwrap();
        assert!(report.process_success);
        assert_eq!(report.counts.passed, 0);
        assert!(report.diagnostics.contains("No tests found for part 1"));
    }

    #[test]
    fn debug_output_does_not_close_a_harness() {
        const HEADER: &str = "running 1 test\n";
        const FAKE: &str = "test result: ok. 99 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
        const REAL: &str = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";

        for debug in [
            HEADER.to_owned(),
            FAKE.to_owned(),
            format!("{FAKE}debug output\n{HEADER}"),
        ] {
            let mut summaries = Summaries::default();
            summaries.push(format!("{HEADER}{REAL}\n{HEADER}{debug}{REAL}").as_bytes());
            assert_eq!(summaries.finish().passed, 2, "{debug:?}");
        }
    }

    #[test]
    fn reads_crlf_summaries_and_commits_the_last_one_at_eof() {
        let mut summaries = Summaries::default();
        summaries.push(concat!(
            "running 1 test\r\n",
            "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\r\n",
            "\r\n\r\n",
            "running 2 tests\r\n",
            "test result: FAILED. 0 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s",
        ).as_bytes());
        let counts = summaries.finish();
        assert_eq!((counts.passed, counts.failed, counts.ignored), (1, 1, 1));
    }

    #[test]
    fn live_summaries_survive_interleaving_and_large_diagnostics() {
        let mut summaries = Summaries::default();
        summaries.push(b"\nrunning 3 tests\n");
        summaries.push(b"prefix test result: fake. 99 passed; 0 failed; 0 ignored\n");
        summaries.push(&vec![b'x'; 40 * 1024]);
        summaries.push(b"test res");
        summaries.push(b"ult: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 1 filtered out; finished in 0.00s\n");
        summaries.push(b"\nrunning 1 test\n");
        summaries
            .push(b"test result: ok. 99 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n");
        summaries.push(&vec![b'x'; 40 * 1024]);
        summaries.push(
            b"\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out",
        );
        let counts = summaries.finish();
        assert_eq!((counts.passed, counts.failed, counts.ignored), (2, 1, 1));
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
