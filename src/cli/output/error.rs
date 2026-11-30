use crate::cli::error::CliError;

pub(crate) fn print_error(error: &CliError) {
    eprintln!("✗ {error}");
}
