use std::env;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::Args;

use crate::application::progress::{
    EditionProgress, LocalProgress, LocalProgressStore, ReadmeWriteError, StarSnapshot, StarStore,
    StarSyncError, StarSyncOutcome, cached_stars, current_edition_year, registered_days,
    registered_days_cancellable, sync_stars, update_readme,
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
    /// Update the managed README progress section
    #[arg(long)]
    readme: bool,

    /// Print the Markdown without changing the README
    #[arg(long, requires = "readme")]
    dry_run: bool,
}

pub(crate) fn execute(args: &ProgressArgs) -> Result<(), CliError> {
    let current_year = current_edition_year();
    let year = args.year.map_or(current_year, usize::from);
    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;

    let project = match Project::discover(&cwd) {
        Ok(project) => Some(project),
        Err(ProjectError::NotFound { .. }) => None,
        Err(error) => return Err(error.into()),
    };

    let write_target = if args.readme_output.readme && !args.readme_output.dry_run {
        let project = project.as_ref().ok_or(CliError::ReadmeProjectRequired)?;
        if !project.config.progress.readme.enabled {
            return Err(ReadmeWriteError::Disabled.into());
        }

        Some(project)
    } else {
        None
    };

    let (local, registered) = if let Some(project) = &project {
        let store = LocalProgressStore::new(&project.root, project.config.project.language);
        (store.load()?, registered_days(project).ok())
    } else {
        (LocalProgress::default(), None)
    };

    let years = if args.all {
        2015..=current_year
    } else {
        year..=year
    };

    if args.readme_output.readme {
        let markdown = if args.sync {
            if let StarSyncOutcome::Deferred {
                retry_after_seconds,
                ..
            } = sync_stars(year)?
            {
                print_deferred_warning(retry_after_seconds);
            }
            render_all_cached(&local, registered.as_deref())?
        } else {
            let reports = years
                .rev()
                .map(|year| {
                    load_progress(year, false, registered.as_deref(), &local)
                        .map(|(_, report)| report)
                })
                .collect::<Result<Vec<_>, _>>()?;
            render_readme(&reports)?
        };

        if let Some(project) = write_target {
            let changed = update_readme(&project.root, &project.config.progress.readme, &markdown)?;
            output::progress::print_readme_result(changed);
        } else {
            print!("{markdown}");
        }
    } else {
        for year in years.rev() {
            let (source, report) = load_progress(year, args.sync, registered.as_deref(), &local)?;
            if report.confirmations_unavailable {
                eprintln!(
                    "Warning: Local submission confirmations could not be read. \
                     Run `aoc submit history --year {year}` for details."
                );
            }

            if let Some(timestamp) = report.synced_at_unix_seconds {
                output::progress::print_snapshot(year, source, timestamp);
            } else {
                output::progress::print_missing_snapshot(year);
            }

            output::progress::print_edition(&report);
        }

        if args.sync
            && let Some(project) = &project
        {
            let store = LocalProgressStore::new(&project.root, project.config.project.language);
            match update_readme_after_sync(project, &store) {
                Ok(Some(changed)) => output::progress::print_readme_result(changed),
                Ok(None) => {}
                Err(error) => output::error::print_readme_warning(&error),
            }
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
            StarSyncOutcome::Deferred {
                snapshot,
                retry_after_seconds,
            } => {
                print_deferred_warning(retry_after_seconds);
                ("Cached (deferred)", Some(snapshot))
            }
        }
    } else {
        ("Cached", cached_stars(year)?)
    };

    Ok((
        source,
        EditionProgress::new(year, registered, local, snapshot.as_ref()),
    ))
}

fn print_deferred_warning(retry_after_seconds: u64) {
    eprintln!(
        "Warning: Calendar refresh deferred. Using the cached snapshot. \
         Retry manually in {retry_after_seconds}s."
    );
}

pub(crate) fn update_readme_after_run(
    project: &Project,
    store: &LocalProgressStore,
) -> Result<(), CliError> {
    let settings = &project.config.progress.readme;
    if !settings.enabled || !settings.update_on_run {
        return Ok(());
    }

    update_all_cached_readme(project, store)?;
    Ok(())
}

pub(super) fn update_readme_after_watch_run(
    project: &Project,
    store: &LocalProgressStore,
    account: Option<NonZeroU64>,
    shutdown: &AtomicBool,
) -> Result<(), CliError> {
    let settings = &project.config.progress.readme;
    if !settings.enabled || !settings.update_on_run {
        return Ok(());
    }

    let registered = registered_days_cancellable(project, shutdown)
        .ok()
        .flatten();
    if shutdown.load(Ordering::Relaxed) {
        return Ok(());
    }
    let stars = account
        .map(|id| StarStore::global().map(|stars| (stars, id)))
        .transpose()
        .map_err(StarSyncError::from)?;
    let markdown = render_all(&store.load()?, registered.as_deref(), |year| {
        let Some((stars, id)) = &stars else {
            return Ok(None);
        };
        Ok(stars.load(*id, year).map_err(StarSyncError::from)?)
    })?;
    update_readme(&project.root, settings, &markdown)?;
    Ok(())
}

pub(crate) fn update_readme_after_sync(
    project: &Project,
    store: &LocalProgressStore,
) -> Result<Option<bool>, CliError> {
    if !updates_readme_on_sync(project) {
        return Ok(None);
    }
    update_all_cached_readme(project, store).map(Some)
}

pub(super) fn update_readme_after_submission(
    project: &Project,
    store: &LocalProgressStore,
    stars: &StarStore,
    account: NonZeroU64,
) -> Result<Option<bool>, CliError> {
    if !updates_readme_on_sync(project) {
        return Ok(None);
    }
    update_readme_with(project, store, |year| {
        Ok(stars.load(account, year).map_err(StarSyncError::from)?)
    })
    .map(Some)
}

fn updates_readme_on_sync(project: &Project) -> bool {
    let settings = &project.config.progress.readme;
    settings.enabled && settings.update_on_sync
}

fn update_all_cached_readme(
    project: &Project,
    store: &LocalProgressStore,
) -> Result<bool, CliError> {
    update_readme_with(project, store, |year| Ok(cached_stars(year)?))
}

fn update_readme_with(
    project: &Project,
    store: &LocalProgressStore,
    stars: impl FnMut(usize) -> Result<Option<StarSnapshot>, CliError>,
) -> Result<bool, CliError> {
    let registered = registered_days(project).ok();
    let markdown = render_all(&store.load()?, registered.as_deref(), stars)?;
    Ok(update_readme(
        &project.root,
        &project.config.progress.readme,
        &markdown,
    )?)
}

fn render_all_cached(
    local: &LocalProgress,
    registered: Option<&[(usize, usize)]>,
) -> Result<String, CliError> {
    render_all(local, registered, |year| Ok(cached_stars(year)?))
}

fn render_all(
    local: &LocalProgress,
    registered: Option<&[(usize, usize)]>,
    mut stars: impl FnMut(usize) -> Result<Option<StarSnapshot>, CliError>,
) -> Result<String, CliError> {
    let reports = (2015..=current_edition_year())
        .rev()
        .map(|year| {
            let snapshot = stars(year)?;
            Ok(EditionProgress::new(
                year,
                registered,
                local,
                snapshot.as_ref(),
            ))
        })
        .collect::<Result<Vec<_>, CliError>>()?;
    render_readme(&reports)
}

fn render_readme(reports: &[EditionProgress]) -> Result<String, CliError> {
    if let Some(report) = reports
        .iter()
        .find(|report| report.confirmations_unavailable)
    {
        return Err(CliError::ReadmeConfirmationsUnavailable { year: report.year });
    }
    Ok(output::progress::markdown::render(reports))
}
