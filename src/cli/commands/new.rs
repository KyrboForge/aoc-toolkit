use std::env;

use clap::Args;

use crate::application::new::{self, NewOptions};
use crate::cli::error::CliError;
use crate::cli::output::scaffold::print_new_report;
use crate::project::Project;

#[derive(Debug, Args)]
pub struct NewArgs {
    /// Advent of Code year
    #[arg(short, long)]
    year: Option<usize>,

    /// Puzzle day
    #[arg(
        short,
        long,
        value_parser = clap::value_parser!(u8).range(1..=25)
    )]
    day: Option<u8>,
}

pub(crate) fn execute(args: &NewArgs) -> Result<(), CliError> {
    let options = NewOptions::resolve(args.year, args.day.map(usize::from))?;

    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;

    let project = Project::discover(&cwd)?;

    let report = new::execute(&project, &options)?;

    print_new_report(&report);

    Ok(())
}
