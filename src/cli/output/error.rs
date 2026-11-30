use crate::application::progress::LocalProgressStoreError;
use crate::cli::error::CliError;

pub(crate) fn print_error(error: &CliError) {
    eprintln!("✗ {error}");
}

pub(crate) fn print_progress_warning(error: &LocalProgressStoreError) {
    eprintln!("Warning: Could not save local progress: {error}");
}
