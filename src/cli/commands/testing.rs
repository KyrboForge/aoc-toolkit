use std::env;
use std::process::ExitCode;

use super::{bench::install_cancel_handler, run::RunArgs};
use crate::application::run::RunOptions;
use crate::application::testing::{self, TestError};
use crate::cli::error::CliError;
use crate::project::Project;

pub(in crate::cli) fn execute(args: RunArgs) -> Result<ExitCode, CliError> {
    let options = RunOptions::from(args);
    options.validate().map_err(TestError::from)?;
    let cwd = env::current_dir().map_err(CliError::CurrentDirectory)?;
    let project = Project::discover(&cwd)?;
    let cancelled = install_cancel_handler()?;
    match testing::execute(&project, &options, cancelled, None) {
        Ok(report) => {
            print!("{}", report.render());
            Ok(if report.is_success() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Err(TestError::Cancelled) => {
            eprintln!("Tests cancelled");
            Ok(ExitCode::from(130))
        }
        Err(error) => Err(error.into()),
    }
}
