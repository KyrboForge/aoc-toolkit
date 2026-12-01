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

    #[command(flatten)]
    readme_output: ReadmeArgs,
}

#[derive(Debug, Args)]
struct ReadmeArgs {
    /// Render progress as Markdown
    #[arg(long, requires = "dry_run")]
    readme: bool,

    /// Print the Markdown without changing the README
    #[arg(long, requires = "readme")]
    dry_run: bool,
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

    let years = if args.all {
        2015..=current_year
    } else {
        year..=year
    };

    if args.readme_output.readme {
        let reports = years
            .rev()
            .map(|year| {
                load_progress(year, args.sync, registered.as_deref(), &local)
                    .map(|(_, report)| report)
            })
            .collect::<Result<Vec<_>, _>>()?;

        print!("{}", output::progress::markdown::render(&reports));
    } else {
        for year in years.rev() {
            let (source, report) = load_progress(year, args.sync, registered.as_deref(), &local)?;

            if let Some(timestamp) = report.synced_at_unix_seconds {
                output::progress::print_snapshot(year, source, timestamp);
            } else {
                output::progress::print_missing_snapshot(year);
            }

            output::progress::print_edition(&report);
        }
    }

    Ok(())
}

fn load_progress(
    year: usize,
    sync: bool,
    registered: Option<&[(usize, usize)]>,
    local: &LocalProgress,
) -> Result<(&'static str, EditionProgress), CliError> {
    let (source, snapshot) = if sync {
        match sync_stars(year)? {
            StarSyncOutcome::Refreshed(snapshot) => ("Refreshed", Some(snapshot)),
            StarSyncOutcome::Cached(snapshot) => ("Cached", Some(snapshot)),
        }
    } else {
        ("Cached", cached_stars(year)?)
    };

    Ok((
        source,
        EditionProgress::new(year, registered, local, snapshot.as_ref()),
    ))
}
