use std::io::{self, IsTerminal};
use std::process::ExitCode;

use crate::cli::error::CliError;
use crate::recover_requests;

pub(in crate::cli) fn execute() -> Result<ExitCode, CliError> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(CliError::RequestRecoveryTerminalRequired);
    }

    eprintln!(
        "Check Advent of Code in your browser and observe any server wait before recovering."
    );
    if !super::confirm_yes(
        io::stdin().lock(),
        io::stdout().lock(),
        "Recover local request state",
    )
    .map_err(CliError::RequestRecoveryPrompt)?
    {
        eprintln!("Request recovery cancelled.");
        return Ok(ExitCode::FAILURE);
    }

    if recover_requests()? {
        println!("Recovered local request state. Recorded cooldowns still apply.");
    } else {
        println!("No request to recover.");
    }
    Ok(ExitCode::SUCCESS)
}
