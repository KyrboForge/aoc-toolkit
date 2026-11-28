mod cli;
mod commands;
mod context;
mod error;
mod output;
mod report;
mod scaffold;

use crate::core::Registry;
use crate::runner::cli::Cli;
use crate::runner::commands::Command;
use crate::runner::context::CommandContext;
use dotenvy::dotenv;
use std::process::ExitCode;

pub fn run(registry: &Registry) -> ExitCode {
    dotenv().ok();
    match Cli::parse_validated()
        .command
        .execute(&CommandContext { registry })
    {
        Ok(result) => {
            output::print(&result);

            if result.is_success() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }

        Err(error) => {
            output::print_error(&error);

            ExitCode::FAILURE
        }
    }
}
