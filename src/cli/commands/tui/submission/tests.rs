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
            &ReviewedBinding::of(NonZeroU64::new(account).unwrap(), "synthetic-world-token"),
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
    let parts: Vec<_> = parts.iter().map(|&part| (part, Some(ANSWER))).collect();
    picker.apply(Ok(reported_run(
        &parts,
        ExitStatus::default(),
        input_account,
    )));
}

fn reported_run(parts: &[(u8, Option<&str>)], status: ExitStatus, input_account: u64) -> Update {
    let reported: Vec<_> = parts
        .iter()
        .map(|&(part, answer)| {
            if answer.is_some() {
                serde_json::json!({"part": part, "status": "succeeded", "answer": answer,
                    "duration": {"seconds": 1, "nanoseconds": 0}})
            } else {
                serde_json::json!({"part": part, "status": "panicked"})
            }
        })
        .collect();
    let report = serde_json::json!({"kind": "execution", "schema_version": 2,
        "days": [{"year": 2025, "day": 12, "parts": reported}]});
    Update::Ran {
        puzzle: (2025, 12),
        part: (parts.len() == 1).then(|| parts[0].0),
        execution: RunExecution {
            status,
            diagnostics: if status.success() {
                String::new()
            } else {
                "synthetic part panic".into()
            },
            execution_report: Some(serde_json::from_value(report).unwrap()),
            progress_report: Some(ProgressReport {
                schema_version: 1,
                days: vec![DayProgress {
                    year: 2025,
                    day: 12,
                    parts: parts
                        .iter()
                        .map(|&(part, answer)| PartProgress {
                            part,
                            status: if answer.is_some() {
                                PartStatus::Succeeded
                            } else {
                                PartStatus::Panicked
                            },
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
    }
}

/// A live picker showing the result of part 1 run alone.
fn solved() -> Picker {
    let mut picker = loaded_picker();
    picker.submission.live = true;
    ran(&mut picker, &[1], 1);
    send(&mut picker, KeyCode::Char('d'));
    picker
}

fn confirming(world: &World, picker: &mut Picker) {
    let request = send(picker, KeyCode::Char('S'));
    world.work(picker, request);
    assert!(picker.is_typing(), "{}", picker.notice);
}

fn shown_code(display: &str) -> &str {
    display
        .lines()
        .find_map(|line| {
            let (prompt, _) = line.split_once(" + Enter:")?;
            prompt.split_whitespace().last()
        })
        .expect("confirmation code is visible")
}

fn type_review_code(picker: &mut Picker) -> String {
    let code = shown_code(&screen(picker, 80, 24)).to_owned();
    text(picker, &code);
    code
}

#[test]
fn send_requires_the_shown_code_and_creates_one_job() {
    let world = World::new();
    let mut picker = solved();
    confirming(&world, &mut picker);
    assert!(picker.submission.flush_input);
    for (width, height) in [(80, 24), (40, 12)] {
        let frame = screen(&mut picker, width, height);
        let code = shown_code(&frame);
        assert!(matches!(code.parse::<u32>(), Ok(1000..=9999)), "{frame}");
        for expected in ["Account 1", "2025", "Day 12", "Part 1", ANSWER] {
            assert!(frame.contains(expected), "{expected}: {frame}");
        }
    }

    let code = shown_code(&screen(&mut picker, 80, 24)).to_owned();
    for ch in code.chars() {
        assert!(send(&mut picker, repeat(KeyCode::Char(ch))).is_none());
    }
    assert!(send(&mut picker, repeat(KeyCode::Enter)).is_none());
    // Modal input must never trigger quit, rerun, palette or a second submission.
    text(&mut picker, "qRS:W");
    assert!(picker.watch.is_none() && picker.is_typing());
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert!(picker.overlay.is_none());
    assert_eq!(world.posts.get(), 0);

    confirming(&world, &mut picker);
    let code = type_review_code(&mut picker);
    assert!(send(&mut picker, repeat(KeyCode::Enter)).is_none());
    let Some(Request::Submission(job)) = send(&mut picker, KeyCode::Enter) else {
        panic!("typed code sends");
    };
    assert!(!Request::Submission(job.clone()).can_cancel());
    text(&mut picker, &code);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    let reply = world.reply(job.clone(), 1);
    picker.apply(Ok(Update::Submission(reply)));
    assert_eq!(world.posts.get(), 1);
    assert!(screen(&mut picker, 80, 24).contains("Correct"));
    assert!(!picker.notice.contains(ANSWER));
    assert!(matches!(world.reply(job, 1), Reply::Failed(_)));
    text(&mut picker, &code);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert_eq!(world.posts.get(), 1);
}

#[test]
fn palette_and_watch_rerun_cannot_confirm_a_superseded_result() {
    let world = World::new();
    let mut picker = solved();
    send(&mut picker, KeyCode::Char(':'));
    picker.paste_text("Submit answer\r", None);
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

    confirming(&world, &mut picker);
    type_review_code(&mut picker);
    let target = Request::Run((2025, 12), Some(1)).target().unwrap();
    picker.watch = Some(super::super::watch::Watch::new(target));
    assert!(super::super::poll_watch(&mut picker, None));
    let frame = screen(&mut picker, 50, 20);
    assert!(frame.contains("superseded"), "{frame}");
    assert!(!picker.is_typing());
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert_eq!(world.posts.get(), 0);
}

fn reviewing_release(world: &World, picker: &mut Picker) {
    let request = send(picker, KeyCode::Char('H'));
    world.work(picker, request);
    assert!(send(picker, KeyCode::Char('r')).is_none());
    text(picker, ANSWER);
    assert!(send(picker, KeyCode::Enter).is_none());
    assert!(screen(picker, 80, 24).contains("Release submission hold"));
}

fn record_uncertain_post(world: &World) {
    let target = PuzzlePart::new(2025, 12, 1).unwrap();
    let Reply::Confirm(pending, binding) = world.reply(
        Job::Prepare {
            target,
            answer: Answer::new(ANSWER).unwrap(),
            input_account: Some(1),
        },
        1,
    ) else {
        panic!("expected prepared fixture");
    };
    assert!(matches!(
        world.reply(Job::Send(Arc::new(Mutex::new(Some((pending, binding))))), 1),
        Reply::Sent {
            outcome: SubmissionOutcome::NetworkError,
            ..
        }
    ));
}

fn with_each_review(mut check: impl FnMut(&mut Picker, &dyn Fn(&mut Picker))) {
    let world = World::new();
    check(&mut solved(), &|picker| confirming(&world, picker));
    assert_eq!(world.posts.get(), 0);

    let mut world = World::new();
    world.lost = true;
    record_uncertain_post(&world);
    let mut picker = solved();
    picker.submission.live = false;
    check(&mut picker, &|picker| reviewing_release(&world, picker));
    assert_eq!(world.posts.get(), 1);
}

#[test]
fn cancelled_and_wrong_codes_cannot_confirm_send_or_release() {
    with_each_review(|picker, review| {
        review(picker);
        let cancelled = type_review_code(picker);
        assert!(send(picker, KeyCode::Esc).is_none());
        assert!(picker.overlay.is_none());

        review(picker);
        let current = shown_code(&screen(picker, 80, 24)).to_owned();
        assert_ne!(cancelled, current);
        text(picker, &cancelled);
        assert!(send(picker, KeyCode::Enter).is_none());
        assert_eq!(picker.notice, NOT_SENT);

        for wrong in ["", "0000"] {
            review(picker);
            text(picker, wrong);
            assert!(send(picker, KeyCode::Enter).is_none());
            assert!(picker.overlay.is_none());
            assert_eq!(picker.notice, NOT_SENT);
        }
    });
}

#[test]
fn bracketed_paste_leaves_typed_code_unchanged() {
    with_each_review(|picker, review| {
        review(picker);
        let code = shown_code(&screen(picker, 80, 24)).to_owned();
        text(picker, &code[..1]);
        let before = screen(picker, 80, 24);
        picker.paste_text(&format!("{code}\r"), None);
        assert!(picker.notice.contains("type the code"), "{}", picker.notice);
        let after = screen(picker, 80, 24);
        let input = |display: &str| {
            display
                .lines()
                .find(|line| line.contains(" + Enter:"))
                .unwrap()
                .to_owned()
        };
        assert_eq!(input(&before), input(&after));
        assert!(send(picker, KeyCode::Enter).is_none());
        assert!(picker.overlay.is_none());
    });
}

#[test]
fn unbracketed_yes_and_enter_cannot_confirm() {
    with_each_review(|picker, review| {
        review(picker);
        text(picker, "yes");
        assert!(send(picker, KeyCode::Enter).is_none());
        assert!(picker.overlay.is_none());
        assert_eq!(picker.notice, NOT_SENT);
    });
}

#[test]
fn a_code_from_one_target_cannot_confirm_another() {
    let mut world = World::new();
    let mut picker = solved();
    confirming(&world, &mut picker);
    let old = type_review_code(&mut picker);

    picker
        .day
        .select(picker.days.iter().position(|day| day.day == 11));
    picker.invalidate_prefill(None);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert!(!picker.is_typing());
    assert!(send(&mut picker, KeyCode::Esc).is_none());

    assert!(picker.openable(), "{:?}", picker.puzzle());
    assert!(send(&mut picker, KeyCode::Char('S')).is_none());
    assert!(picker.is_typing());
    text(&mut picker, ANSWER);
    let request = send(&mut picker, KeyCode::Enter);
    world.work(&mut picker, request);
    let display = screen(&mut picker, 80, 24);
    assert!(display.contains("Day 11"), "{display}");
    let other = shown_code(&display);
    assert_ne!(old, other);
    text(&mut picker, &old);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert_eq!(picker.notice, NOT_SENT);
    assert_eq!(world.posts.get(), 0);

    world.lost = true;
    record_uncertain_post(&world);
    reviewing_release(&world, &mut picker);
    let release = screen(&mut picker, 80, 24);
    assert!(release.contains("Day 12"), "{release}");
    assert_ne!(other, shown_code(&release));
    text(&mut picker, other);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert_eq!(picker.notice, NOT_SENT);
    assert_eq!(world.posts.get(), 1);
}

#[test]
fn prefilled_review_can_switch_to_masked_manual_entry() {
    let world = World::new();
    let mut picker = solved();
    confirming(&world, &mut picker);
    let frame = screen(&mut picker, 50, 20);
    assert!(frame.contains("Manual entry"), "{frame}");
    let prefilled_code = shown_code(&frame);
    send(&mut picker, KeyCode::Char('m'));
    picker.paste_text("manual-synthetic\r", None);
    let frame = screen(&mut picker, 50, 20);
    assert!(frame.contains("****************"), "{frame}");
    assert!(!frame.contains(ANSWER) && !frame.contains("manual-synthetic"));

    let request = send(&mut picker, KeyCode::Enter);
    assert!(matches!(&request, Some(Request::Submission(Job::Prepare {
        input_account: None, answer, target
    })) if answer.as_str() == "manual-synthetic" && target.part() == 1));
    world.work(&mut picker, request);
    ran(&mut picker, &[1], 1);
    assert!(picker.is_typing());
    assert_ne!(prefilled_code, shown_code(&screen(&mut picker, 80, 24)));
    text(&mut picker, prefilled_code);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert_eq!(world.posts.get(), 0);
}

#[test]
fn changing_selection_discards_a_prefill_and_its_late_review() {
    let world = World::new();
    let mut picker = solved();
    let request = send(&mut picker, KeyCode::Char('S'));
    picker.part.select(Some(1));
    picker.invalidate_prefill(None);
    world.work(&mut picker, request);
    let frame = screen(&mut picker, 50, 20);
    assert!(frame.contains("superseded"), "{frame}");
    assert!(!picker.is_typing());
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
    assert!(matches!(
        send(&mut picker, KeyCode::Enter),
        Some(Request::Open((2025, 12)))
    ));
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
    type_review_code(&mut picker);
    let request = send(&mut picker, KeyCode::Enter);
    world.work(&mut picker, request);
    let frame = screen(&mut picker, 50, 20);
    assert!(frame.contains("/2025/day/12"), "{frame}");
    let hit = picker
        .mouse
        .hits
        .borrow()
        .iter()
        .find_map(|&(area, hit)| matches!(hit, Hit::Key(KeyCode::Enter)).then_some(area))
        .unwrap();
    let click = crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: hit.x,
        row: hit.y,
        modifiers: KeyModifiers::NONE,
    };
    assert!(matches!(
        super::super::mouse::dispatch(&mut picker, None, click, std::time::Instant::now(), |_| {
            false
        }),
        Flow::Continue(Some(Request::Open((2025, 12))))
    ));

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
    let code = type_review_code(&mut picker);
    let Some(Request::Submission(job)) = send(&mut picker, KeyCode::Enter) else {
        panic!("typed code releases");
    };
    text(&mut picker, &code);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert!(matches!(world.reply(job.clone(), 2), Reply::Failed(_)));
    let reply = world.reply(job.clone(), 1);
    assert!(matches!(reply, Reply::Released(true)));
    picker.apply(Ok(Update::Submission(reply)));
    assert!(screen(&mut picker, 80, 24).contains("hold released"));
    assert!(matches!(world.reply(job, 1), Reply::Released(false)));
    text(&mut picker, &code);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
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
    type_review_code(&mut picker);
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
fn a_confirmation_that_was_not_shown_whole_cannot_be_accepted() {
    with_each_review(|picker, review| {
        review(picker);
        type_review_code(picker);
        for (width, height) in [(20, 8), (28, 10)] {
            screen(picker, width, height);
            assert!(send(picker, KeyCode::Enter).is_none());
            assert!(picker.is_typing() && picker.notice == TOO_SMALL);
        }
        screen(picker, 80, 24);
        assert!(send(picker, KeyCode::Enter).is_some());
    });
}

#[test]
fn confirmation_stays_closed_to_input_when_the_answer_cannot_wrap() {
    let world = World::new();
    let mut picker = loaded_picker();
    picker.submission.live = true;
    // Consecutive Hangul leading jamo form one grapheme.
    let answer = "ᄀ".repeat(20);
    assert!(send(&mut picker, KeyCode::Char('S')).is_none());
    text(&mut picker, &answer);
    let request = send(&mut picker, KeyCode::Enter);
    world.work(&mut picker, request);
    let wide = screen(&mut picker, 80, 24);
    assert!(wide.contains(&answer), "{wide}");
    text(&mut picker, shown_code(&wide));
    screen(&mut picker, 40, 12);
    assert!(send(&mut picker, KeyCode::Enter).is_none());
    assert_eq!(picker.notice, TOO_SMALL);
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
fn mixed_run_keeps_single_part_success_stale_and_recovery_prefills_its_own_account() {
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;

    let mut picker = solved();
    press(&mut picker, KeyCode::Esc);
    picker.apply(Ok(reported_run(
        &[(1, None), (2, Some("fresh second part"))],
        ExitStatus::from_raw(256),
        2,
    )));
    let display = screen(&mut picker, 80, 24);
    for expected in [
        ANSWER,
        "Stale result",
        "Panicked",
        "fresh second part",
        "synthetic part panic",
    ] {
        assert!(display.contains(expected), "{display}");
    }
    assert_eq!(display.matches("Stale result").count(), 1);
    assert_eq!(picker.copy_target(KeyCode::Char('1')), Some((1, ANSWER)));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('R')),
        Some(Request::Run((2025, 12), None))
    ));
    press(&mut picker, KeyCode::Char('d'));
    assert!(send(&mut picker, KeyCode::Char('S')).is_none());
    assert!(
        matches!(picker.overlay, Some(Overlay::Submission(Dialog::Entry { ref text, .. })) if text.is_empty())
    );
    press(&mut picker, KeyCode::Esc);

    press(&mut picker, KeyCode::Esc);
    picker.apply(Ok(reported_run(
        &[(1, Some("recovered"))],
        ExitStatus::default(),
        3,
    )));
    assert!(matches!(
        send(&mut picker, KeyCode::Char('S')),
        Some(Request::Submission(Job::Prepare { answer, input_account: Some(3), .. }))
            if answer.as_str() == "recovered"
    ));
}

#[test]
fn a_single_part_failure_keeps_the_answer_from_a_both_parts_run() {
    let mut picker = solved();
    press(&mut picker, KeyCode::Esc);
    ran(&mut picker, &[1, 2], 1);
    press(&mut picker, KeyCode::Esc);
    let target = Request::Run((2025, 12), Some(2)).target().unwrap();
    picker.apply(Ok(Update::Failed {
        target,
        error: "synthetic compile failure".into(),
    }));
    let display = screen(&mut picker, 80, 24);
    assert!(display.contains("synthetic compile failure"), "{display}");
    assert!(display.contains("Stale result"), "{display}");
    assert!(display.contains(ANSWER), "{display}");
    assert!(picker.prefill((2025, 12), 1, None).is_some());
    assert!(picker.prefill((2025, 12), 2, None).is_none());
    assert!(picker.prefill((2025, 12), 2, Some(None)).is_none());
}

#[test]
fn history_click_selects_without_reconciling_or_sending() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    use std::time::Instant;

    let mut picker = loaded_picker();
    picker.show(Dialog::History(History {
        account: NonZeroU64::MIN,
        year: 2025,
        cooldown: 0,
        request_status: "Shared request cooldown 900s".into(),
        attempts: [1, 2]
            .map(|part| SubmissionAttempt {
                timestamp_unix_seconds: NOW,
                target: PuzzlePart::new(2025, 12, part).unwrap(),
                outcome: SubmissionOutcome::Unknown,
            })
            .to_vec(),
        confirmations_unavailable: false,
        selected: 0,
    }));
    screen(&mut picker, 80, 24);
    let area = picker
        .mouse
        .hits
        .borrow()
        .iter()
        .find_map(|&(area, hit)| (hit == Hit::SubmissionHistory(1)).then_some(area))
        .unwrap();
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: area.x,
        row: area.y,
        modifiers: KeyModifiers::NONE,
    };
    assert!(matches!(
        super::super::mouse::dispatch(&mut picker, None, event, Instant::now(), |_| false),
        Flow::Continue(None)
    ));
    assert!(
        matches!(&picker.overlay, Some(Overlay::Submission(Dialog::History(history))) if history.selected == 1)
    );
    assert!(send(&mut picker, KeyCode::Char('r')).is_none());
    assert!(matches!(
        picker.overlay,
        Some(Overlay::Submission(Dialog::Entry {
            part: 2,
            release: Some(_),
            ..
        }))
    ));
}

#[test]
fn compact_submission_dialogs_keep_the_notice_visible_and_allow_scrolling() {
    let mut picker = loaded_picker();
    assert!(send(&mut picker, KeyCode::Char('S')).is_none());
    let display = screen(&mut picker, 28, 10);
    assert!(display.contains("Live submission is"), "{display}");
    assert!(display.contains("unavailable"), "{display}");
    assert!(send(&mut picker, KeyCode::PageDown).is_none());
    let display = screen(&mut picker, 28, 10);
    assert!(display.contains("/day/12"), "{display}");
    picker.show(Dialog::Message(
        "Submission error\nfirst detail\nsecond detail\nthird detail\nlast detail".into(),
    ));
    assert!(screen(&mut picker, 28, 10).contains("Submission error"));
    assert!(send(&mut picker, KeyCode::PageDown).is_none());
    assert!(screen(&mut picker, 28, 10).contains("last detail"));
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

// shortcut: the Unix child can isolate the platform data directory with HOME.
// Add Windows coverage when its known-folder path can be isolated for a child.
#[cfg(unix)]
#[test]
fn submission_worker_reloads_verified_star_and_updates_configured_readme() {
    use std::{fs, process::Command, sync::Arc};

    use sha2::{Digest, Sha256};

    use crate::application::progress::VerifiedStar;

    use super::super::{calendar, work::Task};

    const CHILD: &str = "AOC_TUI_SUBMISSION_WORKER_CHILD";
    const TOKEN: &str = "synthetic-worker-session";
    const NAME: &str = "cli::commands::tui::submission::tests::submission_worker_reloads_verified_star_and_updates_configured_readme";
    if std::env::var_os(CHILD).is_none() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", NAME, "--nocapture"])
            .current_dir(root)
            .env_clear()
            .env(CHILD, "1")
            .env("SESSION_ID", TOKEN)
            .env("HOME", root)
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_CACHE_HOME", root.join("cache"))
            .env("AOC_TOOLKIT_CACHE_DIR", root.join("toolkit"))
            // No registry executable is needed to render verified stars.
            .env("PATH", root)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let root = std::env::current_dir().unwrap();
    let sessions = root.join("toolkit/sessions");
    fs::create_dir_all(&sessions).unwrap();
    let fingerprint = hex::encode(Sha256::digest(TOKEN.as_bytes()));
    fs::write(sessions.join(format!("{fingerprint}.txt")), "1").unwrap();
    fs::write(
        root.join("aoc.toml"),
        "schema_version = 1\n[project]\nlanguage = 'rust'\nsolutions = 'src'\n\
         [runner]\nmanifest = 'Cargo.toml'\nprofile = 'dev'\n\
         [progress.readme]\nenabled = true\nupdate_on_sync = true\npath = 'progress.md'\n",
    )
    .unwrap();
    let readme_path = root.join("progress.md");
    fs::write(
        &readme_path,
        "Project introduction\n<!-- aoc-toolkit:progress:start -->\nOld progress\n<!-- aoc-toolkit:progress:end -->\nProject notes\n",
    ).unwrap();
    let project = Arc::new(Project::discover(&root).unwrap());
    let run_worker = |picker: &mut Picker, request| {
        let task = Task::spawn_with_submission(Arc::clone(&project), request, |project, job| {
            let sending = matches!(job, Job::Send(_));
            let posts = Cell::new(0);
            let reply = execute_with_transport(project, job, |session| {
                assert_eq!(session.account_id(), NonZeroU64::MIN);
                Ok(Fake {
                    posts: &posts,
                    account: session.account_id().get(),
                    lost: false,
                })
            });
            assert_eq!(posts.get(), u32::from(sending));
            reply
        })
        .unwrap();
        picker.task_started(&task);
        picker.finish_task(task);
    };

    let mut picker = solved();
    picker.data.as_mut().unwrap().account = Account::load();
    let star = |picker: &Picker| calendar::verified(calendar::snapshot(picker, 2025), 12, 1);
    assert_eq!(star(&picker), VerifiedStar::Unknown);
    let prepare = send(&mut picker, KeyCode::Char('S')).unwrap();
    run_worker(&mut picker, prepare);
    assert!(matches!(
        picker.overlay,
        Some(Overlay::Submission(Dialog::Confirm { .. }))
    ));
    assert!(screen(&mut picker, 80, 24).contains(ANSWER));
    type_review_code(&mut picker);
    let confirmed = send(&mut picker, KeyCode::Enter).unwrap();
    run_worker(&mut picker, confirmed);
    assert!(screen(&mut picker, 80, 24).contains("Correct"));
    assert_eq!(star(&picker), VerifiedStar::Earned);
    assert_worker_display(&project, &root, &mut picker);
    let history = SubmissionStore::global()
        .unwrap()
        .history(NonZeroU64::MIN, 2025)
        .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].outcome, SubmissionOutcome::Correct);
    assert_eq!(history[0].target, PuzzlePart::new(2025, 12, 1).unwrap());
    let readme = fs::read_to_string(readme_path).unwrap();
    assert!(
        readme.contains("[⭐?](https://adventofcode.com/2025/day/12)"),
        "{readme}"
    );
    assert!(readme.starts_with("Project introduction\n") && readme.ends_with("Project notes\n"));
    assert!(!readme.contains("Old progress") && !readme.contains(ANSWER));
}

#[cfg(unix)]
fn assert_worker_display(project: &Project, root: &std::path::Path, picker: &mut Picker) {
    use std::fs;
    send(picker, KeyCode::Esc);
    send(picker, KeyCode::Esc);
    let display = screen(picker, 100, 30);
    assert!(display.contains("★·"), "{display}");
    assert!(!root.join("toolkit/stars").exists());
    let cache = if cfg!(target_os = "macos") {
        root.join("Library/Caches")
    } else {
        root.join("cache")
    };
    assert!(!cache.join("kyrboforge/aoc-toolkit/network").exists());
    let network = cache.join("kyrboforge/aoc-toolkit/network");
    fs::create_dir_all(&network).unwrap();
    let until = unix_seconds().unwrap() + 900;
    fs::write(network.join("state.json"), format!(
        r#"{{"schema_version":1,"state":{{"next_request_at":0,"next_progress_at":0,"blocked_until":{until}}}}}"#
    )).unwrap();
    let posts = Cell::new(0);
    let reply = execute_with_transport(project, Job::History(2025), |session| {
        Ok(Fake {
            posts: &posts,
            account: session.account_id().get(),
            lost: false,
        })
    });
    picker.show(Dialog::Waiting("Reading local submission history…", None));
    picker.apply(Ok(Update::Submission(reply)));
    let display = screen(picker, 80, 24);
    assert!(
        display.contains("Shared request cooldown 8")
            || display.contains("Shared request cooldown 900"),
        "{display}"
    );
    assert_eq!(posts.get(), 0);
}

#[test]
fn confirmation_shows_full_details_at_50_columns() {
    let world = World::new();
    let mut picker = solved();
    confirming(&world, &mut picker);
    let display = screen(&mut picker, 50, 20);
    for expected in ["Account ", "Day 12", "Part 1", "Answer:"] {
        assert!(display.contains(expected), "{expected}: {display}");
    }
    type_review_code(&mut picker);
    assert!(send(&mut picker, KeyCode::Enter).is_some());
}

/// Runs `scenario` in a child process with an isolated cache, data directory and
/// `.env` session. No real credential store, session or network is touched.
#[cfg(unix)]
fn isolated(name: &str, scenario: impl FnOnce(&Review)) {
    use std::process::Command;

    const CHILD: &str = "AOC_TUI_SESSION_BINDING_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("cli::commands::tui::submission::tests::{name}"),
                "--nocapture",
            ])
            .current_dir(root)
            .env_clear()
            .env(CHILD, "1")
            .env("HOME", root)
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_CACHE_HOME", root.join("cache"))
            .env("AOC_TOOLKIT_CACHE_DIR", root.join("toolkit"))
            .env("PATH", root)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    scenario(&Review::new());
}

#[cfg(unix)]
struct Review {
    root: std::path::PathBuf,
    project: Project,
    posts: Cell<u32>,
}

#[cfg(unix)]
impl Review {
    const A: &'static str = "synthetic-binding-token-a";
    const B: &'static str = "synthetic-binding-token-b";

    fn new() -> Self {
        let root = std::env::current_dir().unwrap();
        std::fs::write(
            root.join("aoc.toml"),
            "schema_version = 1\n[project]\nlanguage = 'rust'\nsolutions = 'src'\n\
             [runner]\nmanifest = 'Cargo.toml'\nprofile = 'dev'\n",
        )
        .unwrap();
        let project = Project::discover(&root).unwrap();
        Self {
            root,
            project,
            posts: Cell::new(0),
        }
    }

    fn binding_file(&self, token: &str) -> std::path::PathBuf {
        use sha2::{Digest, Sha256};
        self.root.join("toolkit/sessions").join(format!(
            "{}.txt",
            hex::encode(Sha256::digest(token.as_bytes()))
        ))
    }

    /// Makes `token` the configured session, verified for `account`.
    fn session(&self, token: &str, account: u64) {
        let file = self.binding_file(token);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, account.to_string()).unwrap();
        std::fs::write(self.root.join(".env"), format!("SESSION_ID={token}\n")).unwrap();
    }

    fn run(&self, job: Job) -> Reply {
        execute_with_transport(&self.project, job, |session| {
            Ok(Fake {
                posts: &self.posts,
                account: session.account_id().get(),
                lost: false,
            })
        })
    }

    /// The Send job the TUI builds after a review of the current session.
    fn reviewed(&self) -> Job {
        let reply = self.run(Job::Prepare {
            target: PuzzlePart::new(2025, 12, 1).unwrap(),
            answer: Answer::new(ANSWER).unwrap(),
            input_account: Some(1),
        });
        let Reply::Confirm(pending, binding) = reply else {
            panic!("expected a review");
        };
        Job::Send(Arc::new(Mutex::new(Some((pending, binding)))))
    }

    /// The session changed: nothing is posted, the user is told to review again
    /// and the spent confirmation cannot be replayed even if the session returns.
    fn assert_blocked(&self, send: &Job, restore: impl FnOnce()) {
        let Reply::Failed(error) = self.run(send.clone()) else {
            panic!("a changed session must not send");
        };
        assert_eq!(error, SESSION_CHANGED);
        assert!(!error.contains(Self::A) && !error.contains(Self::B));
        assert_eq!(self.posts.get(), 0);
        restore();
        let Reply::Failed(error) = self.run(send.clone()) else {
            panic!("a spent confirmation must not send");
        };
        assert_eq!(error, "This confirmation was already used");
        assert_eq!(self.posts.get(), 0);
    }
}

#[cfg(unix)]
#[test]
fn same_account_token_rotation_after_review_sends_nothing() {
    isolated(
        "same_account_token_rotation_after_review_sends_nothing",
        |review| {
            review.session(Review::A, 1);
            let send = review.reviewed();
            review.session(Review::B, 1);
            review.assert_blocked(&send, || review.session(Review::A, 1));
        },
    );
}

#[cfg(unix)]
#[test]
fn account_switch_after_review_sends_nothing() {
    isolated("account_switch_after_review_sends_nothing", |review| {
        review.session(Review::A, 1);
        let send = review.reviewed();
        review.session(Review::B, 2);
        review.assert_blocked(&send, || review.session(Review::A, 1));
        // The same token re-bound to another account is rejected as well.
        review.session(Review::A, 1);
        let send = review.reviewed();
        std::fs::write(review.binding_file(Review::A), "2").unwrap();
        review.assert_blocked(&send, || review.session(Review::A, 1));
    });
}

#[cfg(unix)]
#[test]
fn removed_or_unreadable_session_or_binding_after_review_sends_nothing() {
    isolated(
        "removed_or_unreadable_session_or_binding_after_review_sends_nothing",
        |review| {
            let mutations: [&dyn Fn(); 3] = [
                // Unusable configured session.
                &|| std::fs::write(review.root.join(".env"), "SESSION_ID=\n").unwrap(),
                // Verified account binding removed.
                &|| std::fs::remove_file(review.binding_file(Review::A)).unwrap(),
                // Verified account binding unreadable.
                &|| std::fs::write(review.binding_file(Review::A), "not-an-account").unwrap(),
            ];
            for mutate in mutations {
                review.session(Review::A, 1);
                let send = review.reviewed();
                mutate();
                review.assert_blocked(&send, || review.session(Review::A, 1));
            }
        },
    );
}

#[cfg(unix)]
#[test]
fn unchanged_session_sends_the_reviewed_answer_exactly_once() {
    isolated(
        "unchanged_session_sends_the_reviewed_answer_exactly_once",
        |review| {
            review.session(Review::A, 1);
            let send = review.reviewed();
            assert!(matches!(review.run(send.clone()), Reply::Sent { .. }));
            assert_eq!(review.posts.get(), 1);
            assert!(matches!(review.run(send), Reply::Failed(_)));
            assert_eq!(review.posts.get(), 1);
        },
    );
}

#[test]
fn tui_and_cli_sends_share_one_binding_check() {
    let tui = include_str!("../submission.rs");
    let client = include_str!("../../../../client/submission.rs");
    // The TUI resolves a reviewed session only through the shared check, and the
    // CLI POST rechecks through the same function; neither compares tokens itself.
    assert_eq!(tui.matches("SubmissionSession::ensure_current(").count(), 1);
    assert_eq!(tui.matches(".binding() ==").count(), 0);
    let production = client.split("#[cfg(test)]").next().unwrap();
    assert_eq!(
        production
            .matches("Self::ensure_current(&self.binding())")
            .count(),
        1
    );
    assert_eq!(production.matches("current.binding() ==").count(), 1);
    assert_eq!(production.matches("Self::resolve()").count(), 1);
}
