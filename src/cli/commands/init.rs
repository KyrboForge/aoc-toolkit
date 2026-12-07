use std::path::{self, PathBuf};

use clap::{Args, ValueEnum};

use crate::application::init::{self, InitOptions};
use crate::application::privacy::PrivacyError;
use crate::cli::commands::privacy;
use crate::cli::error::CliError;
use crate::cli::output::scaffold::{print_init_report, print_privacy_hint};
use crate::project::Language;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum LanguageArg {
    Rust,
}

impl From<LanguageArg> for Language {
    fn from(value: LanguageArg) -> Self {
        match value {
            LanguageArg::Rust => Self::Rust,
        }
    }
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// Destination directory
    #[arg(default_value = ".")]
    destination: PathBuf,

    /// Override the generated package name
    #[arg(short, long)]
    name: Option<String>,

    /// Project programming language
    #[arg(short, long, value_enum, default_value = "rust")]
    language: LanguageArg,

    /// Install Git privacy hooks after scaffolding
    #[arg(long)]
    privacy_hooks: bool,
}

pub(crate) fn execute(args: InitArgs) -> Result<(), CliError> {
    let destination =
        path::absolute(&args.destination).map_err(|source| CliError::ResolveDestination {
            path: args.destination.clone(),
            source,
        })?;

    let package_name = match args.name {
        Some(name) => name,
        None => destination
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .ok_or_else(|| CliError::MissingPackageName(destination.clone()))?,
    };

    let report = init::execute(InitOptions {
        destination,
        package_name,
        language: args.language.into(),
    })?;

    print_init_report(&report);
    if args.privacy_hooks {
        privacy::install(&report.root, false).map_err(|error| match error {
            PrivacyError::NotRepository => CliError::InitPrivacyRepository,
            error => error.into(),
        })?;
    } else {
        print_privacy_hint();
    }

    Ok(())
}

#[cfg(feature = "tui")]
pub(crate) fn execute_current(privacy_hooks: bool) -> Result<(), CliError> {
    execute(InitArgs {
        destination: PathBuf::from("."),
        name: None,
        language: LanguageArg::Rust,
        privacy_hooks,
    })
}
