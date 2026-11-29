use std::path::PathBuf;

use thiserror::Error;

use super::calendar::CalendarDate;
use crate::adapters::rust;
use crate::project::{Language, Project};

pub use crate::scaffold::error::ScaffoldError;

#[derive(Debug)]
pub struct NewOptions {
    pub year: usize,
    pub day: usize,
}

#[derive(Debug)]
pub struct NewReport {
    pub root: PathBuf,
    pub year: usize,
    pub day: usize,
    pub created_files: Vec<PathBuf>,
    pub updated_files: Vec<PathBuf>,
}

#[derive(Debug, Error)]
pub enum NewError {
    #[error("Invalid Advent of Code year: {0}")]
    InvalidYear(usize),

    #[error("Invalid Advent of Code day: {0}")]
    InvalidDay(usize),

    #[error(transparent)]
    Scaffold(#[from] ScaffoldError),

    #[error("Cannot infer puzzle day; specify --day")]
    MissingDay,
}

impl NewOptions {
    /// Validates the requested year and day.
    ///
    /// # Errors
    ///
    /// Returns an error if either value is outside
    /// the supported structural range.
    pub fn validate(&self) -> Result<(), NewError> {
        if !(2015..=9999).contains(&self.year) {
            return Err(NewError::InvalidYear(self.year));
        }

        if !(1..=25).contains(&self.day) {
            return Err(NewError::InvalidDay(self.day));
        }

        Ok(())
    }

    /// Resolves missing year and day from the current `AoC` date.
    ///
    /// # Errors
    ///
    /// Returns an error if a day cannot be inferred
    /// or the resolved options are invalid.
    pub fn resolve(year: Option<usize>, day: Option<usize>) -> Result<Self, NewError> {
        Self::resolve_at(year, day, CalendarDate::today())
    }

    fn resolve_at(
        year: Option<usize>,
        day: Option<usize>,
        today: CalendarDate,
    ) -> Result<Self, NewError> {
        let year = year.unwrap_or(today.year);

        let day = match day {
            Some(day) => day,
            None if year == today.year && today.month == 12 && (1..=25).contains(&today.day) => {
                today.day
            }
            None => return Err(NewError::MissingDay),
        };

        let options = Self { year, day };

        options.validate()?;

        Ok(options)
    }
}

/// Creates and registers a new puzzle solver.
///
/// # Errors
///
/// Returns an error if the options are invalid,
/// the registry is modified or the scaffold cannot be applied.
pub fn execute(project: &Project, options: &NewOptions) -> Result<NewReport, NewError> {
    options.validate()?;

    let plan = match project.config.project.language {
        Language::Rust => rust::build_new_plan(project, options.year, options.day)?,
    };

    let report = plan.apply(&project.root)?;

    Ok(NewReport {
        root: project.root.clone(),
        year: options.year,
        day: options.day,
        created_files: report.created,
        updated_files: report.updated,
    })
}

#[cfg(test)]
mod tests;
