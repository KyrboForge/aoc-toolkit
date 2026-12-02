use std::env;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use clap::Args;

use super::run::RunArgs;
use crate::application::benchmark::{self, BenchmarkError, BenchmarkPhase, BenchmarkRequest};
use crate::benchmark::{DEFAULT_ITERATIONS, DEFAULT_WARMUP, MAX_ITERATIONS, MAX_WARMUP};
use crate::cli::{error::CliError, output};
use crate::project::Project;

/// Unix `SIGINT` exit status (`128 + 2`), used uniformly across platforms on cancellation.
const CANCELLED_EXIT_CODE: u8 = 130;

#[derive(Debug, Args)]
pub struct BenchArgs {
    #[command(flatten)]
    selection: RunArgs,

    #[arg(long, default_value_t = DEFAULT_ITERATIONS, help = format!("Measured iterations per part (1 to {MAX_ITERATIONS})"))]
    iterations: u32,

    #[arg(long, default_value_t = DEFAULT_WARMUP, help = format!("Warmup iterations per part (0 to {MAX_WARMUP})"))]
    warmup: u32,
}

impl TryFrom<BenchArgs> for BenchmarkRequest {
    type Error = BenchmarkError;

    fn try_from(args: BenchArgs) -> Result<Self, Self::Error> {
        Self::new(args.selection.into(), args.iterations, args.warmup)
    }
}

pub(in crate::cli) fn execute(args: BenchArgs) -> Result<ExitCode, CliError> {
    let request = BenchmarkRequest::try_from(args)?;
    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;
    let project = Project::discover(&cwd)?;
    let cancelled = install_cancel_handler()?;
    execute_project(&project, &request, cancelled)
}

#[cfg(test)]
pub(in crate::cli) fn execute_with_flag(
    args: BenchArgs,
    cancelled: &AtomicBool,
) -> Result<ExitCode, CliError> {
    let request = BenchmarkRequest::try_from(args)?;
    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;
    let project = Project::discover(&cwd)?;
    execute_project(&project, &request, cancelled)
}

fn execute_project(
    project: &Project,
    request: &BenchmarkRequest,
    cancelled: &AtomicBool,
) -> Result<ExitCode, CliError> {
    match benchmark::execute(project, request, cancelled, &mut print_phase) {
        Ok(execution) => {
            print!("{}", output::benchmark::render(&execution));
            Ok(if execution.is_success() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Err(BenchmarkError::Cancelled) => {
            eprintln!("Benchmark cancelled");
            Ok(ExitCode::from(CANCELLED_EXIT_CODE))
        }
        Err(error) => Err(CliError::Benchmark(error)),
    }
}

fn print_phase(phase: BenchmarkPhase) {
    match phase {
        BenchmarkPhase::Planning => {
            eprintln!("Planning benchmark (building runner)...");
        }
        BenchmarkPhase::PreparingInputs => {
            eprintln!("Preparing puzzle inputs...");
        }
        BenchmarkPhase::Running {
            parts,
            iterations,
            warmup,
        } => {
            let part_label = if parts == 1 { "part" } else { "parts" };
            eprintln!(
                "Benchmarking {parts} {part_label}: {iterations} iterations, {warmup} warmup..."
            );
        }
    }
}

pub(super) fn install_cancel_handler() -> Result<&'static Arc<AtomicBool>, CliError> {
    static CANCELLED: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    if let Some(flag) = CANCELLED.get() {
        return Ok(flag);
    }
    let flag = Arc::new(AtomicBool::new(false));
    let handler_flag = Arc::clone(&flag);
    ctrlc::set_handler(move || {
        handler_flag.store(true, Ordering::Relaxed);
    })
    .map_err(CliError::CancelHandler)?;
    Ok(CANCELLED.get_or_init(|| flag))
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::application::run::{RunOptions, RunOptionsError};
    use crate::benchmark::BenchmarkOptionsError;
    use crate::cli::args::{Cli, Commands};

    fn parse(flags: &[&str]) -> BenchArgs {
        let cli =
            Cli::try_parse_from(["aoc", "bench"].into_iter().chain(flags.iter().copied())).unwrap();
        let Some(Commands::Bench(args)) = cli.command else {
            panic!("expected a bench command");
        };
        args
    }

    #[test]
    fn cancel_handler_error_formats_actionably_with_source() {
        use std::error::Error;

        let error = CliError::CancelHandler(ctrlc::Error::MultipleHandlers);
        assert_eq!(
            error.to_string(),
            "Cannot install the Ctrl+C handler needed to cancel benchmarks safely: Ctrl-C error: Ctrl-C signal handler already registered"
        );
        assert!(error.source().is_some());
    }

    #[test]
    fn parses_the_shared_selectors_and_defaults() {
        let args = parse(&["-y", "2024", "-d", "7", "-p", "2"]);
        assert_eq!((args.iterations, args.warmup), (100, 10));
        let options: RunOptions = args.selection.into();
        assert_eq!(
            (options.year, options.day, options.part),
            (Some(2024), Some(7), Some(2))
        );
        let all: RunOptions = parse(&["--year", "2024", "--all"]).selection.into();
        assert!(all.all);
        assert_eq!(all.year, Some(2024));
    }

    #[test]
    fn validates_count_bounds_and_selector_conflicts() {
        for (iterations, warmup) in [("1", "0"), ("100000", "10000")] {
            assert!(
                BenchmarkRequest::try_from(parse(&[
                    "--iterations",
                    iterations,
                    "--warmup",
                    warmup
                ]))
                .is_ok()
            );
        }
        assert!(matches!(
            BenchmarkRequest::try_from(parse(&["--warmup", "10001"])),
            Err(BenchmarkError::InvalidOptions(
                BenchmarkOptionsError::InvalidWarmup
            ))
        ));
        assert!(matches!(
            BenchmarkRequest::try_from(parse(&["--iterations", "100001"])),
            Err(BenchmarkError::InvalidOptions(
                BenchmarkOptionsError::InvalidIterations
            ))
        ));
        assert!(matches!(
            BenchmarkRequest::try_from(parse(&["--year", "2024", "--part", "2"])),
            Err(BenchmarkError::InvalidSelection(
                RunOptionsError::MissingDay
            ))
        ));
        let conflict = Cli::try_parse_from(["aoc", "bench", "--all", "--day", "1"]).unwrap_err();
        assert_eq!(conflict.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn invalid_benchmark_options_are_rejected_before_project_and_session_access() {
        const FIXTURE: &str = "AOC_TOOLKIT_TEST_INVALID_BENCH_OPTIONS";
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("aoc.toml"),
            "synthetic malformed TOML",
        )
        .unwrap();
        let cache = directory.path().join("cache");
        let child = std::process::Command::new(env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "cli::commands::bench::tests::invalid_options_fixture",
            ])
            .current_dir(directory.path())
            .env(FIXTURE, "1")
            .env("AOC_TOOLKIT_CACHE_DIR", &cache)
            .env("SESSION_ID", "synthetic;invalid")
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
        assert!(!cache.exists());
    }

    #[test]
    #[ignore = "runs in an isolated cwd with synthetic configuration"]
    fn invalid_options_fixture() {
        if env::var_os("AOC_TOOLKIT_TEST_INVALID_BENCH_OPTIONS").is_none() {
            return;
        }
        assert!(matches!(
            execute(parse(&["--iterations", "0"])),
            Err(CliError::Benchmark(BenchmarkError::InvalidOptions(
                BenchmarkOptionsError::InvalidIterations,
            )))
        ));
        assert!(matches!(
            execute(parse(&["--year", "2024", "--part", "2"])),
            Err(CliError::Benchmark(BenchmarkError::InvalidSelection(
                RunOptionsError::MissingDay,
            )))
        ));
    }

    #[test]
    fn pre_cancelled_benchmark_exits_with_130_without_touching_sessions() {
        const FIXTURE: &str = "AOC_TOOLKIT_TEST_CANCELLED_BENCH";
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("aoc.toml"),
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
        let cache = directory.path().join("cache");
        let child = std::process::Command::new(env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "--nocapture",
                "cli::commands::bench::tests::cancelled_bench_fixture",
            ])
            .current_dir(directory.path())
            .env(FIXTURE, "1")
            .env("AOC_TOOLKIT_CACHE_DIR", &cache)
            .env("SESSION_ID", "synthetic;invalid")
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
        assert!(String::from_utf8_lossy(&child.stderr).contains("Benchmark cancelled"));
        assert!(!cache.exists());
    }

    #[test]
    #[ignore = "runs in an isolated cwd with synthetic configuration"]
    fn cancelled_bench_fixture() {
        if env::var_os("AOC_TOOLKIT_TEST_CANCELLED_BENCH").is_none() {
            return;
        }
        let exit = execute_with_flag(parse(&[]), &AtomicBool::new(true)).unwrap();
        assert_eq!(exit, ExitCode::from(130));
    }
}
