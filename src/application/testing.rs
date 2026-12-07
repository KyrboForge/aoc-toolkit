use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

use super::output::{OutputLog, OutputStatus};
use crate::adapters;
use crate::application::run::{RunError, RunOptions, RunOptionsError, decode_plan};
use crate::project::Project;

#[derive(Debug, Default)]
pub(crate) struct TestCounts {
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
}

#[derive(Debug)]
pub(crate) struct DayTestReport {
    pub year: usize,
    pub day: usize,
    pub counts: TestCounts,
    pub process_success: bool,
    pub diagnostics: String,
}

impl DayTestReport {
    fn outcome(&self) -> &'static str {
        if self.counts.failed > 0 {
            "Failed"
        } else if !self.process_success {
            "Build or test runner error"
        } else if self.counts.passed > 0 {
            "Passed"
        } else if self.counts.ignored > 0 {
            "Skipped (ignored only)"
        } else {
            "No matching tests"
        }
    }

    fn is_success(&self) -> bool {
        self.process_success && self.counts.failed == 0 && self.counts.passed > 0
    }
}

#[derive(Debug)]
pub(crate) struct TestReport {
    pub days: Vec<DayTestReport>,
}

impl TestReport {
    pub(crate) fn is_success(&self) -> bool {
        !self.days.is_empty() && self.days.iter().all(DayTestReport::is_success)
    }

    pub(crate) fn summary(&self) -> String {
        let passed = self.days.iter().filter(|day| day.is_success()).count();
        format!("Tests: {passed}/{} days passed", self.days.len())
    }

    pub(crate) fn render(&self) -> String {
        let mut text = self.summary();
        text.push('\n');
        for day in &self.days {
            let _ = writeln!(
                text,
                "\n{} / Day {:02} · {} · {} passed, {} failed, {} ignored",
                day.year,
                day.day,
                day.outcome(),
                day.counts.passed,
                day.counts.failed,
                day.counts.ignored
            );
            text.push_str(&day.diagnostics);
            text.push('\n');
        }
        text
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TestError {
    #[error(transparent)]
    Selection(#[from] RunOptionsError),
    #[error(transparent)]
    InvalidPlan(#[from] RunError),
    #[error("Cannot execute tests: {0}")]
    Process(#[from] std::io::Error),
    #[error("Cannot plan tests: {0}")]
    Plan(String),
    #[error("Tests cancelled")]
    Cancelled,
}

pub(crate) fn execute(
    project: &Project,
    options: &RunOptions,
    cancelled: &AtomicBool,
    log: Option<&OutputLog>,
) -> Result<TestReport, TestError> {
    let result = execute_inner(project, options, cancelled, log);
    if let Some(log) = log {
        log.finish(match &result {
            Ok(report) if report.is_success() => OutputStatus::Finished,
            Err(TestError::Cancelled) => OutputStatus::Cancelled,
            _ => OutputStatus::Failed,
        });
    }
    result
}

fn execute_inner(
    project: &Project,
    options: &RunOptions,
    cancelled: &AtomicBool,
    log: Option<&OutputLog>,
) -> Result<TestReport, TestError> {
    options.validate()?;
    if cancelled.load(Ordering::Relaxed) {
        return Err(TestError::Cancelled);
    }
    let plan = adapters::plan_cancellable_with_output(project, options, cancelled, log)?
        .ok_or(TestError::Cancelled)?;
    if !plan.status.success() {
        return Err(TestError::Plan(
            String::from_utf8_lossy(&plan.stderr).into_owned(),
        ));
    }
    let mut days = Vec::new();
    for (year, day) in decode_plan(&plan.stdout)? {
        let result = adapters::test_day(project, year, day, options.part, cancelled, log)?
            .ok_or(TestError::Cancelled)?;
        days.push(result);
    }
    Ok(TestReport { days })
}
