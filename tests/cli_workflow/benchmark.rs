use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use aoc_toolkit::benchmark::{MAX_ITERATIONS, MAX_WARMUP};
use tempfile::tempdir;

use super::{
    TEST_SOLVER, aoc, aoc_command, assert_failure, assert_stdout_contains, assert_success,
    cache_input, prepare_cache, use_local_toolkit,
};

const INPUT: &str = "synthetic-benchmark-answer";
const EDITIONS: [(u16, u8); 3] = [(2024, 1), (2024, 2), (2025, 1)];

#[test]
fn benchmarks_selected_parts_and_continues_after_solver_failures() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("cache");
    let temporary_files = directory.path().join("tmp");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&temporary_files).unwrap();
    prepare_cache(&cache);
    assert_success(&aoc(
        &root,
        &cache,
        &["init", "--name", "benchmark-fixture"],
    ));
    use_local_toolkit(&root);

    let panic_solver = TEST_SOLVER.replace("self.input.clone()", r#"panic!("synthetic panic")"#);
    let changing_solver = TEST_SOLVER.replace(
        "self.input.clone()",
        r#"use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        format!("synthetic-changing-answer-{}", SEQUENCE.fetch_add(1, Ordering::Relaxed))"#,
    );
    for ((year, day), solver) in
        EDITIONS
            .into_iter()
            .zip([panic_solver.as_str(), changing_solver.as_str(), TEST_SOLVER])
    {
        assert_success(&aoc(
            &root,
            &cache,
            &[
                "new",
                "--year",
                &year.to_string(),
                "--day",
                &day.to_string(),
            ],
        ));
        fs::write(root.join(format!("src/{year}/day{day}.rs")), solver).unwrap();
        cache_input(&cache, year.into(), day.into(), INPUT);
    }

    assert_success(&aoc(
        &root,
        &cache,
        &["run", "--year", "2025", "--day", "1", "--part", "1"],
    ));
    let progress = root.join(".aoc-toolkit/progress/rust.json");
    let readme = root.join("README.md");
    let readme_before = b"# Benchmark fixture\n<!-- aoc-toolkit:progress:start -->\nManual entry.\n<!-- aoc-toolkit:progress:end -->\n";
    fs::write(&readme, readme_before).unwrap();
    let progress_before = fs::read(&progress).unwrap();
    let project_paths = directory_entries(&root);
    let cache_paths = directory_entries(&cache);

    let bench = |args: &[&str]| {
        aoc_command(&root, &cache)
            .env("TMPDIR", &temporary_files)
            .env("TMP", &temporary_files)
            .env("TEMP", &temporary_files)
            .args(["bench", "--iterations", "3"])
            .args(args)
            .output()
            .unwrap()
    };

    let selected = bench(&[
        "--year", "2025", "--day", "1", "--part", "2", "--warmup", "1",
    ]);
    assert_success(&selected);
    assert_stdout_contains(&selected, "3 measured, 1 warmup");
    assert_stdout_contains(
        &selected,
        "Timings exclude compilation, runner startup, and input I/O.",
    );
    assert_benchmark_rows(&selected, &[(2025, 1, 2)]);

    let year = bench(&["--year", "2025", "--all", "--warmup", "0"]);
    assert_success(&year);
    assert_stdout_contains(&year, "3 measured, 0 warmup");
    assert_benchmark_rows(&year, &[(2025, 1, 1), (2025, 1, 2)]);

    let batch = bench(&["--all", "--warmup", "1"]);
    assert!(
        !batch.status.success(),
        "Batch with solver failures succeeded"
    );
    assert_benchmark_rows(&batch, &[(2025, 1, 1), (2025, 1, 2)]);
    assert_stdout_contains(&batch, "Failed days");
    assert_stdout_contains(&batch, "2024 Day 01 Part 1 [panic]");
    assert_stdout_contains(&batch, "2024 Day 02 Part 1 [nondeterministic]");

    for output in [selected, year, batch] {
        for stream in [&output.stdout, &output.stderr] {
            let text = String::from_utf8_lossy(stream);
            for answer in [INPUT, "test-part-two", "synthetic-changing-answer"] {
                assert!(
                    !text.contains(answer),
                    "Benchmark printed an answer: {text}"
                );
            }
        }
    }
    assert_eq!(fs::read(progress).unwrap(), progress_before);
    assert_eq!(fs::read(readme).unwrap(), readme_before);
    assert_eq!(directory_entries(&root), project_paths);
    assert_eq!(directory_entries(&cache), cache_paths);
    assert_eq!(directory_entries(&temporary_files), Vec::<PathBuf>::new());
}

#[test]
fn rejects_invalid_benchmark_counts_before_compiling_or_preparing_inputs() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("project");
    let cache = directory.path().join("cache");
    let target = directory.path().join("nested-target");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&cache).unwrap();
    assert_success(&aoc(
        &root,
        &cache,
        &["init", "--name", "benchmark-options"],
    ));
    use_local_toolkit(&root);
    assert_success(&aoc(
        &root,
        &cache,
        &["new", "--year", "2025", "--day", "1"],
    ));

    for (flag, value) in [
        ("--iterations", 0),
        ("--iterations", MAX_ITERATIONS + 1),
        ("--warmup", MAX_WARMUP + 1),
    ] {
        let output = aoc_command(&root, &cache)
            .env("CARGO_TARGET_DIR", &target)
            .args([
                "bench",
                "--year",
                "2025",
                "--day",
                "1",
                flag,
                &value.to_string(),
            ])
            .output()
            .unwrap();
        assert_failure(&output, flag);
        assert!(!target.exists(), "Invalid {flag} spawned Cargo");
        assert!(
            directory_entries(&cache).is_empty(),
            "Invalid {flag} touched the cache"
        );
    }
}

fn assert_benchmark_rows(output: &Output, expected: &[(u16, u8, u8)]) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let header = [
        "Year", "Day", "Part", "Phase", "Samples", "Min", "Median", "Mean", "Max",
    ];
    assert!(
        stdout
            .lines()
            .any(|line| line.split_whitespace().eq(header)),
        "Missing benchmark table header:\n{stdout}",
    );
    let mut keys = Vec::new();
    for line in stdout.lines() {
        let columns: Vec<_> = line.split_whitespace().collect();
        if columns.get(1).is_none_or(|day| day.parse::<u8>().is_err()) {
            continue;
        }
        assert_eq!(columns.len(), 13, "Malformed benchmark row: {line}");
        let key = (
            columns[0].parse::<u16>().unwrap(),
            columns[1].parse::<u8>().unwrap(),
            columns[2].parse::<u8>().unwrap(),
        );
        keys.push((key, columns[3]));
        assert_eq!(columns[4], "3", "Unexpected sample count: {line}");
        let min = nanos(columns[5], columns[6]);
        let median = nanos(columns[7], columns[8]);
        let max = nanos(columns[11], columns[12]);
        assert!(min <= median && median <= max, "{line}");
    }
    let expected: Vec<_> = expected
        .iter()
        .flat_map(|&key| [(key, "parse"), (key, "execute")])
        .collect();
    assert_eq!(keys, expected, "Unexpected benchmark rows:\n{stdout}");
}

fn nanos(value: &str, unit: &str) -> f64 {
    let scale = match unit {
        "ns" => 1.0,
        "us" => 1_000.0,
        "ms" => 1_000_000.0,
        "s" => 1_000_000_000.0,
        _ => panic!("Unknown duration unit: {unit}"),
    };
    value.parse::<f64>().unwrap() * scale
}

fn directory_entries(directory: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut directories = vec![directory.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                directories.push(path.clone());
            }
            paths.push(path);
        }
    }
    paths.sort_unstable();
    paths
}
