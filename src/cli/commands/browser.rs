use clap::{Args, Subcommand};

use crate::adapters::browser::install_native_host;
use crate::cli::error::CliError;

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
}

pub(crate) fn execute(args: &BrowserArgs) -> Result<(), CliError> {
    match &args.command {
        BrowserCommand::Install { extension_id } => {
            let path = install_native_host(extension_id).map_err(CliError::BrowserRegistration)?;

            println!("✓ Native messaging host registered.");
            println!("Manifest: {}", path.display());
        }
    }

    Ok(())
}
