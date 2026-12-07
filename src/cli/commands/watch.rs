use std::env;
use std::num::NonZeroU64;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::{Args, CommandFactory, error::ErrorKind};

use super::{
    bench::install_cancel_handler, progress::update_readme_after_watch_run, run::record_progress,
};
use crate::application::run::RunOptions;
use crate::application::target::Operation;
use crate::application::watch::execute::{Outcome, Session};
use crate::application::watch::monitor::Monitor;
use crate::application::watch::{Event, watch};
use crate::cli::{args::Cli, error::CliError};
use crate::project::Project;

#[derive(Debug, Args)]
pub struct WatchArgs {
    #[arg(short, long)]
    year: Option<usize>,

    #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=25))]
    day: Option<u8>,

    #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=2))]
    part: Option<u8>,

    /// Run the solver's unit tests instead of the solver
    #[arg(long)]
    test: bool,
}

pub(in crate::cli) fn execute(args: &WatchArgs) -> Result<ExitCode, CliError> {
    let options = RunOptions {
        year: args.year,
        day: args.day,
        part: args.part,
        all: false,
    };
    if let Err(error) = options.validate() {
        Cli::command()
            .error(ErrorKind::InvalidValue, error.to_string())
            .exit();
    }
    let operation = if args.test {
        Operation::Test
    } else {
        Operation::Run
    };

    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;
    let project = Project::discover(&cwd)?;
    let cancelled = install_cancel_handler()?;
    // Keep edits made during an unresolved startup plan available for its retry.
    let startup_monitor = if options.year.is_none() || options.day.is_none() {
        Some(Monitor::new(&project)?)
    } else {
        None
    };
    if let Some(mut session) = Session::prepare(&project, operation, options, cancelled)? {
        let account = session.account_id();
        let mut monitor = match startup_monitor {
            Some(monitor) => monitor,
            None => Monitor::new(&project)?,
        };
        let puzzle = session.puzzle().map_or_else(
            || "puzzle not resolved yet".to_owned(),
            |(year, day)| format!("{year} / Day {day:02}"),
        );
        let part = args
            .part
            .map_or_else(String::new, |part| format!(" / Part {part}"));
        let action = if args.test { "tests" } else { "solver" };
        println!(
            "Watching {} · {action} · {puzzle}{part} · Ctrl+C to stop",
            project.root.display()
        );
        watch(
            &mut monitor,
            cancelled,
            session.take_initial_failure(),
            |cancelled| {
                let outcome = session.execute(&project, cancelled);
                // In the worker, so a change can also cancel the README refresh.
                record(&project, account, cancelled, &outcome);
                outcome
            },
            present,
        );
    }

    eprintln!("Watch cancelled");
    Ok(ExitCode::from(130))
}

fn record(
    project: &Project,
    account: Option<NonZeroU64>,
    cancelled: &AtomicBool,
    outcome: &Outcome,
) {
    if let Outcome::Ran(execution) = outcome
        && let Some(report) = &execution.progress_report
        && !cancelled.load(Ordering::Relaxed)
    {
        record_progress(project, report, |project, store| {
            update_readme_after_watch_run(project, store, account, cancelled)
        });
    }
}

fn present(event: Event<Outcome>) {
    match event {
        Event::Started => println!("\nRunning…"),
        // The runner has already printed to the terminal.
        Event::Finished(Outcome::Ran(_)) => {}
        Event::Finished(Outcome::Tested(report)) => print!("{}", report.render()),
        Event::Cancelled | Event::Finished(Outcome::Cancelled) => eprintln!("Run cancelled"),
        Event::Finished(Outcome::Failed(diagnostic)) => eprintln!("✗ {}", diagnostic.trim_end()),
        Event::Panicked => eprintln!("✗ The watch worker failed"),
        Event::Warning(warning) => eprintln!("Warning: {warning}"),
        Event::Waiting => println!("Waiting for changes…"),
    }
}
