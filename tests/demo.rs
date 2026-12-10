//! Guards the demo sandbox used to record documentation media (see `demos/README.md`).
#![cfg(all(unix, feature = "cli", feature = "runner"))]

use std::{
    collections::BTreeMap,
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
};

fn demos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("demos")
}

struct Sandbox(PathBuf);

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Passes a decoy HOME, cache and sandbox path that setup must leave untouched.
fn setup(decoy: &Path, target: &Path, existing: &Path) -> Sandbox {
    let home = PathBuf::from(env::var_os("HOME").expect("HOME is set"));
    let toolchain = |name: &str, default: &str| {
        env::var_os(name).map_or_else(|| home.join(default), PathBuf::from)
    };
    let output = Command::new("/bin/bash")
        .arg(demos().join("setup.sh"))
        .arg(env!("CARGO_BIN_EXE_aoc"))
        .env("CARGO_HOME", toolchain("CARGO_HOME", ".cargo"))
        .env("RUSTUP_HOME", toolchain("RUSTUP_HOME", ".rustup"))
        .env("HOME", decoy)
        .env("AOC_DEMO_DIR", existing)
        .env("AOC_TOOLKIT_CACHE_DIR", decoy.join("cache"))
        .env("CARGO_BUILD_RUSTC", decoy.join("missing-rustc"))
        .env("AOC_DEMO_TARGET_DIR", target)
        .output()
        .expect("bash runs");
    let log = text(&output);
    if !output.status.success() {
        assert_no_real_home(&log, target);
        panic!("{log}");
    }

    let stdout = std::str::from_utf8(&output.stdout).expect("UTF-8 sandbox path");
    let path = PathBuf::from(stdout.strip_suffix('\n').expect("sandbox path line"));
    let tmp = fs::canonicalize("/tmp").expect("physical /tmp path");
    assert_eq!(path.parent(), Some(tmp.as_path()));
    let suffix = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("aoc-demo."))
        .expect("sandbox directory name");
    assert_eq!(suffix.len(), 8);
    assert!(suffix.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    let sandbox = Sandbox(path);
    assert_no_real_home(&log, target);
    assert_eq!(
        sandbox.0.metadata().unwrap().permissions().mode() & 0o7777,
        0o700
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    for expected in [
        "demo: kite knots are not handled yet",
        "demo: expected one knot",
    ] {
        assert!(stderr.contains(expected), "missing {expected:?}: {stderr}");
    }
    sandbox
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn assert_no_real_home(output: &str, target: &Path) {
    let home = env::var("HOME").expect("HOME is set");
    let output = output.replace(target.to_str().expect("UTF-8 target path"), "");
    assert!(
        !output.contains(&home),
        "demo output exposed the real HOME path"
    );
}

fn aoc(sandbox: &Path, target: &Path, args: &[&str]) -> String {
    let output = Command::new("/bin/bash")
        .env_clear()
        .env("PATH", env::var_os("PATH").expect("PATH is set"))
        .envs(
            env::var_os("LLVM_PROFILE_FILE")
                .filter(|path| Path::new(path).is_absolute())
                .map(|path| ("LLVM_PROFILE_FILE", path)),
        )
        .args(["-c", r#". "$0/env.sh" && cd "$0/aoc-demo" && aoc "$@""#])
        .arg(sandbox)
        .args(args)
        .output()
        .expect("bash runs");
    let log = text(&output);
    assert!(output.status.success(), "aoc {args:?}: {log}");
    assert_no_real_home(&log, target);
    log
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
    let temporary = tempfile::tempdir().expect("temporary directory");
    let decoy = temporary.path().join("decoy");
    fs::create_dir(&decoy).unwrap();
    let existing = decoy.join("existing");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("keep.txt"), "mine").unwrap();

    let targets =
        tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("temporary target directories");
    let first_target = targets.path().join("first");
    let second_target = targets.path().join("second");
    let (first, second) = thread::scope(|scope| {
        let first = scope.spawn(|| setup(&decoy, &first_target, &existing));
        let second = scope.spawn(|| setup(&decoy, &second_target, &existing));
        (first.join().unwrap(), second.join().unwrap())
    });
    let (first_path, second_path) = (&first.0, &second.0);
    assert_ne!(first_path, second_path);
    for directory in ["aoc-demo", "cache"] {
        let [a, b] = [first_path, second_path].map(|sandbox| {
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
        1,
        "setup wrote outside the sandbox"
    );
    assert_eq!(
        fs::read_to_string(existing.join("keep.txt")).unwrap(),
        "mine"
    );
    assert_eq!(fs::read_dir(&existing).unwrap().count(), 1);
    let aoc = |args: &[&str]| aoc(first_path, &first_target, args);
    let progress = aoc(&["progress", "--year", "2024"]);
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

    let history = aoc(&["bench", "history"]);
    for run in ["0000000a", "0000000b", "0000000c"] {
        assert!(history.contains(run), "{history}");
    }
    let comparison = aoc(&["bench", "compare"]);
    assert!(comparison.contains("faster"), "{comparison}");
    assert!(comparison.contains("slower"), "{comparison}");
}

#[test]
fn setup_rejects_an_extra_directory_argument() {
    let existing = tempfile::tempdir().expect("pre-existing directory");
    fs::write(existing.path().join("keep.txt"), "mine").unwrap();
    let output = Command::new("/bin/bash")
        .arg(demos().join("setup.sh"))
        .arg(existing.path())
        .arg(env!("CARGO_BIN_EXE_aoc"))
        .output()
        .expect("bash runs");
    assert!(!output.status.success());
    assert_eq!(output.stdout, b"");
    assert!(text(&output).contains("usage: setup.sh <aoc-binary>"));
    assert_eq!(
        fs::read_to_string(existing.path().join("keep.txt")).unwrap(),
        "mine"
    );
    assert_eq!(fs::read_dir(existing.path()).unwrap().count(), 1);
}

#[test]
fn record_refuses_an_existing_lock_and_unknown_tapes() {
    let temporary = tempfile::tempdir().expect("temporary directory");
    let root = temporary.path();
    let script = root.join("demos/record.sh");
    let lock = root.join("docs/assets/.record.lock");
    let bin = root.join("bin");
    fs::create_dir_all(script.parent().unwrap()).unwrap();
    fs::copy(demos().join("record.sh"), &script).unwrap();
    fs::create_dir(&bin).unwrap();
    for tool in ["vhs", "ttyd", "ffmpeg", "cargo"] {
        let stub = bin.join(tool);
        fs::write(
            &stub,
            "#!/bin/sh\necho 'unexpected tool execution' >&2\nexit 99\n",
        )
        .unwrap();
        fs::set_permissions(stub, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::create_dir_all(&lock).unwrap();

    let record = |args: &[&str]| {
        let output = Command::new("/bin/bash")
            .arg(&script)
            .args(args)
            .env_clear()
            .env(
                "PATH",
                env::join_paths([bin.as_path(), Path::new("/usr/bin"), Path::new("/bin")]).unwrap(),
            )
            .output()
            .expect("bash runs");
        assert!(!output.status.success());
        assert!(lock.is_dir(), "record removed someone else's lock");
        let log = text(&output);
        assert!(!log.contains("unexpected tool execution"), "{log}");
        log
    };
    let log = record(&["hero"]);
    assert!(log.contains("could not acquire recording lock"), "{log}");
    let log = record(&["hero", "../workflow"]);
    assert!(log.contains("unknown tape: ../workflow"), "{log}");
}

#[test]
fn tapes_guard_sandbox_entry_and_avoid_clipboard_commands() {
    for name in [
        "hero",
        "watch",
        "submit",
        "quickstart",
        "workflow",
        "tests",
        "benchmark",
        "themes",
        "settings",
    ] {
        let tape = fs::read_to_string(demos().join(format!("{name}.tape"))).unwrap();
        let lines = tape.lines().map(str::trim_start);
        for line in lines.clone() {
            let command = line
                .split(|c: char| c.is_whitespace() || c == '@')
                .next()
                .unwrap();
            assert!(
                !["Paste", "Copy", "Ctrl+V"]
                    .iter()
                    .any(|key| command.eq_ignore_ascii_case(key)),
                "{name}: {line}"
            );
        }
        if name != "settings" {
            let mut lines = lines.skip_while(|line| *line != "Hide").skip(1);
            let first = lines.next().expect("hidden setup command");
            assert!(
                first.starts_with(r#"Type `. "$AOC_DEMO_DIR/env.sh" && cd "#)
                    && first.ends_with(" && clear || exec cat`"),
                "{name}: {first}"
            );
        }
    }
}

#[test]
fn submission_tapes_never_confirm_the_browser_handoff() {
    for name in ["submit", "workflow"] {
        let tape = fs::read_to_string(demos().join(format!("{name}.tape"))).unwrap();
        let after_submit = tape.split("Type \"S\"").nth(1).expect("submit key");
        assert!(
            !after_submit
                .lines()
                .any(|line| line.trim_start().starts_with("Enter")),
            "{name}: Enter would open the real browser"
        );
    }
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
