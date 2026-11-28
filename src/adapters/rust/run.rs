use std::io;
use std::process::{Command, ExitStatus};

use crate::application::run::RunOptions;
use crate::project::Project;

/// Executes the local Rust runner.
///
/// # Errors
///
/// Returns an error if Cargo cannot be started
/// or the child process cannot be awaited.
pub fn run(project: &Project, options: &RunOptions) -> io::Result<ExitStatus> {
    let mut command = Command::new("cargo");

    command
        .current_dir(&project.root)
        .arg("run")
        .arg("--quiet")
        .arg("--profile")
        .arg(&project.config.runner.profile)
        .arg("--manifest-path")
        .arg(project.manifest_path());

    if let Some(binary) = &project.config.runner.binary {
        command.arg("--bin").arg(binary);
    }

    command.arg("--").arg("run");

    if let Some(year) = options.year {
        command.arg("--year").arg(year.to_string());
    }

    if let Some(day) = options.day {
        command.arg("--day").arg(day.to_string());
    }

    if let Some(part) = options.part {
        command.arg("--part").arg(part.to_string());
    }

    if options.all {
        command.arg("--all");
    }

    command.status()
}
