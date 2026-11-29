use clap::Args;

use crate::application::auth::{self, AuthStatus};
use crate::cli::error::CliError;

#[derive(Debug, Args)]
#[command(after_help = super::auth::MANUAL_LOGIN_HELP)]
pub struct SetupArgs {
    /// Authenticate manually without opening the browser
    #[arg(long)]
    manual: bool,
}

pub(crate) fn execute(args: &SetupArgs) -> Result<(), CliError> {
    println!("Welcome to AOC Toolkit!");
    println!();

    match auth::status()? {
        AuthStatus::Authenticated => {
            println!("✓ Advent of Code session verified.");
        }

        AuthStatus::Missing | AuthStatus::Expired => {
            super::auth::login(args.manual)?;
        }
    }

    println!();
    println!("You're ready to solve puzzles!");
    println!("Run `aoc init` to create your first project.");

    Ok(())
}
