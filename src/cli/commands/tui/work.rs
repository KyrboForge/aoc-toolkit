use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::num::NonZeroU64;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use crate::adapters::browser::SystemBrowser;
use crate::application::{
    benchmark::{BenchmarkError, BenchmarkPhase, BenchmarkRequest},
    benchmark_history::{
        BenchmarkHistoryError, RecordedBenchmark, RecordingOutcome, list_history,
        load_history_record, record_benchmark,
    },
    fetch::{self, FetchOptions},
    new::{self, NewOptions},
    output::{OutputLog, OutputStatus},
    progress::{
        LocalProgress, LocalProgressStore, RegistryError, StarSnapshot, StarStore, StarSyncOutcome,
        current_edition_year, edition_progress, registered_days_cancellable, sync_stars,
    },
    run::{self, RunExecution, RunOptions},
    testing::{self, TestReport},
    watch::{
        execute::{Outcome, Session, execute},
        monitor::Monitor,
    },
};
use crate::benchmark::history::{BenchmarkRecord, HistoryCursor, HistoryFilter, HistoryPage};
use crate::cli::commands::progress::{
    update_readme_after_run, update_readme_after_sync, update_readme_after_watch_run,
};
use crate::cli::error::CliError;
use crate::client::{
    cache,
    inputs::is_cached,
    session::{SessionStore, resolve_session},
};
use crate::project::Project;

pub(super) use crate::application::target::{Operation, Target};

use super::{
    benchmark::{
        BenchmarkTaskRequest,
        format::{format_benchmark_error_safe, format_store_error_safe},
    },
    picker::Puzzle,
    submission::{self, Job, Reply},
    watch::{Inputs, MonitorTask, Prepared},
};

#[derive(Default)]
pub(super) enum Account {
    #[default]
    Missing,
    Unverified,
    Known {
        inputs: BTreeMap<Puzzle, bool>,
        stars: BTreeMap<usize, StarSnapshot>,
    },
    Unavailable,
}

impl Account {
    pub(super) fn load() -> Self {
        Self::read().unwrap_or(Self::Unavailable)
    }

    fn read() -> Result<Self, Box<dyn std::error::Error>> {
        let Some((token, _)) = resolve_session()? else {
            return Ok(Self::Missing);
        };
        let root = cache::root()?;
        let Some(id) = SessionStore::known_account(&root, &token)?.and_then(NonZeroU64::new) else {
            return Ok(Self::Unverified);
        };
        let account_root = root.join("inputs").join(id.to_string());
        let store = StarStore::global()?;
        let mut stars = BTreeMap::new();
        let mut inputs = BTreeMap::new();
        for year in 2015..=current_edition_year() {
            if let Ok(Some(snapshot)) = store.load(id, year) {
                stars.insert(year, snapshot);
            }
            for day in edition_progress(year, None, &LocalProgress::default()) {
                if let Ok(cached) = is_cached(&account_root, year, day.day) {
                    inputs.insert((year, day.day), cached);
                }
            }
        }
        Ok(Self::Known { inputs, stars })
    }
}

pub(super) struct ProjectData {
    pub registered: BTreeSet<Puzzle>,
    pub local: LocalProgress,
    pub account: Account,
    pub warning: Option<String>,
}

#[derive(Clone)]
pub(super) enum Request {
    Load,
    Run(Puzzle, Option<u8>),
    PrepareWatch(Target),
    Watched(Target, Inputs),
    Benchmark(BenchmarkTaskRequest),
    /// Loads one history page: the first when `None`, otherwise the page after the cursor.
    LoadBenchmarkHistory(Option<HistoryCursor>),
    Test(Puzzle, Option<u8>),
    Create(Puzzle),
    Open(Puzzle),
    OpenUrl(String),
    Sync(usize),
    Submission(Job),
    Fetch {
        puzzle: Puzzle,
        force: bool,
    },
}

impl From<Target> for Request {
    fn from(target: Target) -> Self {
        match target.operation {
            Operation::Run => Self::Run(target.puzzle, target.part),
            Operation::Test => Self::Test(target.puzzle, target.part),
        }
    }
}

impl Request {
    pub(super) fn target(&self) -> Option<Target> {
        let (operation, puzzle, part) = match *self {
            Self::Run(puzzle, part) => (Operation::Run, puzzle, part),
            Self::Test(puzzle, part) => (Operation::Test, puzzle, part),
            Self::Watched(target, _) => return Some(target),
            _ => return None,
        };
        Some(Target {
            operation,
            puzzle,
            part,
        })
    }

    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Load => "Loading project registry…",
            Self::Run(..) => "Running solver…",
            Self::PrepareWatch(_) => "Preparing watch…",
            Self::Watched(..) => "Running watched target…",
            Self::Benchmark(..) => "Running benchmark…",
            Self::LoadBenchmarkHistory(_) => "Loading benchmark history…",
            Self::Test(..) => "Running unit tests…",
            Self::Create(_) => "Creating solver files…",
            Self::Open(_) => "Opening puzzle…",
            Self::OpenUrl(_) => "Opening browser…",
            Self::Sync(_) => "Refreshing verified stars…",
            Self::Submission(job) => job.label(),
            Self::Fetch { force: true, .. } => "Refreshing puzzle input…",
            Self::Fetch { force: false, .. } => "Fetching puzzle input…",
        }
    }

    pub(super) fn can_cancel(&self) -> bool {
        matches!(
            self,
            Self::Load
                | Self::Run(..)
                | Self::Test(..)
                | Self::Benchmark(..)
                | Self::PrepareWatch(_)
                | Self::Watched(..)
        )
    }

    pub(super) fn is_benchmark(&self) -> bool {
        matches!(self, Self::Benchmark(..))
    }

    pub(super) fn is_watched(&self) -> bool {
        matches!(self, Self::Watched(..))
    }

    pub(super) fn is_watch(&self) -> bool {
        self.is_watched() || matches!(self, Self::PrepareWatch(_))
    }

    fn perform(
        self,
        project: &Project,
        cancelled: &AtomicBool,
        updates: &mpsc::Sender<Update>,
        output: Option<&OutputLog>,
        submit: impl FnOnce(&Project, Job) -> Reply,
    ) -> Result<Update, String> {
        let store = LocalProgressStore::new(&project.root, project.config.project.language);
        match self {
            Self::Load => Self::load(project, &store, cancelled),
            Self::Run(puzzle, part) => Self::run(project, &store, puzzle, part, cancelled, output),
            Self::PrepareWatch(target) => prepare_watch(project, target, cancelled),
            Self::Watched(target, inputs) => Ok(run_watched(
                project, &store, target, &inputs, cancelled, output,
            )),
            Self::Benchmark(req) => Self::benchmark(project, req, cancelled, updates),
            Self::LoadBenchmarkHistory(cursor) => {
                let append = cursor.is_some();
                let (page, warning) = load_benchmark_history(project, cursor.as_ref());
                Ok(Update::BenchmarkHistoryLoaded {
                    page,
                    warning,
                    append,
                })
            }
            Self::Test(puzzle, part) => {
                let (year, day) = puzzle;
                let options = RunOptions {
                    year: Some(year),
                    day: Some(u8::try_from(day).map_err(message)?),
                    part,
                    all: false,
                };
                match testing::execute(project, &options, cancelled, output) {
                    Ok(report) => Ok(Update::Tested {
                        puzzle,
                        part,
                        report,
                    }),
                    Err(testing::TestError::Cancelled) => Ok(Update::Cancelled),
                    Err(error) => Err(error.to_string()),
                }
            }
            Self::Create((year, day)) => {
                new::execute(project, &NewOptions { year, day }).map_err(message)?;
                Ok(Update::Created((year, day)))
            }
            Self::Open((year, day)) => {
                SystemBrowser::open(&format!("https://adventofcode.com/{year}/day/{day}"))
                    .map_err(message)?;
                Ok(Update::Notice("Puzzle opened in browser"))
            }
            Self::OpenUrl(url) => {
                SystemBrowser::open(&url).map_err(message)?;
                Ok(Update::Notice("Link opened in browser"))
            }
            Self::Submission(job) => Ok(Update::Submission(submit(project, job))),
            Self::Fetch {
                puzzle: (year, day),
                force,
            } => {
                let mut reports = fetch::execute(&FetchOptions {
                    year: Some(year),
                    day: Some(day),
                    all: false,
                    force,
                })
                .map_err(message)?;
                let report = reports
                    .pop()
                    .ok_or_else(|| "Fetch returned no result".to_owned())?;
                let source = report.outcome.map_err(message)?;
                Ok(Update::Fetched {
                    puzzle: (year, day),
                    source,
                    account: Account::load(),
                })
            }
            Self::Sync(year) => {
                let notice = match sync_stars(year).map_err(message)? {
                    StarSyncOutcome::Refreshed(_) => "Verified stars refreshed".to_owned(),
                    StarSyncOutcome::Cached(_) => {
                        "Using the cached verified star snapshot".to_owned()
                    }
                    StarSyncOutcome::Deferred {
                        retry_after_seconds,
                        ..
                    } => {
                        format!("Refresh deferred · Cached stars · Retry in {retry_after_seconds}s")
                    }
                };
                let notice = match update_readme_after_sync(project, &store) {
                    Ok(Some(true)) => format!("{notice} · README updated"),
                    Ok(Some(false)) => format!("{notice} · README up to date"),
                    Ok(None) => notice,
                    Err(error) => format!("{notice} · README warning: {}", message(error)),
                };
                Ok(Update::Synced(Account::load(), notice))
            }
        }
    }

    fn load(
        project: &Project,
        store: &LocalProgressStore,
        cancelled: &AtomicBool,
    ) -> Result<Update, String> {
        let days = match registered_days_cancellable(project, cancelled) {
            Ok(Some(days)) => days,
            Ok(None) => return Ok(Update::Cancelled),
            Err(RegistryError::RunnerDiagnostics { stderr, .. }) => {
                return Ok(Update::RegistryFailed(stderr));
            }
            Err(error) => return Err(message(error)),
        };
        let (local, warning) = match store.load() {
            Ok(local) => (local, None),
            Err(error) => (LocalProgress::default(), Some(message(error))),
        };
        Ok(Update::Loaded(ProjectData {
            registered: days.into_iter().collect(),
            local,
            account: Account::load(),
            warning,
        }))
    }

    fn benchmark(
        project: &Project,
        req: BenchmarkTaskRequest,
        cancelled: &AtomicBool,
        updates: &mpsc::Sender<Update>,
    ) -> Result<Update, String> {
        let (year, day) = req.puzzle;
        let selection = RunOptions {
            year: Some(year),
            day: Some(u8::try_from(day).map_err(message)?),
            part: req.part,
            all: false,
        };
        let request = match BenchmarkRequest::new(selection, req.iterations, req.warmup) {
            Ok(request) => request,
            Err(err) => return Ok(Update::BenchmarkFailed(format_benchmark_error_safe(&err))),
        };
        let mut on_phase = |phase: BenchmarkPhase| {
            let _ = updates.send(Update::BenchmarkPhase(phase));
        };
        match record_benchmark(project, &request, cancelled, &mut on_phase, req.record) {
            Ok(recorded) => {
                // The new record extends a window the view already loaded.
                let saved = match &recorded.recording {
                    RecordingOutcome::Saved { run_id, .. } => {
                        load_history_record(project, run_id).ok().map(Box::new)
                    }
                    _ => None,
                };
                Ok(Update::Benchmarked {
                    puzzle: req.puzzle,
                    profile: project.config.runner.profile.clone(),
                    recorded,
                    saved,
                    history: load_benchmark_history(project, None),
                })
            }
            Err(BenchmarkError::Cancelled) => Ok(Update::BenchmarkCancelled),
            Err(err) => Ok(Update::BenchmarkFailed(format_benchmark_error_safe(&err))),
        }
    }

    fn run(
        project: &Project,
        store: &LocalProgressStore,
        puzzle: Puzzle,
        part: Option<u8>,
        cancelled: &AtomicBool,
        output: Option<&OutputLog>,
    ) -> Result<Update, String> {
        let (year, day) = puzzle;
        let options = RunOptions {
            year: Some(year),
            day: Some(u8::try_from(day).map_err(message)?),
            part,
            all: false,
        };
        let result = run::execute_for_tui(project, &options, cancelled, output);
        let (execution, input_account) = match result {
            Ok(result) => result,
            Err(run::RunError::Cancelled) => return Ok(Update::Cancelled),
            Err(error) => return Err(error.to_string()),
        };

        let (local, warning) = record_execution(&execution, store, || {
            update_readme_after_run(project, store)
        });
        Ok(Update::Ran {
            puzzle,
            part,
            execution,
            local,
            account: Some(Account::load()),
            input_account,
            warning,
        })
    }
}

fn prepare_watch(
    project: &Project,
    target: Target,
    cancelled: &AtomicBool,
) -> Result<Update, String> {
    let monitor = Monitor::new(project).map_err(message)?;
    let Some(session) = Session::prepare(project, target.operation, target.options(), cancelled)
        .map_err(message)?
    else {
        return Ok(Update::Cancelled);
    };
    let inputs = Inputs {
        dir: session.input_dir().map(std::path::Path::to_path_buf),
        account: session.account_id(),
    };
    let monitor = MonitorTask::spawn(monitor).map_err(message)?;
    Ok(Update::WatchReady(Prepared { inputs, monitor }))
}

fn run_watched(
    project: &Project,
    store: &LocalProgressStore,
    target: Target,
    inputs: &Inputs,
    cancelled: &AtomicBool,
    output: Option<&OutputLog>,
) -> Update {
    let Target { puzzle, part, .. } = target;
    let outcome = execute(
        project,
        target,
        inputs.dir.as_deref(),
        true,
        cancelled,
        output,
    );
    if cancelled.load(Ordering::Relaxed) {
        return Update::Cancelled;
    }
    match outcome {
        Outcome::Ran(execution) => {
            let (local, warning) = record_execution(&execution, store, || {
                update_readme_after_watch_run(project, store, inputs.account, cancelled)
            });
            Update::Ran {
                puzzle,
                part,
                execution,
                local,
                account: None,
                input_account: inputs.account.map(std::num::NonZeroU64::get),
                warning,
            }
        }
        Outcome::Tested(report) => Update::Tested {
            puzzle,
            part,
            report,
        },
        Outcome::Cancelled => Update::Cancelled,
        Outcome::Failed(error) => Update::Failed { target, error },
    }
}

fn record_execution(
    execution: &RunExecution,
    store: &LocalProgressStore,
    update_readme: impl FnOnce() -> Result<(), CliError>,
) -> (Option<LocalProgress>, Option<String>) {
    let warning = execution.progress_report.as_ref().and_then(|report| {
        store.record(report).err().map(message).or_else(|| {
            if report.days.iter().any(|day| !day.parts.is_empty()) {
                update_readme().err().map(message)
            } else {
                None
            }
        })
    });
    match store.load() {
        Ok(mut local) => {
            if let Some(report) = &execution.progress_report {
                local.record(report);
            }
            (Some(local), warning)
        }
        Err(error) => (None, warning.or_else(|| Some(message(error)))),
    }
}

pub(super) enum Update {
    Loaded(ProjectData),
    WatchReady(Prepared),
    RegistryFailed(String),
    Fetched {
        puzzle: Puzzle,
        source: crate::InputSource,
        account: Account,
    },
    Ran {
        puzzle: Puzzle,
        part: Option<u8>,
        execution: RunExecution,
        local: Option<LocalProgress>,
        account: Option<Account>,
        /// Account whose input the solver read.
        input_account: Option<u64>,
        warning: Option<String>,
    },
    BenchmarkHistoryLoaded {
        page: HistoryPage,
        warning: Option<String>,
        append: bool,
    },
    BenchmarkPhase(BenchmarkPhase),
    Benchmarked {
        puzzle: Puzzle,
        profile: String,
        recorded: RecordedBenchmark,
        saved: Option<Box<BenchmarkRecord>>,
        /// First history page, used when no history tab was opened yet.
        history: (HistoryPage, Option<String>),
    },
    BenchmarkCancelled,
    BenchmarkFailed(String),
    Tested {
        puzzle: Puzzle,
        part: Option<u8>,
        report: TestReport,
    },
    Created(Puzzle),
    Synced(Account, String),
    Submission(Reply),
    Notice(&'static str),
    Cancelled,
    Failed {
        target: Target,
        error: String,
    },
}

pub(super) struct Task {
    pub request: Request,
    pub output: Option<OutputLog>,
    pub started: Instant,
    cancelled: Arc<AtomicBool>,
    updates: mpsc::Receiver<Update>,
    handle: JoinHandle<Result<Update, String>>,
}

impl Task {
    pub fn spawn(project: Arc<Project>, request: Request) -> io::Result<Self> {
        Self::spawn_with_submission(project, request, submission::execute)
    }

    pub fn spawn_with_submission(
        project: Arc<Project>,
        request: Request,
        submit: impl FnOnce(&Project, Job) -> Reply + Send + 'static,
    ) -> io::Result<Self> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancelled);
        let (tx, rx) = mpsc::channel();
        let job = request.clone();
        let output = request.target().map(|_| OutputLog::new());
        let capture = output.clone();
        let handle = thread::Builder::new()
            .name("aoc-tui-work".into())
            .spawn(move || job.perform(&project, &flag, &tx, capture.as_ref(), submit))?;
        Ok(Self {
            request,
            output,
            started: Instant::now(),
            cancelled,
            updates: rx,
            handle,
        })
    }

    pub fn drain_updates(&self) -> Vec<Update> {
        let mut drained = Vec::new();
        while let Ok(update) = self.updates.try_recv() {
            drained.push(update);
        }
        drained
    }

    pub fn is_finished(&self) -> bool {
        self.handle.is_finished()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn finish(self) -> Result<Update, String> {
        let result = self
            .handle
            .join()
            .unwrap_or_else(|_| Err("Background task failed".to_owned()));
        if let Some(output) = self.output {
            // A cancelled watch attempt is stale even if it completed first.
            let stale = self.request.is_watched() && self.cancelled.load(Ordering::Relaxed);
            output.settle(match &result {
                _ if stale => OutputStatus::Cancelled,
                Ok(Update::Ran { execution, .. }) if execution.status.success() => {
                    OutputStatus::Finished
                }
                Ok(Update::Tested { report, .. }) if report.is_success() => OutputStatus::Finished,
                Ok(Update::Cancelled) => OutputStatus::Cancelled,
                _ => OutputStatus::Failed,
            });
        }
        match (result, self.request) {
            (Err(error), Request::Benchmark(_)) => Ok(Update::BenchmarkFailed(error)),
            (Err(error), Request::Submission(_)) => {
                Ok(Update::Submission(Reply::interrupted(&error)))
            }
            (Ok(Update::Cancelled), Request::Load) => Ok(Update::Notice("Cancelled · u Reload")),
            (Err(error), request) => match request.target() {
                Some(target) => Ok(Update::Failed { target, error }),
                None => Err(error),
            },
            (result, _) => result,
        }
    }
}

fn load_benchmark_history(
    project: &Project,
    cursor: Option<&HistoryCursor>,
) -> (HistoryPage, Option<String>) {
    match list_history(project, &HistoryFilter::default(), cursor) {
        Ok(page) => (page, None),
        Err(BenchmarkHistoryError::Store(err)) => {
            (HistoryPage::default(), Some(format_store_error_safe(&err)))
        }
        Err(err) => (HistoryPage::default(), Some(message(err))),
    }
}

pub(super) fn message(error: impl std::fmt::Display) -> String {
    error
        .to_string()
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::application::benchmark_history::RecordMode;
    use crate::cli::commands::tui::picker::Picker;
    use crossterm::event::{KeyCode, KeyEvent};

    pub(in super::super) fn task(
        request: Request,
        job: impl FnOnce(&AtomicBool) -> Result<Update, String> + Send + 'static,
    ) -> Task {
        let (_, updates) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancelled);
        Task {
            output: request.target().map(|_| OutputLog::new()),
            request,
            started: std::time::Instant::now(),
            cancelled,
            updates,
            handle: thread::spawn(move || job(&flag)),
        }
    }

    #[test]
    fn run_worker_panic_opens_retryable_diagnostics() {
        let mut picker = Picker::new(false);
        let request = Request::Run((2025, 12), Some(2));
        picker.started(&request);
        picker.apply(task(request, |_| panic!("synthetic worker panic")).finish());
        assert!(picker.result_view.is_some());
        assert!(matches!(
            picker.handle_key(KeyEvent::from(KeyCode::Char('R')), false),
            Some(Request::Run((2025, 12), Some(2)))
        ));
    }

    #[test]
    fn benchmark_worker_panic_releases_workspace_for_retry() {
        let mut picker = Picker::new(true);
        let config = BenchmarkTaskRequest {
            puzzle: (2025, 1),
            part: Some(2),
            iterations: 3,
            warmup: 1,
            record: RecordMode::Skip,
        };
        let request = Request::Benchmark(config);
        picker.started(&request);
        assert!(picker.benchmark.in_flight.is_some());
        picker.apply(task(request, |_| panic!("synthetic worker panic")).finish());
        assert!(picker.benchmark.in_flight.is_none());
        assert_eq!(picker.benchmark.last_config, Some(config));
    }
}
