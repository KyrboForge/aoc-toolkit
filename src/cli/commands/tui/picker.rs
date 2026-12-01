use std::collections::BTreeMap;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::widgets::ListState;

use crate::application::{
    progress::{
        DayAvailability, ProgressDay, SolverRegistration, current_edition_year, edition_progress,
    },
    run::RunExecution,
};

use super::work::{Account, ProjectData, Request, Update};

pub(super) type Puzzle = (usize, usize);

const DEMO_DAYS: &[(usize, &[usize])] = &[(2025, &[1, 2, 4, 5]), (2026, &[1, 3, 7, 8, 12])];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Panel {
    Days,
    Parts,
}

pub(super) struct Picker {
    pub demo: bool,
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
        };
        if demo {
            picker.refresh_days(None);
        }
        picker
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

    fn action(&mut self, code: KeyCode) -> Option<Request> {
        match code {
            KeyCode::Char('u') if !self.demo => Some(Request::Load),
            KeyCode::Char('s') if self.data.is_some() => Some(Request::Sync(self.year)),
            KeyCode::Char('o') if self.openable() => self.puzzle().map(Request::Open),
            KeyCode::Char('n') if self.creatable() => {
                self.confirm_create = true;
                None
            }
            KeyCode::Char('r') | KeyCode::Enter if self.runnable() => {
                let part = match self.panel {
                    Panel::Days => None,
                    Panel::Parts => Some(if self.part.selected() == Some(1) {
                        2
                    } else {
                        1
                    }),
                };
                self.puzzle().map(|puzzle| Request::Run(puzzle, part))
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

    fn refresh_days(&mut self, previous: Option<usize>) {
        self.days = if self.demo {
            DEMO_DAYS
                .iter()
                .find(|(year, _)| *year == self.year)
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
                .range((self.year, 0)..=(self.year, usize::MAX))
                .copied()
                .collect();
            edition_progress(self.year, Some(&registered), &data.local)
        } else {
            Vec::new()
        };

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
                if let Some(data) = &mut self.data {
                    if let Some(local) = local {
                        data.local = local;
                    }
                    data.account = account;
                }
                warning.unwrap_or_else(|| format!("{outcome} {} / Day {:02}", puzzle.0, puzzle.1))
            }
            Ok(Update::Synced(account, notice)) => {
                if let Some(data) = &mut self.data {
                    data.account = account;
                }
                notice.into()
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
