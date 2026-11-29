use std::io::ErrorKind;
use std::path::{self, Path, PathBuf};

use thiserror::Error;

use crate::adapters::rust;
use crate::project::Language;

pub use crate::scaffold::error::ScaffoldError;

#[derive(Debug)]
pub struct InitOptions {
    pub destination: PathBuf,
    pub package_name: String,
    pub language: Language,
}

#[derive(Debug)]
pub struct InitReport {
    pub root: PathBuf,
    pub package_name: String,
    pub created_files: Vec<PathBuf>,
}

#[derive(Debug, Error)]
pub enum InitError {
    #[error("Invalid {language:?} package name: {name}")]
    InvalidPackageName { name: String, language: Language },

    #[error(transparent)]
    Scaffold(#[from] ScaffoldError),
}

/// Initializes a new Advent of Code project.
///
/// # Errors
///
/// Returns an error if the package name or destination is invalid,
/// a template cannot be rendered, or the scaffold cannot be applied.
pub fn execute(options: InitOptions) -> Result<InitReport, InitError> {
    validate_package_name(&options)?;

    let root = resolve_destination(&options.destination)?;

    let plan = match options.language {
        Language::Rust => rust::build_init_plan(&options)?,
    };

    let report = plan.apply(&root)?;

    Ok(InitReport {
        root,
        package_name: options.package_name,
        created_files: report.created,
    })
}

fn validate_package_name(options: &InitOptions) -> Result<(), InitError> {
    let valid = match options.language {
        Language::Rust => rust::is_valid_package_name(&options.package_name),
    };

    if !valid {
        return Err(InitError::InvalidPackageName {
            name: options.package_name.clone(),
            language: options.language,
        });
    }

    Ok(())
}

fn resolve_destination(destination: &Path) -> Result<PathBuf, ScaffoldError> {
    let root = path::absolute(destination).map_err(|source| ScaffoldError::Io {
        path: destination.to_path_buf(),
        source,
    })?;

    match root.symlink_metadata() {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(ScaffoldError::SymbolicLink(root));
            }

            if !metadata.is_dir() {
                return Err(ScaffoldError::NotDirectory(root));
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(source) => {
            return Err(ScaffoldError::Io { path: root, source });
        }
    }

    Ok(root)
}

#[cfg(test)]
mod tests;
