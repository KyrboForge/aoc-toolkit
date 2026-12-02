use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::num::NonZeroU64;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::{self, JoinHandle};

use crate::adapters::browser::SystemBrowser;
use crate::application::{
    fetch::{self, FetchOptions},
    new::{self, NewOptions},
    progress::{
        LocalProgress, LocalProgressStore, RegistryError, StarSnapshot, StarStore, StarSyncOutcome,
        current_edition_year, edition_progress, registered_days_cancellable, sync_stars,
    },
    run::{self, RunExecution, RunOptions},
    testing::{self, TestReport},
};
use crate::cli::commands::progress::{update_readme_after_run, update_readme_after_sync};
use crate::client::{
    cache,
    inputs::is_cached,
    session::{SessionStore, resolve_session},
};
use crate::project::Project;

use super::picker::Puzzle;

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
    fn load() -> Self {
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

#[derive(Clone, Copy)]
pub(super) enum Request {
    Load,
    Run(Puzzle, Option<u8>),
    Test(Puzzle, Option<u8>),
    Create(Puzzle),
    Open(Puzzle),
    Sync(usize),
    Fetch { puzzle: Puzzle, force: bool },
}

impl Request {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Load => "Loading project registry…",
            Self::Run(..) => "Running solver…",
            Self::Test(..) => "Running unit tests…",
            Self::Create(_) => "Creating solver files…",
            Self::Open(_) => "Opening puzzle…",
            Self::Sync(_) => "Refreshing verified stars…",
            Self::Fetch { force: true, .. } => "Refreshing puzzle input…",
            Self::Fetch { force: false, .. } => "Fetching puzzle input…",
        }
    }

    pub(super) fn can_cancel(self) -> bool {
        matches!(self, Self::Load | Self::Run(..) | Self::Test(..))
    }

    fn perform(self, project: &Project, cancelled: &AtomicBool) -> Result<Update, String> {
        let store = LocalProgressStore::new(&project.root, project.config.project.language);
        match self {
            Self::Load => Self::load(project, &store, cancelled),
            Self::Run(puzzle, part) => Self::run(project, &store, puzzle, part, cancelled),
            Self::Test(puzzle, part) => {
                let (year, day) = puzzle;
                let options = RunOptions {
                    year: Some(year),
                    day: Some(u8::try_from(day).map_err(message)?),
                    part,
                    all: false,
                };
                match testing::execute(project, &options, cancelled) {
                    Ok(report) => Ok(Update::Tested {
                        puzzle,
                        part,
                        report,
                    }),
                    Err(testing::TestError::Cancelled) => Ok(Update::Cancelled),
                    Err(error) => Err(message(error)),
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
                    StarSyncOutcome::Refreshed(_) => "Verified stars refreshed",
                    StarSyncOutcome::Cached(_) => "Using the recent verified star snapshot",
                };
                let notice = match update_readme_after_sync(project, &store) {
                    Ok(Some(true)) => format!("{notice} · README updated"),
                    Ok(Some(false)) => format!("{notice} · README up to date"),
                    Ok(None) => notice.to_owned(),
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

    fn run(
        project: &Project,
        store: &LocalProgressStore,
        puzzle: Puzzle,
        part: Option<u8>,
        cancelled: &AtomicBool,
    ) -> Result<Update, String> {
        let (year, day) = puzzle;
        let options = RunOptions {
            year: Some(year),
            day: Some(u8::try_from(day).map_err(message)?),
            part,
            all: false,
        };
        let execution = match run::execute_for_tui(project, &options, cancelled) {
            Ok(execution) => execution,
            Err(run::RunError::Cancelled) => return Ok(Update::Cancelled),
            Err(error) => return Err(message(error)),
        };

        let warning = execution.progress_report.as_ref().and_then(|report| {
            store.record(report).err().map(message).or_else(|| {
                if report.days.iter().any(|day| !day.parts.is_empty()) {
                    update_readme_after_run(project, store).err().map(message)
                } else {
                    None
                }
            })
        });
        let (local, warning) = match store.load() {
            Ok(mut local) => {
                if let Some(report) = &execution.progress_report {
                    local.record(report);
                }
                (Some(local), warning)
            }
            Err(error) => (None, warning.or_else(|| Some(message(error)))),
        };
        Ok(Update::Ran {
            puzzle,
            execution,
            local,
            account: Account::load(),
            warning,
        })
    }
}

pub(super) enum Update {
    Loaded(ProjectData),
    RegistryFailed(String),
    Fetched {
        puzzle: Puzzle,
        source: crate::InputSource,
        account: Account,
    },
    Ran {
        puzzle: Puzzle,
        execution: RunExecution,
        local: Option<LocalProgress>,
        account: Account,
        warning: Option<String>,
    },
    Tested {
        puzzle: Puzzle,
        part: Option<u8>,
        report: TestReport,
    },
    Created(Puzzle),
    Synced(Account, String),
    Notice(&'static str),
    Cancelled,
}

pub(super) struct Task {
    pub request: Request,
    cancelled: Arc<AtomicBool>,
    handle: JoinHandle<Result<Update, String>>,
}

impl Task {
    pub fn spawn(project: Arc<Project>, request: Request) -> io::Result<Self> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancelled);
        let handle = thread::Builder::new()
            .name("aoc-tui-work".into())
            .spawn(move || request.perform(&project, &flag))?;
        Ok(Self {
            request,
            cancelled,
            handle,
        })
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
        self.handle
            .join()
            .map_err(|_| "Background task failed".to_owned())?
    }
}

fn message(error: impl std::fmt::Display) -> String {
    error
        .to_string()
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}
