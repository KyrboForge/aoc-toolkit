use clap::Args;

use crate::application::fetch::{self, FetchOptions};
use crate::cli::error::CliError;
use crate::cli::output::fetch::print_fetch_report;

#[derive(Debug, Args)]
pub struct FetchArgs {
    /// Advent of Code year
    #[arg(short, long)]
    year: Option<usize>,

    /// Puzzle day
    #[arg(short, long)]
    day: Option<usize>,

    /// Fetch all unlocked puzzles for the selected year
    #[arg(long, conflicts_with = "day")]
    all: bool,

    /// Download again even if an input is already cached
    #[arg(long, conflicts_with = "all")]
    force: bool,
}

pub(crate) fn execute(args: &FetchArgs) -> Result<bool, CliError> {
    let reports = fetch::execute(&FetchOptions {
        year: args.year,
        day: args.day,
        all: args.all,
        force: args.force,
    })?;

    print_fetch_report(&reports, args.all);

    Ok(reports.iter().all(|report| report.outcome.is_ok()))
}
