#![cfg(feature = "cli")]

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use sha2::{Digest, Sha256};
use tempfile::{TempDir, tempdir};

struct Repo {
    directory: TempDir,
    root: PathBuf,
    cache: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let directory = tempdir().unwrap();
        let root = directory.path().join("repo");
        let cache = directory.path().join("cache");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&cache).unwrap();
        let repo = Self {
            directory,
            root,
            cache,
        };
        repo.git(&["init", "-qb", "main"]);
        repo.git(&["config", "user.name", "Privacy Test"]);
        repo.git(&["config", "user.email", "privacy@example.invalid"]);
        repo
    }

    fn command(&self, executable: &str) -> Command {
        let mut command = Command::new(executable);
        for (key, _) in std::env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("GIT_")
            {
                command.env_remove(key);
            }
        }
        command
            .env_remove("SESSION_ID")
            .env("AOC_TOOLKIT_CACHE_DIR", &self.cache)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.directory.path().join("no-config"))
            .env("GIT_TEMPLATE_DIR", "")
            .current_dir(&self.root);
        command
    }

    fn git(&self, args: &[&str]) -> String {
        let output = self.command("git").args(args).output().unwrap();
        success(&output);
        stdout(&output).trim_end().to_owned()
    }

    fn aoc(&self, args: &[&str]) -> Command {
        let mut command = self.command(env!("CARGO_BIN_EXE_aoc"));
        command.args(args);
        command
    }

    fn privacy(&self, args: &[&str]) -> Output {
        self.aoc(&["privacy"]).args(args).output().unwrap()
    }

    fn put_hook(&self, name: &str, content: &str) {
        self.put(name, content);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(self.root.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn put(&self, name: &str, content: &str) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn diagnostic(output: &Output) -> String {
    stdout(output) + &String::from_utf8_lossy(&output.stderr)
}

fn success(output: &Output) {
    assert!(output.status.success(), "{}", diagnostic(output));
}

fn findings(output: &Output, paths: &[&str]) {
    assert!(!output.status.success());
    let report = diagnostic(output);
    for path in paths {
        assert!(report.contains(path), "missing {path:?} in {report:?}");
    }
}

fn with_input(mut command: Command, input: &[u8]) -> Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn audits_index_and_only_staged_changes_when_requested() {
    let repo = Repo::new();
    repo.put("baseline/puzzle.TXT", "synthetic");
    repo.git(&["add", "."]);
    findings(
        &repo.privacy(&["audit", "--staged"]),
        &["baseline/puzzle.TXT"],
    );
    repo.git(&["commit", "-qm", "baseline"]);
    repo.put("working/input.txt", "working tree only");
    let staged = repo.privacy(&["audit", "--staged"]);
    success(&staged);
    assert!(diagnostic(&staged).contains("No cached inputs"));
    findings(&repo.privacy(&["audit"]), &["baseline/puzzle.TXT"]);

    let token = "b".repeat(72);
    repo.put("leak.txt", &format!("SESSION_ID={token}"));
    repo.git(&["add", "leak.txt"]);
    let index = repo.git(&["ls-files", "--stage"]);
    repo.put("leak.txt", "clean working copy");
    let output = repo.privacy(&["audit", "--staged"]);
    findings(&output, &["leak.txt"]);
    assert!(!diagnostic(&output).contains(&token));
    assert!(!diagnostic(&output).contains("working/input.txt"));
    assert_eq!(repo.git(&["ls-files", "--stage"]), index);
    assert_eq!(
        fs::read_to_string(repo.root.join("leak.txt")).unwrap(),
        "clean working copy"
    );
}

#[test]
fn staged_audit_ignores_intent_to_add_on_an_unborn_branch() {
    let repo = Repo::new();
    repo.put("nested/.env", "working tree only");
    repo.git(&["add", "-N", "nested/.env"]);
    success(&repo.privacy(&["audit", "--staged"]));
}

#[test]
fn scans_the_inherited_index_from_a_subdirectory() {
    let repo = Repo::new();
    let mut alternate = repo.command("git");
    alternate.env("GIT_INDEX_FILE", ".git/alternate-index");
    repo.put("nested/.ENV", "synthetic");
    success(&alternate.args(["add", "."]).output().unwrap());
    success(&repo.privacy(&["audit"]));
    let output = repo
        .aoc(&["privacy", "audit", "--staged"])
        .current_dir(repo.root.join("nested"))
        .env("GIT_DIR", "../.git")
        .env("GIT_WORK_TREE", "..")
        .env("GIT_INDEX_FILE", ".git/alternate-index")
        .output()
        .unwrap();
    findings(&output, &["nested/.ENV"]);
}

#[test]
fn detects_bom_marked_utf16_content_without_printing_it() {
    let repo = Repo::new();
    let input = "synthetic input with a snowman ☃";
    let inputs = repo.cache.join("inputs/90123456/2025");
    fs::create_dir_all(&inputs).unwrap();
    fs::write(inputs.join("1.txt"), input).unwrap();
    let session = "b".repeat(72);
    let credential = format!("SESSION_ID={session}");
    let prose = "<article class=\"day-desc\">synthetic</article>";

    for (bom, encode) in [
        ([0xff, 0xfe], u16::to_le_bytes as fn(u16) -> [u8; 2]),
        ([0xfe, 0xff], u16::to_be_bytes),
    ] {
        for (path, content) in [
            ("cached.dat", input),
            ("credential.dat", credential.as_str()),
            ("article.dat", prose),
        ] {
            let mut bytes = bom.to_vec();
            bytes.extend(content.encode_utf16().flat_map(encode));
            fs::write(repo.root.join(path), bytes).unwrap();
        }
        repo.git(&["add", "."]);
        let output = repo.privacy(&["audit", "--staged"]);
        findings(&output, &["cached.dat", "credential.dat", "article.dat"]);
        let report = diagnostic(&output);
        for hidden in [input, session.as_str(), prose] {
            assert!(!report.contains(hidden), "{report}");
        }
    }
}

#[test]
fn detects_raw_content_in_bom_marked_files_without_duplicate_findings() {
    let repo = Repo::new();
    let inputs = repo.cache.join("inputs/90123456/2025");
    fs::create_dir_all(&inputs).unwrap();
    let input = "synthetic mixed encoding input fixture";
    fs::write(inputs.join("1.txt"), input).unwrap();
    let session = "c".repeat(72);
    let credential = format!("SESSION_ID={session}");
    let prose = "<article class=\"day-desc\">mixed encoding fixture</article>";
    let content = format!("{input}\n{credential}\n{prose}");
    repo.put("utf8.dat", &content);

    for (endian, bom, surrogate) in [
        ("le", [0xff, 0xfe], 0xd800_u16.to_le_bytes()),
        ("be", [0xfe, 0xff], 0xd800_u16.to_be_bytes()),
    ] {
        let mut even = bom.to_vec();
        even.extend_from_slice(content.as_bytes());
        if even.len().is_multiple_of(2) {
            even.push(b'!');
        }
        fs::write(repo.root.join(format!("{endian}-even.dat")), even).unwrap();

        let mut odd = bom.to_vec();
        odd.extend_from_slice(&surrogate);
        odd.push(b'!');
        odd.extend_from_slice(content.as_bytes());
        fs::write(repo.root.join(format!("{endian}-odd.dat")), odd).unwrap();
    }

    let mut both = vec![0xff, 0xfe];
    both.extend(credential.encode_utf16().flat_map(u16::to_le_bytes));
    both.extend_from_slice(credential.as_bytes());
    fs::write(repo.root.join("both.dat"), both).unwrap();

    repo.git(&["add", "."]);
    let output = repo.privacy(&["audit", "--staged"]);
    assert!(!output.status.success());
    let report = diagnostic(&output);
    for hidden in [input, &session, prose] {
        assert!(
            !report.contains(hidden),
            "matched contents appeared in output"
        );
    }
    for path in [
        "utf8.dat",
        "le-even.dat",
        "le-odd.dat",
        "be-even.dat",
        "be-odd.dat",
    ] {
        for rule in ["cached input", "session credential", "puzzle prose"] {
            let finding = format!("{path} — {rule}");
            assert!(
                report.lines().any(|line| line == finding),
                "missing {finding}"
            );
        }
    }
    assert_eq!(
        report
            .lines()
            .filter(|line| *line == "both.dat — session credential")
            .count(),
        1
    );
}

#[test]
fn detects_full_cached_inputs_credentials_and_prose_without_printing_them() {
    let repo = Repo::new();
    let account = "90123456";
    let inputs = repo.cache.join("inputs").join(account).join("2025");
    fs::create_dir_all(&inputs).unwrap();
    let sentence = "synthetic privacy fixture with enough bytes";
    fs::write(
        inputs.join("1.txt"),
        format!("{sentence}  \r\nsecond line\r\n"),
    )
    .unwrap();
    fs::write(inputs.join("2.txt"), "42\n").unwrap();
    let session = "abcdef01".repeat(16);
    let known = repo.cache.join("sessions");
    fs::create_dir(&known).unwrap();
    fs::write(
        known.join(format!("{}.txt", hex::encode(Sha256::digest(&session)))),
        account,
    )
    .unwrap();
    let cookie = ["53616c7465645f5f", &"12".repeat(32)].concat();
    repo.put("copy.dat", &format!("{sentence}\nsecond line"));
    repo.put(
        "embedded.rs",
        &format!("const INPUT: &str = r#\"\n{sentence}\nsecond line\n\"#;"),
    );
    repo.put("short.dat", "42");
    let long_line = "single line synthetic privacy fixture, long enough";
    fs::write(inputs.join("3.txt"), long_line).unwrap();
    repo.put(
        "inline.rs",
        &format!("const INPUT: &str = \"{long_line}\";"),
    );
    repo.put(
        "tests/example.rs",
        &format!("only one line: {sentence}\n42"),
    );
    repo.put("tests/example/puzzle.md", "public example");
    repo.put(".env.example", "SESSION_ID=placeholder");
    repo.put("tests/example-cookie.rs", &cookie);
    repo.put("known.dat", &session);
    repo.put(
        "article.dat",
        "<article class=\"day-desc\">synthetic</article>",
    );
    repo.put(
        "prose.dat",
        "--- Day 1: Synthetic ---\n\n--- Part Two ---\n",
    );
    repo.git(&["add", "."]);
    let audit = repo.privacy(&["audit"]);
    findings(
        &audit,
        &[
            "copy.dat",
            "embedded.rs",
            "inline.rs",
            "short.dat",
            "example-cookie.rs",
            "known.dat",
            "article.dat",
            "prose.dat",
        ],
    );
    let report = diagnostic(&audit);
    for hidden in [
        sentence,
        &session,
        &cookie,
        account,
        "tests/example.rs",
        "tests/example/puzzle.md",
        ".env.example",
    ] {
        assert!(!report.contains(hidden), "{report}");
    }
}

fn push_input(tip: &str, remote_tip: &str) -> String {
    format!("refs/heads/main {tip} refs/heads/main {remote_tip}\n")
}

#[test]
fn pre_push_scans_intermediate_and_root_commits() {
    let repo = Repo::new();
    repo.put("inputs/root.txt", "synthetic");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "root"]);
    let root = repo.git(&["rev-parse", "HEAD"]);
    repo.put("nested/.env", "synthetic");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "add"]);
    let added = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["rm", "-q", "--", "nested/.env", "inputs/root.txt"]);
    repo.git(&["commit", "-qm", "remove"]);
    let tip = repo.git(&["rev-parse", "HEAD"]);
    let audit = || repo.aoc(&["privacy", "audit", "--pre-push", "origin"]);
    findings(
        &with_input(audit(), push_input(&tip, &"0".repeat(tip.len())).as_bytes()),
        &["inputs/root.txt", &root[..7], "nested/.env", &added[..7]],
    );
    let output = with_input(audit(), push_input(&tip, &root).as_bytes());
    findings(&output, &["nested/.env"]);
    assert!(!diagnostic(&output).contains("inputs/root.txt"));
    repo.git(&["update-ref", "refs/remotes/origin/other", &added]);
    findings(
        &with_input(audit(), push_input(&tip, &root).as_bytes()),
        &["nested/.env"],
    );
    let blob = repo.git(&["rev-parse", &format!("{added}:nested/.env")]);
    assert!(
        !with_input(audit(), push_input(&blob, &root).as_bytes())
            .status
            .success()
    );
    success(&with_input(
        audit(),
        push_input(&"0".repeat(tip.len()), &root).as_bytes(),
    ));
}

#[test]
fn pre_push_does_not_exclude_a_new_ref_history_using_other_ref_updates() {
    let repo = Repo::new();
    repo.put("private/input.txt", "synthetic");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "add"]);
    let old = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["rm", "-q", "--", "private/input.txt"]);
    repo.git(&["commit", "-qm", "remove"]);
    let tip = repo.git(&["rev-parse", "HEAD"]);
    let zero = "0".repeat(tip.len());

    for existing in [
        push_input(&tip, &old),
        format!("(delete) {zero} refs/heads/main {old}\n"),
    ] {
        let updates = format!("{existing}refs/heads/new {tip} refs/heads/new {zero}\n");
        let command = repo.aoc(&["privacy", "audit", "--pre-push", "origin"]);
        let output = with_input(command, updates.as_bytes());
        findings(&output, &["private/input.txt", &old[..7]]);
        assert_eq!(diagnostic(&output).matches("private/input.txt").count(), 1);
    }
}

#[test]
fn pre_push_does_not_let_another_refs_old_tip_hide_a_commit_in_this_refs_range() {
    let repo = Repo::new();
    repo.put("README.md", "root");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "root"]);
    let root = repo.git(&["rev-parse", "HEAD"]);
    repo.put("private/input.txt", "synthetic");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "add"]);
    let old = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["rm", "-q", "--", "private/input.txt"]);
    repo.git(&["commit", "-qm", "remove"]);
    let tip = repo.git(&["rev-parse", "HEAD"]);

    // Ref `a` already has `old` on the remote; ref `b` does not, so the commit
    // that added the file is new for `b` even though `a`'s base contains it.
    let updates =
        format!("refs/heads/a {tip} refs/heads/a {old}\nrefs/heads/b {tip} refs/heads/b {root}\n");
    let command = repo.aoc(&["privacy", "audit", "--pre-push", "origin"]);
    let output = with_input(command, updates.as_bytes());
    findings(&output, &["private/input.txt", &old[..7]]);
}

#[test]
fn pre_push_audits_a_blob_introduced_by_a_merge() {
    let repo = Repo::new();
    repo.put("base", "base");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "root"]);
    let root = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["branch", "side"]);
    repo.git(&["commit", "--allow-empty", "-qm", "main"]);
    repo.git(&["checkout", "-q", "side"]);
    repo.git(&["commit", "--allow-empty", "-qm", "side"]);
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&["merge", "--no-commit", "--no-ff", "side"]);
    repo.put("merge/puzzle.html", "synthetic");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "merge"]);
    let tip = repo.git(&["rev-parse", "HEAD"]);
    findings(
        &with_input(
            repo.aoc(&["privacy", "audit", "--pre-push", "origin"]),
            push_input(&tip, &root).as_bytes(),
        ),
        &["merge/puzzle.html", &tip[..7]],
    );
}

#[test]
fn refuses_foreign_hook_without_changing_either_and_honors_hooks_path() {
    let repo = Repo::new();
    let hooks = repo.root.join("custom-hooks");
    repo.git(&["config", "core.hooksPath", "custom-hooks"]);
    let existing = "#!/bin/sh\r\nexit 0\r\n";
    repo.put_hook("custom-hooks/pre-push", existing);
    fs::create_dir(repo.root.join("nested")).unwrap();
    let install = |chain: bool| {
        let mut aoc = repo.aoc(&["privacy", "install-hooks"]);
        if chain {
            aoc.arg("--chain");
        }
        aoc.current_dir(repo.root.join("nested")).output().unwrap()
    };
    findings(
        &install(false),
        &["pre-push", "aoc privacy audit --pre-push"],
    );
    assert!(!hooks.join("pre-commit").exists());
    assert_eq!(
        fs::read(hooks.join("pre-push")).unwrap(),
        existing.as_bytes()
    );
    success(&install(true));
    let chained = fs::read(hooks.join("pre-push")).unwrap();
    assert!(chained.starts_with(b"#!/bin/sh\n"));
    assert!(!chained.contains(&b'\r'));
    success(&install(false));
    assert_eq!(fs::read(hooks.join("pre-push")).unwrap(), chained);
}

#[test]
fn linked_worktree_can_install_hooks_in_the_git_common_directory() {
    let repo = Repo::new();
    repo.git(&["commit", "--allow-empty", "-qm", "root"]);
    repo.git(&["worktree", "add", "-qb", "linked", "../linked"]);
    let output = repo
        .aoc(&["privacy", "install-hooks"])
        .current_dir(repo.directory.path().join("linked"))
        .output()
        .unwrap();
    success(&output);
    assert!(repo.root.join(".git/hooks/pre-commit").is_file());
    assert!(repo.root.join(".git/hooks/pre-push").is_file());
}

#[test]
fn refuses_shared_hooks_and_non_shell_hooks() {
    let repo = Repo::new();
    let shared = repo.directory.path().join("shared");
    repo.git(&["config", "core.hooksPath", shared.to_str().unwrap()]);
    findings(&repo.privacy(&["install-hooks"]), &["aoc privacy audit"]);
    assert!(!shared.exists());
    repo.git(&["config", "core.hooksPath", "custom-hooks"]);
    repo.put_hook(
        "custom-hooks/pre-push",
        "#!/usr/bin/env python3\nprint(0)\n",
    );
    findings(
        &repo.privacy(&["install-hooks", "--chain"]),
        &["pre-push", "expected a UTF-8 sh, bash, dash, or zsh script"],
    );
    assert!(!repo.root.join("custom-hooks/pre-commit").exists());
    assert_eq!(
        fs::read_to_string(repo.root.join("custom-hooks/pre-push")).unwrap(),
        "#!/usr/bin/env python3\nprint(0)\n"
    );
}

#[test]
fn gitignore_appends_missing_defaults_and_leaves_index_and_files_in_place() {
    let repo = Repo::new();
    let old = "# keep exactly this\r\n.env\r\n!.env.example\r\nexisting-without-newline";
    repo.put(".gitignore", old);
    repo.put("inputs/private.txt", "synthetic");
    repo.git(&["add", "."]);
    let index = repo.git(&["ls-files", "--stage"]);
    let result = repo.privacy(&["gitignore"]);
    findings(&result, &["git rm --cached"]);
    assert!(diagnostic(&result).contains("inputs/private.txt"));
    let ignore = fs::read_to_string(repo.root.join(".gitignore")).unwrap();
    assert!(ignore.starts_with(old));
    assert_eq!(ignore.lines().filter(|line| *line == ".env").count(), 1);
    findings(&repo.privacy(&["gitignore"]), &["inputs/private.txt"]);
    assert_eq!(
        fs::read_to_string(repo.root.join(".gitignore")).unwrap(),
        ignore
    );
    assert_eq!(repo.git(&["ls-files", "--stage"]), index);
    assert!(repo.root.join("inputs/private.txt").is_file());
    for name in [
        "inputs/another.txt",
        "year/input.txt",
        "year/puzzle.html",
        ".env.local",
        ".aoc-toolkit/index",
        "nested/.aoc-toolkit/index",
    ] {
        repo.git(&["check-ignore", "--no-index", name]);
    }
    for name in [
        "src/inputs/mod.rs",
        "tests/example.rs",
        "tests/examples/input.txt",
        "input/example.txt",
        ".env.example",
    ] {
        let check = repo
            .command("git")
            .args(["check-ignore", "--no-index", name])
            .output()
            .unwrap();
        assert_eq!(check.status.code(), Some(1), "ignored {name}");
    }
}

#[test]
fn init_installs_hooks_only_when_explicitly_requested() {
    let repo = Repo::new();
    let default = repo.aoc(&["init", "plain"]).output().unwrap();
    success(&default);
    assert!(diagnostic(&default).contains("--privacy-hooks"));
    assert!(!repo.root.join(".git/hooks/pre-commit").exists());

    success(
        &repo
            .aoc(&["init", "guarded", "--privacy-hooks"])
            .output()
            .unwrap(),
    );
    assert!(repo.root.join(".git/hooks/pre-commit").exists());

    let outside = repo
        .aoc(&["init", "outside", "--privacy-hooks"])
        .current_dir(repo.directory.path())
        .output()
        .unwrap();
    findings(&outside, &["git init", "aoc privacy install-hooks"]);
    assert!(repo.directory.path().join("outside/aoc.toml").is_file());
}

#[cfg(unix)]
#[test]
fn findings_escape_control_characters_in_paths() {
    let repo = Repo::new();
    repo.put("weird\n\t\u{1b}/input.txt", "synthetic");
    repo.git(&["add", "."]);
    let output = repo.privacy(&["audit"]);
    findings(&output, &[r"weird\n\t\u{1b}/input.txt"]);
    assert!(!diagnostic(&output).contains('\u{1b}'));
}

fn hook_path(repo: &Repo) -> std::ffi::OsString {
    let bin = repo.directory.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let aoc = bin.join(format!("aoc{}", std::env::consts::EXE_SUFFIX));
    #[cfg(unix)]
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_aoc"), aoc).unwrap();
    // Windows symlinks need extra privileges.
    #[cfg(not(unix))]
    fs::copy(env!("CARGO_BIN_EXE_aoc"), aoc).unwrap();
    std::env::join_paths(
        std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap()
}

#[cfg(unix)]
#[test]
fn chained_hooks_run_audit_first_and_preserve_push_stdin_and_status() {
    let repo = Repo::new();
    let path = hook_path(&repo);
    repo.put_hook(".git/hooks/pre-commit", "#!/bin/sh\nexit 17\n");
    repo.put_hook(
        ".git/hooks/pre-push",
        "#!/bin/sh\nprintf '%s' \"$0\" > hook-name\ncat > received\nexit 23\n",
    );
    success(&repo.privacy(&["install-hooks", "--chain"]));
    for input in [b"".as_slice(), b"refs/heads/main 0000000000000000000000000000000000000000 refs/heads/main 1111111111111111111111111111111111111111", b"refs/heads/main 0000000000000000000000000000000000000000 refs/heads/main 1111111111111111111111111111111111111111\n\n"] {
        let mut hook = repo.command("./.git/hooks/pre-push");
        hook.env("PATH", &path).arg("origin");
        let output = with_input(hook, input);
        assert_eq!(output.status.code(), Some(23), "{}", diagnostic(&output));
        assert_eq!(fs::read(repo.root.join("received")).unwrap(), input);
        assert_eq!(fs::read_to_string(repo.root.join("hook-name")).unwrap(), "./.git/hooks/pre-push");
    }
    let mut hook = repo.command("./.git/hooks/pre-push");
    hook.env("PATH", &path).arg("origin");
    let output = with_input(hook, b"invalid hook input\n");
    assert_eq!(output.status.code(), Some(1));
    let output = repo
        .command("./.git/hooks/pre-commit")
        .env("PATH", &path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(17), "{}", diagnostic(&output));
    let missing = repo
        .command("./.git/hooks/pre-commit")
        .env("PATH", "")
        .output()
        .unwrap();
    findings(&missing, &["aoc is required on PATH"]);
}

#[test]
fn hooks_block_real_commit_and_local_push() {
    let repo = Repo::new();
    let path = hook_path(&repo);
    success(&repo.privacy(&["install-hooks"]));
    repo.put(".env", "synthetic");
    repo.git(&["add", "."]);
    let commit = repo
        .command("git")
        .env("PATH", &path)
        .args(["commit", "-qm", "blocked"])
        .output()
        .unwrap();
    findings(&commit, &[".env"]);
    assert_eq!(repo.git(&["ls-files"]), ".env");
    assert!(repo.root.join(".env").is_file());

    success(
        &repo
            .command("git")
            .env("PATH", &path)
            .args(["commit", "--no-verify", "-qm", "test fixture"])
            .output()
            .unwrap(),
    );
    repo.git(&["init", "--bare", "-q", "../remote.git"]);
    repo.git(&["remote", "add", "origin", "../remote.git"]);
    let push = repo
        .command("git")
        .env("PATH", &path)
        .args(["push", "origin", "main"])
        .output()
        .unwrap();
    findings(&push, &[".env"]);
    assert_eq!(
        repo.command("git")
            .args([
                "--git-dir=../remote.git",
                "show-ref",
                "--verify",
                "--quiet",
                "refs/heads/main"
            ])
            .output()
            .unwrap()
            .status
            .code(),
        Some(1)
    );
}

#[test]
fn chained_pre_push_replays_stdin_through_git() {
    let repo = Repo::new();
    let path = hook_path(&repo);
    repo.put("solution.rs", "// synthetic");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "fixture"]);
    repo.put_hook(".git/hooks/pre-push", "#!/bin/sh\ncat > received\n");
    success(&repo.privacy(&["install-hooks", "--chain"]));
    repo.git(&["init", "--bare", "-q", "../remote.git"]);
    repo.git(&["remote", "add", "origin", "../remote.git"]);
    success(
        &repo
            .command("git")
            .env("PATH", &path)
            .args(["push", "origin", "main"])
            .output()
            .unwrap(),
    );
    let received = fs::read_to_string(repo.root.join("received")).unwrap();
    assert!(received.starts_with("refs/heads/main "), "{received}");
}

#[cfg(unix)]
#[test]
fn refuses_symlink_hooks_and_gitignore() {
    use std::os::unix::fs::symlink;

    let repo = Repo::new();
    repo.put("do-not-write", "unchanged");
    fs::create_dir_all(repo.root.join(".git/hooks")).unwrap();
    symlink(
        repo.root.join("do-not-write"),
        repo.root.join(".git/hooks/pre-push"),
    )
    .unwrap();
    findings(&repo.privacy(&["install-hooks", "--chain"]), &["pre-push"]);
    assert!(!repo.root.join(".git/hooks/pre-commit").exists());
    symlink(repo.root.join("do-not-write"), repo.root.join(".gitignore")).unwrap();
    assert!(!repo.privacy(&["gitignore"]).status.success());
    assert_eq!(
        fs::read_to_string(repo.root.join("do-not-write")).unwrap(),
        "unchanged"
    );
}

fn local_remote(repo: &Repo) {
    repo.git(&["init", "--bare", "-q", "../remote.git"]);
    repo.git(&["remote", "add", "origin", "../remote.git"]);
}

fn push(repo: &Repo, path: &std::ffi::OsStr, args: &[&str]) -> Output {
    repo.command("git")
        .env("PATH", path)
        .arg("push")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn pre_push_new_branch_audits_history_despite_deleted_remote_branch() {
    let repo = Repo::new();
    let path = hook_path(&repo);
    local_remote(&repo);
    repo.put("private/input.txt", "synthetic");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "private ancestor"]);
    let private = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["push", "-q", "origin", "HEAD:refs/heads/deleted"]);
    repo.git(&[
        "--git-dir=../remote.git",
        "update-ref",
        "-d",
        "refs/heads/deleted",
    ]);
    assert_eq!(
        repo.git(&["rev-parse", "refs/remotes/origin/deleted"]),
        private
    );
    repo.git(&["rm", "-q", "private/input.txt"]);
    repo.git(&["commit", "-qm", "remove private file"]);
    success(&repo.privacy(&["install-hooks"]));
    findings(
        &push(&repo, &path, &["origin", "HEAD:refs/heads/new"]),
        &["private/input.txt", &private[..7]],
    );
    assert_eq!(repo.git(&["--git-dir=../remote.git", "for-each-ref"]), "");
}

#[test]
fn pre_push_checks_force_rewrites_with_known_and_unknown_remote_tips() {
    for unknown in [false, true] {
        let repo = Repo::new();
        let path = hook_path(&repo);
        local_remote(&repo);
        repo.git(&["commit", "--allow-empty", "-qm", "remote base"]);
        repo.git(&["push", "-q", "origin", "main"]);
        if unknown {
            let other = Repo::new();
            other.put("remote-only", "synthetic");
            other.git(&["add", "."]);
            other.git(&["commit", "-qm", "unknown remote history"]);
            other.git(&[
                "remote",
                "add",
                "origin",
                repo.directory.path().join("remote.git").to_str().unwrap(),
            ]);
            other.git(&["push", "-q", "--force", "origin", "main"]);
        }
        let remote_tip = repo.git(&["--git-dir=../remote.git", "rev-parse", "refs/heads/main"]);
        let known = repo
            .command("git")
            .args(["cat-file", "-e", &remote_tip])
            .output()
            .unwrap();
        assert_eq!(known.status.success(), !unknown);
        repo.git(&["checkout", "-q", "--orphan", "rewritten"]);
        repo.put("rewrite/input.txt", "synthetic");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "rewritten private root"]);
        repo.git(&["rm", "-q", "rewrite/input.txt"]);
        repo.git(&["commit", "-qm", "remove private file"]);
        success(&repo.privacy(&["install-hooks"]));
        findings(
            &push(&repo, &path, &["--force", "origin", "HEAD:main"]),
            &["rewrite/input.txt"],
        );
        assert_eq!(
            repo.git(&["--git-dir=../remote.git", "rev-parse", "refs/heads/main"]),
            remote_tip
        );
        repo.git(&["checkout", "-q", "--orphan", "clean"]);
        repo.git(&[
            "-c",
            "core.hooksPath=disabled-hooks",
            "commit",
            "--allow-empty",
            "-qm",
            "clean rewritten root",
        ]);
        success(&push(&repo, &path, &["--force", "origin", "HEAD:main"]));
        assert_eq!(
            repo.git(&["--git-dir=../remote.git", "rev-parse", "refs/heads/main"]),
            repo.git(&["rev-parse", "HEAD"])
        );
    }
}

#[test]
fn pre_push_checks_side_branch_and_merge_resolution_content() {
    let repo = Repo::new();
    let path = hook_path(&repo);
    local_remote(&repo);
    repo.git(&["commit", "--allow-empty", "-qm", "root"]);
    repo.git(&["push", "-q", "origin", "main"]);
    repo.git(&["branch", "side"]);
    repo.git(&["commit", "--allow-empty", "-qm", "main"]);
    repo.git(&["checkout", "-q", "side"]);
    repo.put("side/input.txt", "synthetic side branch");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "side"]);
    let side = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&["merge", "--no-commit", "--no-ff", "side"]);
    repo.put("resolution/puzzle.html", "synthetic merge resolution");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "merge"]);
    let merge = repo.git(&["rev-parse", "HEAD"]);
    success(&repo.privacy(&["install-hooks"]));
    findings(
        &push(&repo, &path, &["origin", "main"]),
        &[
            "side/input.txt",
            &side[..7],
            "resolution/puzzle.html",
            &merge[..7],
        ],
    );
}

#[test]
fn example_paths_exempt_only_path_rules_in_staged_and_outgoing_content() {
    let repo = Repo::new();
    let input = "synthetic cached input with at least thirty-two bytes";
    let inputs = repo.cache.join("inputs/90123456/2025");
    fs::create_dir_all(&inputs).unwrap();
    fs::write(inputs.join("1.txt"), input).unwrap();
    let session = "abcdef01".repeat(16);
    let sessions = repo.cache.join("sessions");
    fs::create_dir(&sessions).unwrap();
    fs::write(
        sessions.join(format!("{}.txt", hex::encode(Sha256::digest(&session)))),
        "90123456",
    )
    .unwrap();
    let names = [
        "examples/day1/input.txt",
        "exact.example",
        "examples/embedded/input.txt",
        "embedded.example",
        "examples/session/input.txt",
        "session.example",
    ];
    for name in &names[..2] {
        repo.put(name, input);
    }
    for name in &names[2..4] {
        repo.put(name, &format!("prefix {input} suffix"));
    }
    for name in &names[4..] {
        repo.put(name, &session);
    }
    repo.put("examples/clean/input.txt", "public synthetic example");
    repo.git(&["add", "."]);
    let staged = repo.privacy(&["audit", "--staged"]);
    findings(&staged, &names);
    repo.git(&["commit", "-qm", "synthetic examples"]);
    let tip = repo.git(&["rev-parse", "HEAD"]);
    let outgoing = with_input(
        repo.aoc(&["privacy", "audit", "--pre-push", "origin"]),
        push_input(&tip, &"0".repeat(tip.len())).as_bytes(),
    );
    findings(&outgoing, &names);
    for output in [&staged, &outgoing] {
        let report = diagnostic(output);
        assert!(!report.contains("examples/clean/input.txt"), "{report}");
        assert!(!report.contains("prohibited path"), "{report}");
        assert!(!report.contains(input), "{report}");
        assert!(!report.contains(&session), "{report}");
    }
}

#[cfg(unix)]
#[test]
fn refuses_inactive_hook_without_modifying_either_hook() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new();
    let body = "#!/bin/sh\nexit 0\n";
    // Git ignores a hook its owner cannot execute, even with group or other execute bits.
    for (inactive, mode) in [
        ("pre-commit", 0o644),
        ("pre-push", 0o644),
        ("pre-commit", 0o654),
    ] {
        for name in ["pre-commit", "pre-push"] {
            repo.put_hook(&format!(".git/hooks/{name}"), body);
        }
        fs::set_permissions(
            repo.root.join(format!(".git/hooks/{inactive}")),
            fs::Permissions::from_mode(mode),
        )
        .unwrap();
        findings(
            &repo.privacy(&["install-hooks", "--chain"]),
            &[
                "not executable",
                "aoc privacy audit --staged",
                "aoc privacy audit --pre-push",
            ],
        );
        for name in ["pre-commit", "pre-push"] {
            let hook = repo.root.join(format!(".git/hooks/{name}"));
            assert_eq!(fs::read_to_string(&hook).unwrap(), body);
            let expected = if name == inactive { mode } else { 0o755 };
            assert_eq!(
                fs::metadata(hook).unwrap().permissions().mode() & 0o777,
                expected
            );
        }
    }
}

#[test]
fn chained_pre_commit_audits_index_changes_after_body_exit_exec_and_environment_changes() {
    for ending in [
        "",
        "exit 0",
        "exec true",
        "cd /\nunset PATH\ntrap 'exit 0' 0",
    ] {
        let repo = Repo::new();
        let path = hook_path(&repo);
        repo.git(&["commit", "--allow-empty", "-qm", "root"]);
        let head = repo.git(&["rev-parse", "HEAD"]);
        repo.put("private/input.txt", "synthetic");
        repo.put_hook(
            ".git/hooks/pre-commit",
            &format!("#!/bin/sh\ngit add private/input.txt\n{ending}"),
        );
        success(&repo.privacy(&["install-hooks", "--chain"]));
        let commit = repo
            .command("git")
            .env("PATH", &path)
            .args(["commit", "--allow-empty", "-qm", "blocked"])
            .output()
            .unwrap();
        findings(&commit, &["private/input.txt"]);
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
    }
}

#[test]
fn chained_pre_commit_preserves_failure_status_and_errexit() {
    for (shebang, body, status) in [
        ("#!/bin/sh", "git add private/input.txt\nexit 37", 37),
        (
            "#!/bin/sh",
            "git add private/input.txt\nset -e\nfalse\nexit 0",
            1,
        ),
        (
            "#!/bin/sh -e",
            "git add private/input.txt\nfalse\nexit 0",
            1,
        ),
    ] {
        let repo = Repo::new();
        let path = hook_path(&repo);
        repo.put("private/input.txt", "synthetic");
        repo.put_hook(".git/hooks/pre-commit", &format!("{shebang}\n{body}"));
        success(&repo.privacy(&["install-hooks", "--chain"]));
        let output = repo
            .command("git")
            .env("PATH", &path)
            .args(["hook", "run", "pre-commit"])
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(status),
            "{}",
            diagnostic(&output)
        );
        findings(&output, &["private/input.txt"]);
    }
}

#[test]
fn chained_pre_commit_preserves_empty_bodies_arguments_and_heredocs() {
    for body in [
        "",
        "# comment without newline",
        "printf '%s\\n' \"$0\" \"$@\" > received",
        "cat > received <<'FIXTURE'\nsynthetic heredoc\nFIXTURE",
        "cat > received <<'FIXTURE'\nsynthetic heredoc\n",
        "sh -c 'echo \"${aoc_privacy_chained-clean}\"' > received",
    ] {
        let repo = Repo::new();
        let path = hook_path(&repo);
        repo.put_hook(".git/hooks/pre-commit", &format!("#!/bin/sh\n{body}"));
        success(&repo.privacy(&["install-hooks", "--chain"]));
        let output = repo
            .command("git")
            .env("PATH", &path)
            .args(["hook", "run", "pre-commit", "--", "first arg", "second"])
            .output()
            .unwrap();
        success(&output);
        assert_eq!(diagnostic(&output).matches("No cached inputs").count(), 2);
        if body.starts_with("printf") {
            let received = fs::read_to_string(repo.root.join("received"))
                .unwrap()
                .replace('\\', "/");
            assert_eq!(received, ".git/hooks/pre-commit\nfirst arg\nsecond\n");
        } else if body.starts_with("sh -c") {
            // Hooks of nested repositories must not inherit the recursion guard.
            assert_eq!(
                fs::read_to_string(repo.root.join("received")).unwrap(),
                "clean\n"
            );
        } else if body.starts_with("cat") {
            assert_eq!(
                fs::read_to_string(repo.root.join("received")).unwrap(),
                "synthetic heredoc\n"
            );
        }
    }
}
