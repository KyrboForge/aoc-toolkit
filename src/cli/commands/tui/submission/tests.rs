//! Synthetic answers, a counting transport and temporary store roots only.

use std::cell::Cell;
use std::process::ExitStatus;

use crossterm::event::{KeyEvent, KeyEventKind, KeyModifiers};
use tempfile::TempDir;

use super::*;
use crate::application::run::{
    DayProgress, PartProgress, PartStatus, ProgressReport, RunExecution,
};
use crate::application::submission::{TransportError, TransportResponse};

use super::super::{
    Flow, dispatch_key,
    tests::{loaded_picker, press, screen},
    work::{Update, tests::task},
};

const ANSWER: &str = "synthetic-7q";
const NOW: u64 = 1_767_225_600;

struct Fake<'a> {
    posts: &'a Cell<u32>,
    account: u64,
    lost: bool,
}

impl SubmissionTransport for Fake<'_> {
    fn account_id(&self) -> NonZeroU64 {
        NonZeroU64::new(self.account).unwrap()
    }

    fn post(&self, _: PuzzlePart, _: &Answer) -> Result<TransportResponse, TransportError> {
        self.posts.set(self.posts.get() + 1);
        if self.lost {
            return Err(TransportError::Ambiguous);
        }
        Ok(TransportResponse {
            status: 200,
            body: "<main><article>That's the right answer!</article></main>".into(),
            retry_after_seconds: None,
        })
    }
}

#[derive(Default)]
struct World {
    root: Option<TempDir>,
    posts: Cell<u32>,
    lost: bool,
}

impl World {
    fn new() -> Self {
        Self {
            root: Some(tempfile::tempdir().unwrap()),
            ..Self::default()
        }
    }

    fn reply(&self, job: Job, account: u64) -> Reply {
        let root = self.root.as_ref().unwrap().path();
        let store = || SubmissionStore::at_root(root.join("submissions"));
        perform(
            job,
            store(),
            StarStore::at_cache_root(root).with_submissions(store()),
            Fake {
                posts: &self.posts,
                account,
                lost: self.lost,
            },
            || NOW,
        )
    }

    /// Runs the worker for a request the picker returned.
    fn work(&self, picker: &mut Picker, request: Option<Request>) {
        let Some(Request::Submission(job)) = request else {
            panic!("expected a submission job");
        };
        let reply = self.reply(job, 1);
        picker.apply(Ok(Update::Submission(reply)));
    }
}

fn send(picker: &mut Picker, key: impl Into<KeyEvent>) -> Option<Request> {
    match dispatch_key(picker, None, key.into(), |_| panic!("nothing is copied")) {
        Flow::Continue(request) => request,
        Flow::Quit => panic!("unexpected quit"),
    }
}

fn repeat(code: KeyCode) -> KeyEvent {
    KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Repeat)
}

fn text(picker: &mut Picker, text: &str) {
    for ch in text.chars() {
        assert!(send(picker, KeyCode::Char(ch)).is_none());
    }
}

fn ran(picker: &mut Picker, parts: &[u8], input_account: u64) {
    let reported: Vec<_> = parts
        .iter()
        .map(|part| {
            serde_json::json!({"part": part, "status": "succeeded", "answer": ANSWER,
                "duration": {"seconds": 1, "nanoseconds": 0}})
        })
        .collect();
    let report = serde_json::json!({"kind": "execution", "schema_version": 2,
        "days": [{"year": 2025, "day": 12, "parts": reported}]});
    picker.apply(Ok(Update::Ran {
        puzzle: (2025, 12),
        part: (parts.len() == 1).then(|| parts[0]),
        execution: RunExecution {
            status: ExitStatus::default(),
            diagnostics: String::new(),
            execution_report: Some(serde_json::from_value(report).unwrap()),
            progress_report: Some(ProgressReport {
                schema_version: 1,
                days: vec![DayProgress {
                    year: 2025,
                    day: 12,
                    parts: parts
                        .iter()
                        .map(|&part| PartProgress {
                            part,
                            status: PartStatus::Succeeded,
                        })
                        .collect(),
                    day_error: None,
                }],
            }),
        },
        local: None,
        account: None,
        input_account: Some(input_account),
        warning: None,
    }));
}

/// A live picker showing the result of part 1 run alone.
fn solved() -> Picker {
    let mut picker = loaded_picker();
    picker.submission.live = true;
    ran(&mut picker, &[1], 1);
    picker
}

fn confirming(world: &World, picker: &mut Picker) {
    let request = send(picker, KeyCode::Char('S'));
    world.work(picker, request);
    assert!(picker.is_typing(), "{}", picker.notice);
}

#[test]
fn one_post_only_after_a_typed_and_pressed_yes() {
    let world = World::new();
    let mut picker = solved();
    confirming(&world, &mut picker);
    assert!(picker.submission.flush_input);
    for (width, height) in [(80, 24), (40, 12)] {
        let frame = screen(&mut picker, width, height);
        for expected in ["Account 1", "2025", "Day 12", "Part 1", ANSWER, "Type yes"] {
            assert!(frame.contains(expected), "{expected}: {frame}");
        }
    }
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert!(picker.overlay.is_none());

    for wrong in ["y", "no", "yess"] {
        confirming(&world, &mut picker);
        text(&mut picker, wrong);
        assert!(send(&mut picker, KeyCode::Enter).is_none());
    }

    confirming(&world, &mut picker);
    for ch in ['y', 'e', 's'] {
        assert!(send(&mut picker, repeat(KeyCode::Char(ch))).is_none());
    }
    assert!(send(&mut picker, repeat(KeyCode::Enter)).is_none());
    // Shortcuts are plain text here: no quit, rerun, palette or second submission.
    text(&mut picker, "qRS:W");
    assert!(picker.watch.is_none() && picker.is_typing());
    assert!(send(&mut picker, KeyCode::Esc).is_none());
    assert_eq!(world.posts.get(), 0);

    confirming(&world, &mut picker);
    text(&mut picker, "yes");
    assert!(send(&mut picker, repeat(KeyCode::Enter)).is_none());
    let Some(Request::Submission(job)) = send(&mut picker, KeyCode::Enter) else {
        panic!("typed yes sends");
    };
    assert!(!Request::Submission(job.clone()).can_cancel());
    // A second Enter while the job runs creates nothing.
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    let reply = world.reply(job.clone(), 1);
    picker.apply(Ok(Update::Submission(reply)));
    assert_eq!(world.posts.get(), 1);
    assert!(screen(&mut picker, 80, 24).contains("Correct"));
    assert!(!picker.notice.contains(ANSWER));
    assert!(matches!(world.reply(job, 1), Reply::Failed(_)));
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert_eq!(world.posts.get(), 1);
}

#[test]
fn palette_watch_and_reruns_never_confirm() {
    let world = World::new();
    let mut picker = solved();
    send(&mut picker, KeyCode::Char(':'));
    text(&mut picker, "Submit answer");
    let request = send(&mut picker, KeyCode::Enter);
    assert!(matches!(
        &request,
        Some(Request::Submission(Job::Prepare { .. }))
    ));
    world.work(&mut picker, request);
    assert!(send(&mut picker, KeyCode::Enter).is_none());

    assert!(matches!(
        send(&mut picker, KeyCode::Char('R')),
        Some(Request::Run(..))
    ));
    ran(&mut picker, &[1], 1);
    assert!(picker.overlay.is_none());

    // A run finishing under the dialog changes nothing about what is confirmed.
    confirming(&world, &mut picker);
    ran(&mut picker, &[1], 1);
    assert!(picker.is_typing());
    // A busy task keeps the confirmation and sends nothing.
    text(&mut picker, "yes");
    assert!(picker.handle_key(KeyCode::Enter.into(), true).is_none());
    assert!(picker.is_typing());
    assert_eq!(world.posts.get(), 0);
}

#[test]
fn closing_the_waiting_dialog_discards_the_confirmation() {
    let world = World::new();
    let mut picker = solved();
    let request = send(&mut picker, KeyCode::Char('S'));
    send(&mut picker, KeyCode::Esc);
    world.work(&mut picker, request);
    assert!(picker.overlay.is_none());
    assert_eq!(picker.notice, NOT_SENT);
}

#[test]
fn closed_gate_only_offers_the_puzzle_page() {
    let mut picker = loaded_picker();
    assert_eq!(picker.submission.live, LIVE_SUBMISSION_ENABLED);
    picker.submission.live = false;
    ran(&mut picker, &[1], 1);
    assert!(send(&mut picker, KeyCode::Char('S')).is_none());
    let frame = screen(&mut picker, 80, 24);
    assert!(frame.contains("unavailable"), "{frame}");
    text(&mut picker, "yes");
    assert!(matches!(
        send(&mut picker, KeyCode::Enter),
        Some(Request::Open((2025, 12)))
    ));
    assert!(picker.overlay.is_none());
}

#[test]
fn another_accounts_input_is_refused() {
    let world = World::new();
    let mut picker = solved();
    ran(&mut picker, &[1], 2);
    let request = send(&mut picker, KeyCode::Char('S'));
    world.work(&mut picker, request);
    assert!(!picker.is_typing());
    assert!(picker.notice.contains("account"), "{}", picker.notice);
    assert_eq!(world.posts.get(), 0);
}

#[test]
fn a_run_of_both_parts_offers_the_selected_parts_answer() {
    let world = World::new();
    let mut picker = loaded_picker();
    picker.submission.live = true;
    ran(&mut picker, &[1, 2], 1);
    confirming(&world, &mut picker);
    assert!(screen(&mut picker, 80, 24).contains(ANSWER));
    assert_eq!(world.posts.get(), 0);
}

#[test]
fn without_a_result_the_answer_is_entered_hidden() {
    let world = World::new();
    let mut picker = loaded_picker();
    picker.submission.live = true;
    assert!(press(&mut picker, KeyCode::Char('S')).is_none());
    text(&mut picker, "q-typed");
    let frame = screen(&mut picker, 80, 24);
    assert!(
        frame.contains("*******") && !frame.contains("q-typed"),
        "{frame}"
    );
    let request = send(&mut picker, KeyCode::Enter);
    assert!(matches!(
        &request,
        Some(Request::Submission(Job::Prepare {
            input_account: None,
            ..
        }))
    ));
    world.work(&mut picker, request);
    assert!(screen(&mut picker, 80, 24).contains("q-typed"));
    assert_eq!(world.posts.get(), 0);
}

#[test]
fn history_shows_an_uncertain_post_and_reconcile_releases_it() {
    let mut world = World::new();
    world.lost = true;
    let mut picker = solved();
    confirming(&world, &mut picker);
    text(&mut picker, "yes");
    let request = send(&mut picker, KeyCode::Enter);
    world.work(&mut picker, request);
    send(&mut picker, KeyCode::Esc);

    // History and reconcile work with the live gate closed.
    picker.submission.live = false;
    let request = send(&mut picker, KeyCode::Char('H'));
    world.work(&mut picker, request);
    for (width, height) in [(80, 24), (40, 12)] {
        let frame = screen(&mut picker, width, height);
        assert!(
            frame.contains("Day 12 P1 Uncertain") && !frame.contains(ANSWER),
            "{frame}"
        );
    }

    send(&mut picker, KeyCode::Char('r'));
    text(&mut picker, ANSWER);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert!(screen(&mut picker, 80, 24).contains("Release submission hold"));
    text(&mut picker, "yes");
    let Some(Request::Submission(job)) = send(&mut picker, KeyCode::Enter) else {
        panic!("typed yes releases");
    };
    assert!(matches!(world.reply(job.clone(), 2), Reply::Failed(_)));
    let reply = world.reply(job.clone(), 1);
    assert!(matches!(reply, Reply::Released(true)));
    picker.apply(Ok(Update::Submission(reply)));
    assert!(screen(&mut picker, 80, 24).contains("hold released"));
    assert!(matches!(world.reply(job, 1), Reply::Released(false)));
    assert_eq!(world.posts.get(), 1);
}

#[test]
fn the_mouse_never_submits_or_confirms() {
    use super::super::mouse::{self, Hit};
    use crossterm::event::{MouseEvent, MouseEventKind};

    let world = World::new();
    let mut picker = solved();
    let hits = |picker: &mut Picker| -> Vec<Hit> {
        screen(picker, 120, 45);
        let hits = picker.mouse.hits.borrow();
        hits.iter().map(|&(_, hit)| hit).collect()
    };
    let forbidden = ['S', 'H', 'y'].map(|ch| Hit::Key(KeyCode::Char(ch)));
    assert!(screen(&mut picker, 120, 45).contains("S Submit"));
    assert!(!hits(&mut picker).iter().any(|hit| forbidden.contains(hit)));
    send(&mut picker, KeyCode::Char(':'));
    text(&mut picker, "Submi");
    assert_eq!(hits(&mut picker), [Hit::Key(KeyCode::Esc)]);
    send(&mut picker, KeyCode::Esc);

    confirming(&world, &mut picker);
    text(&mut picker, "yes");
    assert_eq!(hits(&mut picker), [Hit::Key(KeyCode::Esc)]);
    let wheel = MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: 0,
        row: 0,
        modifiers: KeyModifiers::NONE,
    };
    let flow = mouse::dispatch(&mut picker, None, wheel, std::time::Instant::now(), |_| {
        panic!("nothing is copied")
    });
    assert!(matches!(flow, Flow::Continue(None)));
    assert!(picker.is_typing());
    assert_eq!(world.posts.get(), 0);
}

#[test]
fn a_confirmation_that_was_not_shown_whole_cannot_be_sent() {
    let world = World::new();
    let mut picker = solved();
    confirming(&world, &mut picker);
    text(&mut picker, "yes");
    for (width, height) in [(20, 8), (28, 10)] {
        screen(&mut picker, width, height);
        assert!(send(&mut picker, KeyCode::Enter).is_none());
        assert!(picker.is_typing() && picker.notice == TOO_SMALL);
    }
    screen(&mut picker, 80, 24);
    assert!(send(&mut picker, KeyCode::Enter).is_some());
}

#[test]
fn a_cancelled_rerun_does_not_prefill_the_earlier_answer() {
    let mut picker = solved();
    picker.finish_task(task(Request::Run((2025, 12), Some(1)), |_| {
        Ok(Update::Cancelled)
    }));
    assert!(send(&mut picker, KeyCode::Char('S')).is_none());
    assert!(matches!(
        picker.overlay,
        Some(Overlay::Submission(Dialog::Entry { .. }))
    ));
}

#[test]
fn history_follows_the_year_of_the_shown_result() {
    let mut picker = solved();
    picker.year = 2024;
    assert!(matches!(
        send(&mut picker, KeyCode::Char('H')),
        Some(Request::Submission(Job::History(2025)))
    ));
}
