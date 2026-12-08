use std::io;
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::sync::mpsc::{self, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::application::watch::{ChangeSource, monitor::Changes};

use super::work::{Operation, Request, Target, Task};

#[derive(Clone, Default)]
pub(super) struct Inputs {
    pub(super) dir: Option<PathBuf>,
    pub(super) account: Option<NonZeroU64>,
}

pub(super) struct Prepared {
    pub(super) inputs: Inputs,
    pub(super) monitor: MonitorTask,
}

pub(super) struct MonitorTask {
    changes: mpsc::Receiver<Changes>,
    stop: mpsc::Sender<()>,
    handle: JoinHandle<()>,
}

impl MonitorTask {
    pub(super) fn spawn(mut source: impl ChangeSource + Send + 'static) -> io::Result<Self> {
        let (send, changes) = mpsc::sync_channel(1);
        let (stop, shutdown) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("aoc-tui-watch".into())
            .spawn(move || {
                let mut pending = Changes::default();
                while let Err(mpsc::RecvTimeoutError::Timeout) =
                    shutdown.recv_timeout(Duration::from_millis(25))
                {
                    let mut changes = poll_source(&mut source);
                    pending.changed |= changes.changed;
                    if let Some(warning) = changes.warnings.pop() {
                        pending.warnings.clear();
                        pending.warnings.push(warning);
                    }
                    if pending.changed || !pending.warnings.is_empty() {
                        match send.try_send(std::mem::take(&mut pending)) {
                            Ok(()) => {}
                            Err(mpsc::TrySendError::Full(changes)) => pending = changes,
                            Err(mpsc::TrySendError::Disconnected(_)) => break,
                        }
                    }
                }
            })?;
        Ok(Self {
            changes,
            stop,
            handle,
        })
    }

    // Dropping the sender also stops the monitor. Join only after restoring the terminal.
    pub(super) fn finish(self) {
        drop(self.stop);
        let _ = self.handle.join();
    }
}

fn poll_source(source: &mut impl ChangeSource) -> Changes {
    let changes = source.poll();
    if changes.changed {
        // Every reported change queues an execution, even if a manual job delays it.
        source.mark();
    }
    changes
}

pub(super) struct Watch {
    pub(super) target: Target,
    pub(super) prepared: Option<Prepared>,
    pub(super) last: Option<&'static str>,
    pub(super) warning: Option<String>,
    pending: bool,
}

impl Watch {
    pub(super) fn new(target: Target) -> Self {
        Self {
            target,
            prepared: None,
            last: None,
            warning: None,
            pending: true,
        }
    }

    pub(super) fn poll(&mut self, task: Option<&Task>) {
        while let Some(prepared) = &self.prepared {
            match prepared.monitor.changes.try_recv() {
                Ok(changes) => self.observe(changes, task),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.warning = Some("File monitor stopped".into());
                    break;
                }
            }
        }
    }

    fn observe(&mut self, changes: Changes, task: Option<&Task>) {
        if let Some(warning) = changes.warnings.into_iter().last() {
            self.warning = Some(warning);
        }
        if changes.changed {
            self.pending = true;
            if let Some(task) = task.filter(|task| task.request.is_watched()) {
                task.cancel();
            }
        }
    }

    pub(super) fn is_pending(&self) -> bool {
        self.pending
    }

    pub(super) fn is_ready(&self) -> bool {
        self.pending && self.prepared.is_some()
    }

    pub(super) fn next(&mut self, task: Option<&Task>) -> Option<Request> {
        if task.is_some() || !self.pending {
            return None;
        }
        let inputs = self.prepared.as_ref()?.inputs.clone();
        self.pending = false;
        Some(Request::Watched(self.target, inputs))
    }

    pub(super) fn clear_pending(&mut self) {
        self.pending = false;
    }

    pub(super) fn marked_status(&self, theme: super::theme::Theme, task: Option<&Task>) -> String {
        format!("{} {}", theme.icons.watch, self.status(task))
    }

    pub(super) fn status(&self, task: Option<&Task>) -> String {
        let phase = if self.prepared.is_none() {
            "setup"
        } else if self.pending {
            "pending"
        } else if let Some(task) = task.filter(|task| task.request.is_watched()) {
            if task.is_cancelled() {
                "cancel"
            } else {
                "running"
            }
        } else {
            return format!("Watching {}", self.label());
        };
        format!("Watch {} {phase}", self.label())
    }

    fn label(&self) -> String {
        let (year, day) = self.target.puzzle;
        let operation = match self.target.operation {
            Operation::Run => "Run",
            Operation::Test => "Test",
        };
        let part = self
            .target
            .part
            .map_or(String::new(), |part| format!(".{part}"));
        format!("{operation} {year}/{day:02}{part}")
    }
}

#[cfg(test)]
mod tests;
