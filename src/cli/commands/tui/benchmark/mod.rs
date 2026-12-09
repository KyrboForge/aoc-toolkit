pub(crate) mod compare;
pub(crate) mod config;
pub(crate) mod demo;
pub(crate) mod format;
pub(crate) mod history;
mod results;
pub(crate) mod trend;
pub(crate) mod view;

#[cfg(test)]
mod tests;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

#[cfg(test)]
use crate::application::benchmark::BenchmarkExecution;
use crate::application::benchmark::{
    BenchmarkDayOutcome, BenchmarkPartOutcome, BenchmarkPhase, BenchmarkSummary,
};
use crate::application::benchmark_history::{
    NotRecordedReason, RecordMode, RecordedBenchmark, RecordingOutcome, SkipReason,
};
use crate::benchmark::history::{
    BenchmarkRecord, HistoryCursor, HistoryPage, HistoryWarning, PartBaselineResult, RunId,
};
use crate::benchmark::{BenchmarkFailure, Statistics};
use crate::cli::commands::tui::picker::Puzzle;

use compare::CompareViewState;
use config::{BenchmarkConfigForm, ConfigField, PartChoice, RunFocus};
use history::HistoryViewState;
use trend::TrendViewState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BenchmarkTaskRequest {
    pub puzzle: Puzzle,
    pub part: Option<u8>,
    pub iterations: u32,
    pub warmup: u32,
    pub record: RecordMode,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BenchmarkTab {
    #[default]
    Run,
    History,
    Compare,
    Trend,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecordingStatusView {
    Saved { run_id: RunId },
    Skipped(SkipReason),
    NotRecorded(NotRecordedReason),
    Failed(String),
    DemoNotPersisted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BenchmarkPartOutcomeView {
    Completed {
        parse: Statistics,
        execute: Statistics,
    },
    Failed(BenchmarkFailure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BenchmarkPartView {
    pub part: u8,
    pub outcome: BenchmarkPartOutcomeView,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BenchmarkDayView {
    pub year: u16,
    pub day: u8,
    pub parts: Vec<BenchmarkPartView>,
    pub input_failure: Option<BenchmarkFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BenchmarkResultView {
    pub puzzle: Puzzle,
    pub iterations: u32,
    pub warmup: u32,
    pub profile: String,
    pub days: Vec<BenchmarkDayView>,
    pub summary: BenchmarkSummary,
    pub recording: RecordingStatusView,
    pub comparison: Option<Vec<PartBaselineResult>>,
    pub diagnostics: String,
}

impl BenchmarkResultView {
    pub(crate) fn from_recorded(
        puzzle: Puzzle,
        profile: String,
        recorded: &RecordedBenchmark,
    ) -> Self {
        let execution = &recorded.execution;
        let days = execution
            .days
            .iter()
            .map(|day| match &day.outcome {
                BenchmarkDayOutcome::Measured { parts } => BenchmarkDayView {
                    year: day.year,
                    day: day.day,
                    parts: parts
                        .iter()
                        .map(|part| BenchmarkPartView {
                            part: part.part,
                            outcome: match part.outcome {
                                BenchmarkPartOutcome::Completed { parse, execute } => {
                                    BenchmarkPartOutcomeView::Completed { parse, execute }
                                }
                                BenchmarkPartOutcome::Failed(failure) => {
                                    BenchmarkPartOutcomeView::Failed(failure)
                                }
                            },
                        })
                        .collect(),
                    input_failure: None,
                },
                BenchmarkDayOutcome::InputFailed { parts, failure } => BenchmarkDayView {
                    year: day.year,
                    day: day.day,
                    parts: parts
                        .iter()
                        .map(|&p| BenchmarkPartView {
                            part: p,
                            outcome: BenchmarkPartOutcomeView::Failed(*failure),
                        })
                        .collect(),
                    input_failure: Some(*failure),
                },
            })
            .collect();

        let recording = match &recorded.recording {
            RecordingOutcome::Saved { run_id, .. } => RecordingStatusView::Saved {
                run_id: run_id.clone(),
            },
            RecordingOutcome::Skipped(reason) => RecordingStatusView::Skipped(*reason),
            RecordingOutcome::NotRecorded(reason) => RecordingStatusView::NotRecorded(*reason),
            RecordingOutcome::Failed(err) => {
                RecordingStatusView::Failed(format::format_store_error_safe(err))
            }
        };

        Self {
            puzzle,
            iterations: execution.options.iterations(),
            warmup: execution.options.warmup(),
            profile,
            days,
            summary: execution.summary(),
            recording,
            comparison: recorded.comparison.clone(),
            diagnostics: sanitize_diagnostics(&execution.diagnostics),
        }
    }

    #[cfg(test)]
    pub(crate) fn from_execution_for_test(
        puzzle: Puzzle,
        execution: &BenchmarkExecution,
        recording: RecordingStatusView,
        comparison: Option<Vec<PartBaselineResult>>,
    ) -> Self {
        let recorded = RecordedBenchmark {
            execution: BenchmarkExecution {
                options: execution.options,
                status: execution.status,
                days: execution
                    .days
                    .iter()
                    .map(|d| crate::application::benchmark::BenchmarkDayResult {
                        year: d.year,
                        day: d.day,
                        outcome: match &d.outcome {
                            BenchmarkDayOutcome::Measured { parts } => {
                                BenchmarkDayOutcome::Measured {
                                    parts: parts
                                        .iter()
                                        .map(|p| {
                                            crate::application::benchmark::BenchmarkPartResult {
                                                part: p.part,
                                                outcome: match p.outcome {
                                                    BenchmarkPartOutcome::Completed {
                                                        parse,
                                                        execute,
                                                    } => BenchmarkPartOutcome::Completed {
                                                        parse,
                                                        execute,
                                                    },
                                                    BenchmarkPartOutcome::Failed(f) => {
                                                        BenchmarkPartOutcome::Failed(f)
                                                    }
                                                },
                                            }
                                        })
                                        .collect(),
                                }
                            }
                            BenchmarkDayOutcome::InputFailed { parts, failure } => {
                                BenchmarkDayOutcome::InputFailed {
                                    parts: parts.clone(),
                                    failure: *failure,
                                }
                            }
                        },
                    })
                    .collect(),
                diagnostics: execution.diagnostics.clone(),
            },
            recording: RecordingOutcome::Skipped(SkipReason::NoHistory),
            comparison,
        };
        let mut view = Self::from_recorded(puzzle, "release".into(), &recorded);
        view.recording = recording;
        view
    }
}

fn sanitize_diagnostics(diagnostics: &str) -> String {
    diagnostics
        .lines()
        .map(format::sanitize_single_line)
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InFlightBenchmark {
    pub puzzle: Puzzle,
    pub part: Option<u8>,
    pub iterations: u32,
    pub warmup: u32,
    pub phase: Option<BenchmarkPhase>,
    pub cancelling: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunOutcomeBanner {
    Completed,
    Cancelled,
    Failed(String),
}

pub(crate) enum WorkspaceAction {
    None,
    Notice(std::borrow::Cow<'static, str>),
    StartReal(BenchmarkTaskRequest),
    /// Load a history page: the first when `None`, otherwise the page after the cursor.
    LoadHistory(Option<HistoryCursor>),
    CancelRunning,
    CloseWorkspace,
    OpenHelp,
}

/// How much of the on-disk history the workspace currently holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HistoryWindow {
    /// A load was requested (possibly still running).
    pub requested: bool,
    /// The first page arrived (or the load failed); views may draw `records`.
    pub loaded: bool,
    /// Cursor for the next older page; `None` when everything was loaded.
    pub next: Option<HistoryCursor>,
    /// The last page stopped at the scan bound rather than the page size.
    pub scan_limited: bool,
}

pub(crate) struct BenchmarkWorkspace {
    pub open: bool,
    pub demo: bool,
    pub puzzle: Option<Puzzle>,
    pub tab: BenchmarkTab,
    pub config: BenchmarkConfigForm,
    pub run_focus: RunFocus,
    pub in_flight: Option<InFlightBenchmark>,
    pub last_config: Option<BenchmarkTaskRequest>,
    pub last_result: Option<BenchmarkResultView>,
    pub last_outcome_banner: Option<RunOutcomeBanner>,
    pub result_details: bool,
    pub result_scroll: u16,
    pub records: Vec<BenchmarkRecord>,
    pub warnings: Vec<HistoryWarning>,
    pub history_error: Option<String>,
    pub window: HistoryWindow,
    pub warnings_modal: Option<u16>,
    pub history: HistoryViewState,
    pub compare: CompareViewState,
    pub trend: TrendViewState,
    demo_run_seq: u32,
}

impl BenchmarkWorkspace {
    pub(crate) fn new(demo: bool) -> Self {
        Self {
            open: false,
            demo,
            puzzle: None,
            tab: BenchmarkTab::Run,
            config: BenchmarkConfigForm::default(),
            run_focus: RunFocus::Part,
            in_flight: None,
            last_config: None,
            last_result: None,
            last_outcome_banner: None,
            result_details: false,
            result_scroll: 0,
            records: Vec::new(),
            warnings: Vec::new(),
            history_error: None,
            window: HistoryWindow::default(),
            warnings_modal: None,
            history: HistoryViewState::default(),
            compare: CompareViewState::default(),
            trend: TrendViewState::default(),
            demo_run_seq: 0,
        }
    }

    pub(crate) fn init_demo(&mut self) {
        self.demo = true;
        self.records = demo::build_demo_records();
        self.warnings.clear();
        self.history_error = None;
        self.window = HistoryWindow {
            requested: true,
            loaded: true,
            ..HistoryWindow::default()
        };
    }

    pub(crate) fn open_for(&mut self, puzzle: Puzzle, part_hint: Option<u8>) {
        let same_puzzle = self.puzzle == Some(puzzle);
        self.open = true;
        self.puzzle = Some(puzzle);
        self.tab = BenchmarkTab::Run;
        self.warnings_modal = None;
        self.config.editing = None;
        if let Some(hint) = part_hint {
            self.config.part = PartChoice::from_part_hint(Some(hint));
        } else if !same_puzzle {
            self.config.part = PartChoice::Both;
        }
        if !same_puzzle {
            self.run_focus = RunFocus::Part;
            self.result_details = false;
            self.result_scroll = 0;
            self.last_result = None;
            self.last_outcome_banner = None;
            self.history.list_state.select(None);
            self.history.selected_baseline = None;
            self.compare.reset_pair();
            self.trend.scroll = 0;
        }
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
        self.warnings_modal = None;
        self.config.editing = None;
    }

    pub(super) fn paste_text(&mut self, text: &str) {
        if !self.open || self.warnings_modal.is_some() || self.in_flight.is_some() {
            return;
        }
        let editing = self.config.editing;
        let field = editing.or_else(|| {
            (self.tab == BenchmarkTab::Run)
                .then(|| self.run_focus.field())
                .flatten()
        });
        if let Some(field) = field {
            for ch in text
                .chars()
                .filter(|ch| !ch.is_control() && (editing.is_some() || ch.is_ascii_digit()))
            {
                self.config.push_char(field, ch);
            }
        }
    }

    pub(crate) fn is_editing(&self) -> bool {
        self.open && self.config.editing.is_some()
    }

    /// Applies a loaded page: the first page replaces the window, later pages append.
    pub(crate) fn apply_history_page(
        &mut self,
        page: HistoryPage,
        error: Option<String>,
        append: bool,
    ) {
        if self.demo {
            return;
        }
        let HistoryPage {
            records,
            warnings,
            next,
            truncated,
            ..
        } = page;
        if append {
            for stored in records {
                if !self
                    .records
                    .iter()
                    .any(|r| r.run_id == stored.record.run_id)
                {
                    self.records.push(stored.record);
                }
            }
            self.warnings.extend(warnings);
        } else {
            self.records = records.into_iter().map(|s| s.record).collect();
            self.warnings = warnings;
        }
        self.records.sort_by(|lhs, rhs| rhs.cmp_chronological(lhs));
        self.history_error = error;
        self.window = HistoryWindow {
            requested: true,
            loaded: true,
            next,
            scan_limited: truncated.is_some(),
        };
    }

    /// Requests the first history page the first time a history-backed tab opens.
    fn open_tab(&mut self, tab: BenchmarkTab, task_busy: bool) -> WorkspaceAction {
        self.tab = tab;
        if tab != BenchmarkTab::Run && !self.demo && !self.window.requested && !task_busy {
            self.window.requested = true;
            return WorkspaceAction::LoadHistory(None);
        }
        WorkspaceAction::None
    }

    pub(crate) fn mark_started(&mut self, request: BenchmarkTaskRequest) {
        self.puzzle = Some(request.puzzle);
        self.last_config = Some(request);
        self.last_outcome_banner = None;
        self.result_scroll = 0;
        self.in_flight = Some(InFlightBenchmark {
            puzzle: request.puzzle,
            part: request.part,
            iterations: request.iterations,
            warmup: request.warmup,
            phase: None,
            cancelling: false,
        });
    }

    pub(crate) fn mark_cancelling(&mut self) {
        if let Some(in_flight) = &mut self.in_flight {
            in_flight.cancelling = true;
        }
    }

    pub(crate) fn apply_phase(&mut self, phase: BenchmarkPhase) {
        if let Some(in_flight) = &mut self.in_flight {
            in_flight.phase = Some(phase);
        }
    }

    pub(crate) fn apply_completed(
        &mut self,
        result: BenchmarkResultView,
        saved: Option<BenchmarkRecord>,
    ) {
        self.in_flight = None;
        self.last_outcome_banner = Some(RunOutcomeBanner::Completed);
        self.last_result = Some(result);
        self.result_details = false;
        self.result_scroll = 0;
        // Only extend a window that exists; otherwise the first open reads it from disk.
        if let Some(record) = saved
            && !self.demo
            && self.window.loaded
            && !self.records.iter().any(|r| r.run_id == record.run_id)
        {
            self.records.push(record);
            self.records.sort_by(|lhs, rhs| rhs.cmp_chronological(lhs));
        }
    }

    pub(crate) fn apply_cancelled(&mut self) {
        self.in_flight = None;
        self.last_outcome_banner = Some(RunOutcomeBanner::Cancelled);
    }

    pub(crate) fn apply_failed(&mut self, error: String) {
        self.in_flight = None;
        self.last_outcome_banner = Some(RunOutcomeBanner::Failed(error));
    }

    pub(crate) fn handle_key(
        &mut self,
        key: KeyEvent,
        task_busy: bool,
        puzzle_runnable: bool,
        can_rerun_last: bool,
    ) -> WorkspaceAction {
        if let Some(scroll) = self.warnings_modal {
            return self.handle_warnings_key(key.code, scroll);
        }
        if let Some(field) = self.config.editing {
            return self.handle_editing_key(key, field);
        }

        if self.in_flight.is_some() {
            return self.handle_running_key(key);
        }

        if key.kind == KeyEventKind::Press && key.code == KeyCode::Char('?') {
            return WorkspaceAction::OpenHelp;
        }

        // Global workspace tab / reload / warnings keys
        match key.code {
            KeyCode::Char('b') => {
                return self.open_tab(BenchmarkTab::Run, task_busy);
            }
            KeyCode::Char('h') => {
                return self.open_tab(BenchmarkTab::History, task_busy);
            }
            KeyCode::Char('c') => {
                return self.open_tab(BenchmarkTab::Compare, task_busy);
            }
            KeyCode::Char('t') => {
                return self.open_tab(BenchmarkTab::Trend, task_busy);
            }
            KeyCode::Char('w') if !self.warnings.is_empty() => {
                self.warnings_modal = Some(0);
                return WorkspaceAction::None;
            }
            KeyCode::Char('u') if !self.demo && !task_busy => {
                self.window.requested = true;
                return WorkspaceAction::LoadHistory(None);
            }
            KeyCode::Char('m') if self.tab != BenchmarkTab::Run => {
                return self.load_more(task_busy);
            }
            KeyCode::Char('r') => {
                return self.trigger_rerun(task_busy, can_rerun_last);
            }
            _ => {}
        }

        match self.tab {
            BenchmarkTab::Run => self.handle_run_key(key.code, task_busy, puzzle_runnable),
            BenchmarkTab::History => self.handle_history_key(key.code, task_busy, puzzle_runnable),
            BenchmarkTab::Compare => self.handle_compare_key(key.code, task_busy, puzzle_runnable),
            BenchmarkTab::Trend => self.handle_trend_key(key.code, task_busy, puzzle_runnable),
        }
    }

    fn load_more(&self, task_busy: bool) -> WorkspaceAction {
        match &self.window.next {
            Some(cursor) if !self.demo && !task_busy => {
                WorkspaceAction::LoadHistory(Some(cursor.clone()))
            }
            Some(_) if !self.demo => WorkspaceAction::Notice("Wait for the running task".into()),
            _ => WorkspaceAction::Notice("All benchmark history is loaded".into()),
        }
    }

    fn handle_running_key(&mut self, key: KeyEvent) -> WorkspaceAction {
        if key.kind != KeyEventKind::Press {
            return WorkspaceAction::None;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('c' | 'x') => {
                self.mark_cancelling();
                WorkspaceAction::CancelRunning
            }
            KeyCode::Char('?') => WorkspaceAction::OpenHelp,
            KeyCode::Char('s' | 'r') | KeyCode::Enter => WorkspaceAction::Notice(
                "Benchmark already running — press Esc or c to cancel".into(),
            ),
            _ => WorkspaceAction::None,
        }
    }

    fn handle_warnings_key(&mut self, code: KeyCode, scroll: u16) -> WorkspaceAction {
        match code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('w') => {
                self.warnings_modal = None;
            }
            KeyCode::Up => self.warnings_modal = Some(scroll.saturating_sub(1)),
            KeyCode::Down => self.warnings_modal = Some(scroll.saturating_add(1)),
            KeyCode::PageUp => self.warnings_modal = Some(scroll.saturating_sub(6)),
            KeyCode::PageDown => self.warnings_modal = Some(scroll.saturating_add(6)),
            KeyCode::Char('?') => return WorkspaceAction::OpenHelp,
            _ => {}
        }
        WorkspaceAction::None
    }

    fn handle_editing_key(&mut self, key: KeyEvent, field: ConfigField) -> WorkspaceAction {
        match key.code {
            KeyCode::Esc | KeyCode::Enter => {
                self.config.editing = None;
                let _ = self.config.validate();
            }
            KeyCode::Backspace => self.config.pop_char(field),
            KeyCode::Delete => self.config.clear_field(field),
            KeyCode::Char(ch) if !ch.is_control() => self.config.push_char(field, ch),
            _ => {}
        }
        WorkspaceAction::None
    }

    fn handle_run_key(
        &mut self,
        code: KeyCode,
        task_busy: bool,
        puzzle_runnable: bool,
    ) -> WorkspaceAction {
        match code {
            KeyCode::Esc => return WorkspaceAction::CloseWorkspace,
            KeyCode::Backspace => {
                if let Some(field) = self.run_focus.field() {
                    self.config.pop_char(field);
                } else {
                    return WorkspaceAction::CloseWorkspace;
                }
            }
            KeyCode::Delete => {
                if let Some(field) = self.run_focus.field() {
                    self.config.clear_field(field);
                }
            }
            KeyCode::Tab | KeyCode::Char('p') => {
                self.config.part = self.config.part.next();
            }
            KeyCode::BackTab => self.config.part = self.config.part.prev(),
            KeyCode::Left if self.run_focus == RunFocus::Part => {
                self.config.part = self.config.part.prev();
            }
            KeyCode::Right | KeyCode::Char(' ') if self.run_focus == RunFocus::Part => {
                self.config.part = self.config.part.next();
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')
                if self.run_focus == RunFocus::Record =>
            {
                // Demo runs are never persisted, so the setting stays fixed there.
                if !self.demo {
                    self.config.toggle_record();
                }
            }
            KeyCode::Up => self.move_run_focus_up(),
            KeyCode::Down => self.move_run_focus_down(),
            KeyCode::PageUp => self.result_scroll = self.result_scroll.saturating_sub(6),
            KeyCode::PageDown => {
                if self.last_result.is_some()
                    || matches!(self.last_outcome_banner, Some(RunOutcomeBanner::Failed(_)))
                {
                    self.result_scroll = self.result_scroll.saturating_add(6);
                }
            }
            KeyCode::Char('e') => {
                if let Some(field) = self.run_focus.field() {
                    self.config.editing = Some(field);
                } else {
                    self.run_focus = RunFocus::Iterations;
                    self.config.editing = Some(ConfigField::Iterations);
                }
            }
            KeyCode::Char(ch) if ch.is_ascii_digit() => {
                if let Some(field) = self.run_focus.field() {
                    self.config.push_char(field, ch);
                }
            }
            KeyCode::Char('d') if self.last_result.is_some() => {
                self.result_details = !self.result_details;
                self.result_scroll = 0;
                if self.result_details {
                    self.run_focus = RunFocus::Result;
                }
            }
            KeyCode::Char('s') | KeyCode::Enter => {
                return self.start_from_form(task_busy, puzzle_runnable);
            }
            _ => {}
        }
        WorkspaceAction::None
    }

    fn move_run_focus_up(&mut self) {
        match self.run_focus {
            RunFocus::Part => {}
            RunFocus::Iterations => self.run_focus = RunFocus::Part,
            RunFocus::Warmup => self.run_focus = RunFocus::Iterations,
            RunFocus::Record => self.run_focus = RunFocus::Warmup,
            RunFocus::Result => {
                if self.result_scroll > 0 {
                    self.result_scroll = self.result_scroll.saturating_sub(1);
                } else {
                    self.run_focus = RunFocus::Record;
                }
            }
        }
    }

    fn move_run_focus_down(&mut self) {
        match self.run_focus {
            RunFocus::Part => self.run_focus = RunFocus::Iterations,
            RunFocus::Iterations => self.run_focus = RunFocus::Warmup,
            RunFocus::Warmup => self.run_focus = RunFocus::Record,
            RunFocus::Record => {
                if self.last_result.is_some() {
                    self.run_focus = RunFocus::Result;
                }
            }
            RunFocus::Result => {
                self.result_scroll = self.result_scroll.saturating_add(1);
            }
        }
    }

    fn handle_history_key(
        &mut self,
        code: KeyCode,
        task_busy: bool,
        puzzle_runnable: bool,
    ) -> WorkspaceAction {
        let Some(puzzle) = self.puzzle else {
            return WorkspaceAction::None;
        };
        let filtered_ids: Vec<RunId> =
            history::filtered_records_for_puzzle(&self.records, puzzle, self.history.part_filter)
                .into_iter()
                .map(|r| r.run_id.clone())
                .collect();
        self.history.clamp_selection(filtered_ids.len());

        match code {
            KeyCode::Esc | KeyCode::Backspace => self.tab = BenchmarkTab::Run,
            KeyCode::Tab | KeyCode::Right => {
                self.history.part_filter = self.history.part_filter.next();
            }
            KeyCode::BackTab | KeyCode::Left => {
                self.history.part_filter = self.history.part_filter.prev();
            }
            KeyCode::Up => self.history.move_selection(-1, filtered_ids.len()),
            KeyCode::Down => self.history.move_selection(1, filtered_ids.len()),
            KeyCode::PageUp => self.history.move_selection(-6, filtered_ids.len()),
            KeyCode::PageDown => self.history.move_selection(6, filtered_ids.len()),
            KeyCode::Char(' ') => {
                if let Some(selected_id) = self
                    .history
                    .list_state
                    .selected()
                    .and_then(|idx| filtered_ids.get(idx))
                {
                    if self.history.selected_baseline.as_ref() == Some(selected_id) {
                        self.history.selected_baseline = None;
                    } else {
                        self.history.selected_baseline = Some(selected_id.clone());
                    }
                }
            }
            KeyCode::Enter => {
                if !history::puzzle_has_any_records(&self.records, puzzle) {
                    self.tab = BenchmarkTab::Run;
                    return self.start_from_form(task_busy, puzzle_runnable);
                }
                if let Some(target_id) = self
                    .history
                    .list_state
                    .selected()
                    .and_then(|idx| filtered_ids.get(idx))
                    .cloned()
                {
                    let baseline = self
                        .history
                        .selected_baseline
                        .clone()
                        .filter(|base| base != &target_id);
                    self.compare.set_pair(baseline, Some(target_id));
                    self.compare.part_filter = self.history.part_filter;
                    self.tab = BenchmarkTab::Compare;
                }
            }
            KeyCode::Char('s') => {
                self.tab = BenchmarkTab::Run;
                return self.start_from_form(task_busy, puzzle_runnable);
            }
            _ => {}
        }
        WorkspaceAction::None
    }

    fn handle_compare_key(
        &mut self,
        code: KeyCode,
        task_busy: bool,
        puzzle_runnable: bool,
    ) -> WorkspaceAction {
        let Some(puzzle) = self.puzzle else {
            return WorkspaceAction::None;
        };
        match code {
            KeyCode::Esc | KeyCode::Backspace => self.tab = BenchmarkTab::Run,
            KeyCode::Tab => {
                self.compare.part_filter = self.compare.part_filter.next();
                self.compare.scroll = 0;
            }
            KeyCode::BackTab => {
                self.compare.part_filter = self.compare.part_filter.prev();
                self.compare.scroll = 0;
            }
            KeyCode::Left | KeyCode::Char('[') => {
                compare::cycle_baseline(&self.records, puzzle, &mut self.compare, -1);
            }
            KeyCode::Right | KeyCode::Char(']') => {
                compare::cycle_baseline(&self.records, puzzle, &mut self.compare, 1);
            }
            KeyCode::Char('y') => {
                if let Some(resolved) =
                    compare::resolve_comparison(&self.records, puzzle, &self.compare)
                    && resolved.needs_cross_env_confirm
                {
                    self.compare.allow_incomparable = true;
                    self.compare.scroll = 0;
                }
            }
            KeyCode::Char('d') => {
                self.compare.show_details = !self.compare.show_details;
            }
            KeyCode::Up => self.compare.scroll = self.compare.scroll.saturating_sub(1),
            KeyCode::Down => self.compare.scroll = self.compare.scroll.saturating_add(1),
            KeyCode::PageUp => self.compare.scroll = self.compare.scroll.saturating_sub(6),
            KeyCode::PageDown => self.compare.scroll = self.compare.scroll.saturating_add(6),
            KeyCode::Char('s') => {
                self.tab = BenchmarkTab::Run;
                return self.start_from_form(task_busy, puzzle_runnable);
            }
            _ => {}
        }
        WorkspaceAction::None
    }

    fn handle_trend_key(
        &mut self,
        code: KeyCode,
        task_busy: bool,
        puzzle_runnable: bool,
    ) -> WorkspaceAction {
        match code {
            KeyCode::Esc | KeyCode::Backspace => self.tab = BenchmarkTab::Run,
            KeyCode::Tab => {
                self.trend.selector.cycle_next();
                self.trend.scroll = 0;
            }
            KeyCode::BackTab => {
                self.trend.selector.cycle_prev();
                self.trend.scroll = 0;
            }
            KeyCode::Char('p') => {
                self.trend.selector.toggle_part();
                self.trend.scroll = 0;
            }
            KeyCode::Left | KeyCode::Right => {
                self.trend.selector.toggle_phase();
                self.trend.scroll = 0;
            }
            KeyCode::Up => self.trend.scroll = self.trend.scroll.saturating_sub(1),
            KeyCode::Down => self.trend.scroll = self.trend.scroll.saturating_add(1),
            KeyCode::PageUp => self.trend.scroll = self.trend.scroll.saturating_sub(6),
            KeyCode::PageDown => self.trend.scroll = self.trend.scroll.saturating_add(6),
            KeyCode::Char('s') => {
                self.tab = BenchmarkTab::Run;
                return self.start_from_form(task_busy, puzzle_runnable);
            }
            _ => {}
        }
        WorkspaceAction::None
    }

    fn start_from_form(&mut self, task_busy: bool, puzzle_runnable: bool) -> WorkspaceAction {
        if self.in_flight.is_some() {
            return WorkspaceAction::Notice(
                "Benchmark already running — press Esc or c to cancel".into(),
            );
        }
        if task_busy {
            return WorkspaceAction::Notice(
                "Another task is running — wait for it to finish".into(),
            );
        }
        let Some(puzzle) = self.puzzle else {
            return WorkspaceAction::Notice("No puzzle selected".into());
        };
        if !puzzle_runnable {
            return WorkspaceAction::Notice("No runnable solver for this puzzle yet".into());
        }
        match self.config.validate() {
            Ok((part, iterations, warmup)) => {
                let req = BenchmarkTaskRequest {
                    puzzle,
                    part,
                    iterations,
                    warmup,
                    record: self.config.record,
                };
                self.start_validated(req)
            }
            Err(invalid_field) => {
                self.run_focus = match invalid_field {
                    ConfigField::Iterations => RunFocus::Iterations,
                    ConfigField::Warmup => RunFocus::Warmup,
                };
                WorkspaceAction::Notice("Fix invalid benchmark configuration first".into())
            }
        }
    }

    fn trigger_rerun(&mut self, task_busy: bool, can_rerun_last: bool) -> WorkspaceAction {
        if self.in_flight.is_some() {
            return WorkspaceAction::Notice(
                "Benchmark already running — press Esc or c to cancel".into(),
            );
        }
        if task_busy {
            return WorkspaceAction::Notice(
                "Another task is running — wait for it to finish".into(),
            );
        }
        let Some(last) = self.last_config else {
            return WorkspaceAction::Notice("No previous benchmark run to rerun".into());
        };
        if !can_rerun_last {
            return WorkspaceAction::Notice("No runnable solver for the previous puzzle".into());
        }
        self.puzzle = Some(last.puzzle);
        self.tab = BenchmarkTab::Run;
        self.config
            .apply_values(last.part, last.iterations, last.warmup, last.record);
        self.start_validated(last)
    }

    fn start_validated(&mut self, req: BenchmarkTaskRequest) -> WorkspaceAction {
        if self.demo {
            self.last_config = Some(req);
            self.demo_run_seq = self.demo_run_seq.wrapping_add(1);
            let result = demo::synthesize_demo_result(
                req.puzzle,
                req.part,
                req.iterations,
                req.warmup,
                self.demo_run_seq,
                &self.records,
            );
            self.last_outcome_banner = Some(RunOutcomeBanner::Completed);
            self.last_result = Some(result);
            self.result_details = false;
            self.result_scroll = 0;
            return WorkspaceAction::Notice(
                format!(
                    "Demo benchmark finished: {} / Day {:02}",
                    req.puzzle.0, req.puzzle.1
                )
                .into(),
            );
        }
        WorkspaceAction::StartReal(req)
    }
}
