mod error;
mod execution;

use crate::benchmark::{DayBenchmarkOutcome, PartBenchmarkOutcome};
use crate::runner::commands::result::CommandOutput;

pub use error::print_error;

pub fn print(output: &CommandOutput) {
    match output {
        CommandOutput::Plan(days) => {
            println!("{}", serde_json::json!(days));
        }
        CommandOutput::Execution(report) => {
            execution::print_report(report);
        }
        CommandOutput::Benchmark(report) => {
            for day in &report.days {
                match &day.outcome {
                    DayBenchmarkOutcome::InputFailed { failure } => {
                        error::print_day_error(
                            usize::from(day.year),
                            usize::from(day.day),
                            failure,
                        );
                    }
                    DayBenchmarkOutcome::Measured { parts } => {
                        for part in parts {
                            if let PartBenchmarkOutcome::Failed { failure } = &part.outcome {
                                error::print_part_error(
                                    usize::from(day.year),
                                    usize::from(day.day),
                                    part.part,
                                    failure,
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
