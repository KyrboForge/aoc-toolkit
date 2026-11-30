use clap::{Args, Subcommand};

use crate::adapters::browser::{install_native_host, native_host_status, uninstall_native_host};
use crate::cli::error::CliError;
use crate::cli::output::browser::{
    print_install_report, print_registration_status, print_uninstall_report,
};

#[derive(Debug, Args)]
pub struct BrowserArgs {
    #[command(subcommand)]
    command: BrowserCommand,
}

#[derive(Debug, Subcommand)]
enum BrowserCommand {
    /// Register the AOC Toolkit native messaging host
    Install {
        /// Browser extension identifier
        #[arg(long)]
        extension_id: String,
    },

    /// Check the native messaging host registration
    Status,

    /// Remove the native messaging host registration
    Uninstall,
}

pub(crate) fn execute(args: &BrowserArgs) -> Result<(), CliError> {
    match &args.command {
        BrowserCommand::Install { extension_id } => {
            let path = install_native_host(extension_id).map_err(CliError::BrowserRegistration)?;

            print_install_report(&path);
        }

        BrowserCommand::Status => {
            let status = native_host_status().map_err(CliError::BrowserRegistration)?;

            print_registration_status(&status);
        }

        BrowserCommand::Uninstall => {
            let removed = uninstall_native_host().map_err(CliError::BrowserRegistration)?;

            print_uninstall_report(removed);
        }
    }

    Ok(())
}
