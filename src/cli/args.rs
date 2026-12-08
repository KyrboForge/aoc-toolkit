use super::commands::{
    auth::AuthArgs,
    bench::BenchArgs,
    fetch::FetchArgs,
    init::InitArgs,
    run::{RunArgs, RunCommandArgs},
    watch::WatchArgs,
};
use crate::cli::commands::browser::BrowserArgs;
use crate::cli::commands::new::NewArgs;
use crate::cli::commands::privacy::PrivacyArgs;
use crate::cli::commands::progress::ProgressArgs;
use crate::cli::commands::setup::SetupArgs;
use crate::cli::commands::submit::SubmitArgs;
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "aoc", version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Initialize a new Advent of Code project
    Init(InitArgs),

    /// Run Advent of Code solutions
    Run(RunCommandArgs),
    /// Submit one answer or manage local submission history
    #[command(args_conflicts_with_subcommands = true)]
    Submit(SubmitArgs),
    /// Recover local request state after an interrupted request
    RecoverRequests,

    /// Run unit tests for selected puzzle solvers
    Test(RunArgs),

    /// Rerun a solver, or its tests, whenever the project changes
    Watch(WatchArgs),

    /// Benchmark Advent of Code solutions, or inspect and compare saved history
    Bench(BenchArgs),

    /// Generate and register a new puzzle solver
    New(NewArgs),

    /// Manage Advent of Code authentication
    Auth(AuthArgs),

    /// Manage browser integration
    Browser(BrowserArgs),

    /// Set up AOC Toolkit
    Setup(SetupArgs),

    /// Fetch puzzle inputs into the global cache
    Fetch(FetchArgs),

    /// Audit Git content and install local privacy guards
    Privacy(PrivacyArgs),

    /// Read or synchronize verified Advent of Code stars
    Progress(ProgressArgs),

    /// Open the interactive Advent of Code interface
    #[cfg(feature = "tui")]
    Tui {
        /// Explore the puzzle picker with sample data
        #[arg(long)]
        demo: bool,
    },
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::{Cli, Commands};

    #[test]
    fn test_command_uses_run_selectors() {
        let cli = Cli::try_parse_from(["aoc", "test", "-y", "2026", "-d", "1", "-p", "2"]).unwrap();
        assert!(matches!(cli.command, Some(Commands::Test(_))));
        assert!(Cli::try_parse_from(["aoc", "test", "--all", "--day", "1"]).is_err());
    }

    #[test]
    fn watch_uses_run_selectors_without_all() {
        let cli =
            Cli::try_parse_from(["aoc", "watch", "-y", "2026", "-d", "1", "-p", "2", "--test"])
                .unwrap();
        assert!(matches!(cli.command, Some(Commands::Watch(_))));
        for flags in [["--all", "--test"], ["--day", "26"], ["--part", "3"]] {
            assert!(Cli::try_parse_from(["aoc", "watch"].into_iter().chain(flags)).is_err());
        }
    }

    #[test]
    fn benchmark_is_registered_with_run_selectors_and_iteration_flags() {
        let cli = Cli::try_parse_from([
            "aoc",
            "bench",
            "-y",
            "2024",
            "-d",
            "7",
            "-p",
            "2",
            "--iterations",
            "3",
            "--warmup",
            "0",
        ])
        .unwrap();
        assert!(matches!(cli.command, Some(Commands::Bench(_))));
    }
}
