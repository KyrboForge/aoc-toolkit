use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use super::run::{append_selectors, cargo_command};
use crate::adapters::benchmark::{RunnerBenchmark, run_with_benchmark_report};
use crate::adapters::process::{BoundedStdout, bounded_stdout, read_optional_report};
use crate::adapters::scrub_runner_env;
use crate::application::run::RunOptions;
use crate::benchmark::BenchmarkOptions;
use crate::benchmark::history::{Metadata, MetadataUnavailableReason};
use crate::project::Project;

fn benchmark_command(
    project: &Project,
    selection: &RunOptions,
    options: BenchmarkOptions,
    input_dir: &Path,
) -> Command {
    let mut command = cargo_command(project);
    command.arg("bench");
    append_selectors(&mut command, selection);
    command
        .arg("--iterations")
        .arg(options.iterations().to_string())
        .arg("--warmup")
        .arg(options.warmup().to_string())
        .arg("--input-dir")
        .arg(input_dir);
    command
}

pub(crate) fn benchmark(
    project: &Project,
    selection: &RunOptions,
    options: BenchmarkOptions,
    input_dir: &Path,
    read_limit: u64,
    cancelled: &AtomicBool,
) -> io::Result<Option<RunnerBenchmark>> {
    run_with_benchmark_report(
        benchmark_command(project, selection, options, input_dir),
        read_limit,
        cancelled,
    )
}

/// Names that make Cargo use a compiler (or compiler wrapper) other than the
/// plain `rustc` resolution this hook can reproduce.
const COMPILER_OVERRIDE_ENV: [&str; 5] = [
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_BUILD_RUSTC",
    "CARGO_BUILD_RUSTC_WRAPPER",
    "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
];
const CONFIG_LIMIT: u64 = 1024 * 1024;

/// Reports the compiler identity Cargo will use, outside measured regions.
///
/// The value is available only when it is `verified`: it comes from
/// `$RUSTC -vV` (or `rustc -vV`) run in the project root with the environment
/// Cargo sees, and no wrapper variable or Cargo config file could redirect the
/// compiler. Otherwise it is `Unverified`; a PATH `rustc` is never reported as
/// authoritative.
pub(crate) fn runtime_version(project: &Project, cancelled: &AtomicBool) -> Metadata<String> {
    runtime_version_with(
        project,
        cancelled,
        &|name| env::var_os(name),
        Duration::from_secs(5),
        4096,
    )
}

fn runtime_version_with(
    project: &Project,
    cancelled: &AtomicBool,
    env: &dyn Fn(&str) -> Option<OsString>,
    timeout: Duration,
    max_bytes: u64,
) -> Metadata<String> {
    use MetadataUnavailableReason as Reason;
    if !project.root.is_dir() {
        return Metadata::Unavailable(Reason::NotAvailable);
    }
    if !compiler_is_verifiable(&project.root, env) {
        return Metadata::Unavailable(Reason::Unverified);
    }

    let mut command = Command::new(env("RUSTC").unwrap_or_else(|| "rustc".into()));
    scrub_runner_env(&mut command);
    command.arg("-vV").current_dir(&project.root);
    match bounded_stdout(command, cancelled, timeout, max_bytes) {
        Ok(BoundedStdout::Cancelled) => Metadata::Unavailable(Reason::NotCollected),
        Ok(BoundedStdout::TimedOut) => Metadata::Unavailable(Reason::TimedOut),
        Ok(BoundedStdout::Completed { status, .. }) if !status.success() => {
            Metadata::Unavailable(Reason::CommandFailed)
        }
        Ok(BoundedStdout::Completed {
            truncated: true, ..
        }) => Metadata::Unavailable(Reason::InvalidOutput),
        Ok(BoundedStdout::Completed { stdout, .. }) => parse_rustc_version_output(&stdout),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            Metadata::Unavailable(Reason::NotAvailable)
        }
        Err(_) => Metadata::Unavailable(Reason::CommandFailed),
    }
}

/// `false` when a wrapper variable is set or a Cargo config (project ancestors
/// or `CARGO_HOME`) mentions `rustc` or `include`, cannot be read or is huge.
/// Deliberately conservative substring check: a false `unverified` is safe.
fn compiler_is_verifiable(root: &Path, env: &dyn Fn(&str) -> Option<OsString>) -> bool {
    if COMPILER_OVERRIDE_ENV.iter().any(|name| env(name).is_some()) {
        return false;
    }
    let Ok(root) = std::path::absolute(root) else {
        return false;
    };
    let Some(cargo_home) = env("CARGO_HOME").map(PathBuf::from).or_else(|| {
        env("HOME")
            .or_else(|| env("USERPROFILE"))
            .map(|h| Path::new(&h).join(".cargo"))
    }) else {
        return false;
    };
    let dirs = root
        .ancestors()
        .map(|dir| dir.join(".cargo"))
        .chain([cargo_home]);
    dirs.flat_map(|dir| [dir.join("config.toml"), dir.join("config")])
        .all(
            |path| match read_optional_report(&path, Some(CONFIG_LIMIT)) {
                Ok(None) => true,
                Ok(Some(bytes)) => {
                    let text = String::from_utf8_lossy(&bytes);
                    !text.contains("rustc") && !text.contains("include")
                }
                Err(_) => false,
            },
        )
}

fn parse_rustc_version_output(bytes: &[u8]) -> Metadata<String> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput);
    };
    let Some(line) = text.lines().map(str::trim).find(|line| !line.is_empty()) else {
        return Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput);
    };
    if !line.starts_with("rustc ")
        || line.len() > 128
        || line.chars().any(char::is_control)
        || line.starts_with('/')
        || line.starts_with('\\')
    {
        return Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput);
    }
    Metadata::Available(line.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn benchmark_uses_the_configured_runner_and_scrubs_inherited_environment() {
        let project = Project {
            root: "synthetic".into(),
            config: toml::from_str(
                r#"
schema_version = 1

[project]
language = "rust"
solutions = "src"

[runner]
manifest = "custom/Cargo.toml"
binary = "local-runner"
profile = "dev"
"#,
            )
            .unwrap(),
        };
        let selection = RunOptions {
            year: Some(2024),
            day: Some(12),
            part: Some(2),
            all: false,
        };
        let command = benchmark_command(
            &project,
            &selection,
            BenchmarkOptions::new(4, 0).unwrap(),
            Path::new("prepared inputs"),
        );
        assert_eq!(command.get_current_dir(), Some(project.root.as_path()));
        assert_eq!(command.get_program(), OsStr::new("cargo"));
        let manifest = project.manifest_path();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [
                OsStr::new("run"),
                OsStr::new("--quiet"),
                OsStr::new("--profile"),
                OsStr::new("dev"),
                OsStr::new("--manifest-path"),
                manifest.as_os_str(),
                OsStr::new("--bin"),
                OsStr::new("local-runner"),
                OsStr::new("--"),
                OsStr::new("bench"),
                OsStr::new("--year"),
                OsStr::new("2024"),
                OsStr::new("--day"),
                OsStr::new("12"),
                OsStr::new("--part"),
                OsStr::new("2"),
                OsStr::new("--iterations"),
                OsStr::new("4"),
                OsStr::new("--warmup"),
                OsStr::new("0"),
                OsStr::new("--input-dir"),
                OsStr::new("prepared inputs"),
            ],
        );
        let env: std::collections::BTreeMap<_, _> = command.get_envs().collect();
        for name in [
            "SESSION_ID",
            "AOC_TOOLKIT_RUNNER_REPORT_FILE",
            "AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE",
            "AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS",
            "AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE",
        ] {
            assert_eq!(env.get(OsStr::new(name)), Some(&None));
        }
    }

    #[test]
    fn runtime_version_parses_and_rejects_unsafe_outputs() {
        assert_eq!(
            parse_rustc_version_output(b"rustc 1.100.0 (0ef1bc386 2026-11-09)\n"),
            Metadata::Available("rustc 1.100.0 (0ef1bc386 2026-11-09)".to_owned())
        );
        assert_eq!(
            parse_rustc_version_output(b""),
            Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput)
        );
        assert_eq!(
            parse_rustc_version_output(b"/Users/secret/bin/rustc 1.100.0\n"),
            Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput)
        );
        assert_eq!(
            parse_rustc_version_output(b"rustc\x07 1.100.0\n"),
            Metadata::Unavailable(MetadataUnavailableReason::InvalidOutput)
        );
    }

    fn rust_project(root: &Path) -> Project {
        Project {
            root: root.to_path_buf(),
            config: toml::from_str(
                "schema_version = 1\n[project]\nlanguage = \"rust\"\nsolutions = \"src\"\n\
                 [runner]\nmanifest = \"Cargo.toml\"\nprofile = \"release\"\n",
            )
            .unwrap(),
        }
    }

    #[cfg(unix)]
    mod fake_rustc {
        use super::*;
        use std::os::unix::fs::PermissionsExt;
        use std::sync::atomic::Ordering;
        use std::time::Instant;

        const VERSION: &str = "rustc 1.2.3 (abc 2000-01-01)";
        // The PID file appears atomically, so its presence means it is complete.
        const PROCESS_TREE: &str = "sleep 60 &\necho $! > ../pid.tmp\nmv ../pid.tmp ../pid\nwait";
        // Generous: a loaded machine can take over a second to start the shell.
        const STARTUP_LIMIT: Duration = Duration::from_secs(5);

        struct Fixture {
            dir: tempfile::TempDir,
            project: Project,
            env: Vec<(&'static str, OsString)>,
        }

        impl Fixture {
            fn new(script: &str) -> Self {
                let dir = tempfile::tempdir().unwrap();
                let rustc = dir.path().join("fake-rustc");
                std::fs::write(&rustc, format!("#!/bin/sh\n{script}\n")).unwrap();
                std::fs::set_permissions(&rustc, std::fs::Permissions::from_mode(0o755)).unwrap();
                let home = dir.path().join("home");
                std::fs::create_dir(&home).unwrap();
                let root = dir.path().join("project");
                std::fs::create_dir(&root).unwrap();
                let env = vec![("RUSTC", rustc.into()), ("CARGO_HOME", home.into())];
                Self {
                    project: rust_project(&root),
                    dir,
                    env,
                }
            }

            fn run(&self, cancelled: &AtomicBool, timeout: Duration) -> Metadata<String> {
                let lookup = |name: &str| {
                    self.env
                        .iter()
                        .find(|(key, _)| *key == name)
                        .map(|(_, value)| value.clone())
                };
                runtime_version_with(&self.project, cancelled, &lookup, timeout, 4096)
            }

            fn unavailable(&self) -> MetadataUnavailableReason {
                let outcome = self.run(&AtomicBool::new(false), Duration::from_secs(10));
                outcome.unavailable_reason().expect("unavailable")
            }
        }

        fn process_is_gone(pid: &str) -> bool {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let alive = Command::new("kill").args(["-0", pid]).output().unwrap();
                if !alive.status.success() {
                    return true;
                }
                if Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }

        #[test]
        fn verified_when_rustc_override_is_queried() {
            let fixture = Fixture::new(&format!(
                "[ \"$1\" = -vV ] || exit 9\necho '{VERSION}'\necho 'host: x'"
            ));
            assert_eq!(
                fixture.run(&AtomicBool::new(false), Duration::from_secs(10)),
                Metadata::Available(VERSION.to_owned())
            );
        }

        #[test]
        fn wrapper_or_config_override_is_unverified_without_running_the_compiler() {
            let marker = "touch ran";
            for name in COMPILER_OVERRIDE_ENV {
                let mut fixture = Fixture::new(&format!("{marker}\necho '{VERSION}'"));
                fixture.env.push((name, "wrapper".into()));
                assert_eq!(fixture.unavailable(), MetadataUnavailableReason::Unverified);
                assert!(!fixture.project.root.join("ran").exists());
            }
            let fixture = Fixture::new(&format!("echo '{VERSION}'"));
            let cargo_dir = fixture.project.root.join(".cargo");
            std::fs::create_dir(&cargo_dir).unwrap();
            std::fs::write(
                cargo_dir.join("config.toml"),
                "[build]\nrustc = \"other\"\n",
            )
            .unwrap();
            assert_eq!(fixture.unavailable(), MetadataUnavailableReason::Unverified);
            std::fs::write(cargo_dir.join("config.toml"), "[term]\nquiet = true\n").unwrap();
            assert!(
                fixture
                    .run(&AtomicBool::new(false), Duration::from_secs(10))
                    .is_available()
            );
            drop(fixture.dir);
        }

        #[test]
        fn unknown_cargo_home_is_unverified() {
            let mut fixture = Fixture::new(&format!("echo '{VERSION}'"));
            fixture.env.retain(|(name, _)| *name != "CARGO_HOME");
            assert_eq!(fixture.unavailable(), MetadataUnavailableReason::Unverified);
        }

        #[test]
        fn nonzero_exit_and_missing_compiler_are_unavailable() {
            let fixture = Fixture::new(&format!("echo '{VERSION}'\nexit 3"));
            assert_eq!(
                fixture.unavailable(),
                MetadataUnavailableReason::CommandFailed
            );
            let mut fixture = Fixture::new("");
            fixture.env[0].1 = fixture.dir.path().join("missing").into();
            assert_eq!(
                fixture.unavailable(),
                MetadataUnavailableReason::NotAvailable
            );
        }

        #[test]
        fn output_over_the_cap_is_invalid() {
            let fixture = Fixture::new(&format!(
                "echo '{VERSION}'\nhead -c 10000 /dev/zero | tr '\\0' a"
            ));
            assert_eq!(
                fixture.unavailable(),
                MetadataUnavailableReason::InvalidOutput
            );
        }

        #[test]
        fn timeout_kills_and_reaps_the_process_tree() {
            let fixture = Fixture::new(PROCESS_TREE);
            let outcome = fixture.run(&AtomicBool::new(false), STARTUP_LIMIT);
            assert_eq!(
                outcome,
                Metadata::Unavailable(MetadataUnavailableReason::TimedOut)
            );
            let pid = std::fs::read_to_string(fixture.dir.path().join("pid")).unwrap();
            assert!(
                process_is_gone(pid.trim()),
                "descendant survived the timeout"
            );
        }

        #[test]
        fn cancellation_aborts_promptly_and_reaps_the_process_tree() {
            let fixture = Fixture::new(PROCESS_TREE);
            let cancelled = AtomicBool::new(false);
            let started = Instant::now();
            let outcome = std::thread::scope(|scope| {
                scope.spawn(|| {
                    let pid = fixture.dir.path().join("pid");
                    while !pid.is_file() && started.elapsed() < STARTUP_LIMIT {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    cancelled.store(true, Ordering::Relaxed);
                });
                fixture.run(&cancelled, Duration::from_secs(60))
            });
            assert!(started.elapsed() < Duration::from_secs(10));
            assert_eq!(
                outcome,
                Metadata::Unavailable(MetadataUnavailableReason::NotCollected)
            );
            let pid = std::fs::read_to_string(fixture.dir.path().join("pid")).unwrap();
            assert!(
                process_is_gone(pid.trim()),
                "descendant survived cancellation"
            );
        }
    }
}
