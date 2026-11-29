use crate::adapters::browser::SystemBrowser;
use crate::application::auth::{self, AuthStatus};
use crate::cli::error::CliError;
use clap::{Args, Subcommand};

#[derive(Debug, Args)]
pub struct AuthArgs {
    #[command(subcommand)]
    command: AuthCommand,
}

#[derive(Debug, Subcommand)]
enum AuthCommand {
    /// Authenticate with Advent of Code
    Login {
        /// Enter a session token manually
        #[arg(long)]
        manual: bool,
    },

    /// Check whether a session is stored
    Status,

    /// Remove the stored session
    Logout,
}

pub(crate) fn execute(args: &AuthArgs) -> Result<(), CliError> {
    match args.command {
        AuthCommand::Login { manual } => {
            login(manual)?;
        }

        AuthCommand::Status => {
            match auth::status()? {
                AuthStatus::Authenticated => {
                    println!("✓ Authenticated with Advent of Code.");
                }

                AuthStatus::Expired => {
                    println!("✗ Stored session is no longer valid.");
                    println!("Run `aoc auth login`.");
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

pub(super) fn login(manual: bool) -> Result<(), CliError> {
    if !manual {
        SystemBrowser::open_login()?;
    }

    let token =
        rpassword::prompt_password("Advent of Code session: ").map_err(CliError::ReadSession)?;

    auth::login(token.trim())?;

    println!("✓ Session stored securely.");

    Ok(())
}
