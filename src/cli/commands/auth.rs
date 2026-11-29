use clap::{Args, Subcommand};

use crate::application::auth::{self, AuthStatus};
use crate::cli::error::CliError;

#[derive(Debug, Args)]
pub struct AuthArgs {
    #[command(subcommand)]
    command: AuthCommand,
}

#[derive(Debug, Subcommand)]
enum AuthCommand {
    /// Store an Advent of Code session
    Login,

    /// Check whether a session is stored
    Status,

    /// Remove the stored session
    Logout,
}

pub(crate) fn execute(args: &AuthArgs) -> Result<(), CliError> {
    match args.command {
        AuthCommand::Login => {
            let token = rpassword::prompt_password("Advent of Code session: ")
                .map_err(CliError::ReadSession)?;

            auth::login(token.trim())?;

            println!("✓ Session stored securely.");
            println!("  Session validity has not been verified.");
        }

        AuthCommand::Status => {
            match auth::status()? {
                AuthStatus::Configured => {
                    println!("✓ Stored session is configured.");
                }

                AuthStatus::Missing => {
                    println!("No stored session.");
                    println!("Run `aoc auth login`.");
                }
            }

            println!("SESSION_ID overrides the stored session.");
        }

        AuthCommand::Logout => {
            auth::logout()?;

            println!("✓ Stored session removed.");
            println!("SESSION_ID overrides are not affected.");
        }
    }

    Ok(())
}
