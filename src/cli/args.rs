use clap::{Parser, Subcommand};

use super::commands::{init::InitArgs, run::RunArgs};

#[derive(Debug, Parser)]
#[command(name = "aoc", version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Initialize a new Advent of Code project
    Init(InitArgs),

    /// Run Advent of Code solutions
    Run(RunArgs),
}
