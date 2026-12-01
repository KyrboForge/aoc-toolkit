use std::env;

use clap::Args;

use crate::application::progress::{
    EditionProgress, LocalProgress, LocalProgressStore, StarSyncOutcome, cached_stars,
    current_edition_year, registered_days, sync_stars,
};
use crate::cli::{error::CliError, output};
use crate::project::{Project, ProjectError};

#[derive(Debug, Args)]
pub struct ProgressArgs {
    /// Advent of Code edition [default: current edition]
    #[arg(long, value_parser = clap::value_parser!(u16).range(2015..=9999))]
    year: Option<u16>,

    /// Show all editions, newest first
    #[arg(long, conflicts_with_all = ["year", "sync"])]
    all: bool,

    /// Refresh verified stars from Advent of Code
    #[arg(long)]
    sync: bool,
}

pub(crate) fn execute(args: &ProgressArgs) -> Result<(), CliError> {
    let current_year = current_edition_year();
    let year = args.year.map_or(current_year, usize::from);
    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;

    let (local, registered) = match Project::discover(&cwd) {
        Ok(project) => {
            let store = LocalProgressStore::new(&project.root, project.config.project.language);
            (store.load()?, registered_days(&project).ok())
        }
        Err(ProjectError::NotFound { .. }) => (LocalProgress::default(), None),
        Err(error) => return Err(error.into()),
    };

    if args.all {
        for year in (2015..=current_year).rev() {
            print_progress(year, false, registered.as_deref(), &local)?;
        }
    } else {
        print_progress(year, args.sync, registered.as_deref(), &local)?;
    }

    Ok(())
}

fn print_progress(
    year: usize,
    sync: bool,
    registered: Option<&[(usize, usize)]>,
    local: &LocalProgress,
) -> Result<(), CliError> {
    let (source, snapshot) = if sync {
        match sync_stars(year)? {
            StarSyncOutcome::Refreshed(snapshot) => ("Refreshed", Some(snapshot)),
            StarSyncOutcome::Cached(snapshot) => ("Cached", Some(snapshot)),
        }
    } else {
        ("Cached", cached_stars(year)?)
    };

    if let Some(snapshot) = &snapshot {
        output::progress::print_snapshot(year, source, snapshot);
    } else {
        output::progress::print_missing_snapshot(year);
    }

    let report = EditionProgress::new(year, registered, local, snapshot.as_ref());
    output::progress::print_edition(&report);

    Ok(())
}
