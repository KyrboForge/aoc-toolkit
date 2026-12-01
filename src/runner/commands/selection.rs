use clap::{Args, error::ErrorKind};

use crate::core::{Part, RegisteredDay, Registry};
use crate::runner::error::CommandError;

#[derive(Args)]
pub struct Selection {
    /// Year to run [default: latest implemented year]
    #[arg(short, long)]
    year: Option<usize>,
    /// Day to run [default: latest implemented day for the year]
    #[arg(short, long,value_parser = clap::value_parser!(u8).range(1..=25))]
    day: Option<u8>,
    /// Part to run (1 or 2) [default: run both]
    #[arg(short, long,value_parser = clap::value_parser!(u8).range(1..=2))]
    part: Option<u8>,

    /// Run all registered days
    #[arg(long, conflicts_with_all(["day", "part"]))]
    all: bool,
}

impl Selection {
    pub fn part(&self) -> Result<Option<Part>, CommandError> {
        self.part
            .map(Part::try_from)
            .transpose()
            .map_err(CommandError::InvalidPart)
    }

    pub fn validate(&self) -> Result<(), clap::Error> {
        if self.year.is_some() && self.part.is_some() && self.day.is_none() {
            return Err(clap::Error::raw(
                ErrorKind::MissingRequiredArgument,
                "--day is required when using --year with --part",
            ));
        }

        Ok(())
    }
    pub fn resolve_days<'a>(
        &self,
        registry: &'a Registry,
    ) -> Result<Vec<&'a RegisteredDay>, CommandError> {
        if self.all {
            let mut days: Vec<_> = registry
                .iter()
                .filter(|day| self.year.is_none_or(|year| day.year == year))
                .collect();

            if days.is_empty() {
                return Err(match self.year {
                    Some(year) => CommandError::YearNotFound { year },
                    None => CommandError::EmptyRegistry,
                });
            }

            days.sort_unstable_by_key(|day| (day.year, day.day));

            return Ok(days);
        }

        let year_number = self
            .year
            .or_else(|| registry.latest_year())
            .ok_or(CommandError::EmptyRegistry)?;

        let day_number = self
            .day
            .map(usize::from)
            .or_else(|| registry.latest_day(year_number))
            .ok_or(CommandError::YearNotFound { year: year_number })?;

        let day = registry
            .find(year_number, day_number)
            .ok_or(CommandError::DayNotFound {
                year: year_number,
                day: day_number,
            })?;

        Ok(vec![day])
    }
}
