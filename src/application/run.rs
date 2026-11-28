use std::io;
use std::process::ExitStatus;
use crate::adapters;
use crate::project::{Language, Project};

#[derive(Debug, Default, Clone, Copy)]
pub struct RunOptions {
    pub year: Option<usize>,
    pub day: Option<u8>,
    pub part: Option<u8>,
    pub all: bool,
}

/// Executes a project's configured runner.
///
/// # Errors
///
/// Returns an error if the runner process cannot be executed.
pub fn execute(
    project: &Project,
    options: &RunOptions,
) -> io::Result<ExitStatus> {
    match project.config.project.language {
        Language::Rust => adapters::rust::run(project, options),
    }
}