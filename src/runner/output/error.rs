use std::fmt::Display;

use crate::runner::error::CommandError;

pub fn print_error(error: &CommandError) {
    eprintln!("\n✗ Error: {error}\n");
}

pub fn print_day_error(year: usize, day: usize, error: impl Display) {
    eprintln!("  ✗ {year} / Day {day:02} — {error}");
}
