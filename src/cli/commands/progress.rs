use clap::Args;

use crate::application::progress::{StarSyncOutcome, cached_stars, sync_stars};
use crate::cli::{error::CliError, output};

#[derive(Debug, Args)]
pub struct ProgressArgs {
    /// Advent of Code edition
    #[arg(long, value_parser = clap::value_parser!(u16).range(2015..=9999))]
    year: u16,

    /// Refresh verified stars from Advent of Code
    #[arg(long)]
    sync: bool,
}

pub(crate) fn execute(args: &ProgressArgs) -> Result<(), CliError> {
    let year = usize::from(args.year);

    if args.sync {
        match sync_stars(year)? {
            StarSyncOutcome::Refreshed(snapshot) => {
                output::progress::print_snapshot(year, "Refreshed", &snapshot);
            }
            StarSyncOutcome::Cached(snapshot) => {
                output::progress::print_snapshot(year, "Cached", &snapshot);
            }
        }
    } else if let Some(snapshot) = cached_stars(year)? {
        output::progress::print_snapshot(year, "Cached", &snapshot);
    } else {
        output::progress::print_missing_snapshot(year);
    }

    Ok(())
}
