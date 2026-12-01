use crate::core::{Part, PartResult, RegisteredDay};
use crate::runner::commands::result::CommandOutput;
use crate::runner::commands::selection::Selection;
use crate::runner::commands::{Command, CommandResult};
use crate::runner::context::CommandContext;
use crate::runner::error::{CommandError, DayError};
use crate::runner::panic::catch_solver_panic;
use crate::runner::report::execution::{DayReport, ExecutionReport};
use clap::Args;
use std::cell::Cell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Args)]
pub struct Run {
    #[command(flatten)]
    pub selection: Selection,
    #[arg(long, hide = true, conflicts_with = "input_dir")]
    plan: bool,

    #[arg(long, hide = true, required_unless_present = "plan")]
    input_dir: Option<PathBuf>,

    #[arg(long, hide = true, conflicts_with = "plan")]
    report_file: Option<PathBuf>,

    #[arg(long, hide = true, conflicts_with = "plan")]
    execution_report_file: Option<PathBuf>,
}

impl Command for Run {
    fn execute(self, ctx: &CommandContext<'_>) -> CommandResult {
        let part = self.selection.part()?;
        let days = self.selection.resolve_days(ctx.registry)?;
        if self.plan {
            return Ok(CommandOutput::Plan(
                days.iter().map(|day| (day.year, day.day)).collect(),
            ));
        }

        let input_dir = self
            .input_dir
            .as_deref()
            .ok_or(CommandError::MissingInputDirectory)?;

        let results = days
            .into_iter()
            .map(|day| {
                let mut completed = Vec::new();
                let outcome = Self::execute_day(input_dir, day, part, &mut completed);

                DayReport {
                    year: day.year,
                    day: day.day,
                    completed,
                    outcome,
                }
            })
            .collect();

        let report = ExecutionReport { days: results };
        let report_file = self
            .report_file
            .or_else(|| std::env::var_os("AOC_TOOLKIT_RUNNER_REPORT_FILE").map(PathBuf::from));
        let execution_report_file = self.execution_report_file.or_else(|| {
            std::env::var_os("AOC_TOOLKIT_RUNNER_EXECUTION_REPORT_FILE").map(PathBuf::from)
        });

        if let Some(path) = report_file.as_deref() {
            report
                .write_progress_report(path)
                .map_err(CommandError::WriteProgressReport)?;
        }

        if let Some(path) = execution_report_file.as_deref() {
            let include_answers =
                std::env::var("AOC_TOOLKIT_RUNNER_INCLUDE_ANSWERS").as_deref() == Ok("1");
            report
                .write_execution_report(path, include_answers)
                .map_err(CommandError::WriteExecutionReport)?;
        }

        Ok(CommandOutput::Execution(report))
    }
}

impl Run {
    fn execute_day(
        input_dir: &Path,
        day: &RegisteredDay,
        part: Option<Part>,
        completed: &mut Vec<PartResult>,
    ) -> Result<(), DayError> {
        let path = input_dir
            .join(day.year.to_string())
            .join(format!("{}.txt", day.day));

        let input = fs::read_to_string(path).map_err(DayError::Input)?;

        if input.trim().is_empty() {
            return Err(DayError::Input(io::Error::new(
                io::ErrorKind::InvalidData,
                "Puzzle input is empty",
            )));
        }

        let active_part = Cell::new(None);
        let result = catch_solver_panic(|| {
            day.run_parts(
                input,
                part,
                |part| active_part.set(Some(part)),
                |result| {
                    active_part.set(None);
                    completed.push(result);
                },
            );
        });

        result.map_err(|payload| {
            let message = if let Some(message) = payload.downcast_ref::<String>() {
                message.clone()
            } else if let Some(message) = payload.downcast_ref::<&str>() {
                (*message).to_owned()
            } else {
                "Unknown panic payload".to_owned()
            };
            match active_part.get() {
                Some(part) => DayError::PartPanic { part, message },
                None => DayError::Panic(message),
            }
        })
    }
}
