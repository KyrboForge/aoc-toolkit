use clap::Args;

use crate::application::progress::LocalProgressStore;
use crate::application::run::{ProgressReport, RunOptions};
use crate::cli::error::CliError;
use crate::cli::output;
use crate::project::Project;

/// Saves local outcomes and refreshes the managed README after a run.
pub(in crate::cli) fn record_progress(
    project: &Project,
    report: &ProgressReport,
    update_readme: impl FnOnce(&Project, &LocalProgressStore) -> Result<(), CliError>,
) {
    let store = LocalProgressStore::new(&project.root, project.config.project.language);

    match store.record(report) {
        Err(error) => output::error::print_progress_warning(&error),
        Ok(()) if report.days.iter().any(|day| !day.parts.is_empty()) => {
            if let Err(error) = update_readme(project, &store) {
                output::error::print_readme_warning(&error);
            }
        }
        Ok(()) => {}
    }
}

#[derive(Debug, Args)]
pub struct RunCommandArgs {
    #[command(flatten)]
    pub selectors: RunArgs,
    /// Confirm and submit this single solver answer
    #[arg(long, requires_all = ["day", "part"], conflicts_with = "all")]
    pub submit: bool,
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[arg(short, long)]
    year: Option<usize>,

    #[arg(
        short,
        long,
        value_parser = clap::value_parser!(u8).range(1..=25)
    )]
    day: Option<u8>,

    #[arg(
        short,
        long,
        value_parser = clap::value_parser!(u8).range(1..=2)
    )]
    part: Option<u8>,

    #[arg(long, conflicts_with_all(["day", "part"]))]
    all: bool,
}

impl From<RunArgs> for RunOptions {
    fn from(args: RunArgs) -> Self {
        Self {
            year: args.year,
            day: args.day,
            part: args.part,
            all: args.all,
        }
    }
}
