use std::env;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use clap::{Args, Subcommand};

use super::run::RunArgs;
use crate::application::benchmark::{BenchmarkError, BenchmarkPhase, BenchmarkRequest};
use crate::application::benchmark_history::{
    self, BenchmarkHistoryError, NotRecordedReason, RecordMode, RecordingOutcome, SkipReason,
};
use crate::benchmark::history::{
    ComparePolicy, HistoryFilter, HistoryStoreError, LocalHistoryStore, Reason, RunId,
};
use crate::benchmark::{DEFAULT_ITERATIONS, DEFAULT_WARMUP, MAX_ITERATIONS, MAX_WARMUP};
use crate::cli::{error::CliError, output};
use crate::project::{Language, Project};

/// Unix `SIGINT` exit status (`128 + 2`), used uniformly across platforms on cancellation.
const CANCELLED_EXIT_CODE: u8 = 130;

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct BenchArgs {
    #[command(subcommand)]
    command: Option<BenchCommand>,

    #[command(flatten)]
    selection: RunArgs,

    #[arg(long, default_value_t = DEFAULT_ITERATIONS, help = format!("Measured iterations per part (1 to {MAX_ITERATIONS})"))]
    iterations: u32,

    #[arg(long, default_value_t = DEFAULT_WARMUP, help = format!("Warmup iterations per part (0 to {MAX_WARMUP})"))]
    warmup: u32,

    /// Skip saving this benchmark run to local history and skip post-run comparison
    #[arg(long)]
    no_history: bool,
}

#[derive(Debug, Subcommand)]
enum BenchCommand {
    /// List locally saved benchmark history runs
    History(BenchHistoryArgs),

    /// Compare two locally saved benchmark runs
    Compare(BenchCompareArgs),
}

#[derive(Debug, Args)]
struct BenchHistoryArgs {
    /// Filter runs that include puzzles from this Advent of Code year
    #[arg(short, long, value_parser = clap::value_parser!(u16).range(2015..=9999))]
    year: Option<u16>,

    /// Filter runs that include this puzzle day (1 to 25)
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=25))]
    day: Option<u8>,

    /// Filter runs that include this puzzle part (1 or 2)
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=2))]
    part: Option<u8>,

    /// Maximum number of runs to display (1 to 1000)
    #[arg(
        long,
        default_value_t = 20,
        value_parser = clap::value_parser!(u16).range(1..=1000)
    )]
    limit: u16,

    /// Override the project language store to inspect
    #[arg(long)]
    language: Option<String>,
}

#[derive(Debug, Args)]
struct BenchCompareArgs {
    /// Scope comparison to puzzles from this Advent of Code year
    #[arg(short, long, value_parser = clap::value_parser!(u16).range(2015..=9999))]
    year: Option<u16>,

    /// Scope comparison to this puzzle day (1 to 25)
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=25))]
    day: Option<u8>,

    /// Scope comparison to this puzzle part (1 or 2)
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=2))]
    part: Option<u8>,

    /// Baseline run ID (defaults to the previous comparable run)
    #[arg(long, value_name = "ID")]
    baseline: Option<RunId>,

    /// Target run ID (defaults to the newest matching run)
    #[arg(long, value_name = "ID")]
    target: Option<RunId>,

    /// Allow comparing runs across incompatible profiles, OSes, architectures, or methodologies
    #[arg(long)]
    allow_incomparable: bool,

    /// Override the project language store to compare
    #[arg(long)]
    language: Option<String>,
}

impl TryFrom<BenchArgs> for BenchmarkRequest {
    type Error = BenchmarkError;

    fn try_from(args: BenchArgs) -> Result<Self, Self::Error> {
        Self::new(args.selection.into(), args.iterations, args.warmup)
    }
}

pub(in crate::cli) fn execute(args: BenchArgs) -> Result<ExitCode, CliError> {
    if let Some(subcommand) = args.command {
        return match subcommand {
            BenchCommand::History(history_args) => execute_history(&history_args),
            BenchCommand::Compare(compare_args) => execute_compare(&compare_args),
        };
    }

    let mode = record_mode(&args);
    let request = BenchmarkRequest::try_from(args)?;
    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;
    let project = Project::discover(&cwd)?;
    let cancelled = install_cancel_handler()?;
    execute_project(&project, &request, cancelled, mode)
}

#[cfg(test)]
pub(in crate::cli) fn execute_with_flag(
    args: BenchArgs,
    cancelled: &AtomicBool,
) -> Result<ExitCode, CliError> {
    if let Some(subcommand) = args.command {
        return match subcommand {
            BenchCommand::History(history_args) => execute_history(&history_args),
            BenchCommand::Compare(compare_args) => execute_compare(&compare_args),
        };
    }

    let mode = record_mode(&args);
    let request = BenchmarkRequest::try_from(args)?;
    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;
    let project = Project::discover(&cwd)?;
    execute_project(&project, &request, cancelled, mode)
}

const fn record_mode(args: &BenchArgs) -> RecordMode {
    if args.no_history {
        RecordMode::Skip
    } else {
        RecordMode::Record
    }
}

fn execute_project(
    project: &Project,
    request: &BenchmarkRequest,
    cancelled: &AtomicBool,
    mode: RecordMode,
) -> Result<ExitCode, CliError> {
    match benchmark_history::record_benchmark(project, request, cancelled, &mut print_phase, mode) {
        Ok(recorded) => {
            print!("{}", output::benchmark::render(&recorded.execution));
            match &recorded.recording {
                RecordingOutcome::Saved { run_id, .. } => {
                    print!(
                        "{}",
                        output::benchmark_compare::render_post_run(recorded.comparison.as_ref())
                    );
                    println!("History: saved {run_id}");
                }
                RecordingOutcome::Skipped(SkipReason::NoHistory) => {
                    println!("History: not recorded (--no-history)");
                }
                RecordingOutcome::NotRecorded(NotRecordedReason::InvalidExecution) => {
                    eprintln!(
                        "Benchmark history was not saved: invalid execution summary. Measured results above are unaffected."
                    );
                }
                RecordingOutcome::Failed(err) => {
                    let reason = format_store_error(&project.root, err);
                    eprintln!(
                        "Benchmark history was not saved: {reason}. Measured results above are unaffected."
                    );
                }
            }
            Ok(ExitCode::from(recorded.suggested_exit_code()))
        }
        Err(BenchmarkError::Cancelled) => {
            eprintln!("Benchmark cancelled");
            Ok(ExitCode::from(CANCELLED_EXIT_CODE))
        }
        Err(error) => Err(CliError::Benchmark(error)),
    }
}

fn execute_history(args: &BenchHistoryArgs) -> Result<ExitCode, CliError> {
    let filter = HistoryFilter {
        year: args.year,
        day: args.day,
        part: args.part,
        language: args.language.clone(),
        profile: None,
        limit: Some(usize::from(args.limit)),
    };
    filter.validate()?;

    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;
    let project = Project::discover(&cwd)?;
    let listing = benchmark_history::list_history(&project, &filter)
        .map_err(|err| map_history_error(&project.root, &err))?;
    print!("{}", output::benchmark_history::render(&listing, &filter));
    Ok(ExitCode::SUCCESS)
}

fn execute_compare(args: &BenchCompareArgs) -> Result<ExitCode, CliError> {
    if let (Some(baseline), Some(target)) = (&args.baseline, &args.target)
        && baseline == target
    {
        return Err(CliError::SameCompareRunId {
            run_id: baseline.clone(),
        });
    }

    let filter = HistoryFilter {
        year: args.year,
        day: args.day,
        part: args.part,
        language: args.language.clone(),
        profile: None,
        limit: None,
    };
    filter.validate()?;

    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;
    let project = Project::discover(&cwd)?;

    let policy = ComparePolicy {
        allow_incomparable: args.allow_incomparable,
    };
    let comparison = benchmark_history::compare_runs(
        &project,
        args.baseline.as_ref(),
        args.target.as_ref(),
        &filter,
        policy,
    )
    .map_err(|err| map_history_error(&project.root, &err))?;

    if !comparison.comparability.is_comparable()
        && (!args.allow_incomparable || comparison.parts.is_empty())
    {
        let reasons = comparison
            .comparability
            .reasons()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        let allow_incomparable_hint = !args.allow_incomparable
            && !comparison
                .comparability
                .reasons()
                .contains(&Reason::NoMatchingParts);
        return Err(CliError::IncomparableRuns {
            baseline: comparison.baseline_run_id,
            target: comparison.target_run_id,
            reasons,
            hint: if allow_incomparable_hint {
                ". Re-run with --allow-incomparable to inspect raw deltas without verdicts"
            } else {
                ""
            },
        });
    }

    let language = filter
        .language
        .as_deref()
        .unwrap_or_else(|| language_id(project.config.project.language));
    let store = LocalHistoryStore::new(&project.root, language).map_err(|err| {
        CliError::BenchmarkHistory(capitalize_first(&format_store_error(&project.root, &err)))
    })?;
    let baseline_record = store.load(&comparison.baseline_run_id).map_err(|err| {
        CliError::BenchmarkHistory(capitalize_first(&format_store_error(&project.root, &err)))
    })?;
    let target_record = store.load(&comparison.target_run_id).map_err(|err| {
        CliError::BenchmarkHistory(capitalize_first(&format_store_error(&project.root, &err)))
    })?;

    print!(
        "{}",
        output::benchmark_compare::render(&comparison, &baseline_record, &target_record)
    );
    Ok(ExitCode::SUCCESS)
}

const fn language_id(language: Language) -> &'static str {
    match language {
        Language::Rust => "rust",
    }
}

fn map_history_error(project_root: &Path, err: &BenchmarkHistoryError) -> CliError {
    match err {
        BenchmarkHistoryError::InvalidFilter(query_err) => {
            CliError::BenchmarkHistoryQuery(*query_err)
        }
        BenchmarkHistoryError::Store(store_err) => CliError::BenchmarkHistory(capitalize_first(
            &format_store_error(project_root, store_err),
        )),
        BenchmarkHistoryError::NoRunsFound | BenchmarkHistoryError::NoBaselineFound { .. } => {
            CliError::BenchmarkHistory(err.to_string())
        }
    }
}

fn format_store_error(project_root: &Path, err: &HistoryStoreError) -> String {
    match err {
        HistoryStoreError::InvalidLanguage => {
            "invalid benchmark history language identifier".to_owned()
        }
        HistoryStoreError::SymbolicLink { path } => {
            format!(
                "symbolic link rejected in {}",
                safe_relative_path(project_root, path)
            )
        }
        HistoryStoreError::NotDirectory { path } => {
            format!(
                "expected directory at {}",
                safe_relative_path(project_root, path)
            )
        }
        HistoryStoreError::NotRegularFile { path } => {
            format!(
                "expected regular file at {}",
                safe_relative_path(project_root, path)
            )
        }
        HistoryStoreError::AlreadyExists { run_id } => {
            format!("benchmark history record `{run_id}` already exists")
        }
        HistoryStoreError::NotFound { run_id } => {
            format!("benchmark history record `{run_id}` was not found")
        }
        HistoryStoreError::LanguageMismatch { expected, actual } => {
            format!("benchmark history record language `{actual}` does not match `{expected}`")
        }
        HistoryStoreError::RunIdMismatch { file } => {
            format!("benchmark history record run id does not match `{file}`")
        }
        HistoryStoreError::Io { path, source } => {
            format!(
                "cannot access {}: {}",
                safe_relative_path(project_root, path),
                format_io_error(source)
            )
        }
        HistoryStoreError::Record(record_err) => record_err.to_string(),
    }
}

fn format_io_error(source: &std::io::Error) -> String {
    if let Some(code) = source.raw_os_error() {
        return std::io::Error::from_raw_os_error(code).to_string();
    }
    std::io::Error::from(source.kind()).to_string()
}

fn safe_relative_path(project_root: &Path, path: &Path) -> String {
    if let Ok(relative) = path.strip_prefix(project_root) {
        if relative.as_os_str().is_empty() {
            return "project root".to_owned();
        }
        return relative.display().to_string();
    }
    if let Some(name) = path.file_name().and_then(|segment| segment.to_str()) {
        return name.to_owned();
    }
    "benchmark history store".to_owned()
}

fn capitalize_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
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
        BenchmarkPhase::Recording => {
            eprintln!("Recording benchmark history...");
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
        assert!(args.command.is_none());
        assert!(!args.no_history);
        assert_eq!((args.iterations, args.warmup), (100, 10));
        let options: RunOptions = args.selection.into();
        assert_eq!(
            (options.year, options.day, options.part),
            (Some(2024), Some(7), Some(2))
        );
        let all: RunOptions = parse(&["--year", "2024", "--all"]).selection.into();
        assert!(all.all);
        assert_eq!(all.year, Some(2024));

        let no_history = parse(&["--no-history"]);
        assert!(no_history.no_history);
    }

    #[test]
    fn parses_history_and_compare_subcommands_and_rejects_conflicts() {
        let history = parse(&["history"]);
        assert!(matches!(
            history.command,
            Some(BenchCommand::History(BenchHistoryArgs {
                year: None,
                day: None,
                part: None,
                limit: 20,
                language: None,
            }))
        ));

        let filtered_history = parse(&[
            "history",
            "--year",
            "2024",
            "--day",
            "7",
            "--part",
            "1",
            "--limit",
            "5",
            "--language",
            "rust",
        ]);
        assert!(matches!(
            filtered_history.command,
            Some(BenchCommand::History(BenchHistoryArgs {
                year: Some(2024),
                day: Some(7),
                part: Some(1),
                limit: 5,
                language: Some(ref lang),
            })) if lang == "rust"
        ));

        let id1 = "20261202T000001000Z-00000001";
        let id2 = "20261202T000002000Z-00000002";
        let compare = parse(&[
            "compare",
            "--year",
            "2024",
            "--day",
            "7",
            "--part",
            "2",
            "--baseline",
            id1,
            "--target",
            id2,
            "--allow-incomparable",
        ]);
        assert!(matches!(
            compare.command,
            Some(BenchCommand::Compare(BenchCompareArgs {
                year: Some(2024),
                day: Some(7),
                part: Some(2),
                baseline: Some(ref b),
                target: Some(ref t),
                allow_incomparable: true,
                language: None,
            })) if b.as_str() == id1 && t.as_str() == id2
        ));

        for invalid_cli in [
            &["aoc", "bench", "--iterations", "5", "history"][..],
            &["aoc", "bench", "--no-history", "history"],
            &["aoc", "bench", "-y", "2024", "history"],
            &["aoc", "bench", "--iterations", "5", "compare"],
            &["aoc", "bench", "--all", "--day", "1"],
            &["aoc", "bench", "history", "--limit", "0"],
            &["aoc", "bench", "history", "--limit", "1001"],
            &["aoc", "bench", "compare", "--baseline", "invalid-id"],
            &["aoc", "bench", "compare", "--target", "../bad"],
        ] {
            assert!(
                Cli::try_parse_from(invalid_cli).is_err(),
                "expected {invalid_cli:?} to be rejected by clap"
            );
        }
    }

    #[test]
    fn rejects_same_baseline_and_target_before_project_discovery() {
        let id = "20261202T000001000Z-00000001";
        let args = parse(&["compare", "--baseline", id, "--target", id]);
        let err = execute(args).unwrap_err();
        assert!(matches!(
            err,
            CliError::SameCompareRunId { ref run_id } if run_id.as_str() == id
        ));
    }

    #[test]
    fn store_errors_never_expose_absolute_project_paths() {
        let root = Path::new("/Users/synthetic-secret/private/my-aoc");
        let io_err = HistoryStoreError::Io {
            path: root.join(".aoc-toolkit/benchmarks/rust/runs"),
            source: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        };
        let formatted = format_store_error(root, &io_err);
        assert!(!formatted.contains("/Users"));
        assert!(!formatted.contains("synthetic-secret"));
        assert!(formatted.contains(".aoc-toolkit/benchmarks/rust/runs"));

        let link_err = HistoryStoreError::SymbolicLink {
            path: Path::new("/outside/secret/link").to_path_buf(),
        };
        let formatted_link = format_store_error(root, &link_err);
        assert!(!formatted_link.contains("/outside"));
        assert_eq!(formatted_link, "symbolic link rejected in link");

        let wrapped_io_err = HistoryStoreError::Io {
            path: root.join(".aoc-toolkit/benchmarks/rust/runs"),
            source: std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "Permission denied at path \"/Users/synthetic-secret/private/my-aoc/.tmp123\"",
            ),
        };
        let formatted_wrapped = format_store_error(root, &wrapped_io_err);
        assert!(!formatted_wrapped.contains("/Users"));
        assert!(!formatted_wrapped.contains("synthetic-secret"));
    }

    #[test]
    fn help_documents_bench_flags_and_history_compare_subcommands() {
        use clap::CommandFactory;

        let mut cmd = Cli::command();
        let top_help = cmd.render_help().to_string();
        assert!(top_help.contains("bench"));

        let bench_cmd = cmd.find_subcommand_mut("bench").unwrap();
        let bench_help = bench_cmd.render_help().to_string();
        for needle in [
            "--no-history",
            "--iterations",
            "--warmup",
            "history",
            "compare",
        ] {
            assert!(
                bench_help.contains(needle),
                "missing {needle} in bench help:\n{bench_help}"
            );
        }

        let history_help = bench_cmd
            .find_subcommand_mut("history")
            .unwrap()
            .render_help()
            .to_string();
        for needle in ["--year", "--day", "--part", "--limit", "--language"] {
            assert!(
                history_help.contains(needle),
                "missing {needle} in history help"
            );
        }

        let compare_help = bench_cmd
            .find_subcommand_mut("compare")
            .unwrap()
            .render_help()
            .to_string();
        for needle in [
            "--year",
            "--day",
            "--part",
            "--baseline",
            "--target",
            "--allow-incomparable",
        ] {
            assert!(
                compare_help.contains(needle),
                "missing {needle} in compare help"
            );
        }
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
        assert!(matches!(
            execute(parse(&["history", "--language", "../bad"])),
            Err(CliError::BenchmarkHistoryQuery(_))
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
        assert!(!directory.path().join(".aoc-toolkit").exists());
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
