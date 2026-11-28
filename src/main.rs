use std::env;
use std::error::Error;
use std::process::ExitCode;

use aoc_toolkit::adapters;
use aoc_toolkit::application::run::RunOptions;
use aoc_toolkit::project::Project;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let project = Project::discover(&env::current_dir()?)?;

    let options = RunOptions::default();

    let status = adapters::rust::run(&project, &options)?;

    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}