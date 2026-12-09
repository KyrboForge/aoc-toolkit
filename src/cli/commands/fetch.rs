use clap::Args;
use std::io::{self, BufRead, IsTerminal, Write};

use crate::application::fetch::{self, FetchError, FetchOptions};
use crate::cli::error::CliError;
use crate::cli::output::fetch::print_fetch_report;

#[derive(Debug, Args)]
pub struct FetchArgs {
    /// Advent of Code year
    #[arg(short, long)]
    year: Option<usize>,

    /// Puzzle day
    #[arg(short, long)]
    day: Option<usize>,

    /// List missing unlocked inputs and confirm one download for the selected year
    #[arg(long, conflicts_with = "day")]
    all: bool,

    /// Download again even if an input is already cached
    #[arg(long, conflicts_with = "all")]
    force: bool,
}

pub(crate) fn execute(args: &FetchArgs) -> Result<bool, CliError> {
    let reports = fetch::execute_with_confirmation(
        &FetchOptions {
            year: args.year,
            day: args.day,
            all: args.all,
            force: args.force,
        },
        |missing| {
            let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
            confirm_missing(missing, terminal, io::stdin().lock(), io::stdout().lock())
        },
    )?;

    print_fetch_report(&reports, args.all);

    Ok(reports.iter().all(|report| report.outcome.is_ok()))
}

fn confirm_missing(
    missing: &[(usize, usize)],
    terminal: bool,
    input: impl BufRead,
    mut output: impl Write,
) -> Result<(), FetchError> {
    let Some(&(year, day)) = missing.first() else {
        return Ok(());
    };
    writeln!(output, "Missing inputs").map_err(FetchError::BulkConfirmationPrompt)?;
    for &(year, day) in missing {
        writeln!(output, "  {year} / Day {day:02}").map_err(FetchError::BulkConfirmationPrompt)?;
    }
    if !terminal {
        return Err(FetchError::BulkConfirmationRequired);
    }
    let action = format!("Download {year} / Day {day:02} (one input per invocation)");
    if super::confirm_yes(input, output, &action).map_err(FetchError::BulkConfirmationPrompt)? {
        Ok(())
    } else {
        Err(FetchError::BulkConfirmationDeclined)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{cache, inputs::test_server::InputServer};
    use crate::{ClientError, InputSource};

    const DAYS: [(usize, usize); 3] = [(2025, 1), (2025, 2), (2025, 3)];
    const PLAIN: &str = "Content-Type: text/plain\r\n";

    #[test]
    fn wrong_empty_or_non_terminal_confirmation_sends_no_requests() {
        let directory = tempfile::tempdir().unwrap();
        let server = InputServer::new("200 OK", PLAIN, "synthetic input");
        let mut store = server.store(directory.path(), 123);
        for (terminal, reply) in [(true, "no\n"), (true, "\n"), (true, ""), (false, "yes\n")] {
            let mut output = Vec::new();
            let error = fetch::execute_bulk(&mut store, &DAYS, |missing| {
                confirm_missing(missing, terminal, reply.as_bytes(), &mut output)
            })
            .unwrap_err();
            assert!(matches!(
                (terminal, error),
                (true, FetchError::BulkConfirmationDeclined)
                    | (false, FetchError::BulkConfirmationRequired)
            ));
            assert_eq!(server.requests(), Vec::<String>::new());
        }
    }

    #[test]
    fn confirmed_bulk_downloads_only_one_missing_input_and_honors_spacing() {
        let directory = tempfile::tempdir().unwrap();
        let server = InputServer::new("200 OK", PLAIN, "synthetic input");
        let mut store = server.store(directory.path(), 123);
        cache::store(&store.account_root().join("2025/1.txt"), "cached input").unwrap();

        let mut output = Vec::new();
        let reports = fetch::execute_bulk(&mut store, &DAYS, |missing| {
            assert_eq!(missing, [(2025, 2), (2025, 3)]);
            assert_eq!(server.requests(), Vec::<String>::new());
            confirm_missing(missing, true, &b"yes\n"[..], &mut output)
        })
        .unwrap();
        let prompt = String::from_utf8(output).unwrap();
        assert!(prompt.contains("Download 2025 / Day 02"));
        assert_eq!(reports.len(), 3);
        assert!(matches!(reports[0].outcome, Ok(InputSource::Cached)));
        assert!(matches!(reports[1].outcome, Ok(InputSource::Downloaded)));
        assert!(matches!(
            reports[2].outcome,
            Err(ClientError::BulkInputDeferred { day: 3, .. })
        ));
        assert_eq!(server.requests(), ["GET /2025/day/2/input HTTP/1.1"]);

        let reports = fetch::execute_bulk(&mut store, &DAYS, |missing| {
            assert_eq!(missing, [(2025, 3)]);
            confirm_missing(missing, true, &b"yes\n"[..], io::sink())
        })
        .unwrap();
        assert!(matches!(
            reports[2].outcome,
            Err(ClientError::RequestDeferred { .. })
        ));
        assert_eq!(server.requests(), ["GET /2025/day/2/input HTTP/1.1"]);
    }

    #[test]
    fn confirmed_bulk_stops_on_the_first_error() {
        let directory = tempfile::tempdir().unwrap();
        let server = InputServer::new("500 Internal Server Error", PLAIN, "synthetic error");
        let mut store = server.store(directory.path(), 123);
        let reports = fetch::execute_bulk(&mut store, &DAYS, |missing| {
            confirm_missing(missing, true, &b"yes\n"[..], io::sink())
        })
        .unwrap();

        assert_eq!(reports.len(), 3);
        assert!(matches!(
            reports[0].outcome,
            Err(ClientError::UnexpectedStatus(_))
        ));
        for (report, day) in reports[1..].iter().zip([2, 3]) {
            assert!(matches!(
                report.outcome,
                Err(ClientError::BulkInputDeferred { year: 2025, day: d }) if d == day
            ));
        }
        assert_eq!(server.requests(), ["GET /2025/day/1/input HTTP/1.1"]);
    }
}
