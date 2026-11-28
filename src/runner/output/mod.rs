mod error;
mod execution;
mod scaffold;

use crate::runner::commands::result::CommandOutput;
pub use error::print_error;

pub fn print(output: &CommandOutput) {
    match output {
        CommandOutput::Execution(report) => {
            execution::print_report(report);
        }
    }
}
