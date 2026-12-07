//! Watch mode shared by the frontends: change detection, scheduling and
//! cache-only execution. Presentation stays with the caller.

pub(crate) mod debounce;
pub(crate) mod execute;
pub(crate) mod filter;
pub(crate) mod monitor;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;
use std::time::Duration;

use monitor::Changes;

use super::run::RunError;

const TICK: Duration = Duration::from_millis(25);

#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    #[error("Cannot watch the project for changes: {0}")]
    Notify(#[from] notify::Error),
    #[error(transparent)]
    Run(#[from] RunError),
    #[error("Year must be between 2015 and 9999")]
    InvalidYear,
}

/// Where the loop learns about changes; [`monitor::Monitor`] outside tests.
pub(crate) trait ChangeSource {
    /// Non-blocking. `changed` means settled content differs from the last mark.
    fn poll(&mut self) -> Changes;
    /// Remembers the content an execution starts with.
    fn mark(&mut self);
}

pub(crate) enum Event<R> {
    Started,
    Finished(R),
    Cancelled,
    /// The execution panicked; the loop keeps watching.
    Panicked,
    Warning(String),
    Waiting,
}

/// Cancels the running execution when dropped, so unwinding cannot leave the
/// scope waiting on a solver that never ends.
#[derive(Default)]
struct Active(Option<Arc<AtomicBool>>);

impl Active {
    fn cancel(&self) {
        if let Some(flag) = &self.0 {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Executes once, then again after every settled change, until `shutdown` is
/// set. Executions never overlap; a change cancels the stale one through its
/// own flag. Returns after the worker has finished and been joined. An initial
/// result from startup planning is reported against the existing source mark.
pub(crate) fn watch<R: Send>(
    source: &mut impl ChangeSource,
    shutdown: &AtomicBool,
    initial: Option<R>,
    mut execute: impl FnMut(&AtomicBool) -> R + Send,
    mut report: impl FnMut(Event<R>),
) {
    thread::scope(|scope| {
        let (jobs, queue) = mpsc::channel::<Arc<AtomicBool>>();
        let (done, results) = mpsc::channel::<Option<R>>();
        scope.spawn(move || {
            for cancelled in queue {
                let result = catch_unwind(AssertUnwindSafe(|| execute(&cancelled))).ok();
                if done.send(result).is_err() {
                    break;
                }
            }
        });

        let mut active = Active::default();
        let mut pending = initial.is_none();
        if let Some(result) = initial
            && !shutdown.load(Ordering::Relaxed)
        {
            report(Event::Finished(result));
            report(Event::Waiting);
        }
        loop {
            let stopping = shutdown.load(Ordering::Relaxed);
            if stopping {
                active.cancel();
            } else {
                let changes = source.poll();
                for warning in changes.warnings {
                    report(Event::Warning(warning));
                }
                if changes.changed {
                    pending = true;
                    active.cancel();
                }
            }

            if let Some(cancelled) = &active.0 {
                match results.recv_timeout(TICK) {
                    Ok(result) => {
                        let event = if cancelled.load(Ordering::Relaxed)
                            || shutdown.load(Ordering::Relaxed)
                        {
                            Event::Cancelled
                        } else {
                            result.map_or(Event::Panicked, Event::Finished)
                        };
                        active.0 = None;
                        report(event);
                        if !pending && !shutdown.load(Ordering::Relaxed) {
                            report(Event::Waiting);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        report(Event::Panicked);
                        break;
                    }
                }
            }

            if shutdown.load(Ordering::Relaxed) {
                break;
            }
            if pending {
                pending = false;
                source.mark();
                let cancelled = Arc::new(AtomicBool::new(false));
                report(Event::Started);
                if jobs.send(Arc::clone(&cancelled)).is_err() {
                    report(Event::Panicked);
                    break;
                }
                active.0 = Some(cancelled);
            } else {
                thread::sleep(TICK);
            }
        }
    });
}

#[cfg(test)]
mod tests;
