mod error;
mod execution;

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
    }
}
