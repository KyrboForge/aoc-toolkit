use std::io;

use crate::core::Part;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("No registered solutions found.")]
    EmptyRegistry,

    #[error("Year {year} has no implemented days.")]
    YearNotFound { year: usize },

    #[error("Day {day} of {year} is not registered.")]
    DayNotFound { year: usize, day: usize },

    #[error("Invalid part number: {0}. Expected 1 or 2.")]
    InvalidPart(u8),

    #[error("No prepared input directory provided.")]
    MissingInputDirectory,

    #[error("Failed to write runner progress report: {0}")]
    WriteProgressReport(#[source] io::Error),

    #[error("Failed to write runner execution report: {0}")]
    WriteExecutionReport(#[source] io::Error),
}

#[derive(Debug, Error)]
pub enum DayError {
    #[error("Failed to load puzzle input: {0}")]
    Input(#[source] io::Error),

    #[error("Solver panicked: {0}")]
    Panic(String),

    #[error("Solver panicked in part {part}: {message}")]
    PartPanic { part: Part, message: String },
}
