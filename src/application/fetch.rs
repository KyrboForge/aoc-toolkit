use thiserror::Error;

use crate::{ClientError, InputSource, InputStore};

#[derive(Debug, Clone, Copy)]
pub struct FetchOptions {
    pub year: usize,
    pub day: usize,
}

#[derive(Debug)]
pub struct FetchReport {
    pub year: usize,
    pub day: usize,
    pub source: InputSource,
}

#[derive(Debug, Error)]
pub enum FetchError {
    #[error("Invalid Advent of Code year: {0}")]
    InvalidYear(usize),

    #[error("Invalid Advent of Code day: {0}")]
    InvalidDay(usize),

    #[error(transparent)]
    Client(#[from] ClientError),
}

impl FetchOptions {
    /// Validates the requested puzzle coordinates.
    ///
    /// # Errors
    ///
    /// Returns an error if the year or day is
    /// outside the supported structural range.
    pub fn validate(&self) -> Result<(), FetchError> {
        if !(2015..=9999).contains(&self.year) {
            return Err(FetchError::InvalidYear(self.year));
        }

        if !(1..=25).contains(&self.day) {
            return Err(FetchError::InvalidDay(self.day));
        }

        Ok(())
    }
}

/// Fetches a puzzle input into the global cache.
///
/// # Errors
///
/// Returns an error if the options are invalid
/// or the input cannot be acquired.
pub fn execute(options: &FetchOptions) -> Result<FetchReport, FetchError> {
    options.validate()?;

    let mut store = InputStore::global()?;

    let (_, source) = store.get_with_source(options.year, options.day)?;

    Ok(FetchReport {
        year: options.year,
        day: options.day,
        source,
    })
}
