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
    run(args)?.map_or(Ok(()), Err)
}

/// A failed hook install is returned rather than raised: the project already exists.
fn run(args: InitArgs) -> Result<Option<CliError>, CliError> {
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
        return Ok(privacy::install(&report.root, false)
            .err()
            .map(|error| match error {
                PrivacyError::NotRepository => CliError::InitPrivacyRepository,
                error => error.into(),
            }));
    }
    print_privacy_hint();

    Ok(None)
}

#[cfg(feature = "tui")]
pub(crate) fn execute_current(privacy_hooks: bool) -> Result<Option<CliError>, CliError> {
    run(InitArgs {
        destination: PathBuf::from("."),
        name: None,
        language: LanguageArg::Rust,
        privacy_hooks,
    })
}

#[cfg(all(test, feature = "tui"))]
mod tests {
    use std::{fs, path::Path, process::Command};

    use super::{CliError, InitArgs, LanguageArg, PrivacyError, run};

    fn init_with_hooks(destination: &Path) -> Option<CliError> {
        run(InitArgs {
            destination: destination.to_path_buf(),
            name: Some("synthetic".into()),
            language: LanguageArg::Rust,
            privacy_hooks: true,
        })
        .expect("a hook failure must not fail initialization")
    }

    #[test]
    fn failed_hooks_keep_the_project_without_touching_git() {
        let directory = tempfile::tempdir().unwrap();
        let bare = directory.path().join("no-repository");
        assert!(matches!(
            init_with_hooks(&bare),
            Some(CliError::InitPrivacyRepository)
        ));
        assert!(bare.join("aoc.toml").is_file());
        assert!(!bare.join(".git").exists());

        let hooked = directory.path().join("existing-hook");
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .args(args)
                    .current_dir(directory.path())
                    .status()
                    .unwrap()
                    .success()
            );
        };
        git(&["init", "-q", "existing-hook"]);
        // A developer's global core.hooksPath must not redirect this test.
        git(&[
            "-C",
            "existing-hook",
            "config",
            "core.hooksPath",
            ".git/hooks",
        ]);
        fs::create_dir_all(hooked.join(".git/hooks")).unwrap();
        let hook = hooked.join(".git/hooks/pre-commit");
        fs::write(&hook, "#!/bin/sh\n# synthetic\n").unwrap();

        assert!(matches!(
            init_with_hooks(&hooked),
            Some(CliError::Privacy(PrivacyError::ExistingHook("pre-commit")))
        ));
        assert!(hooked.join("aoc.toml").is_file());
        assert_eq!(
            fs::read_to_string(hook).unwrap(),
            "#!/bin/sh\n# synthetic\n"
        );
        assert!(!hooked.join(".git/hooks/pre-push").exists());
    }
}
