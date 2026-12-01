mod error;
mod execution;

use crate::benchmark::DayBenchmarkOutcome;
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
                if let DayBenchmarkOutcome::Failed { message, .. } = &day.outcome {
                    error::print_day_error(usize::from(day.year), usize::from(day.day), message);
                }
            }
        }
    }
}
