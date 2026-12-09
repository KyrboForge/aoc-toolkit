//! Answer submission and local submission history. Send and release jobs require
//! the code shown in their review. The session never leaves the worker.

use std::cell::Cell;
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{List, ListState, Paragraph, Wrap},
};

use crate::application::progress::{LocalProgressStore, StarSnapshot, StarStore};
use crate::application::submission::{
    Answer, LIVE_SUBMISSION_ENABLED, PendingSubmission, PuzzlePart, SubmissionAttempt,
    SubmissionError, SubmissionOutcome, SubmissionService, SubmissionStore, SubmissionTransport,
};
use crate::cli::commands::progress::update_readme_after_submission;
use crate::cli::commands::submit::{outcome_message, submission_request_status, unix_seconds};
use crate::client::submission::{ReviewedBinding, SubmissionSession};
use crate::project::Project;

use super::{
    mouse::{Hit, Mouse},
    picker::{Overlay, Picker, Puzzle, ResultView},
    theme::Theme,
    work::{Account, Operation, Request, Target, message},
};

const MAX_ANSWER_BYTES: usize = 1024;
const TOO_SMALL: &str = "Enlarge the terminal to review the submission";
// shortcut: only the newest attempts are kept for display; page if anyone needs older ones.
const MAX_ROWS: usize = 100;
const NOT_SENT: &str = "Cancelled. No submission was sent.";
const SESSION_CHANGED: &str =
    "Session changed since review. No submission sent. Close and press S to review again.";
const SUPERSEDED: &str =
    "Solver result superseded. No submission sent. Close and press S to review again.";

#[derive(PartialEq, Eq)]
struct Prefill {
    target: PuzzlePart,
    year: usize,
    puzzle: Option<Puzzle>,
    part: Option<usize>,
    result: Option<ResultView>,
}

pub(super) struct SubmissionState {
    /// The compile-time gate; only tests open it, with a fake transport.
    pub live: bool,
    /// Asks the event loop to discard keys typed before a confirmation appeared.
    pub flush_input: bool,
    /// Set by the last draw when a confirmation did not fit on screen.
    pub details_hidden: Cell<bool>,
    scroll: Cell<u16>,
    prefill: Option<Prefill>,
    previous_code: Option<u32>,
}

impl Default for SubmissionState {
    fn default() -> Self {
        Self {
            live: LIVE_SUBMISSION_ENABLED,
            flush_input: false,
            details_hidden: Cell::new(false),
            scroll: Cell::new(0),
            prefill: None,
            previous_code: None,
        }
    }
}

#[derive(Clone)]
pub(super) enum Job {
    Prepare {
        target: PuzzlePart,
        answer: Answer,
        input_account: Option<u64>,
    },
    /// The confirmed selection and the session binding it was reviewed under; taken
    /// by the first worker, so it is sent at most once.
    Send(Arc<Mutex<Option<(PendingSubmission, ReviewedBinding)>>>),
    History(usize),
    Release {
        account: NonZeroU64,
        target: PuzzlePart,
        answer: Answer,
    },
}

impl Job {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Prepare { .. } => "Checking the submission locally…",
            Self::Send(_) => "Submitting answer…",
            Self::History(_) => "Reading submission history…",
            Self::Release { .. } => "Releasing the submission hold…",
        }
    }
}

pub(super) enum Reply {
    Confirm(PendingSubmission, ReviewedBinding),
    Sent {
        outcome: SubmissionOutcome,
        /// Reloaded after a correct answer so verified stars refresh.
        account: Option<Account>,
        warning: Option<String>,
    },
    History(History),
    Released(bool),
    Failed(String),
}

impl Reply {
    pub(super) fn interrupted(error: &str) -> Self {
        Self::Failed(format!(
            "{error}. Check submission history (H) and the puzzle page before retrying."
        ))
    }
}

pub(super) struct History {
    account: NonZeroU64,
    year: usize,
    cooldown: u64,
    request_status: String,
    /// Newest first.
    attempts: Vec<SubmissionAttempt>,
    confirmations_unavailable: bool,
    selected: usize,
}

impl History {
    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.attempts.len().saturating_sub(1));
    }
}

/// The real session and stores. The token stays inside this worker call.
pub(super) fn execute(project: &Project, job: Job) -> Reply {
    let posts = matches!(job, Job::Prepare { .. } | Job::Send(_));
    if posts && !LIVE_SUBMISSION_ENABLED {
        return Reply::Failed("Live submission is unavailable in this build".into());
    }
    execute_with_transport(project, job, SubmissionSession::transport)
}

fn execute_with_transport<T: SubmissionTransport>(
    project: &Project,
    job: Job,
    connect: impl FnOnce(SubmissionSession) -> Result<T, crate::ClientError>,
) -> Reply {
    let open = || -> Result<_, String> {
        // A confirmed Send must still find exactly the session that was reviewed; any
        // difference, or an unreadable session, sends nothing and needs a new review.
        let reviewed_for_send = match &job {
            Job::Send(slot) => slot
                .lock()
                .ok()
                .and_then(|slot| slot.as_ref().map(|(_, binding)| binding.clone())),
            _ => None,
        };
        let session = match &reviewed_for_send {
            Some(reviewed) => SubmissionSession::ensure_current(reviewed).map_err(|_| {
                // Spend the confirmation: this review can no longer be sent.
                if let Job::Send(slot) = &job
                    && let Ok(mut slot) = slot.lock()
                {
                    slot.take();
                }
                SESSION_CHANGED.to_owned()
            })?,
            None => SubmissionSession::resolve().map_err(|error| {
                format!("Cannot resolve submission session: {}", message(error))
            })?,
        };
        let reviewed = session.binding();
        let transport = connect(session)
            .map_err(|error| format!("Cannot resolve submission session: {}", message(error)))?;
        let submissions = SubmissionStore::global().map_err(message)?;
        let stars = StarStore::global().map_err(message)?;
        let now = unix_seconds().ok_or_else(|| message(SubmissionError::InvalidClock))?;
        Ok((transport, reviewed, submissions, stars, now))
    };
    let (transport, reviewed, submissions, stars, started) = match open() {
        Ok(opened) => opened,
        Err(error) => return Reply::Failed(error),
    };
    let account = transport.account_id();
    let clock = || unix_seconds().unwrap_or(started);
    let mut reply = perform(job, submissions, stars, transport, &reviewed, clock);
    if let Reply::History(history) = &mut reply {
        history.request_status = submission_request_status();
    }
    if let Reply::Sent {
        outcome: SubmissionOutcome::Correct,
        account: refreshed,
        warning,
    } = &mut reply
    {
        *refreshed = Some(Account::load());
        let store = LocalProgressStore::new(&project.root, project.config.project.language);
        *warning = StarStore::global()
            .map_err(message)
            .and_then(|stars| {
                update_readme_after_submission(project, &store, &stars, account).map_err(message)
            })
            .err();
    }
    reply
}

pub(super) fn perform<T: SubmissionTransport>(
    job: Job,
    store: SubmissionStore,
    stars: StarStore,
    transport: T,
    reviewed: &ReviewedBinding,
    clock: impl Fn() -> u64,
) -> Reply {
    run_job(job, store, stars, transport, reviewed, clock)
        .unwrap_or_else(|error| Reply::Failed(message(error)))
}

fn run_job<T: SubmissionTransport>(
    job: Job,
    store: SubmissionStore,
    stars: StarStore,
    transport: T,
    reviewed: &ReviewedBinding,
    clock: impl Fn() -> u64,
) -> Result<Reply, SubmissionError> {
    let account = transport.account_id();
    Ok(match job {
        Job::Prepare {
            target,
            answer,
            input_account,
        } => Reply::Confirm(
            SubmissionService::new(store, stars, transport, clock).prepare_from_input(
                input_account,
                target,
                answer,
            )?,
            reviewed.clone(),
        ),
        Job::Send(confirmed) => {
            let pending = confirmed.lock().ok().and_then(|mut slot| slot.take());
            let Some((pending, _)) = pending else {
                return Ok(Reply::Failed("This confirmation was already used".into()));
            };
            let service = SubmissionService::new(store, stars, transport, clock);
            Reply::Sent {
                outcome: service.submit(pending.confirm())?,
                account: None,
                warning: None,
            }
        }
        Job::History(year) => {
            let mut attempts = store.history(account, year)?;
            attempts.reverse();
            attempts.truncate(MAX_ROWS);
            Reply::History(History {
                account,
                year,
                cooldown: store.cooldown_remaining(account, clock())?,
                request_status: String::new(),
                attempts,
                confirmations_unavailable: stars.load(account, year).map_or(true, |snapshot| {
                    snapshot
                        .as_ref()
                        .is_some_and(StarSnapshot::confirmations_unavailable)
                }),
                selected: 0,
            })
        }
        Job::Release {
            account: confirmed,
            target,
            answer,
        } => {
            if confirmed != account {
                return Err(SubmissionError::AccountChanged);
            }
            Reply::Released(store.reconcile(account, target, &answer)?)
        }
    })
}

pub(super) enum Confirmation {
    Send(PendingSubmission, ReviewedBinding),
    Release {
        account: NonZeroU64,
        target: PuzzlePart,
        answer: Answer,
    },
}

pub(super) enum Dialog {
    Unavailable(Puzzle),
    Entry {
        puzzle: Puzzle,
        part: u8,
        text: String,
        /// Set when releasing a hold of this account instead of submitting.
        release: Option<NonZeroU64>,
    },
    Waiting(&'static str, Option<PuzzlePart>),
    Confirm {
        what: Confirmation,
        code: u32,
        typed: String,
    },
    History(History),
    Message(String),
    Fallback(PuzzlePart, String),
}

impl Dialog {
    pub(super) fn browser_puzzle(&self) -> Option<Puzzle> {
        match self {
            Self::Unavailable(puzzle) => Some(*puzzle),
            Self::Fallback(target, _) => Some((target.year(), target.day())),
            _ => None,
        }
    }

    pub(super) fn hints(&self, prefilled: bool) -> &'static str {
        match self {
            Self::Unavailable(_) | Self::Fallback(..) => {
                "↑/↓ Scroll · Esc Back · Enter Open puzzle page · q Quit"
            }
            Self::Entry { release: None, .. } => "Enter Continue · ↑/↓ Part · Esc Cancel",
            Self::Entry { .. } => "Enter Continue · Esc Cancel",
            Self::Waiting(..) => "Esc Close · q Quit",
            Self::Confirm { .. } if prefilled => {
                "Type code · Enter Confirm · m Manual entry · Esc Cancel"
            }
            Self::Confirm { .. } => "Type code · Enter Confirm · Esc Cancel",
            Self::History(_) => "↑/↓ Select · r Reconcile · Esc Back · q Quit",
            Self::Message(_) => "↑/↓ Scroll · Esc Back · q Quit",
        }
    }
}

impl Picker {
    pub(super) fn has_prefill(&self) -> bool {
        self.submission.prefill.is_some()
    }

    fn prefill_context(&self, target: PuzzlePart) -> Prefill {
        Prefill {
            target,
            year: self.year,
            puzzle: self.puzzle(),
            part: self.part.selected(),
            result: self.result_view,
        }
    }

    pub(super) fn invalidate_prefill(&mut self, run: Option<Target>) {
        if let Some(prefill) = &self.submission.prefill
            && (*prefill != self.prefill_context(prefill.target)
                || run.is_some_and(|run| {
                    run.operation == Operation::Run
                        && run.puzzle == (prefill.target.year(), prefill.target.day())
                        && run.part.is_none_or(|part| part == prefill.target.part())
                }))
        {
            self.show(Dialog::Message(SUPERSEDED.into()));
            self.notice = SUPERSEDED.into();
        }
    }

    pub(super) fn is_typing(&self) -> bool {
        matches!(
            self.overlay,
            Some(Overlay::Submission(
                Dialog::Entry { .. } | Dialog::Confirm { .. }
            ))
        )
    }

    fn show_confirmation(&mut self, what: Confirmation) -> String {
        let code = loop {
            match super::super::confirmation_code() {
                Ok(code) if self.submission.previous_code != Some(code) => break code,
                Ok(_) => {}
                Err(_) => {
                    let notice = "Could not generate a confirmation code. Nothing confirmed.";
                    self.show(Dialog::Message(notice.into()));
                    return notice.into();
                }
            }
        };
        self.submission.previous_code = Some(code);
        self.submission.details_hidden.set(true);
        self.submission.flush_input = true;
        self.show(Dialog::Confirm {
            what,
            code,
            typed: String::new(),
        });
        "Type the code shown to confirm".into()
    }

    fn show(&mut self, dialog: Dialog) {
        if !matches!(dialog, Dialog::Waiting(..) | Dialog::Confirm { .. }) {
            self.submission.prefill = None;
        }
        self.submission.scroll.set(0);
        self.overlay = Some(Overlay::Submission(dialog));
    }

    /// `S` and `H`. Nothing here sends anything.
    pub(super) fn handle_submission_shortcut(
        &mut self,
        code: KeyCode,
        busy: bool,
    ) -> Option<Request> {
        if code == KeyCode::Char('H') {
            if busy || !matches!(self.result_view, None | Some(ResultView::Run(..))) {
                return None;
            }
            let year = match self.result_view {
                Some(ResultView::Run((year, _), _)) => year,
                _ => self.year,
            };
            let job = Job::History(year);
            self.show(Dialog::Waiting(job.label(), None));
            return Some(Request::Submission(job));
        }
        let selected = u8::from(self.part.selected() == Some(1)) + 1;
        // `selection` is the part selection of the run whose result is on screen.
        let (puzzle, part, selection) = match self.result_view {
            Some(ResultView::Run(puzzle, run)) => (puzzle, run.unwrap_or(selected), Some(run)),
            None if self.openable() => (self.puzzle()?, selected, None),
            _ => return None,
        };
        if !self.submission.live {
            self.show(Dialog::Unavailable(puzzle));
            return None;
        }
        if busy {
            return None;
        }
        let target = PuzzlePart::new(puzzle.0, puzzle.1, part).ok()?;
        let Some((answer, input_account)) = self.prefill(puzzle, part, selection) else {
            self.show(Dialog::Entry {
                puzzle,
                part,
                text: String::new(),
                release: None,
            });
            return None;
        };
        let job = Job::Prepare {
            target,
            answer,
            input_account: Some(input_account),
        };
        self.submission.prefill = Some(self.prefill_context(target));
        self.show(Dialog::Waiting(job.label(), Some(target)));
        Some(Request::Submission(job))
    }

    pub(super) fn handle_submission_key(&mut self, key: KeyEvent, busy: bool) -> Option<Request> {
        self.invalidate_prefill(None);
        let Some(Overlay::Submission(dialog)) = self.overlay.take() else {
            return None;
        };
        if key.code == KeyCode::Esc {
            let prefilled = self.submission.prefill.take().is_some();
            if prefilled || matches!(dialog, Dialog::Entry { .. } | Dialog::Confirm { .. }) {
                self.notice = NOT_SENT.into();
            }
            return None;
        }
        if let Some(puzzle) = dialog.browser_puzzle()
            && key.code == KeyCode::Enter
            && !busy
        {
            return Some(Request::Open(puzzle));
        }
        if dialog.browser_puzzle().is_some() || matches!(dialog, Dialog::Message(_)) {
            let scroll = self.submission.scroll.get();
            let next = match key.code {
                KeyCode::Up => scroll.saturating_sub(1),
                KeyCode::Down => scroll.saturating_add(1),
                KeyCode::PageUp => scroll.saturating_sub(3),
                KeyCode::PageDown => scroll.saturating_add(3),
                _ => scroll,
            };
            self.submission.scroll.set(next);
        }
        match dialog {
            Dialog::Entry {
                puzzle,
                part,
                text,
                release,
            } => return self.handle_entry_key(key.code, busy, puzzle, part, text, release),
            Dialog::Confirm { .. }
                if key.code == KeyCode::Char('m')
                    && let Some(prefill) = &self.submission.prefill =>
            {
                let target = prefill.target;
                self.show(Dialog::Entry {
                    puzzle: (target.year(), target.day()),
                    part: target.part(),
                    text: String::new(),
                    release: None,
                });
            }
            Dialog::Confirm { what, code, typed } => {
                return self.handle_confirm_key(key.code, busy, what, code, typed);
            }
            Dialog::History(mut history) => {
                match key.code {
                    KeyCode::Backspace => return None,
                    KeyCode::Up => history.select(history.selected.saturating_sub(1)),
                    KeyCode::Down => history.select(history.selected + 1),
                    KeyCode::Char('r') => {
                        if let Some(attempt) = history.attempts.get(history.selected) {
                            let target = attempt.target;
                            self.show(Dialog::Entry {
                                puzzle: (target.year(), target.day()),
                                part: target.part(),
                                text: String::new(),
                                release: Some(history.account),
                            });
                            return None;
                        }
                    }
                    _ => {}
                }
                self.show(Dialog::History(history));
            }
            Dialog::Message(_) if matches!(key.code, KeyCode::Enter | KeyCode::Backspace) => {}
            other => self.overlay = Some(Overlay::Submission(other)),
        }
        None
    }

    fn handle_entry_key(
        &mut self,
        code: KeyCode,
        busy: bool,
        puzzle: Puzzle,
        mut part: u8,
        mut text: String,
        release: Option<NonZeroU64>,
    ) -> Option<Request> {
        match code {
            KeyCode::Up | KeyCode::Down | KeyCode::Tab | KeyCode::BackTab if release.is_none() => {
                part = 3 - part;
            }
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(ch)
                if !ch.is_control() && text.len() + ch.len_utf8() <= MAX_ANSWER_BYTES =>
            {
                text.push(ch);
            }
            KeyCode::Enter => {
                match (
                    PuzzlePart::new(puzzle.0, puzzle.1, part),
                    Answer::new(&text),
                ) {
                    (Ok(target), Ok(answer)) => {
                        if let Some(account) = release {
                            self.notice = self.show_confirmation(Confirmation::Release {
                                account,
                                target,
                                answer,
                            });
                            return None;
                        }
                        if !busy {
                            let job = Job::Prepare {
                                target,
                                answer,
                                input_account: None,
                            };
                            self.show(Dialog::Waiting(job.label(), Some(target)));
                            return Some(Request::Submission(job));
                        }
                        self.notice = "Wait for the running task".into();
                    }
                    (Err(error), _) | (_, Err(error)) => self.notice = message(error),
                }
            }
            _ => {}
        }
        self.show(Dialog::Entry {
            puzzle,
            part,
            text,
            release,
        });
        None
    }

    fn handle_confirm_key(
        &mut self,
        key: KeyCode,
        busy: bool,
        what: Confirmation,
        code: u32,
        mut typed: String,
    ) -> Option<Request> {
        match key {
            KeyCode::Backspace => {
                typed.pop();
            }
            KeyCode::Char(ch) if typed.len() < 8 => typed.push(ch),
            KeyCode::Enter if typed != code.to_string() => {
                self.submission.prefill = None;
                self.notice = NOT_SENT.into();
                return None;
            }
            KeyCode::Enter if self.submission.details_hidden.get() => {
                self.notice = TOO_SMALL.into();
            }
            KeyCode::Enter if busy => self.notice = "Wait for the running task".into(),
            KeyCode::Enter => {
                let (job, target) = match what {
                    Confirmation::Send(pending, binding) => {
                        let target = pending.target();
                        let slot = Arc::new(Mutex::new(Some((pending, binding))));
                        (Job::Send(slot), target)
                    }
                    Confirmation::Release {
                        account,
                        target,
                        answer,
                    } => (
                        Job::Release {
                            account,
                            target,
                            answer,
                        },
                        target,
                    ),
                };
                self.submission.prefill = None;
                self.show(Dialog::Waiting(job.label(), Some(target)));
                return Some(Request::Submission(job));
            }
            _ => {}
        }
        self.show(Dialog::Confirm { what, code, typed });
        None
    }

    /// Applies a worker reply and returns the status line, which never holds an answer.
    pub(super) fn apply_submission(&mut self, reply: Reply) -> String {
        // A closed dialog stays closed; the outcome still reaches the status line.
        let (waiting, target) = match self.overlay {
            Some(Overlay::Submission(Dialog::Waiting(_, target))) => (true, target),
            _ => (false, None),
        };
        let fallback = |text: &str| match target {
            Some(target) => Dialog::Fallback(target, text.into()),
            None => Dialog::Message(text.into()),
        };
        let (dialog, notice) = match reply {
            Reply::Confirm(pending, binding) if waiting => {
                return self.show_confirmation(Confirmation::Send(pending, binding));
            }
            Reply::Confirm(..) => (None, NOT_SENT.into()),
            Reply::History(history) => (Some(Dialog::History(history)), String::new()),
            Reply::Sent {
                outcome,
                account,
                warning,
            } => {
                if let (Some(data), Some(account)) = (&mut self.data, account) {
                    data.account = account;
                }
                let mut text = outcome_message(outcome).to_owned();
                if let Some(warning) = warning {
                    text = format!("{text} README warning: {warning}");
                }
                let dialog = if outcome == SubmissionOutcome::Correct {
                    Dialog::Message(text.clone())
                } else {
                    fallback(&text)
                };
                (Some(dialog), text)
            }
            Reply::Released(released) => {
                let text = if released {
                    "Submission hold released. Existing cooldown and history still apply."
                } else {
                    "No unresolved submission matched this account, puzzle part and answer."
                };
                (Some(Dialog::Message(text.into())), text.into())
            }
            Reply::Failed(error) => (Some(fallback(&error)), error),
        };
        if waiting && let Some(dialog) = dialog {
            self.show(dialog);
        }
        notice
    }
}

fn outcome_label(outcome: SubmissionOutcome) -> &'static str {
    match outcome {
        SubmissionOutcome::Correct => "Correct",
        SubmissionOutcome::Incorrect => "Incorrect",
        SubmissionOutcome::TooHigh => "Too high",
        SubmissionOutcome::TooLow => "Too low",
        SubmissionOutcome::AlreadySolved => "Already solved",
        SubmissionOutcome::Locked => "Locked",
        SubmissionOutcome::Cooldown => "Cooldown",
        SubmissionOutcome::AuthenticationRequired => "Auth refused",
        SubmissionOutcome::NetworkError => "Uncertain",
        SubmissionOutcome::Unknown => "Unrecognized",
    }
}

/// Returns true when a confirmation does not fit, so it must not be accepted.
pub(super) fn draw(frame: &mut Frame<'_>, picker: &Picker, dialog: &Dialog, area: Rect) -> bool {
    let theme = picker.theme;
    let title = match dialog {
        Dialog::History(_) => " Submission history ",
        Dialog::Confirm {
            what: Confirmation::Release { .. },
            ..
        }
        | Dialog::Entry {
            release: Some(_), ..
        } => " Release submission hold ",
        _ => " Submit answer ",
    };
    if let Dialog::Confirm { what, code, typed } = dialog {
        return draw_confirmation(frame, theme, title, what, *code, typed, area);
    }
    let block = if area.width >= 36 {
        super::components::filled_panel(theme, title, true)
    } else {
        super::components::panel(theme, title, true).style(theme.surfaces.surface)
    };
    let area = super::components::dialog_area(area, 78, area.height);
    let wrapped = |lines: Vec<Line<'static>>| Paragraph::new(lines).wrap(Wrap { trim: true });
    let message = message_lines(dialog, theme).map(wrapped);
    let content_height = |paragraph: &Paragraph<'_>| {
        u16::try_from(paragraph.line_count(block.inner(area).width))
            .unwrap_or(u16::MAX)
            .saturating_add(2)
    };
    let wanted = match dialog {
        Dialog::Unavailable(_) | Dialog::Message(_) | Dialog::Fallback(..) => {
            message.as_ref().map_or(2, content_height)
        }
        Dialog::Entry { .. } => 8,
        Dialog::Waiting(..) => 4,
        Dialog::History(history) => 8 + u16::try_from(history.attempts.len().min(12)).unwrap_or(12),
        Dialog::Confirm { .. } => unreachable!(),
    };
    let area = super::components::dialog_area(area, area.width, wanted);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let sep = theme.icons.separator;
    let scroll = |paragraph: Paragraph<'static>| {
        let maximum = paragraph
            .line_count(inner.width)
            .saturating_sub(usize::from(inner.height));
        let offset = picker
            .submission
            .scroll
            .get()
            .min(u16::try_from(maximum).unwrap_or(u16::MAX));
        picker.submission.scroll.set(offset);
        paragraph.scroll((offset, 0))
    };
    match dialog {
        Dialog::Unavailable(_) | Dialog::Message(_) | Dialog::Fallback(..) => {
            if let Some(paragraph) = message {
                frame.render_widget(scroll(paragraph), inner);
            }
        }
        Dialog::Entry {
            puzzle: (year, day),
            part,
            text,
            release,
        } => {
            let mut lines = vec![
                Line::from(format!("{year}{sep}Day {day}{sep}Part {part}")),
                Line::from(format!(
                    "Answer (hidden): {}_",
                    "*".repeat(text.chars().count())
                )),
            ];
            if release.is_none() {
                lines.push(Line::styled(
                    "A fresh run of this part can prefill it.",
                    theme.muted,
                ));
            }
            frame.render_widget(wrapped(lines), inner);
        }
        Dialog::Waiting(label, _) => {
            frame.render_widget(wrapped(vec![Line::from(theme.chrome(label))]), inner);
        }
        Dialog::Confirm { .. } => unreachable!(),
        Dialog::History(history) => draw_history(frame, theme, history, inner, &picker.mouse),
    }
    false
}

fn message_lines(dialog: &Dialog, theme: Theme) -> Option<Vec<Line<'static>>> {
    match dialog {
        Dialog::Unavailable((year, day)) => Some(vec![
            Line::styled(
                "Live submission is unavailable in this build.",
                theme.warning,
            ),
            Line::from("Submit in your browser:"),
            Line::from(format!("https://adventofcode.com/{year}/day/{day}")),
        ]),
        Dialog::Message(text) => Some(super::result::plain_lines(text)),
        Dialog::Fallback(target, text) => {
            let year = target.year();
            let day = target.day();
            let sep = theme.icons.separator;
            let mut lines = super::result::plain_lines(text);
            lines.push(Line::from(format!(
                "{year}{sep}Day {day}{sep}Part {}",
                target.part()
            )));
            lines.push(Line::from(format!(
                "https://adventofcode.com/{year}/day/{day}"
            )));
            Some(lines)
        }
        _ => None,
    }
}

fn draw_confirmation(
    frame: &mut Frame<'_>,
    theme: Theme,
    title: &str,
    what: &Confirmation,
    code: u32,
    typed: &str,
    area: Rect,
) -> bool {
    let sep = theme.icons.separator;
    let (account, target, answer) = match what {
        Confirmation::Send(pending, _) => {
            (pending.account_id(), pending.target(), pending.answer())
        }
        Confirmation::Release {
            account,
            target,
            answer,
        } => (*account, *target, answer),
    };
    let head = [
        Line::from(format!("Account {account}")),
        Line::from(format!(
            "{}{sep}Day {}{sep}Part {}",
            target.year(),
            target.day(),
            target.part()
        )),
    ];
    let block = if area.width >= 36 {
        super::components::filled_panel(theme, title, true)
    } else {
        super::components::panel(theme, title, true).style(theme.surfaces.surface)
    };
    let width = area.width.min(86);
    let content_width = block.inner(Rect { width, ..area }).width;
    // The paragraph wrapper drops graphemes wider than its viewport.
    let answer = Span::raw(answer.as_str());
    let answer_fits = answer
        .styled_graphemes(theme.accent)
        .all(|grapheme| Span::raw(grapheme.symbol).width() <= usize::from(content_width));
    let answer =
        Paragraph::new(Line::from(vec![Span::raw("Answer: "), answer])).wrap(Wrap { trim: false });
    let height = answer.line_count(content_width).saturating_add(5);
    let area =
        super::components::dialog_area(area, width, u16::try_from(height).unwrap_or(u16::MAX));
    let area = {
        let inner = block.inner(area);
        frame.render_widget(block, area);
        inner
    };
    let prompt = Line::styled(format!("Type {code} + Enter: {typed}_"), theme.accent);
    let fits = answer_fits
        && head
            .iter()
            .chain(std::iter::once(&prompt))
            .all(|line| line.width() <= usize::from(area.width))
        && answer.line_count(area.width) + 3 <= usize::from(area.height);
    if !fits {
        frame.render_widget(super::components::warning_panel(theme, TOO_SMALL), area);
        return true;
    }
    let [top, body, input] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(head.to_vec()), top);
    frame.render_widget(answer, body);
    frame.render_widget(prompt, input);
    false
}

fn draw_history(frame: &mut Frame<'_>, theme: Theme, history: &History, area: Rect, mouse: &Mouse) {
    let sep = theme.icons.separator;
    let mut head = vec![Line::from(format!(
        "Account {}{sep}{}{sep}Cooldown {}s",
        history.account, history.year, history.cooldown
    ))];
    if !history.request_status.is_empty() {
        head.push(Line::from(history.request_status.as_str()));
    }
    if history.confirmations_unavailable {
        head.push(Line::styled(
            "! Star confirmations unavailable",
            theme.warning,
        ));
    }
    if history.attempts.is_empty() {
        head.push(Line::styled("No local attempts", theme.muted));
    }
    let head = Paragraph::new(head).wrap(Wrap { trim: true });
    let height = u16::try_from(head.line_count(area.width)).unwrap_or(u16::MAX);
    let [top, list] =
        Layout::vertical([Constraint::Length(height), Constraint::Min(0)]).areas(area);
    frame.render_widget(head, top);
    let rows = history.attempts.iter().map(|attempt| {
        let time = i64::try_from(attempt.timestamp_unix_seconds)
            .ok()
            .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
            .map_or_else(String::new, |time| {
                time.format("%m-%d %H:%M UTC").to_string()
            });
        Line::from(format!(
            "Day {:02} P{} {}{sep}{time}",
            attempt.target.day(),
            attempt.target.part(),
            outcome_label(attempt.outcome)
        ))
    });
    let mut state = ListState::default().with_selected(Some(history.selected));
    frame.render_stateful_widget(
        List::new(rows)
            .highlight_symbol(theme.icons.highlight)
            .highlight_style(theme.selection),
        list,
        &mut state,
    );
    mouse.rows(list, state.offset(), history.attempts.len(), |index| {
        Some(Hit::SubmissionHistory(index))
    });
}

#[cfg(test)]
mod tests;
