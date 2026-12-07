use std::io::{self, Read};
use std::path::Path;
use std::process::ExitCode;

use clap::{Args, Subcommand};

use crate::application::privacy::{self, AuditScope, PrivacyError};
use crate::cli::error::CliError;
use crate::cli::output::privacy::{print_audit, print_gitignore, print_hook_help, print_hooks};

#[derive(Debug, Args)]
pub struct PrivacyArgs {
    #[command(subcommand)]
    command: PrivacyCommand,
}

#[derive(Debug, Subcommand)]
enum PrivacyCommand {
    /// Audit indexed files or outgoing commits for private Advent of Code data
    Audit {
        /// Check only changes staged for commit
        #[arg(long, conflicts_with = "pre_push")]
        staged: bool,

        /// Check outgoing commits for this remote using Git pre-push input on stdin
        #[arg(long, value_name = "REMOTE")]
        pre_push: Option<String>,
    },
    /// Install local pre-commit and pre-push privacy hooks
    InstallHooks {
        /// Run the privacy audit before existing shell hooks
        #[arg(long)]
        chain: bool,
    },
    /// Add privacy defaults and report already-tracked prohibited paths
    Gitignore,
}

pub(crate) fn execute(args: PrivacyArgs) -> Result<ExitCode, CliError> {
    let directory = std::env::current_dir().map_err(CliError::CurrentDirectory)?;
    let clean = match args.command {
        PrivacyCommand::Audit { staged, pre_push } => {
            let mut updates = Vec::new();
            let scope = if let Some(remote) = &pre_push {
                io::stdin()
                    .read_to_end(&mut updates)
                    .map_err(CliError::PrivacyStdin)?;
                AuditScope::PrePush {
                    remote,
                    updates: &updates,
                }
            } else if staged {
                AuditScope::Staged
            } else {
                AuditScope::Index
            };
            let report = privacy::audit(&directory, scope)?;
            print_audit(&report);
            report.findings.is_empty()
        }
        PrivacyCommand::InstallHooks { chain } => {
            install(&directory, chain)?;
            true
        }
        PrivacyCommand::Gitignore => {
            let report = privacy::update_gitignore(&directory)?;
            print_gitignore(&report);
            report.tracked_paths.is_empty()
        }
    };
    Ok(if clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

pub(crate) fn install(directory: &Path, chain: bool) -> Result<(), PrivacyError> {
    match privacy::install_hooks(directory, chain) {
        Ok(report) => {
            print_hooks(&report);
            Ok(())
        }
        Err(error) => {
            if matches!(
                error,
                PrivacyError::SharedHooks
                    | PrivacyError::ExistingHook(_)
                    | PrivacyError::UnsupportedHook(_)
            ) {
                print_hook_help();
            }
            Err(error)
        }
    }
}
