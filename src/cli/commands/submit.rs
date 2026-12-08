use std::fmt;
use std::io::{self, BufRead, IsTerminal, Write};
use std::num::NonZeroU64;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Args, CommandFactory, Subcommand, error::ErrorKind};

use crate::application::progress::{
    LocalProgressStore, StarStore, StarSyncError, current_edition_year,
};
use crate::application::run::{RunError, RunOptions, execute_for_submission};
use crate::application::submission::{
    Answer, LIVE_SUBMISSION_ENABLED, PendingSubmission, PuzzlePart, SubmissionError,
    SubmissionOutcome, SubmissionService, SubmissionStore, SubmissionTransport, answer_from_run,
};
use crate::cli::{args::Cli, error::CliError, output};
use crate::client::submission::SubmissionSession;
use crate::project::{Project, ProjectError};

#[derive(Args)]
pub struct SubmitArgs {
    #[command(subcommand)]
    command: Option<SubmitCommand>,
    #[arg(short, long, value_parser = clap::value_parser!(u16).range(2015..=9999))]
    year: Option<u16>,
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=25))]
    day: Option<u8>,
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=2))]
    part: Option<u8>,
    /// Use this answer directly. It can appear in shell history and process listings.
    #[arg(long, conflicts_with = "prompt")]
    answer: Option<String>,
    /// Enter an answer without echoing it at entry
    #[arg(long)]
    prompt: bool,
}

impl fmt::Debug for SubmitArgs {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("SubmitArgs").finish_non_exhaustive()
    }
}

#[derive(Debug, Subcommand)]
enum SubmitCommand {
    /// Show local attempts and the remaining account cooldown
    History {
        #[arg(short, long, value_parser = clap::value_parser!(u16).range(2015..=9999))]
        year: u16,
    },
    /// Release a hold on an uncertain attempt after checking it in the browser
    Reconcile {
        #[arg(short, long, value_parser = clap::value_parser!(u16).range(2015..=9999))]
        year: u16,
        #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=25))]
        day: u8,
        #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=2))]
        part: u8,
    },
}

pub(in crate::cli) fn execute(args: SubmitArgs) -> Result<ExitCode, CliError> {
    match args.command {
        Some(SubmitCommand::History { year }) => history(usize::from(year)),
        Some(SubmitCommand::Reconcile { year, day, part }) => {
            reconcile(PuzzlePart::new(usize::from(year), usize::from(day), part)?)
        }
        None => {
            let (Some(year), Some(day), Some(part)) = (args.year, args.day, args.part) else {
                Cli::command()
                    .error(
                        ErrorKind::MissingRequiredArgument,
                        "submit requires --year, --day and --part",
                    )
                    .exit();
            };
            let target = PuzzlePart::new(usize::from(year), usize::from(day), part)?;
            submit(
                target,
                args.answer,
                args.prompt,
                &RunOptions {
                    year: Some(target.year()),
                    day: Some(day),
                    part: Some(part),
                    all: false,
                },
            )
        }
    }
}

pub(in crate::cli) fn from_run(mut options: RunOptions) -> Result<ExitCode, CliError> {
    let (Some(day), Some(part)) = (options.day, options.part) else {
        return Err(SubmissionError::InvalidTarget.into());
    };
    let year = options.year.unwrap_or_else(current_edition_year);
    options.year = Some(year);
    let target = PuzzlePart::new(year, usize::from(day), part)?;
    submit(target, None, false, &options)
}

fn submit(
    target: PuzzlePart,
    answer: Option<String>,
    prompt: bool,
    options: &RunOptions,
) -> Result<ExitCode, CliError> {
    if !LIVE_SUBMISSION_ENABLED {
        return Err(CliError::LiveSubmissionUnavailable {
            year: target.year(),
            day: target.day(),
        });
    }
    require_terminal()?;
    let mut project = None;
    let (answer, input_account) = match answer {
        Some(answer) => (Answer::new(&answer)?, None),
        None if prompt => (read_answer()?, None),
        None => {
            let root = std::env::current_dir().map_err(CliError::CurrentDirectory)?;
            let found = Project::discover(&root)?;
            let (execution, account) =
                execute_for_submission(&found, options).map_err(|error| match error {
                    RunError::Client(crate::ClientError::InputUnavailable) => {
                        CliError::SubmissionInputUnavailable
                    }
                    other => other.into(),
                })?;
            let answer = answer_from_run(&execution, target)?;
            if let Some(report) = &execution.progress_report {
                super::run::record_progress(
                    &found,
                    report,
                    super::progress::update_readme_after_run,
                );
            }
            project = Some(found);
            (answer, account)
        }
    };
    let session = session()?;
    let account = session.account_id();
    let initial_time = unix_seconds().ok_or(SubmissionError::InvalidClock)?;
    let service = SubmissionService::new(
        SubmissionStore::global()?,
        StarStore::global().map_err(StarSyncError::from)?,
        session.transport().map_err(CliError::SubmissionSession)?,
        || unix_seconds().unwrap_or(initial_time),
    );
    let Some(outcome) = confirm_and_submit(&service, input_account, target, answer, |pending| {
        confirm(
            pending.account_id(),
            pending.target(),
            pending.answer(),
            "Submit this answer",
        )
    })?
    else {
        return Ok(cancelled());
    };
    println!("{}", outcome_message(outcome));
    if outcome == SubmissionOutcome::Correct {
        if let Err(error) = update_readme(project.as_ref(), service.stars(), account) {
            output::error::print_readme_warning(&error);
        }
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

/// Sends at most one answer, and only after confirmation. `None` means cancelled.
fn confirm_and_submit<T: SubmissionTransport, C: Fn() -> u64>(
    service: &SubmissionService<T, C>,
    input_account: Option<u64>,
    target: PuzzlePart,
    answer: Answer,
    confirm: impl FnOnce(&PendingSubmission) -> Result<bool, CliError>,
) -> Result<Option<SubmissionOutcome>, CliError> {
    let pending = service.prepare_from_input(input_account, target, answer)?;
    if !confirm(&pending)? {
        return Ok(None);
    }
    Ok(Some(service.submit(pending.confirm())?))
}

fn update_readme(
    project: Option<&Project>,
    stars: &StarStore,
    account: NonZeroU64,
) -> Result<(), CliError> {
    let owned;
    let project = if let Some(project) = project {
        project
    } else {
        let cwd = std::env::current_dir().map_err(CliError::CurrentDirectory)?;
        owned = match Project::discover(&cwd) {
            Ok(project) => project,
            Err(ProjectError::NotFound { .. }) => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        &owned
    };
    let store = LocalProgressStore::new(&project.root, project.config.project.language);
    if let Some(changed) =
        super::progress::update_readme_after_submission(project, &store, stars, account)?
    {
        output::progress::print_readme_result(changed);
    }
    Ok(())
}

fn session() -> Result<SubmissionSession, CliError> {
    SubmissionSession::resolve().map_err(CliError::SubmissionSession)
}

pub(in crate::cli) fn unix_seconds() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_secs())
}

fn history(year: usize) -> Result<ExitCode, CliError> {
    let account = session()?.account_id();
    let store = SubmissionStore::global()?;
    let attempts = store.history(account, year)?;
    let now = unix_seconds().ok_or(SubmissionError::InvalidClock)?;
    let remaining = store.cooldown_remaining(account, now)?;
    println!("Account {account} · {year} · Remaining submission cooldown {remaining}s");
    println!("{}", submission_request_status());
    println!("Timestamp (Unix seconds) | Day | Part | Outcome");
    for attempt in attempts {
        println!(
            "{} | {:02} | {} | {}",
            attempt.timestamp_unix_seconds,
            attempt.target.day(),
            attempt.target.part(),
            outcome_message(attempt.outcome)
        );
    }
    Ok(ExitCode::SUCCESS)
}

pub(in crate::cli) fn submission_request_status() -> String {
    match SubmissionSession::request_retry_after() {
        Ok(seconds) => format!("Shared request cooldown {seconds}s"),
        Err(crate::ClientError::RequestUnsettled) => {
            "A shared request is running or unsettled. If none runs, see aoc recover-requests."
                .into()
        }
        Err(_) => "Shared request status unavailable. Submission may be blocked.".into(),
    }
}

fn reconcile(target: PuzzlePart) -> Result<ExitCode, CliError> {
    require_terminal()?;
    let account = session()?.account_id();
    let answer = read_answer()?;
    if !confirm(account, target, &answer, "Release the hold for this answer")? {
        return Ok(cancelled());
    }
    if SubmissionStore::global()?.reconcile(account, target, &answer)? {
        println!("Submission hold released. Existing cooldown and history still apply.");
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("No unresolved submission matched this account, puzzle part and answer.");
        Ok(ExitCode::FAILURE)
    }
}

fn require_terminal() -> Result<(), CliError> {
    if io::stdin().is_terminal() && io::stdout().is_terminal() {
        Ok(())
    } else {
        Err(CliError::SubmissionTerminalRequired)
    }
}

fn read_answer() -> Result<Answer, CliError> {
    let answer =
        rpassword::prompt_password("Answer (hidden): ").map_err(CliError::SubmissionPrompt)?;
    Ok(Answer::new(&answer)?)
}

fn confirm(
    account: NonZeroU64,
    target: PuzzlePart,
    answer: &Answer,
    action: &str,
) -> Result<bool, CliError> {
    // A fresh code: input typed or pasted before the review appeared cannot match it.
    let code = getrandom::u32()
        .map_err(|error| CliError::SubmissionPrompt(io::Error::other(error.to_string())))?
        % 9000
        + 1000;
    confirm_with(
        io::stdin().lock(),
        io::stdout().lock(),
        account,
        target,
        answer,
        action,
        code,
    )
    .map_err(CliError::SubmissionPrompt)
}

fn confirm_with(
    mut input: impl BufRead,
    mut output: impl Write,
    account: NonZeroU64,
    target: PuzzlePart,
    answer: &Answer,
    action: &str,
    code: u32,
) -> io::Result<bool> {
    writeln!(
        output,
        "Account {account} · {} · Day {} · Part {}\nAnswer: {}",
        target.year(),
        target.day(),
        target.part(),
        answer.as_str()
    )?;
    write!(output, "{action}? Type {code} to confirm: ")?;
    output.flush()?;
    let mut reply = String::new();
    input.read_line(&mut reply)?;
    Ok(reply.trim_end_matches(['\r', '\n']) == code.to_string())
}

fn cancelled() -> ExitCode {
    eprintln!("Cancelled. No submission was sent.");
    ExitCode::FAILURE
}

pub(in crate::cli) fn outcome_message(outcome: SubmissionOutcome) -> &'static str {
    match outcome {
        SubmissionOutcome::Correct => "Correct. The submitted part is now verified.",
        SubmissionOutcome::Incorrect => "Incorrect.",
        SubmissionOutcome::TooHigh => "Incorrect. The answer was too high.",
        SubmissionOutcome::TooLow => "Incorrect. The answer was too low.",
        SubmissionOutcome::AlreadySolved => {
            "Advent of Code reports the part is already solved or the level is unavailable. Check in your browser."
        }
        SubmissionOutcome::Locked => "This puzzle is locked.",
        SubmissionOutcome::Cooldown => {
            "Advent of Code requested a cooldown. Check aoc submit history before retrying."
        }
        SubmissionOutcome::AuthenticationRequired => {
            "Advent of Code refused authentication. Verify your session and check the puzzle in your browser."
        }
        SubmissionOutcome::NetworkError => {
            "Delivery is uncertain. Check the puzzle in your browser before reconciling this attempt."
        }
        SubmissionOutcome::Unknown => {
            "The response was unrecognized. Check the puzzle in your browser before reconciling this attempt."
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::application::submission::{TransportError, TransportResponse};

    struct CountingTransport<'a>(&'a Cell<u32>);

    impl SubmissionTransport for CountingTransport<'_> {
        fn account_id(&self) -> NonZeroU64 {
            NonZeroU64::MIN
        }

        fn post(&self, _: PuzzlePart, _: &Answer) -> Result<TransportResponse, TransportError> {
            self.0.set(self.0.get() + 1);
            Ok(TransportResponse {
                status: 200,
                body: "<main><article>That's the right answer!</article></main>".into(),
                retry_after_seconds: None,
            })
        }
    }

    #[test]
    fn posts_once_and_only_for_a_confirmed_answer_from_the_same_account() {
        let directory = tempfile::tempdir().unwrap();
        let posts = Cell::new(0);
        let submissions = SubmissionStore::at_root(directory.path().join("submissions"));
        let service = SubmissionService::new(
            SubmissionStore::at_root(directory.path().join("submissions")),
            StarStore::at_cache_root(directory.path()).with_submissions(submissions),
            CountingTransport(&posts),
            || 1_767_225_600,
        );
        let target = PuzzlePart::new(2025, 1, 1).unwrap();
        let run = |input_account, reply: &str| {
            confirm_and_submit(
                &service,
                input_account,
                target,
                Answer::new("synthetic-answer").unwrap(),
                |pending| {
                    let mut display = Vec::new();
                    let confirmed = confirm_with(
                        reply.as_bytes(),
                        &mut display,
                        pending.account_id(),
                        pending.target(),
                        pending.answer(),
                        "Submit this answer",
                        4821,
                    )
                    .unwrap();
                    let display = String::from_utf8(display).unwrap();
                    assert!(display.contains("Account 1 · 2025 · Day 1 · Part 1"));
                    assert!(display.contains("Answer: synthetic-answer"));
                    Ok(confirmed)
                },
            )
        };

        assert!(matches!(
            run(Some(2), "4821\n"),
            Err(CliError::Submission(SubmissionError::AccountChanged))
        ));
        assert_eq!(run(Some(1), "no\n").unwrap(), None);
        assert_eq!(posts.get(), 0);
        assert_eq!(
            run(None, "4821\n").unwrap(),
            Some(SubmissionOutcome::Correct)
        );
        assert_eq!(posts.get(), 1);

        let repeat = confirm_and_submit(
            &service,
            None,
            target,
            Answer::new("synthetic-answer").unwrap(),
            |_| panic!("A solved part must be refused before confirmation"),
        );
        assert!(matches!(
            repeat,
            Err(CliError::Submission(SubmissionError::AlreadyConfirmed))
        ));
        assert_eq!(posts.get(), 1);

        std::fs::write(
            directory.path().join("aoc.toml"),
            "schema_version = 1\n[project]\nlanguage = \"rust\"\nsolutions = \"src\"\n\
             [runner]\nmanifest = \"Cargo.toml\"\nprofile = \"release\"\n\
             [progress.readme]\nenabled = true\n",
        )
        .unwrap();
        let readme = directory.path().join("README.md");
        std::fs::write(&readme, "# Synthetic project\n").unwrap();
        let project = Project::discover(directory.path()).unwrap();
        update_readme(Some(&project), service.stars(), NonZeroU64::MIN).unwrap();
        let updated = std::fs::read_to_string(readme).unwrap();
        assert!(updated.contains("⭐ ≥1/"), "{updated}");
    }

    #[test]
    fn displays_the_exact_selection_and_requires_the_shown_code() {
        let target = PuzzlePart::new(2025, 1, 2).unwrap();
        let answer = Answer::new("exact + & synthetic answer").unwrap();
        for (reply, proceed) in [
            ("4821\n", true),
            ("4821\r\n", true),
            ("yes\n", false),
            ("4820\n", false),
            (" 4821\n", false),
            ("\n", false),
            ("", false),
        ] {
            let mut display = Vec::new();
            assert_eq!(
                confirm_with(
                    reply.as_bytes(),
                    &mut display,
                    NonZeroU64::MIN,
                    target,
                    &answer,
                    "Submit this answer",
                    4821
                )
                .unwrap(),
                proceed
            );
            let display = String::from_utf8(display).unwrap();
            assert!(display.contains("Account 1 · 2025 · Day 1 · Part 2"));
            assert!(display.contains("Answer: exact + & synthetic answer\n"));
            assert!(display.contains("Type 4821 to confirm"));
        }
    }
}
