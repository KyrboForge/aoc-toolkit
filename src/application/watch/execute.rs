//! Executions that never touch the session or the network. Only
//! [`Session::prepare`] may fetch, once, before watching starts.

use std::fmt::Write as _;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::WatchError;
use crate::adapters;
use crate::application::output::OutputLog;
#[cfg(any(feature = "tui", test))]
use crate::application::output::OutputStatus;
use crate::application::run::{
    self, RunError, RunExecution, RunOptions, decode_plan, prepare_inputs,
};
use crate::application::target::{Operation, Target};
use crate::application::testing::{self, TestError, TestReport};
use crate::client::inputs::{has_input, known_account};
use crate::project::Project;

pub(crate) enum Outcome {
    Ran(RunExecution),
    Tested(TestReport),
    Cancelled,
    /// A diagnostic for the user; watching continues.
    Failed(String),
}

/// Runs or tests one resolved puzzle with cached input only. `input_dir` is the
/// account directory captured earlier; tests do not need it. With `capture` the
/// runner reports answers and diagnostics instead of using the terminal.
#[cfg(any(feature = "tui", test))]
pub(crate) fn execute(
    project: &Project,
    target: Target,
    input_dir: Option<&Path>,
    capture: bool,
    cancelled: &AtomicBool,
    log: Option<&OutputLog>,
) -> Outcome {
    let outcome = match check_project(project, cancelled) {
        Ok(()) => execute_target(project, target, input_dir, capture, cancelled, log),
        Err(outcome) => outcome,
    };
    if let Some(log) = log {
        log.finish(match &outcome {
            Outcome::Ran(execution) if execution.status.success() => OutputStatus::Finished,
            Outcome::Tested(report) if report.is_success() => OutputStatus::Finished,
            Outcome::Cancelled => OutputStatus::Cancelled,
            _ => OutputStatus::Failed,
        });
    }
    outcome
}

fn check_project(project: &Project, cancelled: &AtomicBool) -> Result<(), Outcome> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(Outcome::Cancelled);
    }
    let message = "aoc.toml changed. Stop watching and restart `aoc` to apply the change.";
    match Project::discover(&project.root) {
        Ok(current) if current.root == project.root && current.config == project.config => Ok(()),
        Ok(_) => Err(Outcome::Failed(message.to_owned())),
        Err(error) => Err(Outcome::Failed(format!("{message}\n{error}"))),
    }
}

fn execute_target(
    project: &Project,
    target: Target,
    input_dir: Option<&Path>,
    capture: bool,
    cancelled: &AtomicBool,
    log: Option<&OutputLog>,
) -> Outcome {
    if cancelled.load(Ordering::Relaxed) {
        return Outcome::Cancelled;
    }
    match target.operation {
        Operation::Test => match testing::execute(project, &target.options(), cancelled, log) {
            Ok(report) => Outcome::Tested(report),
            Err(TestError::Cancelled) => Outcome::Cancelled,
            Err(error) => Outcome::Failed(error.to_string()),
        },
        Operation::Run => {
            let (year, day) = target.puzzle;
            let Some(input_dir) = input_dir else {
                return Outcome::Failed(format!(
                    "No verified account input cache. \
                     Run `aoc fetch -y {year} -d {day}`, then restart watching."
                ));
            };
            match has_input(input_dir, year, day) {
                Ok(true) => {}
                Ok(false) => {
                    return Outcome::Failed(format!(
                        "No cached input for {year} / Day {day:02}. \
                         Run `aoc fetch -y {year} -d {day}`."
                    ));
                }
                Err(error) => return Outcome::Failed(error.to_string()),
            }
            match run::run_prepared(
                project,
                &target.options(),
                &[target.puzzle],
                input_dir,
                Some(cancelled),
                capture,
                capture,
                log,
            ) {
                Ok(execution) => Outcome::Ran(execution),
                Err(RunError::Cancelled) => Outcome::Cancelled,
                Err(error) => Outcome::Failed(error.to_string()),
            }
        }
    }
}

/// A watched selection. The year and day are resolved once, then stay pinned.
pub(crate) struct Session {
    operation: Operation,
    options: RunOptions,
    account: Option<(PathBuf, u64)>,
    initial_failure: Option<Outcome>,
}

impl Session {
    /// For a run, resolves the puzzle if possible and obtains its input. If the
    /// puzzle cannot be resolved yet, only the account cache is looked up and
    /// later executions retry. Returns `None` when cancelled.
    pub(crate) fn prepare(
        project: &Project,
        operation: Operation,
        options: RunOptions,
        cancelled: &AtomicBool,
    ) -> Result<Option<Self>, WatchError> {
        options.validate().map_err(RunError::from)?;
        if options
            .year
            .is_some_and(|year| !(2015..=9999).contains(&year))
        {
            return Err(WatchError::InvalidYear);
        }
        let mut session = Self {
            operation,
            options,
            account: None,
            initial_failure: None,
        };
        match session.pin(project, cancelled) {
            Ok(_) => {}
            Err(Outcome::Cancelled) => return Ok(None),
            Err(failure) => session.initial_failure = Some(failure),
        }
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if operation == Operation::Run {
            session.account = match session.puzzle() {
                Some(puzzle) => {
                    let Some(inputs) =
                        prepare_inputs(&[puzzle], Some(cancelled)).map_err(RunError::from)?
                    else {
                        return Ok(None);
                    };
                    Some((inputs.account_root().to_path_buf(), inputs.account_id()))
                }
                None => match known_account() {
                    Ok(account) => account,
                    Err(error) => {
                        if let Some(Outcome::Failed(diagnostic)) = &mut session.initial_failure {
                            let _ =
                                write!(diagnostic, "\nCannot locate the cached account: {error}");
                        }
                        None
                    }
                },
            };
        }
        Ok(Some(session))
    }

    pub(crate) fn puzzle(&self) -> Option<(usize, usize)> {
        Some((self.options.year?, usize::from(self.options.day?)))
    }

    pub(crate) fn account_id(&self) -> Option<NonZeroU64> {
        self.account
            .as_ref()
            .and_then(|(_, id)| NonZeroU64::new(*id))
    }

    #[cfg(feature = "tui")]
    pub(crate) fn input_dir(&self) -> Option<&Path> {
        self.account.as_ref().map(|(path, _)| path.as_path())
    }

    pub(crate) fn take_initial_failure(&mut self) -> Option<Outcome> {
        self.initial_failure.take()
    }

    pub(crate) fn execute(&mut self, project: &Project, cancelled: &AtomicBool) -> Outcome {
        if let Err(outcome) = check_project(project, cancelled) {
            return outcome;
        }
        let puzzle = match self.pin(project, cancelled) {
            Ok(puzzle) => puzzle,
            Err(outcome) => return outcome,
        };
        let target = Target {
            operation: self.operation,
            puzzle,
            part: self.options.part,
        };
        let input_dir = self.account.as_ref().map(|(path, _)| path.as_path());
        execute_target(project, target, input_dir, false, cancelled, None)
    }

    fn pin(
        &mut self,
        project: &Project,
        cancelled: &AtomicBool,
    ) -> Result<(usize, usize), Outcome> {
        if let Some(puzzle) = self.puzzle() {
            return Ok(puzzle);
        }
        let failed = |error: &dyn std::fmt::Display| Outcome::Failed(error.to_string());
        let plan = adapters::plan_cancellable(project, &self.options, cancelled)
            .map_err(|error| failed(&error))?
            .ok_or(Outcome::Cancelled)?;
        if !plan.status.success() {
            return Err(Outcome::Failed(format!(
                "Cannot plan execution ({}):\n{}",
                plan.status,
                String::from_utf8_lossy(&plan.stderr).trim_end(),
            )));
        }
        let days = decode_plan(&plan.stdout).map_err(|error| failed(&error))?;
        let &[(year, day)] = days.as_slice() else {
            return Err(failed(&RunError::InvalidPlanDays));
        };
        self.options.year = Some(year);
        self.options.day = u8::try_from(day).ok();
        Ok((year, day))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const CONFIG: &str = r#"schema_version = 1
[project]
language = "rust"
solutions = "src"
[runner]
manifest = "Cargo.toml"
profile = "release"
"#;
    const RUN: Target = Target {
        operation: Operation::Run,
        puzzle: (2025, 3),
        part: None,
    };

    fn project(root: &Path) -> Project {
        fs::create_dir(root).unwrap();
        fs::write(root.join("aoc.toml"), CONFIG).unwrap();
        Project::discover(root).unwrap()
    }

    fn diagnostic(outcome: Outcome) -> String {
        match outcome {
            Outcome::Failed(message) => message,
            _ => panic!("expected diagnostic"),
        }
    }

    fn assert_restart(message: &str) {
        assert!(message.contains("aoc.toml changed"), "{message}");
        assert!(message.contains("restart `aoc`"), "{message}");
    }

    #[test]
    fn missing_or_blank_input_is_a_diagnostic_without_starting_the_runner() {
        // The project has no runner manifest, so starting Cargo would fail differently.
        let directory = tempfile::tempdir().unwrap();
        let project = project(&directory.path().join("project"));
        let inputs = directory.path().join("inputs");
        let run = |input_dir: Option<&Path>| {
            diagnostic(execute(
                &project,
                RUN,
                input_dir,
                true,
                &AtomicBool::new(false),
                None,
            ))
        };
        assert!(run(Some(&inputs)).contains("aoc fetch -y 2025 -d 3"));
        fs::create_dir_all(inputs.join("2025")).unwrap();
        fs::write(inputs.join("2025/3.txt"), " \n").unwrap();
        assert!(run(Some(&inputs)).contains("No cached input"));
        assert!(run(None).contains("No verified account input cache"));

        // Nothing was downloaded, locked or otherwise written.
        assert_eq!(
            fs::read_to_string(inputs.join("2025/3.txt")).unwrap(),
            " \n"
        );
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2);
        assert_eq!(fs::read_dir(&project.root).unwrap().count(), 1);
    }

    #[test]
    fn watched_execution_rejects_configuration_changes_until_reverted() {
        let directory = tempfile::tempdir().unwrap();
        let project = project(&directory.path().join("project"));
        let config = project.root.join("aoc.toml");
        let cancelled = AtomicBool::new(false);
        let run = || diagnostic(execute(&project, RUN, None, true, &cancelled, None));

        fs::write(&config, format!("# Comment\n\n{CONFIG}")).unwrap();
        assert!(run().contains("No verified account input cache"));

        fs::write(&config, CONFIG.replace("release", "dev")).unwrap();
        assert_restart(&run());

        fs::write(&config, "invalid = [").unwrap();
        let message = run();
        assert_restart(&message);
        assert!(message.contains("Invalid configuration"), "{message}");

        fs::write(
            &config,
            CONFIG.replace("schema_version = 1", "schema_version = 2"),
        )
        .unwrap();
        let message = run();
        assert_restart(&message);
        assert!(
            message.contains("Unsupported configuration schema version"),
            "{message}"
        );

        fs::remove_file(&config).unwrap();
        assert_restart(&run());
        fs::write(directory.path().join("aoc.toml"), CONFIG).unwrap();
        assert_restart(&run());

        fs::write(&config, CONFIG).unwrap();
        assert!(run().contains("No verified account input cache"));
    }

    #[test]
    fn cli_checks_configuration_before_planning_an_unresolved_target() {
        let directory = tempfile::tempdir().unwrap();
        let project = project(&directory.path().join("project"));
        let cancelled = AtomicBool::new(false);
        let mut session = Session {
            operation: Operation::Test,
            options: RunOptions {
                year: Some(2025),
                day: None,
                part: None,
                all: false,
            },
            account: None,
            initial_failure: None,
        };
        fs::write(
            project.root.join("aoc.toml"),
            CONFIG.replace("release", "dev"),
        )
        .unwrap();
        assert_restart(&diagnostic(session.execute(&project, &cancelled)));
        assert_eq!(session.puzzle(), None);
    }
}
