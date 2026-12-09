pub mod auth;
pub mod bench;
pub mod browser;
pub mod fetch;
pub mod init;
pub mod new;
pub mod privacy;
pub mod progress;
pub mod recover_requests;
pub mod run;
pub mod setup;
pub mod submit;
pub mod testing;
pub mod watch;

#[cfg(feature = "tui")]
pub mod tui;

use std::io::{self, BufRead, Write};

fn confirmation_code() -> io::Result<u32> {
    getrandom::u32()
        .map(|value| value % 9000 + 1000)
        .map_err(|error| io::Error::other(error.to_string()))
}

fn confirm_yes(mut input: impl BufRead, mut output: impl Write, action: &str) -> io::Result<bool> {
    write!(output, "{action}? Type yes to confirm: ")?;
    output.flush()?;
    let mut reply = String::new();
    input.read_line(&mut reply)?;
    Ok(matches!(reply.as_str(), "yes\n" | "yes\r\n" | "yes"))
}
