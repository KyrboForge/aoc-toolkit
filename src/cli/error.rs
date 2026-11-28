use crate::application::run::RunError;
use crate::project::ProjectError;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("Cannot determine current directory: {0}")]
    CurrentDirectory(#[source] std::io::Error),

    #[error(transparent)]
    Project(#[from] ProjectError),

    #[error(transparent)]
    Run(#[from] RunError),
}
