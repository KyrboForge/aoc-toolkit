use crate::adapters::browser::{BrowserBridge, SystemBrowser};
use crate::application::auth::{self, AuthStatus};
use crate::cli::error::CliError;
use clap::{Args, Subcommand};
use std::time::Duration;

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

    /// Test the local browser bridge
    #[command(hide = true)]
    BridgeProbe,
}

pub(crate) fn execute(args: &AuthArgs) -> Result<(), CliError> {
    match args.command {
        AuthCommand::Login { manual } => {
            if !manual {
                SystemBrowser::open_login()?;
            }

            let token = rpassword::prompt_password("Advent of Code session: ")
                .map_err(CliError::ReadSession)?;

            auth::login(token.trim())?;

            println!("✓ Session stored securely.");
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

        AuthCommand::BridgeProbe => {
            let bridge = BrowserBridge::start()?;

            println!("Browser bridge started.");
            println!("Port: {}", bridge.port());
            println!("Pairing code: {}", bridge.pairing_code());
            println!("Waiting for browser extension...");

            bridge.wait(Duration::from_secs(300))?;

            println!("✓ Browser successfully paired.");
        }
    }

    Ok(())
}
