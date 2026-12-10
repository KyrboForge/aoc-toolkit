use std::mem;
use std::process::ExitStatus;
use std::sync::atomic::Ordering;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::application::{
    output::{OutputStatus, OutputStream},
    run::RunExecution,
    testing::TestReport,
};

use super::super::{
    finish_work, handle_task_key,
    picker::Picker,
    should_quit, stop_work,
    tests::{loaded_picker, press, screen},
    work::{Update, tests::task},
};
use super::*;

const RUN: Target = Target {
    operation: Operation::Run,
    puzzle: (2025, 12),
    part: Some(2),
};
const WAIT: Duration = Duration::from_secs(5);

#[test]
fn slow_consumer_gets_a_coalesced_change_after_the_queue_fills() {
    struct Burst {
        tick: u32,
        polled: mpsc::Sender<u32>,
        resume: mpsc::Receiver<()>,
    }

    impl ChangeSource for Burst {
        fn poll(&mut self) -> Changes {
            self.tick += 1;
            let _ = self.polled.send(self.tick);
            match self.tick {
                1 => Changes {
                    warnings: vec!["first".into()],
                    ..Changes::default()
                },
                2 => Changes {
                    changed: true,
                    ..Changes::default()
                },
                3 => Changes {
                    warnings: vec!["latest".into()],
                    ..Changes::default()
                },
                4 => {
                    self.resume.recv_timeout(WAIT).unwrap();
                    Changes::default()
                }
                _ => Changes::default(),
            }
        }

        fn mark(&mut self) {}
    }

    let (polled, ticks) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let monitor = MonitorTask::spawn(Burst {
        tick: 0,
        polled,
        resume,
    })
    .unwrap();
    while ticks.recv_timeout(WAIT).unwrap() < 4 {}
    let queued: Vec<_> = monitor.changes.try_iter().collect();
    release.send(()).unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].warnings, ["first"]);
    let pending = monitor.changes.recv_timeout(WAIT).unwrap();
    assert!(pending.changed);
    assert_eq!(pending.warnings, ["latest"]);
    monitor.finish();
}

#[derive(Default)]
struct Source {
    next: Changes,
    dropped: Option<mpsc::Sender<()>>,
}

impl ChangeSource for Source {
    fn poll(&mut self) -> Changes {
        mem::take(&mut self.next)
    }

    fn mark(&mut self) {}
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Some(dropped) = &self.dropped {
            let _ = dropped.send(());
        }
    }
}

fn prepare(picker: &mut Picker, request: Request, source: Source) {
    picker.started(&request);
    picker.finish_task(task(request, move |_| {
        Ok(Update::WatchReady(Prepared {
            inputs: Inputs::default(),
            monitor: MonitorTask::spawn(source).unwrap(),
        }))
    }));
}

fn watching() -> Picker {
    let mut picker = loaded_picker();
    press(&mut picker, KeyCode::Enter);
    press(&mut picker, KeyCode::Down);
    let request = press(&mut picker, KeyCode::Char('W')).unwrap();
    prepare(&mut picker, request, Source::default());
    picker
}

fn change(picker: &mut Picker, task: Option<&Task>) {
    let mut source = Source {
        next: Changes {
            changed: true,
            warnings: vec![],
        },
        dropped: None,
    };
    let watch = picker.watch.as_mut().unwrap();
    watch.observe(poll_source(&mut source), task);
}

fn next(picker: &mut Picker, active: Option<&Task>) -> Option<Request> {
    picker.watch.as_mut().unwrap().next(active)
}

#[test]
fn watch_target_is_pinned_through_navigation_and_stops_with_w() {
    let mut picker = watching();
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, KeyCode::Up);
    assert_eq!(picker.puzzle(), Some((2025, 11)));
    press(&mut picker, KeyCode::Tab);
    let initial = next(&mut picker, None).unwrap();
    assert!(matches!(initial, Request::Watched(target, _) if target == RUN));

    let executing = task(initial, |_| Ok(Update::Cancelled));
    handle_task_key(&mut picker, Some(&executing), KeyCode::Char('W').into());
    assert!(picker.watch.is_none());
    assert!(executing.is_cancelled());
    picker.finish_task(executing);
    assert_eq!(picker.notice, "Watch stopped");
}

#[test]
fn starts_from_the_displayed_test_and_is_disabled_in_demo() {
    let mut picker = loaded_picker();
    picker.apply(Ok(Update::Tested {
        puzzle: (2025, 12),
        part: Some(1),
        report: TestReport { days: vec![] },
    }));
    picker.started(&Request::Run((2025, 12), Some(2)));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('W')),
        Some(Request::PrepareWatch(Target {
            operation: Operation::Test,
            puzzle: (2025, 12),
            part: Some(1),
        }))
    ));
    assert!(press(&mut Picker::new(true), KeyCode::Char('W')).is_none());
}

#[test]
fn changes_cancel_a_stale_watched_run_and_coalesce_until_it_is_joined() {
    let mut picker = watching();
    let active = task(next(&mut picker, None).unwrap(), |_| {
        Err("stale diagnostic".into())
    });
    let old_output = active.output.clone().unwrap();
    old_output.push(OutputStream::Stdout, b"stale watch output\n");
    picker.task_started(&active);
    handle_task_key(&mut picker, Some(&active), KeyCode::Char('l').into());
    assert!(screen(&mut picker, 80, 20).contains("out stale watch output"));
    // The change can arrive after capture has already reported an outcome.
    old_output.finish(OutputStatus::Failed);
    change(&mut picker, Some(&active));
    change(&mut picker, Some(&active));
    assert!(active.is_cancelled());
    assert!(next(&mut picker, Some(&active)).is_none());
    picker.finish_task(active);
    assert!(picker.failures.is_empty());
    let cancelled = screen(&mut picker, 80, 20);
    assert!(cancelled.contains("Cancelled"), "{cancelled}");
    assert!(cancelled.contains("out stale watch output"), "{cancelled}");
    let rerun = next(&mut picker, None).unwrap();
    assert!(matches!(rerun, Request::Watched(target, _) if target == RUN));
    assert!(next(&mut picker, None).is_none());
    let fresh = task(rerun, |_| Ok(Update::Cancelled));
    fresh
        .output
        .as_ref()
        .unwrap()
        .push(OutputStream::Stderr, b"fresh watch output\n");
    picker.task_started(&fresh);
    let display = screen(&mut picker, 80, 20);
    assert!(display.contains("Running"), "{display}");
    assert!(display.contains("err fresh watch output"), "{display}");
    assert!(!display.contains("stale watch output"), "{display}");
    picker.finish_task(fresh);
}

#[test]
fn manual_rerun_finishes_before_the_queued_watch_run() {
    let mut picker = watching();
    next(&mut picker, None).unwrap();
    let manual = press(&mut picker, KeyCode::Char('R')).unwrap();
    assert!(matches!(manual, Request::Run((2025, 12), Some(2))));
    let active = task(manual, |_| Ok(Update::Notice("manual completion")));
    change(&mut picker, Some(&active));
    assert!(!active.is_cancelled());
    assert!(next(&mut picker, Some(&active)).is_none());
    picker.finish_task(active);
    assert_eq!(picker.notice, "manual completion");
    assert!(matches!(next(&mut picker, None), Some(Request::Watched(target, _)) if target == RUN));
}

fn finish_run(picker: &mut Picker, request: Request, diagnostics: &'static str) {
    let target = request.target().unwrap();
    picker.started(&request);
    picker.finish_task(task(request, move |_| {
        Ok(Update::Ran {
            puzzle: target.puzzle,
            part: target.part,
            execution: RunExecution {
                status: ExitStatus::default(),
                diagnostics: diagnostics.into(),
                progress_report: None,
                execution_report: None,
            },
            local: None,
            account: None,
            input_account: None,
            warning: None,
        })
    }));
}

#[test]
fn opens_the_watched_part_after_a_manual_run_of_another_part() {
    let mut picker = watching();
    let watched = next(&mut picker, None).unwrap();
    finish_run(&mut picker, watched, "synthetic watched result");
    press(&mut picker, KeyCode::Up);
    let manual = press(&mut picker, KeyCode::Enter).unwrap();
    finish_run(&mut picker, manual, "synthetic manual result");
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, KeyCode::Char('d'));
    assert!(screen(&mut picker, 80, 20).contains("synthetic manual result"));

    press(&mut picker, KeyCode::Char('D'));
    assert!(screen(&mut picker, 80, 20).contains("synthetic watched result"));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('R')),
        Some(Request::Run((2025, 12), Some(2)))
    ));
}

#[test]
fn watched_run_keeps_result_for_another_part_open() {
    let mut picker = watching();
    let watched = next(&mut picker, None).unwrap();
    finish_run(&mut picker, watched, "synthetic watched result");
    press(&mut picker, KeyCode::Up);
    let manual = press(&mut picker, KeyCode::Enter).unwrap();
    finish_run(&mut picker, manual, "synthetic manual result");
    press(&mut picker, KeyCode::Char('d'));
    assert!(screen(&mut picker, 80, 20).contains("synthetic manual result"));

    change(&mut picker, None);
    let watched = next(&mut picker, None).unwrap();
    finish_run(&mut picker, watched, "synthetic watched rerun");
    assert!(screen(&mut picker, 80, 20).contains("synthetic manual result"));
    assert!(matches!(
        press(&mut picker, KeyCode::Char('R')),
        Some(Request::Run((2025, 12), Some(1)))
    ));
}

#[test]
fn watched_failure_preserves_focus_and_waits_for_a_change() {
    let mut picker = watching();
    press(&mut picker, KeyCode::Esc);
    press(&mut picker, KeyCode::Up);
    picker.apply(Ok(Update::Tested {
        puzzle: (2025, 11),
        part: None,
        report: TestReport { days: vec![] },
    }));
    let active = task(next(&mut picker, None).unwrap(), |_| {
        Err("synthetic compilation error".into())
    });
    picker.finish_task(active);
    assert!(matches!(
        picker.result_view,
        Some(super::super::picker::ResultView::Test((2025, 11), None))
    ));
    assert!(next(&mut picker, None).is_none());
    press(&mut picker, KeyCode::Char('D'));
    assert!(screen(&mut picker, 60, 16).contains("synthetic compilation error"));
    change(&mut picker, None);
    assert!(matches!(next(&mut picker, None), Some(Request::Watched(target, _)) if target == RUN));
}

#[test]
fn x_clears_the_queued_rerun_but_accepts_later_changes() {
    let mut picker = watching();
    let active = task(next(&mut picker, None).unwrap(), |_| Ok(Update::Cancelled));
    change(&mut picker, Some(&active));
    handle_task_key(&mut picker, Some(&active), KeyCode::Char('x').into());
    assert!(active.is_cancelled());
    picker.finish_task(active);
    assert!(next(&mut picker, None).is_none());
    change(&mut picker, None);
    assert!(next(&mut picker, None).is_some());
}

#[test]
fn quit_cancels_and_joins_the_worker_and_drops_the_monitor() {
    for key in [
        KeyCode::Char('q').into(),
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
    ] {
        let (dropped, drop_event) = mpsc::channel();
        let mut picker = loaded_picker();
        prepare(
            &mut picker,
            Request::PrepareWatch(RUN),
            Source {
                next: Changes::default(),
                dropped: Some(dropped),
            },
        );
        let (unblock, worker_gate) = mpsc::channel();
        let (finished, worker_event) = mpsc::channel();
        let active = task(next(&mut picker, None).unwrap(), move |flag| {
            worker_gate.recv_timeout(WAIT).unwrap();
            finished.send(flag.load(Ordering::Relaxed)).unwrap();
            Ok(Update::Cancelled)
        });
        assert!(should_quit(key));
        let monitor = stop_work(&mut picker, Some(&active));
        unblock.send(()).unwrap();
        finish_work(Some(active), monitor);
        assert!(worker_event.try_recv().unwrap());
        assert_eq!(drop_event.try_recv(), Ok(()));
        assert!(picker.watch.is_none());
    }
}

#[test]
fn shows_watch_status_in_compact_and_split_layouts() {
    let mut picker = watching();
    let pending = screen(&mut picker, 28, 10);
    assert!(pending.contains("Watch Run 2025/12.2 pending"), "{pending}");
    let active = task(next(&mut picker, None).unwrap(), |_| {
        Err("synthetic error".into())
    });
    picker.finish_task(active);
    let warning = Changes {
        changed: false,
        warnings: vec!["synthetic monitor warning".into()],
    };
    picker.watch.as_mut().unwrap().observe(warning, None);
    let wide = screen(&mut picker, 100, 24);
    assert!(wide.contains("Watching Run 2025/12.2"), "{wide}");
    assert!(wide.contains("Last: Run failed"), "{wide}");
    assert!(wide.contains("synthetic monitor warning"), "{wide}");
}

#[test]
fn watch_banner_tone_follows_the_last_outcome() {
    use ratatui::{Terminal, backend::TestBackend};
    let banner_fill = |picker: &mut Picker| {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal
            .draw(|frame| super::super::view::draw(frame, picker, None))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        let (x, y) = (0..24)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .find(|&(x, y)| buffer[(x, y)].symbol() == "W" && buffer[(x + 1, y)].symbol() == "a")
            .expect("banner text");
        buffer[(x, y)].bg
    };
    let theme = picker_theme();
    let mut picker = watching();
    let active = task(next(&mut picker, None).unwrap(), |_| {
        Err("synthetic error".into())
    });
    picker.finish_task(active);
    picker.watch.as_mut().unwrap().last = Some("Ran OK");
    assert_eq!(
        banner_fill(&mut picker),
        theme.surfaces.success_fill.bg.unwrap()
    );
    picker.watch.as_mut().unwrap().last = Some("Run failed");
    assert_eq!(
        banner_fill(&mut picker),
        theme.surfaces.error_fill.bg.unwrap()
    );
}

fn picker_theme() -> crate::cli::commands::tui::theme::Theme {
    crate::cli::commands::tui::theme::Theme::default()
}
