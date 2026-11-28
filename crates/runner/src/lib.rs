mod cli;
mod commands;
mod error;
mod output;
mod report;
mod scaffold;
mod context;

use crate::cli::Cli;
use crate::commands::Command;
use dotenvy::dotenv;
use std::process::ExitCode;
use aoc_toolkit_core::Registry;
use crate::context::CommandContext;

pub fn run(registry: &Registry) -> ExitCode {
    dotenv().ok();
    match Cli::parse_validated().command.execute(&CommandContext { registry }) {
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
