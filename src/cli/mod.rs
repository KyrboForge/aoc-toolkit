mod args;
mod commands;
mod error;

pub mod output;

use std::env;
#[cfg(feature = "tui")]
use std::io::{self, IsTerminal};
use std::process::{ExitCode, ExitStatus};

use clap::{CommandFactory, Parser, error::ErrorKind};

use crate::application::progress::LocalProgressStore;
use crate::application::run::{self, RunOptions};
use crate::project::Project;

use crate::adapters::browser::{is_native_origin, run_native_host};
use args::{Cli, Commands};
use error::CliError;

pub fn run() -> ExitCode {
    if env::args_os()
        .nth(1)
        .and_then(|arg| arg.into_string().ok())
        .is_some_and(|arg| is_native_origin(&arg))
    {
        return run_native_host();
    }

    let cli = Cli::parse();

    #[cfg(feature = "tui")]
    let command = cli
        .command
        .or_else(|| default_tui(io::stdin().is_terminal(), io::stdout().is_terminal()));
    #[cfg(not(feature = "tui"))]
    let command = cli.command;

    execute_or_help(command).unwrap_or_else(|error| {
        output::error::print_error(&error);

        ExitCode::FAILURE
    })
}

#[cfg(feature = "tui")]
fn default_tui(stdin_is_terminal: bool, stdout_is_terminal: bool) -> Option<Commands> {
    (stdin_is_terminal && stdout_is_terminal).then_some(Commands::Tui { demo: false })
}

fn execute_or_help(command: Option<Commands>) -> Result<ExitCode, CliError> {
    if let Some(command) = command {
        execute(command)
    } else {
        Cli::command().print_help().map_err(CliError::PrintHelp)?;
        Ok(ExitCode::SUCCESS)
    }
}

fn execute(command: Commands) -> Result<ExitCode, CliError> {
    match command {
        Commands::Init(args) => {
            commands::init::execute(args)?;

            Ok(ExitCode::SUCCESS)
        }

        Commands::Run(args) => {
            let options = RunOptions::from(args);

            if let Err(error) = options.validate() {
                Cli::command()
                    .error(ErrorKind::InvalidValue, error.to_string())
                    .exit();
            }

            let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;
            let project = Project::discover(&cwd)?;
            let execution = run::execute_with_report(&project, &options)?;

            if let Some(report) = &execution.progress_report {
                let store = LocalProgressStore::new(&project.root, project.config.project.language);

                match store.record(report) {
                    Err(error) => output::error::print_progress_warning(&error),
                    Ok(()) if report.days.iter().any(|day| !day.parts.is_empty()) => {
                        if let Err(error) =
                            commands::progress::update_readme_after_run(&project, &store)
                        {
                            output::error::print_readme_warning(&error);
                        }
                    }
                    Ok(()) => {}
                }
            }

            Ok(process_exit_code(execution.status))
        }
        Commands::Test(args) => commands::testing::execute(args),
        Commands::Bench(args) => commands::bench::execute(args),
        Commands::New(args) => {
            commands::new::execute(&args)?;

            Ok(ExitCode::SUCCESS)
        }
        Commands::Auth(args) => {
            commands::auth::execute(&args)?;

            Ok(ExitCode::SUCCESS)
        }
        Commands::Browser(args) => {
            commands::browser::execute(&args)?;

            Ok(ExitCode::SUCCESS)
        }
        Commands::Setup(args) => {
            commands::setup::execute(&args)?;

            Ok(ExitCode::SUCCESS)
        }
        Commands::Fetch(args) => {
            let success = commands::fetch::execute(&args)?;

            Ok(if success {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Commands::Privacy(args) => commands::privacy::execute(args),
        Commands::Progress(args) => {
            commands::progress::execute(&args)?;

            Ok(ExitCode::SUCCESS)
        }
        #[cfg(feature = "tui")]
        Commands::Tui { demo } => {
            commands::tui::execute(demo)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn process_exit_code(status: ExitStatus) -> ExitCode {
    status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from)
}

#[cfg(all(test, feature = "tui"))]
mod tests {
    use super::{Commands, default_tui};

    #[test]
    fn default_tui_requires_both_terminal_streams() {
        assert!(matches!(
            default_tui(true, true),
            Some(Commands::Tui { demo: false })
        ));
        assert!(default_tui(false, true).is_none());
        assert!(default_tui(true, false).is_none());
        assert!(default_tui(false, false).is_none());
    }
}
