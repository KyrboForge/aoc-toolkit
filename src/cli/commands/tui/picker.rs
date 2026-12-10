use std::{
    cell::Cell,
    collections::{BTreeMap, VecDeque},
};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::widgets::ListState;

use crate::application::{
    output::OutputLog,
    progress::{
        DayAvailability, LocalProgress, ProgressDay, SolverRegistration, StarSnapshot,
        current_edition_year, edition_progress,
    },
    run::{DayFailure, ExecutionPart, PartStatus, ProgressReport, RunExecution},
    submission::{Answer, PuzzlePart, answer_from_run},
    testing::TestReport,
};

use super::{
    benchmark::{BenchmarkResultView, BenchmarkWorkspace, WorkspaceAction},
    console::Console,
    mouse::Mouse,
    palette::Palette,
    settings::Settings,
    submission::{Dialog, SubmissionState},
    support::Support,
    theme::Theme,
    watch::Watch,
    work::{Account, Operation, ProjectData, Request, Target, Task, Update},
};

pub(super) type Puzzle = (usize, usize);

pub(super) const DEMO_YEAR: usize = 2026;
const DEMO_UNLOCKED: usize = 8;
const MAX_OUTPUT_TARGETS: usize = 8;
const MAX_HISTORY: usize = 5;

/// How an execution of this session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    RanOk,
    Panicked,
    RunFailed,
    TestsPassed,
    TestsFailed,
    Cancelled,
}

/// Part selection of a run; `None` is both parts.
pub(super) type Selection = Option<u8>;

/// Latest outcome and one retained success for a puzzle part.
pub(super) struct Card {
    selection: Selection,
    pub last: Outcome,
    success: Option<PartSuccess>,
}

pub(super) struct PartSuccess {
    selection: Selection,
    attempt: Option<u64>,
    execution: Option<ExecutionPart>,
    input_account: Option<u64>,
    eligible_for_prefill: bool,
}

impl PartSuccess {
    pub fn answer(&self) -> Option<&str> {
        self.execution.as_ref()?.answer.as_deref()
    }

    pub fn attempt(&self) -> Option<u64> {
        self.attempt
    }

    pub fn elapsed(&self) -> Option<std::time::Duration> {
        let duration = self.execution.as_ref()?.duration.as_ref()?;
        Some(std::time::Duration::new(
            duration.seconds,
            duration.nanoseconds,
        ))
    }
}

pub(super) struct RunAttempt {
    pub id: Option<u64>,
    pub outcome: Outcome,
    pub result: Result<RunReport, RunIssue>,
}

pub(super) struct RunReport {
    pub status: std::process::ExitStatus,
    pub diagnostics: String,
    pub progress: Option<ProgressReport>,
    pub has_timings: bool,
}

pub(super) enum RunIssue {
    Failed(String),
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Panel {
    Days,
    Parts,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Dashboard,
    Puzzles,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ResultView {
    Run(Puzzle, Option<u8>),
    Test(Puzzle, Option<u8>),
    Failure(Target),
    Registry,
}

/// A screen or dialog on top of the current context; it owns the keyboard.
pub(super) enum Overlay {
    Palette(Palette),
    Settings(usize),
    Support(Support),
    Submission(Dialog),
}

pub(super) struct Picker {
    pub demo: bool,
    pub demo_stars: Option<StarSnapshot>,
    pub overlay: Option<Overlay>,
    pub settings: Settings,
    pub theme: Theme,
    screen: Screen,
    pub last_target: Option<Target>,
    pub watch: Option<Watch>,
    pub console: Option<Console>,
    output: VecDeque<(Target, OutputLog)>,
    pub result_view: Option<ResultView>,
    pub result_scroll: u16,
    pub registry_diagnostics: Option<String>,
    pub year: usize,
    pub days: Vec<ProgressDay>,
    pub day: ListState,
    pub part: ListState,
    pub panel: Panel,
    pub show_help: bool,
    pub help_scroll: u16,
    pub confirm_create: bool,
    pub notice: String,
    pub data: Option<ProjectData>,
    /// Part selection that produced each puzzle's latest run.
    recent: BTreeMap<Puzzle, Option<u8>>,
    // shortcut: keep only the latest diagnostics for each exact selection.
    pub runs: BTreeMap<(Puzzle, Selection), RunAttempt>,
    pub submission: SubmissionState,
    pub benchmark: BenchmarkWorkspace,
    pub tests: BTreeMap<(Puzzle, Option<u8>), TestReport>,
    /// Diagnostics of runs and tests that ended without a result.
    pub failures: BTreeMap<Target, String>,
    /// Newest first, bounded by `MAX_HISTORY`.
    pub history: VecDeque<(Target, Outcome)>,
    pub cards: BTreeMap<(Puzzle, u8), Card>,
    /// Columns of the dashboard calendar as last drawn; Up/Down move by one row.
    pub calendar_columns: Cell<usize>,
    pub dashboard_warning_scroll: Cell<u16>,
    pub mouse: Mouse,
}

impl Picker {
    pub fn new(demo: bool) -> Self {
        let year = if demo {
            DEMO_YEAR
        } else {
            current_edition_year()
        };
        let mut benchmark = BenchmarkWorkspace::new(demo);
        if demo {
            benchmark.init_demo();
        }
        let mut picker = Self {
            demo,
            demo_stars: demo.then(|| {
                StarSnapshot::new(DEMO_YEAR, 1, vec![2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0])
                    .expect("valid synthetic star snapshot")
            }),
            overlay: None,
            settings: Settings::default(),
            theme: Theme::default(),
            screen: if demo {
                Screen::Puzzles
            } else {
                Screen::Dashboard
            },
            last_target: None,
            watch: None,
            console: None,
            output: VecDeque::new(),
            result_view: None,
            result_scroll: 0,
            registry_diagnostics: None,
            year,
            days: Vec::new(),
            day: ListState::default(),
            part: ListState::default().with_selected(Some(0)),
            panel: Panel::Days,
            show_help: false,
            help_scroll: 0,
            confirm_create: false,
            notice: String::new(),
            data: None,
            recent: BTreeMap::new(),
            runs: BTreeMap::new(),
            submission: SubmissionState::default(),
            benchmark,
            tests: BTreeMap::new(),
            failures: BTreeMap::new(),
            history: VecDeque::new(),
            cards: BTreeMap::new(),
            calendar_columns: Cell::new(1),
            dashboard_warning_scroll: Cell::new(0),
            mouse: Mouse::default(),
        };
        if demo {
            for (day, part, operation, outcome) in [
                (6, Some(1), Operation::Run, Outcome::RanOk),
                (7, None, Operation::Test, Outcome::TestsPassed),
                (7, Some(2), Operation::Run, Outcome::RanOk),
            ] {
                picker.record(
                    Target {
                        operation,
                        puzzle: (DEMO_YEAR, day),
                        part,
                    },
                    outcome,
                );
            }
            picker.refresh_days(None);
        }
        picker
    }

    pub fn is_dashboard(&self) -> bool {
        self.screen == Screen::Dashboard
    }

    pub fn latest_current_puzzle(&self) -> Option<Puzzle> {
        let year = current_edition_year();
        let day = self
            .days_for(year)
            .into_iter()
            .rfind(|day| day.availability == DayAvailability::Unlocked)?;
        Some((year, day.day))
    }

    pub fn selected(&self) -> Option<&ProgressDay> {
        self.days.get(self.day.selected()?)
    }

    pub fn puzzle(&self) -> Option<Puzzle> {
        Some((self.year, self.selected()?.day))
    }

    pub fn runnable(&self) -> bool {
        self.data.is_some()
            && self.selected().is_some_and(|day| {
                day.availability == DayAvailability::Unlocked
                    && day.registration == SolverRegistration::Registered
            })
    }

    pub fn creatable(&self) -> bool {
        self.data.is_some()
            && self.selected().is_some_and(|day| {
                day.availability == DayAvailability::Unlocked
                    && day.registration == SolverRegistration::Unregistered
            })
    }

    pub fn openable(&self) -> bool {
        !self.demo
            && self
                .selected()
                .is_some_and(|day| day.availability == DayAvailability::Unlocked)
    }

    pub fn is_puzzle_runnable(&self, puzzle: Puzzle) -> bool {
        if self.demo {
            return match puzzle {
                // Day 12 retains the existing offline benchmark fixture.
                (DEMO_YEAR, day) => (1..=DEMO_UNLOCKED).contains(&day) || day == 12,
                (2025, 1 | 2 | 4 | 5) => true,
                _ => false,
            };
        }
        self.data
            .as_ref()
            .is_some_and(|data| data.registered.contains(&puzzle))
            && self
                .days_for(puzzle.0)
                .iter()
                .any(|day| day.day == puzzle.1 && day.availability == DayAvailability::Unlocked)
    }

    pub fn benchmark_target_puzzle(&self) -> Option<Puzzle> {
        if self.is_dashboard() {
            self.puzzle()
                .or_else(|| self.last_target.map(|target| target.puzzle))
                .or_else(|| self.latest_current_puzzle())
        } else {
            self.puzzle()
        }
    }

    pub fn can_open_benchmark(&self) -> bool {
        (self.demo || self.data.is_some()) && self.benchmark_target_puzzle().is_some()
    }

    fn open_benchmark(&mut self, puzzle: Puzzle, part_hint: Option<u8>) {
        self.result_view = None;
        self.benchmark.open_for(puzzle, part_hint);
    }

    pub(super) fn watch_target(&self) -> Option<Target> {
        if self.demo || self.show_help || self.confirm_create || self.benchmark.open {
            return None;
        }
        if let Some(console) = &self.console {
            return console
                .target()
                .filter(|target| self.is_puzzle_runnable(target.puzzle));
        }
        if self.result_view.is_some() || self.is_dashboard() {
            let target = if self.result_view.is_some() {
                self.result_target()
            } else {
                self.last_target
            }?;
            return self.is_puzzle_runnable(target.puzzle).then_some(target);
        }
        self.runnable().then_some(Target {
            operation: Operation::Run,
            puzzle: self.puzzle()?,
            part: self.selected_test_part(),
        })
    }

    pub(super) fn watched_result(&self) -> Option<ResultView> {
        let target = self.watch.as_ref()?.target;
        if self.failures.contains_key(&target) {
            return Some(ResultView::Failure(target));
        }
        match target.operation {
            Operation::Run => self
                .runs
                .contains_key(&(target.puzzle, target.part))
                .then_some(ResultView::Run(target.puzzle, target.part)),
            Operation::Test => self
                .tests
                .contains_key(&(target.puzzle, target.part))
                .then_some(ResultView::Test(target.puzzle, target.part)),
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent, busy: bool) -> Option<Request> {
        let repeating = matches!(
            key.code,
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down
        ) || (self.console.is_some()
            && matches!(key.code, KeyCode::PageUp | KeyCode::PageDown));
        if self.overlay.is_none() && self.opens_palette(key) {
            self.overlay = Some(Overlay::Palette(Palette::default()));
            return None;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            || !(key.kind == KeyEventKind::Press
                || (key.kind == KeyEventKind::Repeat
                    && repeating
                    && !self.confirm_create
                    && !self.benchmark.is_editing()))
        {
            return None;
        }
        if self.overlay.is_some() {
            return self.handle_overlay_key(key, busy);
        }
        if key.code == KeyCode::Char('W') {
            if self.watch.take().is_some() {
                self.notice = "Watch stopped".into();
                return None;
            }
            return if busy {
                None
            } else {
                self.watch_target().map(Request::PrepareWatch)
            };
        }
        if self.show_help {
            self.handle_help_key(key.code);
            return None;
        }
        if self.confirm_create {
            self.confirm_create = false;
            return if key.code == KeyCode::Char('y') && !busy {
                self.puzzle().map(Request::Create)
            } else {
                None
            };
        }

        if self.open_overlay(key.code) {
            return None;
        }

        if self.benchmark.open {
            return self.handle_benchmark_key(key, busy);
        }

        let code = key.code;
        if self.console.is_some() {
            return self.handle_console_key(code, busy);
        }
        if code == KeyCode::Char('l') {
            let selection = if let Some(target) = self.result_target() {
                let log = self
                    .output
                    .iter()
                    .find(|(stored, _)| *stored == target)
                    .map(|(_, log)| log.clone());
                Some((target, log))
            } else {
                self.output
                    .back()
                    .map(|(target, log)| (*target, Some(log.clone())))
            };
            self.console = Some(Console::new(selection));
            return None;
        }
        if code == KeyCode::Char('D')
            && let Some(view) = self.watched_result()
        {
            self.show_result(view);
            return None;
        }
        if matches!(code, KeyCode::Char('S' | 'H')) && !self.demo {
            return self.handle_submission_shortcut(code, busy);
        }
        if self.result_view.is_some() {
            return self.handle_result_key(code, busy);
        }
        if matches!(code, KeyCode::Tab | KeyCode::BackTab) {
            self.screen = match self.screen {
                Screen::Dashboard => Screen::Puzzles,
                Screen::Puzzles => Screen::Dashboard,
            };
            return None;
        }
        if self.is_dashboard() {
            return self.handle_dashboard_key(code, busy);
        }
        self.handle_puzzle_key(code, busy)
    }

    fn open_overlay(&mut self, code: KeyCode) -> bool {
        if self.benchmark.is_editing() {
            return false;
        }
        self.overlay = match code {
            KeyCode::Char(',') => Some(Overlay::Settings(0)),
            KeyCode::Char('a') => Some(Overlay::Support(Support::default())),
            _ => None,
        };
        self.overlay.is_some()
    }

    fn handle_overlay_key(&mut self, key: KeyEvent, busy: bool) -> Option<Request> {
        match self.overlay {
            Some(Overlay::Settings(row)) => {
                self.handle_settings_key(key, row);
                None
            }
            Some(Overlay::Support(support)) => self.handle_support_key(key, support, busy),
            Some(Overlay::Submission(_)) => self.handle_submission_key(key, busy),
            // Palette input is consumed by `route_input`.
            Some(Overlay::Palette(_)) | None => None,
        }
    }

    fn handle_help_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('?') => {
                self.show_help = false;
                self.help_scroll = 0;
            }
            KeyCode::Up => self.help_scroll = self.help_scroll.saturating_sub(1),
            KeyCode::Down => self.help_scroll = self.help_scroll.saturating_add(1),
            KeyCode::PageUp => self.help_scroll = self.help_scroll.saturating_sub(6),
            KeyCode::PageDown => self.help_scroll = self.help_scroll.saturating_add(6),
            _ => {}
        }
    }

    fn opens_palette(&self, key: KeyEvent) -> bool {
        let wanted = match key.code {
            KeyCode::Char('k') => key.modifiers == KeyModifiers::CONTROL,
            KeyCode::Char(':') => !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT),
            _ => false,
        };
        wanted
            && key.kind == KeyEventKind::Press
            && !self.show_help
            && !self.confirm_create
            && !self.benchmark.is_editing()
    }

    fn handle_console_key(&mut self, code: KeyCode, busy: bool) -> Option<Request> {
        match code {
            KeyCode::Esc | KeyCode::Backspace => self.console = None,
            KeyCode::Char('?') => {
                self.show_help = true;
                self.help_scroll = 0;
            }
            KeyCode::Char('R') if !busy => {
                return self.console.as_ref()?.target().map(Request::from);
            }
            _ => self.console.as_mut()?.scroll(code),
        }
        None
    }

    fn handle_puzzle_key(&mut self, code: KeyCode, busy: bool) -> Option<Request> {
        match (self.panel, code) {
            (_, KeyCode::Char('?')) => {
                self.show_help = true;
                self.help_scroll = 0;
            }
            (_, KeyCode::Char('b')) if self.can_open_benchmark() => {
                if let Some(puzzle) = self.puzzle() {
                    let hint = match self.panel {
                        Panel::Days => None,
                        Panel::Parts => Some(if self.part.selected() == Some(1) {
                            2
                        } else {
                            1
                        }),
                    };
                    self.open_benchmark(puzzle, hint);
                }
            }
            (Panel::Days, KeyCode::Enter) if self.selected().is_some() => {
                self.panel = Panel::Parts;
            }
            (Panel::Parts, KeyCode::Esc | KeyCode::Backspace) => self.panel = Panel::Days,
            (Panel::Days, KeyCode::Left | KeyCode::Right) => self.move_year(code),
            (Panel::Days, KeyCode::Up | KeyCode::Down) => {
                if let Some(last) = self.days.len().checked_sub(1)
                    && move_selection(&mut self.day, code, last)
                {
                    self.part.select(Some(0));
                }
            }
            (Panel::Parts, KeyCode::Up | KeyCode::Down) => {
                move_selection(&mut self.part, code, 1);
            }
            _ if !busy => return self.action(code),
            _ => {}
        }
        None
    }

    fn handle_benchmark_key(&mut self, key: KeyEvent, busy: bool) -> Option<Request> {
        let puzzle_runnable = self
            .benchmark
            .puzzle
            .is_some_and(|puzzle| self.is_puzzle_runnable(puzzle));
        let can_rerun_last = self
            .benchmark
            .last_config
            .is_some_and(|cfg| self.is_puzzle_runnable(cfg.puzzle));
        match self
            .benchmark
            .handle_key(key, busy, puzzle_runnable, can_rerun_last)
        {
            WorkspaceAction::None => None,
            WorkspaceAction::Notice(msg) => {
                self.notice = match msg {
                    std::borrow::Cow::Borrowed(chrome) => self.theme.chrome(chrome).into_owned(),
                    std::borrow::Cow::Owned(text) => text,
                };
                None
            }
            WorkspaceAction::StartReal(req) => Some(Request::Benchmark(req)),
            WorkspaceAction::LoadHistory(cursor) => Some(Request::LoadBenchmarkHistory(cursor)),
            WorkspaceAction::CancelRunning => {
                self.benchmark.mark_cancelling();
                None
            }
            WorkspaceAction::CloseWorkspace => {
                self.benchmark.close();
                None
            }
            WorkspaceAction::OpenHelp => {
                self.show_help = true;
                self.help_scroll = 0;
                None
            }
        }
    }

    pub fn copy_target(&self, code: KeyCode) -> Option<(u8, &str)> {
        if self.show_help || self.console.is_some() || self.benchmark.open || self.confirm_create {
            return None;
        }
        let (puzzle, selection) = match self.result_view {
            Some(ResultView::Run(puzzle, part)) => (puzzle, Some(part)),
            None if !self.is_dashboard() => (self.puzzle()?, None),
            _ => return None,
        };
        let answer_for = |part: u8| {
            if selection.flatten().is_some_and(|only| only != part) {
                return None;
            }
            let answer = self
                .cards
                .get(&(puzzle, part))?
                .success
                .as_ref()?
                .answer()?;
            (!answer.is_empty()).then_some((part, answer))
        };
        match code {
            KeyCode::Char('1') => answer_for(1),
            KeyCode::Char('2') => answer_for(2),
            KeyCode::Char('c') => {
                let selected = if self.part.selected() == Some(1) {
                    2
                } else {
                    1
                };
                answer_for(selected).or_else(|| answer_for(3 - selected))
            }
            _ => None,
        }
    }

    pub fn copy_feedback(&mut self, part: u8, copied: bool) {
        let run = match self.result_view {
            Some(ResultView::Run(puzzle, shown)) => self.run_part(puzzle, part, Some(shown)),
            _ => self
                .puzzle()
                .and_then(|puzzle| self.run_part(puzzle, part, None)),
        };
        let stale = if run.is_some_and(|(_, stale)| stale) {
            "stale "
        } else {
            ""
        };
        self.notice = if copied {
            format!("Copied {stale}part {part} answer")
        } else {
            "Clipboard unavailable. Select the answer text to copy it.".into()
        };
    }

    fn handle_result_key(&mut self, code: KeyCode, busy: bool) -> Option<Request> {
        match code {
            KeyCode::Esc | KeyCode::Backspace => self.result_view = None,
            KeyCode::Char('?') => {
                self.show_help = true;
                self.help_scroll = 0;
            }
            KeyCode::Char('b') if self.can_open_benchmark() => {
                if let Some(ResultView::Run(puzzle, _)) = self.result_view {
                    self.open_benchmark(puzzle, None);
                }
            }
            KeyCode::Up => self.result_scroll = self.result_scroll.saturating_sub(1),
            KeyCode::Down => self.result_scroll = self.result_scroll.saturating_add(1),
            KeyCode::PageUp => self.result_scroll = self.result_scroll.saturating_sub(8),
            KeyCode::PageDown => self.result_scroll = self.result_scroll.saturating_add(8),
            KeyCode::Char('R') if !busy => {
                if matches!(self.result_view, Some(ResultView::Registry)) {
                    self.result_view = None;
                    return Some(Request::Load);
                }
                let target = self.result_target()?;
                return Some(self.rerun(target));
            }
            _ => {}
        }
        None
    }

    fn result_target(&self) -> Option<Target> {
        match self.result_view? {
            ResultView::Run(puzzle, part) => Some(Target {
                operation: Operation::Run,
                puzzle,
                part,
            }),
            ResultView::Test(puzzle, part) => Some(Target {
                operation: Operation::Test,
                puzzle,
                part,
            }),
            ResultView::Failure(target) => Some(target),
            ResultView::Registry => None,
        }
    }

    fn handle_dashboard_key(&mut self, code: KeyCode, busy: bool) -> Option<Request> {
        match code {
            KeyCode::PageUp => self
                .dashboard_warning_scroll
                .set(self.dashboard_warning_scroll.get().saturating_sub(1)),
            KeyCode::PageDown => self
                .dashboard_warning_scroll
                .set(self.dashboard_warning_scroll.get().saturating_add(1)),
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down => {
                self.move_calendar(code);
            }
            KeyCode::Enter => {
                self.screen = Screen::Puzzles;
                self.panel = Panel::Days;
            }
            KeyCode::Char('r') if !busy && self.runnable() => {
                return self.puzzle().map(|puzzle| Request::Run(puzzle, None));
            }
            KeyCode::Char('f' | 'F' | 'n' | 'o') if !busy => return self.action(code),
            KeyCode::Char('b') if self.can_open_benchmark() => {
                if let Some(puzzle) = self.benchmark_target_puzzle() {
                    self.open_benchmark(puzzle, None);
                }
            }
            KeyCode::Char('t') if !self.demo => {
                if let Some((year, day)) = self.latest_current_puzzle() {
                    self.year = year;
                    self.refresh_days(Some(day));
                    self.panel = Panel::Days;
                    self.screen = Screen::Puzzles;
                }
            }
            KeyCode::Char('d') => self.open_result(self.last_target.map(|target| target.puzzle)),
            KeyCode::Char('?') => {
                self.show_help = true;
                self.help_scroll = 0;
            }
            KeyCode::Char('s') if self.data.is_some() && !busy => {
                return Some(Request::Sync(self.year));
            }
            KeyCode::Char('R') if !busy => return self.last_target.map(|last| self.rerun(last)),
            KeyCode::Char('u') if !self.demo && !busy => return Some(Request::Load),
            _ => {}
        }
        None
    }

    fn move_calendar(&mut self, code: KeyCode) {
        let Some(index) = self.day.selected() else {
            return;
        };
        let row = self.calendar_columns.get();
        let next = match code {
            KeyCode::Left => index.checked_sub(1),
            KeyCode::Right => Some(index + 1),
            KeyCode::Up => index.checked_sub(row),
            _ => Some(index + row),
        };
        if let Some(next) = next.filter(|next| *next < self.days.len()) {
            self.day.select(Some(next));
            self.part.select(Some(0));
        }
    }

    fn record(&mut self, target: Target, outcome: Outcome) {
        self.history.push_front((target, outcome));
        self.history.truncate(MAX_HISTORY);
    }

    pub fn started(&mut self, request: &Request) {
        self.invalidate_prefill(request.target());
        if let Request::PrepareWatch(target) = *request {
            self.watch = Some(Watch::new(target));
            self.last_target = Some(target);
        } else if !request.is_watched()
            && let Some(target) = request.target()
        {
            self.last_target = Some(target);
        }
        if let Request::Benchmark(req) = *request {
            self.benchmark.mark_started(req);
        }
    }

    pub fn task_started(&mut self, task: &Task) {
        self.started(&task.request);
        if let (Some(target), Some(log)) = (task.request.target(), &task.output) {
            self.output.retain(|(stored, _)| *stored != target);
            self.output.push_back((target, log.clone()));
            if self.output.len() > MAX_OUTPUT_TARGETS {
                self.output.pop_front();
            }
            if let Some(console) = &mut self.console
                && console.target().is_none_or(|current| current == target)
            {
                *console = Console::new(Some((target, Some(log.clone()))));
            }
        }
    }

    fn rerun(&mut self, target: Target) -> Request {
        let Target { puzzle, part, .. } = target;
        self.screen = Screen::Puzzles;
        self.result_view = None;
        self.year = puzzle.0;
        self.refresh_days(Some(puzzle.1));
        self.panel = if part.is_some() {
            Panel::Parts
        } else {
            Panel::Days
        };
        self.part.select(Some(usize::from(part == Some(2))));
        target.into()
    }

    /// The view `d` opens for a puzzle; a failed newest attempt comes first.
    pub fn result_for(&self, puzzle: Option<Puzzle>) -> Option<ResultView> {
        let failed = |target: &Target| Some(target.puzzle) == puzzle;
        let last = self.last_target.filter(failed);
        if let Some(last) = last {
            if self.failures.contains_key(&last) {
                return Some(ResultView::Failure(last));
            }
            if self.is_dashboard()
                && last.operation == Operation::Test
                && self.tests.contains_key(&(last.puzzle, last.part))
            {
                return Some(ResultView::Test(last.puzzle, last.part));
            }
        }
        if !self.is_dashboard()
            && self.panel == Panel::Parts
            && let Some(puzzle) = puzzle.filter(|puzzle| Some(*puzzle) == self.puzzle())
            && let Some(part) = self.selected_test_part()
            && let Some(card) = self.cards.get(&(puzzle, part))
        {
            return Some(ResultView::Run(puzzle, card.selection));
        }
        puzzle
            .and_then(|puzzle| {
                let part = *self.recent.get(&puzzle)?;
                Some(ResultView::Run(puzzle, part))
            })
            .or_else(|| {
                let target = self.failures.keys().copied().find(failed)?;
                Some(ResultView::Failure(target))
            })
            .or_else(|| {
                self.registry_diagnostics
                    .as_ref()
                    .map(|_| ResultView::Registry)
            })
    }

    pub fn latest_run(&self, puzzle: Puzzle) -> Option<(Selection, &RunAttempt)> {
        let selection = *self.recent.get(&puzzle)?;
        Some((selection, self.runs.get(&(puzzle, selection))?))
    }

    /// The console shortcut outside a details view shows this target's log.
    pub fn latest_log_is(&self, target: Target, attempt: Option<u64>) -> bool {
        self.output.back().is_some_and(|(stored, log)| {
            *stored == target && log.read(|view| Some(view.attempt) == attempt)
        })
    }

    fn open_result(&mut self, puzzle: Option<Puzzle>) {
        if let Some(view) = self.result_for(puzzle) {
            self.show_result(view);
        }
    }

    fn show_result(&mut self, view: ResultView) {
        self.result_view = Some(view);
        self.result_scroll = 0;
    }

    pub(super) fn selected_test_part(&self) -> Option<u8> {
        match self.panel {
            Panel::Days => None,
            Panel::Parts => Some(if self.part.selected() == Some(1) {
                2
            } else {
                1
            }),
        }
    }

    fn action(&mut self, code: KeyCode) -> Option<Request> {
        match code {
            KeyCode::Char('u') if !self.demo => Some(Request::Load),
            KeyCode::Char('f' | 'F') if self.openable() => {
                self.puzzle().map(|puzzle| Request::Fetch {
                    puzzle,
                    force: code == KeyCode::Char('F'),
                })
            }
            KeyCode::Char('R') => self.last_target.map(|last| self.rerun(last)),
            KeyCode::Char('T') => {
                if let Some(puzzle) = self.puzzle() {
                    let part = self.selected_test_part();
                    if self.tests.contains_key(&(puzzle, part)) {
                        self.show_result(ResultView::Test(puzzle, part));
                    }
                }
                None
            }
            KeyCode::Char('d') => {
                self.open_result(self.puzzle());
                None
            }
            KeyCode::Char('s') if self.data.is_some() => Some(Request::Sync(self.year)),
            KeyCode::Char('o') if self.openable() => self.puzzle().map(Request::Open),
            KeyCode::Char('n') if self.creatable() => {
                self.confirm_create = true;
                None
            }
            KeyCode::Char('r' | 't') | KeyCode::Enter if self.runnable() => {
                let part = self.selected_test_part();
                self.puzzle().map(|puzzle| {
                    if code == KeyCode::Char('t') {
                        Request::Test(puzzle, part)
                    } else {
                        Request::Run(puzzle, part)
                    }
                })
            }
            _ => None,
        }
    }

    fn move_year(&mut self, key: KeyCode) {
        if !self.demo && self.data.is_none() {
            return;
        }
        let (first, last) = if self.demo {
            (2024, DEMO_YEAR)
        } else {
            (2015, current_edition_year())
        };
        let year = if key == KeyCode::Left {
            self.year.saturating_sub(1).max(first)
        } else {
            (self.year + 1).min(last)
        };
        if year != self.year {
            let previous = self.selected().map(|day| day.day);
            self.year = year;
            self.dashboard_warning_scroll.set(0);
            self.refresh_days(previous);
            self.part.select(Some(0));
        }
    }

    pub fn days_for(&self, year: usize) -> Vec<ProgressDay> {
        if self.demo {
            let mut days = edition_progress(year, Some(&[]), &LocalProgress::default());
            for day in &mut days {
                day.availability = if year == DEMO_YEAR && day.day > DEMO_UNLOCKED {
                    DayAvailability::Locked
                } else {
                    DayAvailability::Unlocked
                };
                if day.availability == DayAvailability::Unlocked
                    && self.is_puzzle_runnable((year, day.day))
                {
                    day.registration = SolverRegistration::Registered;
                }
                if year == DEMO_YEAR && day.day < DEMO_UNLOCKED {
                    day.part_one = Some(PartStatus::Succeeded);
                    day.part_two = Some(PartStatus::Succeeded);
                }
            }
            days
        } else if let Some(data) = &self.data {
            let registered: Vec<_> = data
                .registered
                .range((year, 0)..=(year, usize::MAX))
                .copied()
                .collect();
            edition_progress(year, Some(&registered), &data.local)
        } else {
            Vec::new()
        }
    }

    fn refresh_days(&mut self, previous: Option<usize>) {
        self.days = self.days_for(self.year);
        let selected = previous
            .and_then(|wanted| self.days.iter().position(|day| day.day == wanted))
            .or_else(|| {
                self.days
                    .iter()
                    .rposition(|day| day.availability == DayAvailability::Unlocked)
            })
            .or_else(|| (!self.days.is_empty()).then_some(0));

        if self.day.selected() != selected {
            self.day = ListState::default().with_selected(selected);
        }
    }

    pub fn apply(&mut self, result: Result<Update, String>) {
        if matches!(result, Ok(Update::Cancelled))
            && let Some(target) = self.last_target
        {
            self.record_cancellation(target, None);
        }
        self.apply_update(result, true, None);
    }

    pub(super) fn finish_task(&mut self, task: Task) {
        let preparing = matches!(task.request, Request::PrepareWatch(_));
        let watched = task.request.is_watched();
        let cancelled = task.is_cancelled();
        let target = task.request.target();
        let attempt = task
            .output
            .as_ref()
            .map(|log| log.read(|view| view.attempt));
        let result = task.finish();
        if !preparing
            && let Some(target) = target
            && (matches!(result, Ok(Update::Cancelled)) || (watched && cancelled))
        {
            self.record_cancellation(target, attempt);
        }
        if preparing {
            let Some(watch) = &mut self.watch else {
                return;
            };
            match result {
                Ok(Update::WatchReady(prepared)) if !cancelled => {
                    watch.prepared = Some(prepared);
                }
                Err(error) if !cancelled => {
                    self.watch = None;
                    self.notice = format!("Cannot start watch: {error}");
                }
                _ => {
                    self.watch = None;
                    self.notice = "Watch cancelled".into();
                }
            }
        } else if watched {
            if let Some(watch) = &mut self.watch {
                if cancelled || matches!(result, Ok(Update::Cancelled)) {
                    if !watch.is_ready() {
                        watch.last = Some("Cancelled");
                    }
                    return;
                }
                watch.last = Some(match &result {
                    Ok(Update::Ran { execution, .. }) if execution.status.success() => {
                        "Run finished"
                    }
                    Ok(Update::Tested { report, .. }) if report.is_success() => "Tests passed",
                    _ if watch.target.operation == Operation::Test => "Tests failed",
                    _ => "Run failed",
                });
                self.apply_update(result, false, attempt);
            }
        } else {
            self.apply_update(result, self.console.is_none(), attempt);
        }
    }

    fn apply_update(&mut self, result: Result<Update, String>, focus: bool, attempt: Option<u64>) {
        if let Ok(Update::BenchmarkPhase(phase)) = result {
            self.benchmark.apply_phase(phase);
            return;
        }
        let previous = self.selected().map(|day| day.day);
        self.notice = match result {
            Ok(Update::WatchReady(_)) => return,
            Ok(Update::Loaded(data)) => self.apply_loaded(data),
            Ok(Update::RegistryFailed(stderr)) => {
                self.registry_diagnostics = Some(stderr);
                if self.result_view.is_none() && !self.show_help && self.console.is_none() {
                    self.show_result(ResultView::Registry);
                }
                self.theme
                    .chrome("Registry could not load · d Diagnostics · u Reload")
                    .into_owned()
            }
            Ok(Update::Fetched {
                puzzle,
                source,
                account,
            }) => {
                if let Some(data) = &mut self.data {
                    data.account = account;
                }
                let outcome = match source {
                    crate::InputSource::Cached => "Input already cached",
                    crate::InputSource::Downloaded => "Input downloaded",
                };
                format!("{outcome} for {} / Day {:02}", puzzle.0, puzzle.1)
            }
            Ok(Update::Created(puzzle)) => {
                if let Some(data) = &mut self.data {
                    data.registered.insert(puzzle);
                }
                format!("Created solver for {} / Day {:02}", puzzle.0, puzzle.1)
            }
            Ok(Update::Ran {
                puzzle,
                part,
                execution,
                local,
                account,
                input_account,
                warning,
            }) => {
                let outcome = if execution.status.success() {
                    "Finished"
                } else {
                    "Failed"
                };
                let target = Target {
                    operation: Operation::Run,
                    puzzle,
                    part,
                };
                self.store_run(target, Ok(execution), attempt, input_account);
                self.focus_run(target, focus);
                if let Some(data) = &mut self.data {
                    if let Some(local) = local {
                        data.local = local;
                    }
                    if let Some(account) = account {
                        data.account = account;
                    }
                }
                warning.unwrap_or_else(|| format!("{outcome} {} / Day {:02}", puzzle.0, puzzle.1))
            }
            Ok(
                update @ (Update::BenchmarkHistoryLoaded { .. }
                | Update::BenchmarkPhase(_)
                | Update::Benchmarked { .. }
                | Update::BenchmarkCancelled
                | Update::BenchmarkFailed(_)),
            ) => self.apply_benchmark_update(update),
            Ok(Update::Tested {
                puzzle,
                part,
                report,
            }) => self.apply_test_report(puzzle, part, report, focus),
            Ok(Update::Synced(account, notice)) => {
                if let Some(data) = &mut self.data {
                    data.account = account;
                }
                notice
            }
            Ok(Update::Submission(reply)) => self.apply_submission(reply),
            Ok(Update::Notice(notice)) => self.theme.chrome(notice).into_owned(),
            Ok(Update::Cancelled) => self.theme.chrome("Cancelled · R Retry").into_owned(),
            Ok(Update::Failed { target, error }) => {
                self.apply_failure(target, error, focus, attempt)
            }
            Err(error) => error,
        };
        self.refresh_days(previous);
        self.invalidate_prefill(None);
    }

    fn record_cancellation(&mut self, target: Target, attempt: Option<u64>) {
        if target.operation == Operation::Run {
            self.store_run(target, Err(RunIssue::Cancelled), attempt, None);
        } else {
            self.record(target, Outcome::Cancelled);
        }
    }

    fn store_run(
        &mut self,
        target: Target,
        mut result: Result<RunExecution, RunIssue>,
        attempt: Option<u64>,
        input_account: Option<u64>,
    ) {
        self.invalidate_prefill(Some(target));
        let Target { puzzle, part, .. } = target;
        let outcome = match &result {
            Ok(run) => run_outcome(run),
            Err(RunIssue::Failed(_)) => Outcome::RunFailed,
            Err(RunIssue::Cancelled) => Outcome::Cancelled,
        };
        let parts = part.as_ref().map_or(&[1, 2][..], std::slice::from_ref);
        // Check the whole, validated run before moving out the part result.
        let eligible_for_prefill = |number| {
            let Ok(run) = &result else {
                return false;
            };
            PuzzlePart::new(puzzle.0, puzzle.1, number)
                .is_ok_and(|target| answer_from_run(run, target).is_ok())
        };
        let eligible = [eligible_for_prefill(1), eligible_for_prefill(2)];
        for &number in parts {
            let day = result
                .as_ref()
                .ok()
                .and_then(|run| run.progress_report.as_ref()?.days.first());
            let status = day
                .and_then(|day| day.parts.iter().find(|part| part.part == number))
                .map(|part| part.status);
            let last = match status {
                Some(PartStatus::Succeeded) => Outcome::RanOk,
                Some(PartStatus::Panicked) => Outcome::Panicked,
                None if outcome == Outcome::RanOk => Outcome::RunFailed,
                None => outcome,
            };
            let card = self.cards.entry((puzzle, number)).or_insert(Card {
                selection: part,
                last,
                success: None,
            });
            card.selection = part;
            card.last = last;
            if last == Outcome::RanOk
                && let Ok(run) = &mut result
            {
                let execution = run
                    .execution_report
                    .as_mut()
                    .and_then(|report| report.days.first_mut())
                    .and_then(|day| {
                        let index = day.parts.iter().position(|part| part.part == number)?;
                        Some(day.parts.remove(index))
                    });
                card.success = Some(PartSuccess {
                    selection: part,
                    attempt,
                    execution,
                    input_account,
                    eligible_for_prefill: eligible[usize::from(number == 2)],
                });
            }
        }
        let result = result.map(|run| RunReport {
            status: run.status,
            diagnostics: run.diagnostics,
            progress: run.progress_report,
            has_timings: run.execution_report.is_some(),
        });
        self.runs.insert(
            (puzzle, part),
            RunAttempt {
                id: attempt,
                outcome,
                result,
            },
        );
        self.recent.insert(puzzle, part);
        self.record(target, outcome);
    }

    pub fn run_part(
        &self,
        puzzle: Puzzle,
        part: u8,
        selection: Option<Selection>,
    ) -> Option<(&PartSuccess, bool)> {
        let card = self.cards.get(&(puzzle, part))?;
        let success = card.success.as_ref()?;
        let shown = selection.unwrap_or(card.selection);
        let attempt = self.runs.get(&(puzzle, shown))?;
        let stale = card.last != Outcome::RanOk
            || shown != success.selection
            || attempt.id != success.attempt;
        Some((success, stale))
    }

    pub fn prefill(
        &self,
        puzzle: Puzzle,
        part: u8,
        selection: Option<Selection>,
    ) -> Option<(Answer, u64)> {
        let (success, stale) = self.run_part(puzzle, part, selection)?;
        if stale || !success.eligible_for_prefill {
            return None;
        }
        Some((Answer::new(success.answer()?).ok()?, success.input_account?))
    }

    fn focus_run(&mut self, target: Target, focus: bool) {
        let Target { puzzle, part, .. } = target;
        if matches!(self.result_view, Some(ResultView::Run(shown, selection))
            if (shown, selection) == (puzzle, part))
            // Success updates the workspace in place; only failures take over the screen.
            || (focus
                && self.runs.get(&(puzzle, part)).is_some_and(|run| run.outcome != Outcome::RanOk)
                && self.puzzle() == Some(puzzle)
                && !self.is_dashboard()
                && !self.show_help
                && !self.benchmark.open
                && self.result_view.is_none())
        {
            self.show_result(ResultView::Run(puzzle, part));
        }
    }

    fn apply_loaded(&mut self, data: ProjectData) -> String {
        self.registry_diagnostics = None;
        if matches!(self.result_view, Some(ResultView::Registry)) {
            self.result_view = None;
        }
        let notice = data.warning.clone().unwrap_or_else(|| {
            if data.registered.is_empty() {
                "No registered solvers yet. Select an unlocked day and press n.".into()
            } else {
                "Project loaded".into()
            }
        });
        self.data = Some(data);
        self.dashboard_warning_scroll.set(0);
        notice
    }

    fn apply_test_report(
        &mut self,
        puzzle: Puzzle,
        part: Option<u8>,
        report: TestReport,
        focus: bool,
    ) -> String {
        let notice = report.summary();
        let target = Target {
            operation: Operation::Test,
            puzzle,
            part,
        };
        self.failures.remove(&target);
        self.record(
            target,
            if report.is_success() {
                Outcome::TestsPassed
            } else {
                Outcome::TestsFailed
            },
        );
        self.tests.insert((puzzle, part), report);
        if focus
            || matches!(self.result_view, Some(ResultView::Failure(target)) if
            target.operation == Operation::Test && (target.puzzle, target.part) == (puzzle, part))
        {
            self.show_result(ResultView::Test(puzzle, part));
        }
        notice
    }

    fn apply_failure(
        &mut self,
        target: Target,
        error: String,
        focus: bool,
        attempt: Option<u64>,
    ) -> String {
        if target.operation == Operation::Run {
            self.store_run(target, Err(RunIssue::Failed(error)), attempt, None);
            if matches!(self.result_view, Some(ResultView::Run(puzzle, part))
                if (puzzle, part) == (target.puzzle, target.part))
                || (focus && self.result_view.is_none() && !self.show_help && !self.benchmark.open)
            {
                self.show_result(ResultView::Run(target.puzzle, target.part));
            }
            return self
                .theme
                .chrome("Run failed · R Retry · d Diagnostics")
                .into_owned();
        }
        self.tests.remove(&(target.puzzle, target.part));
        let viewing = matches!(
            self.result_view,
            Some(ResultView::Test(shown, shown_part)) if (shown, shown_part) == (target.puzzle, target.part)
        );
        self.failures.insert(target, error);
        self.record(target, Outcome::TestsFailed);
        if viewing
            || (focus && self.result_view.is_none() && !self.show_help && !self.benchmark.open)
        {
            self.show_result(ResultView::Failure(target));
        }
        self.theme
            .chrome("Test failed · R Retry · d Diagnostics")
            .into_owned()
    }

    fn apply_benchmark_update(&mut self, update: Update) -> String {
        match update {
            Update::BenchmarkHistoryLoaded {
                page,
                warning,
                append,
            } => {
                let count = page.records.len();
                self.benchmark
                    .apply_history_page(page, warning.clone(), append);
                warning.unwrap_or_else(|| {
                    format!(
                        "Loaded {count} benchmark record{}",
                        if count == 1 { "" } else { "s" }
                    )
                })
            }
            Update::BenchmarkPhase(_) => String::new(),
            Update::Benchmarked {
                puzzle,
                profile,
                recorded,
                saved,
                history: (page, warning),
            } => {
                // Results shows the trend and records before any history tab was opened.
                if !self.benchmark.window.loaded {
                    self.benchmark.apply_history_page(page, warning, false);
                }
                let success = recorded.execution.is_success();
                let view = BenchmarkResultView::from_recorded(puzzle, profile, &recorded);
                self.benchmark.apply_completed(view, saved.map(|b| *b));
                if success {
                    format!("Benchmark finished for {} / Day {:02}", puzzle.0, puzzle.1)
                } else {
                    format!(
                        "Benchmark completed with failures for {} / Day {:02}",
                        puzzle.0, puzzle.1
                    )
                }
            }
            Update::BenchmarkCancelled => {
                self.benchmark.apply_cancelled();
                "Cancelled".into()
            }
            Update::BenchmarkFailed(error) => {
                self.benchmark.apply_failed(error.clone());
                error
            }
            _ => unreachable!("non-benchmark update"),
        }
    }

    pub fn account(&self) -> Option<&Account> {
        self.data.as_ref().map(|data| &data.account)
    }
}

fn run_outcome(run: &RunExecution) -> Outcome {
    let panicked = run.progress_report.as_ref().is_some_and(|report| {
        report.days.iter().any(|day| {
            day.day_error == Some(DayFailure::Panic)
                || day
                    .parts
                    .iter()
                    .any(|part| part.status == PartStatus::Panicked)
        })
    });
    if panicked {
        Outcome::Panicked
    } else if run.status.success() {
        Outcome::RanOk
    } else {
        Outcome::RunFailed
    }
}

fn move_selection(state: &mut ListState, key: KeyCode, last: usize) -> bool {
    let index = state.selected().unwrap_or_default();
    let next = if key == KeyCode::Up {
        index.saturating_sub(1)
    } else {
        (index + 1).min(last)
    };
    state.select(Some(next));
    next != index
}
