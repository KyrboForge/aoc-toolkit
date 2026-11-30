use clap::Args;

use crate::InputSource;
use crate::application::fetch::{self, FetchOptions};
use crate::cli::error::CliError;

#[derive(Debug, Args)]
pub struct FetchArgs {
    /// Advent of Code year
    #[arg(short, long)]
    year: usize,

    /// Puzzle day
    #[arg(short, long)]
    day: usize,
}

pub(crate) fn execute(args: &FetchArgs) -> Result<(), CliError> {
    let report = fetch::execute(&FetchOptions {
        year: args.year,
        day: args.day,
    })?;

    let status = match report.source {
        InputSource::Cached => "Cached",
        InputSource::Downloaded => "Downloaded",
    };

    println!("✓ {} / Day {:02} — {}", report.year, report.day, status,);

    Ok(())
}
