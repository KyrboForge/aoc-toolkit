mod error;
mod execution;
mod scaffold;

pub use error::print_error;
use crate::commands::result::CommandOutput;

pub fn print(output: &CommandOutput) {
    match output {
        CommandOutput::Execution(report) => {
            execution::print_report(report);
        }
    }
}
