use std::collections::BTreeMap;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::widgets::ListState;

use crate::application::{
    progress::{
        DayAvailability, ProgressDay, SolverRegistration, current_edition_year, edition_progress,
    },
    run::RunExecution,
    testing::TestReport,
};

use super::work::{Account, ProjectData, Request, Update};

pub(super) type Puzzle = (usize, usize);

const DEMO_DAYS: &[(usize, &[usize])] = &[(2025, &[1, 2, 4, 5]), (2026, &[1, 3, 7, 8, 12])];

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

#[derive(Clone, Copy)]
pub(super) enum ResultView {
    Run(Puzzle),
    Test(Puzzle, Option<u8>),
    Registry,
}

pub(super) struct Picker {
    pub demo: bool,
    screen: Screen,
    pub last_run: Option<(Puzzle, Option<u8>)>,
    pub result_view: Option<ResultView>,
    pub result_scroll: u16,
    pub registry_diagnostics: Option<String>,
    pub year: usize,
    pub days: Vec<ProgressDay>,
    pub day: ListState,
    pub part: ListState,
    pub panel: Panel,
    pub show_help: bool,
    pub confirm_create: bool,
    pub notice: String,
    pub data: Option<ProjectData>,
    pub recent: BTreeMap<Puzzle, RunExecution>,
    pub tests: BTreeMap<(Puzzle, Option<u8>), TestReport>,
}

impl Picker {
    pub fn new(demo: bool) -> Self {
        let year = if demo {
            DEMO_DAYS.last().expect("demo editions are nonempty").0
        } else {
            current_edition_year()
        };
        let mut picker = Self {
            demo,
            screen: if demo {
                Screen::Puzzles
            } else {
                Screen::Dashboard
            },
            last_run: None,
            result_view: None,
            result_scroll: 0,
            registry_diagnostics: None,
            year,
            days: Vec::new(),
            day: ListState::default(),
            part: ListState::default().with_selected(Some(0)),
            panel: Panel::Days,
            show_help: false,
            confirm_create: false,
            notice: String::new(),
            data: None,
            recent: BTreeMap::new(),
            tests: BTreeMap::new(),
        };
        if demo {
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

    pub fn handle_key(&mut self, key: KeyEvent, busy: bool) -> Option<Request> {
        let arrow = matches!(
            key.code,
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down
        );
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            || !(key.kind == KeyEventKind::Press
                || (key.kind == KeyEventKind::Repeat && arrow && !self.confirm_create))
        {
            return None;
        }
        if self.show_help {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('?')) {
                self.show_help = false;
            }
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

        let code = key.code;
        if self.result_view.is_some() {
            return self.handle_result_key(code, busy);
        }
        if code == KeyCode::Tab {
            self.screen = match self.screen {
                Screen::Dashboard => Screen::Puzzles,
                Screen::Puzzles => Screen::Dashboard,
            };
            return None;
        }
        if self.is_dashboard() {
            return self.handle_dashboard_key(code, busy);
        }
        match (self.panel, code) {
            (_, KeyCode::Char('?')) => self.show_help = true,
            (Panel::Days, KeyCode::Enter) if self.selected().is_some() => {
                self.panel = Panel::Parts;
            }
            (Panel::Parts, KeyCode::Esc) => self.panel = Panel::Days,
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

    pub fn copy_target(&self, code: KeyCode) -> Option<(u8, &str)> {
        let ResultView::Run(puzzle) = self.result_view? else {
            return None;
        };
        if self.show_help {
            return None;
        }
        let day = self
            .recent
            .get(&puzzle)?
            .execution_report
            .as_ref()?
            .days
            .first()?;
        let answer_for = |part| {
            let answer = day
                .parts
                .iter()
                .find(|candidate| candidate.part == part)?
                .answer
                .as_deref()
                .filter(|answer| !answer.is_empty())?;
            Some((part, answer))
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
        self.notice = if copied {
            format!("Copied part {part} answer")
        } else {
            "Clipboard unavailable. Select the answer text to copy it.".into()
        };
    }

    fn handle_result_key(&mut self, code: KeyCode, busy: bool) -> Option<Request> {
        match code {
            KeyCode::Esc => self.result_view = None,
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Up => self.result_scroll = self.result_scroll.saturating_sub(1),
            KeyCode::Down => self.result_scroll = self.result_scroll.saturating_add(1),
            KeyCode::PageUp => self.result_scroll = self.result_scroll.saturating_sub(8),
            KeyCode::PageDown => self.result_scroll = self.result_scroll.saturating_add(8),
            KeyCode::Char('R') if !busy => {
                if let Some(ResultView::Test(puzzle, part)) = self.result_view {
                    self.result_view = None;
                    return Some(Request::Test(puzzle, part));
                }
                return self.rerun();
            }
            _ => {}
        }
        None
    }

    fn handle_dashboard_key(&mut self, code: KeyCode, busy: bool) -> Option<Request> {
        match code {
            KeyCode::Enter => self.screen = Screen::Puzzles,
            KeyCode::Char('t') if !self.demo => {
                if let Some((year, day)) = self.latest_current_puzzle() {
                    self.year = year;
                    self.refresh_days(Some(day));
                    self.panel = Panel::Days;
                    self.screen = Screen::Puzzles;
                }
            }
            KeyCode::Char('d') => self.open_result(self.last_run.map(|(puzzle, _)| puzzle)),
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Char('s') if self.data.is_some() && !busy => {
                return Some(Request::Sync(current_edition_year()));
            }
            KeyCode::Char('R') if !busy => return self.rerun(),
            KeyCode::Char('u') if !self.demo && !busy => return Some(Request::Load),
            _ => {}
        }
        None
    }

    pub fn started(&mut self, request: Request) {
        if let Request::Run(puzzle, part) = request {
            self.last_run = Some((puzzle, part));
        }
    }

    fn rerun(&mut self) -> Option<Request> {
        let (puzzle, part) = self.last_run?;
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
        Some(Request::Run(puzzle, part))
    }

    fn open_result(&mut self, puzzle: Option<Puzzle>) {
        let view = puzzle
            .filter(|puzzle| self.recent.contains_key(puzzle))
            .map(ResultView::Run)
            .or_else(|| {
                self.registry_diagnostics
                    .as_ref()
                    .map(|_| ResultView::Registry)
            });
        if let Some(view) = view {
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
            KeyCode::Char('R') => self.rerun(),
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
            (DEMO_DAYS[0].0, DEMO_DAYS[DEMO_DAYS.len() - 1].0)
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
            self.refresh_days(previous);
            self.part.select(Some(0));
        }
    }

    pub fn days_for(&self, year: usize) -> Vec<ProgressDay> {
        if self.demo {
            DEMO_DAYS
                .iter()
                .find(|(edition, _)| *edition == year)
                .into_iter()
                .flat_map(|(_, days)| days.iter())
                .map(|&day| ProgressDay {
                    day,
                    availability: DayAvailability::Unlocked,
                    registration: SolverRegistration::Registered,
                    part_one: Some(crate::application::run::PartStatus::Succeeded),
                    part_two: None,
                })
                .collect()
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
        let previous = self.selected().map(|day| day.day);
        self.notice = match result {
            Ok(Update::Loaded(data)) => {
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
                notice
            }
            Ok(Update::RegistryFailed(stderr)) => {
                self.registry_diagnostics = Some(stderr);
                if self.result_view.is_none() && !self.show_help {
                    self.show_result(ResultView::Registry);
                }
                "Registry could not load · d Diagnostics · u Reload".into()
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
                execution,
                local,
                account,
                warning,
            }) => {
                let outcome = if execution.status.success() {
                    "Finished"
                } else {
                    "Failed"
                };
                self.recent.insert(puzzle, execution);
                if self.puzzle() == Some(puzzle)
                    && !self.is_dashboard()
                    && !self.show_help
                    && self.result_view.is_none()
                {
                    self.show_result(ResultView::Run(puzzle));
                }
                if let Some(data) = &mut self.data {
                    if let Some(local) = local {
                        data.local = local;
                    }
                    data.account = account;
                }
                warning.unwrap_or_else(|| format!("{outcome} {} / Day {:02}", puzzle.0, puzzle.1))
            }
            Ok(Update::Tested {
                puzzle,
                part,
                report,
            }) => {
                let notice = report.summary();
                self.tests.insert((puzzle, part), report);
                self.show_result(ResultView::Test(puzzle, part));
                notice
            }
            Ok(Update::Synced(account, notice)) => {
                if let Some(data) = &mut self.data {
                    data.account = account;
                }
                notice
            }
            Ok(Update::Notice(notice)) => notice.into(),
            Ok(Update::Cancelled) => "Cancelled".into(),
            Err(error) => error,
        };
        self.refresh_days(previous);
    }

    pub fn account(&self) -> Option<&Account> {
        self.data.as_ref().map(|data| &data.account)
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
