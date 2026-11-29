use std::io;
use std::process::ExitCode;

#[path = "../src/adapters/browser/native/protocol.rs"]
mod protocol;

fn main() -> ExitCode {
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