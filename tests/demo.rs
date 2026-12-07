//! Guards the demo sandbox used to record documentation media (see `demos/README.md`).
#![cfg(all(unix, feature = "cli", feature = "runner"))]

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn demos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("demos")
}

/// Runs `setup.sh` with a decoy HOME and cache that it must leave untouched.
fn setup(sandbox: &Path, decoy: &Path) -> Output {
    let home = PathBuf::from(env::var_os("HOME").expect("HOME is set"));
    let toolchain = |name: &str, default: &str| {
        env::var_os(name).map_or_else(|| home.join(default), PathBuf::from)
    };
    Command::new("bash")
        .arg(demos().join("setup.sh"))
        .arg(sandbox)
        .arg(env!("CARGO_BIN_EXE_aoc"))
        .env("CARGO_HOME", toolchain("CARGO_HOME", ".cargo"))
        .env("RUSTUP_HOME", toolchain("RUSTUP_HOME", ".rustup"))
        .env("HOME", decoy)
        .env("AOC_TOOLKIT_CACHE_DIR", decoy.join("cache"))
        .env(
            "AOC_DEMO_TARGET_DIR",
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("demo-nested-target"),
        )
        .output()
        .expect("bash runs")
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn aoc(sandbox: &Path, args: &str) -> String {
    let output = Command::new("bash")
        .arg("-c")
        .arg(format!(
            ". {0}/env.sh && cd {0}/aoc-demo && aoc {args}",
            sandbox.display()
        ))
        .output()
        .expect("bash runs");
    assert!(output.status.success(), "aoc {args}: {}", text(&output));
    text(&output)
}

fn snapshot(root: &Path, directory: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(directory).expect("readable directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            snapshot(root, &path, files);
        } else {
            let relative = path.strip_prefix(root).expect("inside root").to_path_buf();
            files.insert(relative, fs::read(&path).expect("readable file"));
        }
    }
}

#[test]
fn sandbox_is_deterministic_isolated_and_shows_every_state() {
    // Outside the repository, so cargo does not treat the sandbox as part of this package.
    let temporary = tempfile::tempdir().expect("temporary directory");
    let root = temporary.path().canonicalize().expect("canonical path");
    let decoy = root.join("decoy");
    fs::create_dir(&decoy).unwrap();

    let [first, second] = ["first", "second"].map(|name| {
        let sandbox = root.join(name);
        let output = setup(&sandbox, &decoy);
        let log = text(&output);
        assert!(output.status.success(), "{log}");
        for expected in [
            "demo: kite knots are not handled yet",
            "demo: expected one knot",
        ] {
            assert!(log.contains(expected), "missing {expected:?}: {log}");
        }
        sandbox
    });

    for directory in ["aoc-demo", "cache"] {
        let [a, b] = [&first, &second].map(|sandbox| {
            let mut files = BTreeMap::new();
            snapshot(sandbox, &sandbox.join(directory), &mut files);
            files
        });
        assert_eq!(
            a.keys().collect::<Vec<_>>(),
            b.keys().collect::<Vec<_>>(),
            "{directory}"
        );
        for (path, content) in &a {
            assert!(content == &b[path], "{} differs", path.display());
        }
    }
    assert_eq!(
        fs::read_dir(&decoy).unwrap().count(),
        0,
        "setup wrote outside the sandbox"
    );

    let progress = aoc(&first, "progress --year 2024");
    assert!(progress.contains("Verified stars: 3/50"), "{progress}");
    // day, registration, part 1 run, part 2 run, part 1 star, part 2 star
    for expected in [
        "01 Registered Succeeded Succeeded Earned Earned",
        "02 Registered Succeeded Panicked Earned Missing",
        "03 Registered No run No run Missing Missing",
        "04 Unregistered No run No run Missing Missing",
        "05 Unregistered No run No run Unknown Unknown",
    ] {
        let day = &expected[..2];
        let row = progress
            .lines()
            .map(|line| line.split('|').map(str::trim).collect::<Vec<_>>())
            .find(|cells| cells.len() == 7 && cells[0] == day)
            .unwrap_or_else(|| panic!("no row for day {day}: {progress}"));
        let row = [&row[..1], &row[2..]].concat().join(" ");
        assert_eq!(row, expected);
    }

    let history = aoc(&first, "bench history");
    for run in ["0000000a", "0000000b", "0000000c"] {
        assert!(history.contains(run), "{history}");
    }
    let comparison = aoc(&first, "bench compare");
    assert!(comparison.contains("faster"), "{comparison}");
    assert!(comparison.contains("slower"), "{comparison}");
}

#[test]
fn setup_refuses_a_directory_it_did_not_create() {
    let temporary = tempfile::tempdir().expect("temporary directory");
    let root = temporary.path().canonicalize().expect("canonical path");
    let existing = root.join("existing");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("keep.txt"), "mine").unwrap();

    let output = setup(&existing, &root);

    assert!(!output.status.success());
    assert!(
        text(&output).contains("refusing to touch"),
        "{}",
        text(&output)
    );
    assert_eq!(
        fs::read_to_string(existing.join("keep.txt")).unwrap(),
        "mine"
    );
    assert_eq!(fs::read_dir(&existing).unwrap().count(), 1);
}

#[test]
fn demo_files_contain_no_private_data_shapes() {
    let mut files = BTreeMap::new();
    snapshot(&demos(), &demos(), &mut files);
    assert!(!files.is_empty());
    let word = |c: char| c.is_ascii_alphanumeric();

    for (path, content) in files {
        let name = path.display();
        let content = String::from_utf8(content).unwrap_or_else(|_| panic!("{name} is not text"));
        assert!(!content.contains("/Users/"), "{name}: home path");
        // `$sandbox/home` is the sandbox's own HOME, anything else is a real one.
        for (index, _) in content.match_indices("/home/") {
            assert!(content[..index].ends_with("$sandbox"), "{name}: home path");
        }
        for (index, _) in content.match_indices('@') {
            let local = content[..index].chars().next_back().is_some_and(word);
            let domain = content[index + 1..]
                .split(|c: char| !(word(c) || c == '.' || c == '-'))
                .next()
                .unwrap_or_default();
            assert!(
                !(local && domain.trim_end_matches('.').contains('.')),
                "{name}: email address"
            );
        }
        assert!(
            content
                .split(|c: char| !c.is_ascii_hexdigit())
                .all(|run| run.len() < 32),
            "{name}: session-token shape"
        );
    }
}
