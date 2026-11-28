use crate::commands::result::CommandOutput;
use crate::context::CommandContext;
use crate::error::CommandError;

pub mod result;
pub mod run;
pub mod new;

pub type CommandResult = Result<CommandOutput, CommandError>;

pub trait Command {
    fn execute(
        self,
        ctx: &CommandContext<'_>,
    ) -> CommandResult;
}
