use std::num::NonZeroU64;

use super::{
    Answer, ConfirmedSubmission, PendingSubmission, PuzzlePart, SubmissionError, SubmissionOutcome,
    SubmissionStore, SubmissionTransport,
};
use crate::application::progress::{StarSnapshot, StarStore, StarStoreError, VerifiedStar};
use crate::application::run::{PartStatus, RunExecution};

/// Submission use case shared by interactive frontends.
pub struct SubmissionService<T, C> {
    store: SubmissionStore,
    account: NonZeroU64,
    stars: StarStore,
    transport: T,
    clock: C,
}

impl<T: SubmissionTransport, C: Fn() -> u64> SubmissionService<T, C> {
    #[must_use]
    pub fn new(store: SubmissionStore, stars: StarStore, transport: T, clock: C) -> Self {
        Self {
            store,
            account: transport.account_id(),
            stars,
            transport,
            clock,
        }
    }

    /// The verified stars this service checks, including its confirmations.
    #[must_use]
    pub fn stars(&self) -> &StarStore {
        &self.stars
    }

    /// Checks local policy and gives the frontend the exact selection to confirm.
    ///
    /// # Errors
    ///
    /// Returns an error if policy rejects the selection or local state cannot be read.
    pub fn prepare(
        &self,
        target: PuzzlePart,
        answer: Answer,
    ) -> Result<PendingSubmission, SubmissionError> {
        self.store.prepare(
            self.account,
            target,
            answer,
            self.day_stars(target)?,
            (self.clock)(),
        )
    }

    /// Submits the confirmed selection once after rechecking policy.
    ///
    /// # Errors
    ///
    /// Returns an error if policy rejects the selection or transport or persistence fails.
    pub fn submit(
        &self,
        confirmed: ConfirmedSubmission,
    ) -> Result<SubmissionOutcome, SubmissionError> {
        let target = confirmed.0.target;
        self.store.submit(
            confirmed,
            self.day_stars(target)?,
            &self.transport,
            &self.clock,
        )
    }

    fn day_stars(&self, target: PuzzlePart) -> Result<[VerifiedStar; 2], SubmissionError> {
        let snapshot = self.stars.load(self.account, target.year())?;
        if snapshot
            .as_ref()
            .is_some_and(StarSnapshot::confirmations_unavailable)
        {
            return Err(StarStoreError::SubmissionConfirmationsUnavailable.into());
        }
        Ok(snapshot.map_or([VerifiedStar::Unknown; 2], |snapshot| {
            [
                snapshot.star(target.day(), 1),
                snapshot.star(target.day(), 2),
            ]
        }))
    }
}

/// Extracts an answer only from a successful structured report for this exact part.
///
/// # Errors
///
/// Returns an error if the requested part did not succeed, the report does not match,
/// or the reported answer is invalid.
pub fn answer_from_run(
    execution: &RunExecution,
    target: PuzzlePart,
) -> Result<Answer, SubmissionError> {
    if !execution.status.success() {
        return Err(SubmissionError::NoRunnerAnswer);
    }
    let Some([day]) = execution
        .execution_report
        .as_ref()
        .map(|report| report.days.as_slice())
    else {
        return Err(SubmissionError::NoRunnerAnswer);
    };
    let [part] = day.parts.as_slice() else {
        return Err(SubmissionError::NoRunnerAnswer);
    };
    if (day.year, day.day, part.part) != (target.year(), target.day(), target.part())
        || day.day_error.is_some()
        || part.status != PartStatus::Succeeded
    {
        return Err(SubmissionError::NoRunnerAnswer);
    }
    Answer::new(
        part.answer
            .as_deref()
            .ok_or(SubmissionError::NoRunnerAnswer)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::run::{RunExecution, RunnerExecutionReport};

    fn execution(status_code: i32, status: &str, answer: Option<&str>) -> RunExecution {
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;

        #[cfg(unix)]
        let status_code = status_code << 8;
        #[cfg(windows)]
        let status_code = u32::try_from(status_code).unwrap();
        let report: RunnerExecutionReport = serde_json::from_value(serde_json::json!({
            "kind": "execution",
            "schema_version": 2,
            "days": [{
                "year": 2025,
                "day": 1,
                "day_error": null,
                "parts": [{
                    "part": 1,
                    "status": status,
                    "duration": null,
                    "answer": answer
                }]
            }]
        }))
        .unwrap();
        RunExecution {
            status: std::process::ExitStatus::from_raw(status_code),
            progress_report: None,
            execution_report: Some(report),
            diagnostics: "synthetic stdout or stderr is not an answer".into(),
        }
    }

    #[test]
    fn extraction_requires_success_and_the_exact_solved_part() {
        let target = PuzzlePart::new(2025, 1, 1).unwrap();
        let solved = execution(0, "succeeded", Some("synthetic-answer"));
        assert_eq!(
            answer_from_run(&solved, target).unwrap().as_str(),
            "synthetic-answer"
        );
        assert!(matches!(
            answer_from_run(&solved, PuzzlePart::new(2025, 1, 2).unwrap()),
            Err(SubmissionError::NoRunnerAnswer)
        ));
        for run in [
            execution(1, "succeeded", Some("synthetic-answer")),
            execution(0, "panicked", None),
            execution(0, "succeeded", None),
        ] {
            assert!(matches!(
                answer_from_run(&run, target),
                Err(SubmissionError::NoRunnerAnswer)
            ));
        }
    }
}
