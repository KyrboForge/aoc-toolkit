use crate::application::auth::SessionSource;
use crate::cli::output::auth::session_source_label;

pub(crate) fn print_welcome() {
    println!("Welcome to AOC Toolkit!");
    println!();
}

pub(crate) fn print_session_verified(source: SessionSource) {
    println!("✓ Advent of Code session verified.");

    println!("  Source: {}", session_source_label(source));
}

pub(crate) fn print_setup_complete() {
    println!();
    println!("You're ready to solve puzzles!");
    println!("Run `aoc init` to create your first project.");
}
