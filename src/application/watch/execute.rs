//! Executions that never touch the session or the network. Only
//! [`Session::prepare`] may fetch, once, before watching starts.

use std::fmt::Write as _;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::WatchError;
use crate::adapters;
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
pub(crate) fn execute(
    project: &Project,
    target: Target,
    input_dir: Option<&Path>,
    capture: bool,
    cancelled: &AtomicBool,
) -> Outcome {
    if cancelled.load(Ordering::Relaxed) {
        return Outcome::Cancelled;
    }
    match target.operation {
        Operation::Test => match testing::execute(project, &target.options(), cancelled) {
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
        execute(project, target, input_dir, false, cancelled)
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
    use super::*;

    fn nowhere(root: &Path) -> Project {
        let config = toml::from_str(
            "schema_version = 1\n[project]\nlanguage = \"rust\"\nsolutions = \"src\"\n\
             [runner]\nmanifest = \"Cargo.toml\"\nprofile = \"release\"\n",
        )
        .unwrap();
        Project {
            root: root.join("nonexistent-project"),
            config,
        }
    }

    #[test]
    fn missing_or_blank_input_is_a_diagnostic_without_starting_the_runner() {
        // The project does not exist, so reaching the runner would fail differently.
        let directory = tempfile::tempdir().unwrap();
        let project = nowhere(directory.path());
        let inputs = directory.path().join("inputs");
        let target = Target {
            operation: Operation::Run,
            puzzle: (2025, 3),
            part: None,
        };
        let diagnostic = |input_dir: Option<&Path>| match execute(
            &project,
            target,
            input_dir,
            true,
            &AtomicBool::new(false),
        ) {
            Outcome::Failed(message) => message,
            _ => panic!("expected a diagnostic"),
        };

        assert!(diagnostic(Some(&inputs)).contains("aoc fetch -y 2025 -d 3"));
        std::fs::create_dir_all(inputs.join("2025")).unwrap();
        std::fs::write(inputs.join("2025/3.txt"), " \n").unwrap();
        assert!(diagnostic(Some(&inputs)).contains("No cached input"));
        assert!(diagnostic(None).contains("No verified account input cache"));
        // Nothing was downloaded, locked or otherwise written.
        assert_eq!(
            std::fs::read_to_string(inputs.join("2025/3.txt")).unwrap(),
            " \n"
        );
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}
