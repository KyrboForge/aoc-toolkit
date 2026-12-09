use crate::application::fetch::FetchReport;
use crate::{ClientError, InputSource};

pub(crate) fn print_fetch_report(reports: &[FetchReport], show_summary: bool) {
    let mut cached = 0;
    let mut downloaded = 0;
    let mut failed = 0;
    let mut not_attempted = 0;

    for report in reports {
        match &report.outcome {
            Ok(source) => {
                let status = match source {
                    InputSource::Cached => {
                        cached += 1;
                        "Cached"
                    }
                    InputSource::Downloaded => {
                        downloaded += 1;
                        "Downloaded"
                    }
                };

                println!("✓ {} / Day {:02} — {}", report.year, report.day, status);
            }
            Err(error) => {
                if matches!(error, ClientError::BulkInputDeferred { .. }) {
                    not_attempted += 1;
                } else {
                    failed += 1;
                }

                eprintln!("✗ {} / Day {:02} — {}", report.year, report.day, error);
            }
        }
    }

    if show_summary {
        println!();
        println!("Fetch summary");
        println!("  Cached        : {cached}");
        println!("  Downloaded    : {downloaded}");
        println!("  Failed        : {failed}");
        println!("  Not attempted : {not_attempted}");
        if not_attempted > 0 {
            println!(
                "{not_attempted} day(s) remain; run `aoc fetch --all` again to fetch the next missing day."
            );
        }
    }
}
