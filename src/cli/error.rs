use std::path::PathBuf;

use crate::application::auth::ClientError;
use crate::application::benchmark::BenchmarkError;
use crate::application::fetch::FetchError;
use crate::application::init::InitError;
use crate::application::new::NewError;
use crate::application::privacy::PrivacyError;
use crate::application::progress::{LocalProgressStoreError, ReadmeWriteError, StarSyncError};
use crate::application::run::RunError;
use crate::application::submission::{SubmissionError, SubmissionStoreError};
use crate::benchmark::history::{HistoryQueryError, RunId};
use crate::project::ProjectError;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("Request recovery requires interactive stdin and stdout")]
    RequestRecoveryTerminalRequired,
    #[error("Cannot read request recovery confirmation: {0}")]
    RequestRecoveryPrompt(#[source] std::io::Error),
    #[error("Cannot print CLI help: {0}")]
    PrintHelp(#[source] std::io::Error),

    #[error("Cannot determine current directory: {0}")]
    CurrentDirectory(#[source] std::io::Error),

    #[error("Cannot resolve destination {path:?}: {source}")]
    ResolveDestination {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Cannot infer package name from {0:?}; use --name")]
    MissingPackageName(PathBuf),

    #[error(transparent)]
    Project(#[from] ProjectError),

    #[error(transparent)]
    Run(#[from] RunError),

    #[error(
        "Live submission is unavailable in this build pending release safety gates. Submit in your browser at https://adventofcode.com/{year}/day/{day}"
    )]
    LiveSubmissionUnavailable { year: usize, day: usize },

    #[error(
        "Submission requires cached puzzle input. Run `aoc fetch` first or submit in your browser."
    )]
    SubmissionInputUnavailable,

    #[error("Answer confirmation requires interactive stdin and stdout")]
    SubmissionTerminalRequired,

    #[error("Unable to read or display the answer confirmation: {0}")]
    SubmissionPrompt(#[source] std::io::Error),

    #[error("Cannot resolve submission session: {0}")]
    SubmissionSession(#[source] ClientError),

    #[error(transparent)]
    Submission(#[from] SubmissionError),

    #[error(transparent)]
    SubmissionStore(#[from] SubmissionStoreError),

    #[error("Cannot install the Ctrl+C handler needed to cancel benchmarks safely: {0}")]
    CancelHandler(#[source] ctrlc::Error),

    #[error(transparent)]
    Test(#[from] crate::application::testing::TestError),

    #[error(transparent)]
    Watch(#[from] crate::application::watch::WatchError),

    #[error(transparent)]
    Benchmark(#[from] BenchmarkError),

    #[error(transparent)]
    BenchmarkHistoryQuery(#[from] HistoryQueryError),

    #[error("{0}")]
    BenchmarkHistory(String),

    #[error("Baseline and target run IDs must be different (`{run_id}`)")]
    SameCompareRunId { run_id: RunId },

    #[error("Benchmark runs `{baseline}` and `{target}` are not comparable: {reasons}{hint}")]
    IncomparableRuns {
        baseline: RunId,
        target: RunId,
        reasons: String,
        hint: &'static str,
    },

    #[error(transparent)]
    Init(#[from] InitError),

    #[error(transparent)]
    New(#[from] NewError),

    #[error(transparent)]
    Privacy(#[from] PrivacyError),

    #[error("Cannot read Git pre-push input: {0}")]
    PrivacyStdin(#[source] std::io::Error),

    #[error("Run `git init` in the generated project, then `aoc privacy install-hooks`")]
    InitPrivacyRepository,

    #[error("Cannot read session from terminal: {0}")]
    ReadSession(#[source] std::io::Error),

    #[error(transparent)]
    Auth(#[from] ClientError),

    #[error("Browser registration failed: {0}")]
    BrowserRegistration(#[source] std::io::Error),

    #[error(transparent)]
    Fetch(#[from] FetchError),

    #[error("Update or remove the configured SESSION_ID override")]
    SessionOverrideRejected,

    #[error(transparent)]
    Progress(#[from] StarSyncError),

    #[error(transparent)]
    LocalProgress(#[from] LocalProgressStoreError),

    #[error("Run README updates inside an Advent of Code project")]
    ReadmeProjectRequired,
    #[error(
        "Cannot export README progress because local submission confirmations could not be read. \
         Run `aoc submit history --year {year}` for details."
    )]
    ReadmeConfirmationsUnavailable { year: usize },

    #[error(transparent)]
    ReadmeWrite(#[from] ReadmeWriteError),

    #[cfg(feature = "tui")]
    #[error("The terminal UI requires an interactive terminal")]
    TuiTerminalRequired,

    #[cfg(feature = "tui")]
    #[error("Terminal UI failed: {0}")]
    Tui(#[source] std::io::Error),
}
