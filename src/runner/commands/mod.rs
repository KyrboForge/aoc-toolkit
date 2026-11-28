use crate::runner::commands::result::CommandOutput;
use crate::runner::context::CommandContext;
use crate::runner::error::CommandError;

pub mod new;
pub mod result;
pub mod run;

pub type CommandResult = Result<CommandOutput, CommandError>;

pub trait Command {
    fn execute(self, ctx: &CommandContext<'_>) -> CommandResult;
}
