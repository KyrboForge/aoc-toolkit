mod protocol;
mod registration;

pub(crate) use registration::{RegistrationStatus, install, status, uninstall};

use std::io;
use std::process::ExitCode;

pub(crate) fn is_native_origin(value: &str) -> bool {
    value
        .strip_prefix("chrome-extension://")
        .and_then(|value| value.strip_suffix('/'))
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|byte| (b'a'..=b'p').contains(&byte)))
}

pub(crate) fn run_native_host() -> ExitCode {
    let input = io::stdin();
    let output = io::stdout();

    match protocol::exchange(input.lock(), output.lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");

            ExitCode::FAILURE
        }
    }
}
