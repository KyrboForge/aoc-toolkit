use std::cell::RefCell;
use std::sync::atomic::AtomicUsize;
use std::time::Instant;

use super::*;

/// Reports one change each time the scripted counter is raised.
struct Scripted<'a>(&'a AtomicUsize);

impl ChangeSource for Scripted<'_> {
    fn poll(&mut self) -> Changes {
        let changed = self.0.load(Ordering::SeqCst) > 0;
        if changed {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
        Changes {
            changed,
            warnings: Vec::new(),
        }
    }

    fn mark(&mut self) {}
}

/// Drives the loop: `on_event` sees every event and may raise changes or stop.
fn drive<R: Send>(
    changes: &AtomicUsize,
    execute: impl FnMut(&AtomicBool) -> R + Send,
    mut on_event: impl FnMut(Event<R>, &AtomicBool),
) {
    let shutdown = AtomicBool::new(false);
    watch(&mut Scripted(changes), &shutdown, None, execute, |event| {
        on_event(event, &shutdown);
    });
}

fn wait_for(flag: &AtomicBool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !flag.load(Ordering::Relaxed) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(1));
    }
    flag.load(Ordering::Relaxed)
}

#[test]
fn changes_during_a_run_cancel_it_and_coalesce_without_overlap() {
    let changes = AtomicUsize::new(0);
    let running = AtomicUsize::new(0);
    let runs = AtomicUsize::new(0);
    let log = RefCell::new(Vec::new());

    drive(
        &changes,
        |cancelled| {
            assert_eq!(running.fetch_add(1, Ordering::SeqCst), 0, "overlap");
            let run = runs.fetch_add(1, Ordering::SeqCst);
            // The first run hangs until cancelled as stale, and outlives
            // every change.
            if run == 0 {
                assert!(wait_for(cancelled));
            }
            while changes.load(Ordering::SeqCst) > 0 {
                thread::yield_now();
            }
            running.fetch_sub(1, Ordering::SeqCst);
            run
        },
        |event, shutdown| match event {
            Event::Started if log.borrow().is_empty() => {
                changes.store(3, Ordering::SeqCst);
                log.borrow_mut().push("started".to_owned());
            }
            Event::Cancelled => log.borrow_mut().push("cancelled".to_owned()),
            Event::Finished(run) => log.borrow_mut().push(format!("finished:{run}")),
            Event::Waiting => shutdown.store(true, Ordering::Relaxed),
            _ => {}
        },
    );

    assert_eq!(log.into_inner(), ["started", "cancelled", "finished:1"]);
}

#[test]
fn failures_and_panics_keep_watching_until_recovery() {
    let mut attempt = 0;
    let mut outcomes = Vec::new();

    let changes = AtomicUsize::new(0);
    drive(
        &changes,
        move |_| {
            attempt += 1;
            assert!(attempt != 2, "synthetic worker panic");
            if attempt < 4 {
                Err(attempt)
            } else {
                Ok(attempt)
            }
        },
        |event, shutdown| match event {
            Event::Finished(result) => {
                outcomes.push(Some(result));
                if result.is_ok() {
                    shutdown.store(true, Ordering::Relaxed);
                }
            }
            Event::Panicked => outcomes.push(None),
            Event::Waiting => changes.store(1, Ordering::SeqCst),
            _ => {}
        },
    );

    assert_eq!(outcomes, [Some(Err(1)), None, Some(Err(3)), Some(Ok(4))]);
}

#[test]
fn shutdown_cancels_the_active_run_and_joins_the_worker() {
    let finished = AtomicBool::new(false);
    let mut observed = false;

    drive(
        &AtomicUsize::new(0),
        |cancelled| {
            assert!(wait_for(cancelled));
            finished.store(true, Ordering::Relaxed);
        },
        |event, shutdown| match event {
            Event::Started => shutdown.store(true, Ordering::Relaxed),
            Event::Cancelled => observed = true,
            Event::Waiting => panic!("no waiting after shutdown"),
            _ => {}
        },
    );

    assert!(finished.load(Ordering::Relaxed));
    assert!(observed);
}

#[test]
fn failed_startup_plan_waits_for_a_change_before_retrying() {
    let changes = AtomicUsize::new(0);
    let shutdown = AtomicBool::new(false);
    let mut reports = Vec::new();
    watch(
        &mut Scripted(&changes),
        &shutdown,
        Some("startup failure"),
        |_| "recovered",
        |event| match event {
            Event::Finished(result) => reports.push(result),
            Event::Started => assert_eq!(reports, ["startup failure"]),
            Event::Waiting if reports.len() == 1 => changes.store(1, Ordering::SeqCst),
            Event::Waiting => shutdown.store(true, Ordering::Relaxed),
            _ => {}
        },
    );
    assert_eq!(reports, ["startup failure", "recovered"]);
}
