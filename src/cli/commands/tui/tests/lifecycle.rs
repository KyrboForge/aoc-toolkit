use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use sha2::{Digest, Sha256};

use super::{KeyCode, Picker, Request, Update, loaded_picker, press, screen, show_solver_result};
use crate::cli::commands::tui::work::Task;
use crate::project::Project;

const PUZZLE: (usize, usize) = (2025, 12);
const RERUN: KeyCode = KeyCode::Char('R');

#[test]
fn watched_run_records_progress_and_keeps_using_only_the_prepared_cache() {
    in_isolated_child(
        "watched_run_records_progress_and_keeps_using_only_the_prepared_cache",
        |root| {
            let project = fixture(root);
            fs::write(root.join("src/main.rs"), RUNNER).unwrap();
            let mut picker = loaded_picker();
            press(&mut picker, KeyCode::Enter);
            press(&mut picker, KeyCode::Down);
            let request = press(&mut picker, KeyCode::Char('W')).unwrap();
            picker.started(&request);
            picker.finish_task(Task::spawn(Arc::clone(&project), request).unwrap());

            let run = picker.watch.as_mut().unwrap().next(None).unwrap();
            execute(&mut picker, &project, &run);
            assert_console_output(&mut picker, "out synthetic runner stdout");
            press(&mut picker, KeyCode::Char('D'));
            assert!(screen(&mut picker, 100, 24).contains("synthetic runner answer"));
            assert!(root.join(".aoc-toolkit/progress/rust.json").is_file());

            fs::remove_file(root.join("cache/inputs/123/2025/12.txt")).unwrap();
            execute(&mut picker, &project, &run);
            let failed = screen(&mut picker, 100, 24);
            assert!(failed.contains("No cached input"), "{failed}");
            assert!(failed.contains("Stale result"), "{failed}");
            assert!(failed.contains("synthetic runner answer"), "{failed}");

            let task = crate::cli::commands::tui::work::tests::task(run.clone(), |_| {
                Ok(Update::Cancelled)
            });
            picker.task_started(&task);
            task.cancel();
            picker.finish_task(task);
            press(&mut picker, KeyCode::Char('D'));
            let cancelled = screen(&mut picker, 100, 24);
            assert!(cancelled.contains("Cancelled"), "{cancelled}");
            assert!(cancelled.contains("Stale result"), "{cancelled}");
            assert!(cancelled.contains("synthetic runner answer"), "{cancelled}");

            fs::write(root.join("cache/inputs/123/2025/12.txt"), "synthetic input").unwrap();
            fs::write(
                root.join("src/main.rs"),
                RUNNER.replace("synthetic runner answer", "synthetic recovered answer"),
            )
            .unwrap();
            execute(&mut picker, &project, &run);
            let recovered = screen(&mut picker, 100, 24);
            assert!(
                recovered.contains("synthetic recovered answer"),
                "{recovered}"
            );
            assert!(!recovered.contains("Stale result"), "{recovered}");
            assert!(
                !recovered.contains("synthetic runner answer"),
                "{recovered}"
            );
            assert!(picker.watch.is_some());
            assert!(!root.join("cache/download.lock").exists());
        },
    );
}

#[test]
fn dashboard_retries_the_last_test_after_a_run() {
    let mut picker = loaded_picker();
    picker.started(&Request::Run(PUZZLE, None));
    picker.started(&Request::Test(PUZZLE, Some(2)));
    press(&mut picker, KeyCode::Tab);
    let output = screen(&mut picker, 80, 20);
    assert!(matches!(
        press(&mut picker, RERUN),
        Some(Request::Test(PUZZLE, Some(2)))
    ));
    assert!(output.contains("Last test"), "{output}");
}

#[test]
fn rerun_uses_the_displayed_run_instead_of_the_latest_request() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [Some("fixture"), None]);
    press(&mut picker, KeyCode::Char('d'));
    picker.started(&Request::Run(PUZZLE, Some(2)));
    assert!(matches!(
        press(&mut picker, RERUN),
        Some(Request::Run(PUZZLE, None))
    ));
}

#[test]
fn rerun_reloads_registry_diagnostics() {
    let mut picker = loaded_picker();
    picker.started(&Request::Run(PUZZLE, None));
    picker.apply(Ok(Update::RegistryFailed(
        "synthetic registry error".into(),
    )));
    assert!(matches!(press(&mut picker, RERUN), Some(Request::Load)));
}

#[test]
fn cancellation_preserves_previous_result_and_offers_retry() {
    let mut picker = loaded_picker();
    show_solver_result(&mut picker, 2, [Some("previous synthetic answer"), None]);
    press(&mut picker, KeyCode::Esc);
    picker.started(&Request::Run(PUZZLE, None));
    picker.apply(Ok(Update::Cancelled));
    assert!(picker.notice.contains("R Retry"), "{}", picker.notice);
    press(&mut picker, KeyCode::Char('d'));
    assert!(screen(&mut picker, 80, 20).contains("previous synthetic answer"));
    assert!(matches!(
        press(&mut picker, RERUN),
        Some(Request::Run(PUZZLE, None))
    ));
}

#[test]
fn failure_keeps_focus_and_a_later_result_clears_it() {
    let mut picker = loaded_picker();
    let request = Request::Run(PUZZLE, None);
    picker.started(&request);
    press(&mut picker, KeyCode::Char('?'));
    picker.apply(Ok(Update::Failed {
        target: request.target().unwrap(),
        error: "synthetic failure".into(),
    }));
    assert!(picker.result_view.is_none());
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, KeyCode::Char('d'));
    assert!(screen(&mut picker, 80, 20).contains("synthetic failure"));
    show_solver_result(&mut picker, 2, [Some("fixture"), None]);
    assert!(picker.failures.is_empty());
    assert!(screen(&mut picker, 80, 20).contains("fixture"));
}

#[test]
fn real_test_worker_retries_compile_errors_and_failed_tests() {
    in_isolated_child(
        "real_test_worker_retries_compile_errors_and_failed_tests",
        |root| {
            let project = fixture(root);
            let source = root.join("src/main.rs");
            let mut picker = loaded_picker();
            fs::write(&source, format!("{RUNNER}\n{PASSING_TEST}")).unwrap();
            execute(&mut picker, &project, &Request::Test(PUZZLE, Some(1)));
            assert!(screen(&mut picker, 100, 26).contains("1 passed"));
            assert_console_output(&mut picker, "synthetic test stdout");
            assert_console_output(&mut picker, "err synthetic test stderr");

            fs::write(
                &source,
                format!("{RUNNER}\ncompile_error!(\"fixture compile failure\");"),
            )
            .unwrap();
            retry(&mut picker, &project);
            let output = screen(&mut picker, 100, 26);
            assert!(output.contains("Test failed"), "{output}");
            assert!(
                output
                    .lines()
                    .any(|line| line.contains("Cannot plan tests") && !line.contains("-->")),
                "{output}"
            );
            assert!(
                output.lines().any(|line| line
                    .trim_start_matches(['│', '|', ' '])
                    .starts_with("--> src")),
                "{output}"
            );
            assert!(output.contains("R Retry"), "{output}");
            assert!(!picker.tests.contains_key(&(PUZZLE, Some(1))));

            press(&mut picker, KeyCode::Esc);
            press(&mut picker, KeyCode::Char('d'));
            assert!(screen(&mut picker, 100, 26).contains("fixture compile failure"));
            fs::write(
                &source,
                format!("{RUNNER}\n{}", PASSING_TEST.replace("2 + 2, 4", "2 + 2, 5")),
            )
            .unwrap();
            retry(&mut picker, &project);
            assert!(screen(&mut picker, 100, 26).contains("1 failed"));

            fs::write(&source, format!("{RUNNER}\n{PASSING_TEST}")).unwrap();
            retry(&mut picker, &project);
            assert!(screen(&mut picker, 100, 26).contains("1 passed"));
            retry(&mut picker, &project);
            assert!(screen(&mut picker, 100, 26).contains("1 passed"));
        },
    );
}

#[test]
fn real_run_worker_retries_compile_error_panic_and_report_error() {
    in_isolated_child(
        "real_run_worker_retries_compile_error_panic_and_report_error",
        |root| {
            let project = fixture(root);
            let source = root.join("src/main.rs");
            let mut picker = loaded_picker();
            fs::write(&source, RUNNER).unwrap();
            execute(&mut picker, &project, &Request::Run(PUZZLE, Some(2)));
            let output = screen(&mut picker, 100, 26);
            assert!(output.contains("synthetic runner answer"), "{output}");
            assert_console_output(&mut picker, "out synthetic runner stdout");
            assert_console_output(&mut picker, "err synthetic runner stderr");

            for (contents, expected) in [
                (
                    "compile_error!(\"fixture compile failure\"); fn main() {}",
                    "fixture compile failure",
                ),
                (
                    &RUNNER.replace(
                        "write_reports();",
                        "let _ = write_reports; panic!(\"synthetic solver panic\");",
                    ),
                    "synthetic solver panic",
                ),
                (
                    &RUNNER.replace(
                        "write_reports();",
                        "write(\"AOC_TOOLKIT_RUNNER_REPORT_FILE\", \"invalid report\");",
                    ),
                    "progress report",
                ),
                (RUNNER, "synthetic runner answer"),
                (RUNNER, "synthetic runner answer"),
            ] {
                fs::write(&source, contents).unwrap();
                let request =
                    press(&mut picker, RERUN).expect("retry must be available after completion");
                assert!(matches!(request, Request::Run(PUZZLE, Some(2))));
                execute(&mut picker, &project, &request);
                let output = screen(&mut picker, 100, 26);
                assert!(output.contains(expected), "{output}");
                assert!(output.contains("synthetic runner answer"), "{output}");
                assert_eq!(
                    output.contains("Stale"),
                    expected != "synthetic runner answer",
                    "{output}"
                );
                if expected == "fixture compile failure" {
                    // The failure hint must not push the retained card off a compact screen.
                    press(&mut picker, KeyCode::Esc);
                    press(&mut picker, KeyCode::Enter);
                    let compact = screen(&mut picker, 50, 20);
                    assert!(compact.contains("Run failed"), "{compact}");
                    assert!(compact.contains("synthetic runner answer"), "{compact}");
                    press(&mut picker, KeyCode::Char('d'));
                }
                if expected == "progress report" {
                    assert!(output.contains("R Retry"), "{output}");
                    assert!(picker.latest_run(PUZZLE).unwrap().1.result.is_err());
                }
            }
            assert!(!root.join("cache/download.lock").exists());
        },
    );
}

const RUNNER: &str = r##"
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--plan") {
        println!("[[2025,12]]");
    } else {
        write_reports();
    }
}

fn write_reports() {
    println!("synthetic runner stdout");
    eprintln!("synthetic runner stderr");
    write("AOC_TOOLKIT_RUNNER_REPORT_FILE", r#"{
        "schema_version": 1,
        "days": [{"year": 2025, "day": 12, "parts": [{"part": 2, "status": "succeeded"}]}]
    }"#);
    write("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE", r#"{
        "kind": "execution", "schema_version": 2,
        "days": [{"year": 2025, "day": 12, "parts": [
            {"part": 2, "status": "succeeded", "answer": "synthetic runner answer",
             "duration": {"seconds": 0, "nanoseconds": 1}}
        ]}]
    }"#);
}

fn write(var: &str, data: &str) {
    std::fs::write(std::env::var_os(var).unwrap(), data).unwrap();
}
"##;

const PASSING_TEST: &str = r#"
#[cfg(test)]
mod registry {
    mod y2025 {
        mod day12 {
            #[test]
            fn test_part1() {
                    println!("synthetic test stdout");
                    eprintln!("synthetic test stderr");
                assert_eq!(2 + 2, 4);
            }
        }
    }
}
"#;

fn fixture(root: &Path) -> Arc<Project> {
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = 'synthetic-tui-fixture'\nversion = '0.1.0'\nedition = '2024'\n",
    )
    .unwrap();
    fs::write(
        root.join("aoc.toml"),
        "schema_version = 1\n[project]\nlanguage = 'rust'\nsolutions = 'src'\n\
         [runner]\nmanifest = 'Cargo.toml'\nprofile = 'dev'\n",
    )
    .unwrap();
    Arc::new(Project::discover(root).unwrap())
}

fn execute(picker: &mut Picker, project: &Arc<Project>, request: &Request) {
    let task = Task::spawn(Arc::clone(project), request.clone()).unwrap();
    picker.task_started(&task);
    assert!(
        picker
            .handle_key(crossterm::event::KeyEvent::from(RERUN), true)
            .is_none()
    );
    picker.finish_task(task);
}

fn assert_console_output(picker: &mut Picker, line: &str) {
    press(picker, KeyCode::Char('l'));
    let display = screen(picker, 100, 26);
    assert!(display.contains("Finished"), "{display}");
    assert!(display.contains(line), "{display}");
    press(picker, KeyCode::Esc);
}

fn retry(picker: &mut Picker, project: &Arc<Project>) {
    let request = press(picker, RERUN).expect("retry must be available after completion");
    assert!(matches!(request, Request::Test(PUZZLE, Some(1))));
    execute(picker, project, &request);
}

fn in_isolated_child(name: &str, test: impl FnOnce(&Path)) {
    const CHILD: &str = "AOC_TOOLKIT_TUI_LIFECYCLE_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        test(&std::env::current_dir().unwrap());
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cache = root.join("cache");
    let session = "synthetic-tui-session";
    let fingerprint = hex::encode(Sha256::digest(session));
    fs::create_dir_all(cache.join("sessions")).unwrap();
    fs::write(
        cache.join("sessions").join(format!("{fingerprint}.txt")),
        "123",
    )
    .unwrap();
    fs::create_dir_all(cache.join("inputs/123/2025")).unwrap();
    fs::write(
        cache.join("inputs/123/2025/12.txt"),
        "invented fixture input",
    )
    .unwrap();

    let (_, module) = module_path!().split_once("::").unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", &format!("{module}::{name}"), "--nocapture"])
        .current_dir(root)
        .env(CHILD, "1")
        .env("SESSION_ID", session)
        .env("AOC_TOOLKIT_CACHE_DIR", &cache)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("XDG_CACHE_HOME", root)
        .env("LOCALAPPDATA", root)
        .env("CARGO_HOME", root.join("cargo"))
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env("CARGO_NET_OFFLINE", "true");
    if std::env::var_os("RUSTUP_HOME").is_none()
        && let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
    {
        command.env("RUSTUP_HOME", Path::new(&home).join(".rustup"));
    }
    for key in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "http_proxy",
        "https_proxy",
        "ALL_PROXY",
    ] {
        command.env(key, "http://127.0.0.1:9");
    }
    command.env("NO_PROXY", "").env("no_proxy", "");
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
