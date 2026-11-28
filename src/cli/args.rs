use clap::{Parser, Subcommand};

use super::commands::run::RunArgs;

#[derive(Debug, Parser)]
#[command(name = "aoc", version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Run Advent of Code solutions
    Run(RunArgs),
}
