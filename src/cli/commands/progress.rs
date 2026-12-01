use std::env;

use clap::Args;

use crate::application::progress::{
    EditionProgress, LocalProgress, LocalProgressStore, StarSyncOutcome, cached_stars,
    registered_days, sync_stars,
};
use crate::cli::{error::CliError, output};
use crate::project::{Project, ProjectError};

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
    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;

    let (local, registered) = match Project::discover(&cwd) {
        Ok(project) => {
            let store = LocalProgressStore::new(&project.root, project.config.project.language);
            (store.load()?, registered_days(&project).ok())
        }
        Err(ProjectError::NotFound { .. }) => (LocalProgress::default(), None),
        Err(error) => return Err(error.into()),
    };

    let (source, snapshot) = if args.sync {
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

    let report = EditionProgress::new(year, registered.as_deref(), &local, snapshot.as_ref());
    output::progress::print_edition(&report);

    Ok(())
}
