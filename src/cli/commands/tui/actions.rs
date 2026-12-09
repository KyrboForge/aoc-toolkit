//! One table of actions per context. It drives the footer and the command palette;
//! both end up in the same key handling as the keyboard.

use crossterm::event::KeyCode;

use super::{
    benchmark::BenchmarkTab,
    picker::{Panel, Picker, ResultView},
    work::{Account, Task},
};

pub(super) struct Action {
    pub key: KeyCode,
    pub label: &'static str,
    /// Wide and narrow footer text; `None` keeps the action out of the footer.
    pub footer: Option<(&'static str, &'static str)>,
    pub unavailable: Option<&'static str>,
}

impl Action {
    fn hint(mut self, wide: &'static str, narrow: &'static str) -> Self {
        self.footer = Some((wide, narrow));
        self
    }

    pub(super) fn key_name(&self) -> String {
        key_name(self.key)
    }
}

pub(super) fn key_name(key: KeyCode) -> String {
    match key {
        KeyCode::Enter => "Enter".into(),
        KeyCode::Char(ch) => ch.to_string(),
        code => code.to_string(),
    }
}

fn action(key: KeyCode, label: &'static str, unavailable: Option<&'static str>) -> Action {
    Action {
        key,
        label,
        footer: None,
        unavailable,
    }
}

fn key(ch: char, label: &'static str, unavailable: Option<&'static str>) -> Action {
    action(KeyCode::Char(ch), label, unavailable)
}

fn need(met: bool, reason: &'static str) -> Option<&'static str> {
    (!met).then_some(reason)
}

fn idle(task: Option<&Task>) -> Option<&'static str> {
    need(task.is_none(), "task running")
}

fn live(picker: &Picker) -> Option<&'static str> {
    need(!picker.demo, "demo mode")
}

fn cancel(task: Option<&Task>) -> Action {
    let cancellable = task.is_some_and(|task| task.request.can_cancel() && !task.is_cancelled());
    key(
        'x',
        "Cancel running task",
        need(cancellable, "nothing to cancel"),
    )
    .hint("x Cancel", "x Cancel")
}

/// Actions available from every non-benchmark screen, in footer order.
pub(super) fn global(picker: &Picker, task: Option<&Task>) -> Vec<Action> {
    let mut actions = Vec::new();
    if !picker.benchmark.open && picker.console.is_none() {
        actions.push(key('l', "Open console", None).hint("l Console", "l Console"));
    }
    actions.push(key('?', "Keyboard help", None).hint("? Help", "? Help"));
    actions.push(key('q', "Quit", None).hint("q Quit", "q Quit"));
    actions.push(key(':', "Command palette", None).hint(": Actions", ": Actions"));
    if picker.watch.is_some() {
        actions.push(key('W', "Stop watch", None).hint("W Stop", "W Stop"));
        if !picker.benchmark.open && picker.console.is_none() {
            let result = need(picker.watched_result().is_some(), "no watched result yet");
            actions.push(
                key('D', "Open watched result", result).hint("D Watch result", "D Watch result"),
            );
        }
    } else {
        let target = need(picker.watch_target().is_some(), "nothing runnable here");
        actions.push(
            key(
                'W',
                "Watch selected target",
                live(picker).or(idle(task)).or(target),
            )
            .hint("W Watch", "W Watch"),
        );
    }
    actions.push(key(',', "Settings", None));
    actions.push(key('a', "Support Advent of Code", None));
    actions
}

/// Actions of the current screen, in footer order.
pub(super) fn context(picker: &Picker, task: Option<&Task>) -> Vec<Action> {
    if picker.benchmark.open {
        return benchmark(picker, task);
    }
    if let Some(console) = &picker.console {
        let target = need(console.target().is_some(), "no target shown");
        return vec![
            cancel(task),
            key('R', "Rerun shown target", idle(task).or(target)).hint("R Rerun", "R Rerun"),
            action(KeyCode::Home, "Scroll to top", None),
            action(KeyCode::End, "Follow output", None),
            action(KeyCode::Esc, "Close console", None),
        ];
    }
    let mut actions = vec![cancel(task)];
    if let Some(view) = picker.result_view {
        result(picker, task, view, &mut actions);
        return actions;
    }
    if picker.is_dashboard() {
        let latest = need(
            picker.latest_current_puzzle().is_some(),
            "no puzzle unlocked",
        );
        actions.extend([
            action(KeyCode::Enter, "Open selected day", None),
            action(KeyCode::Tab, "Switch to puzzles", None),
            key('t', "Go to latest puzzle", live(picker).or(latest)),
            key('r', "Run both parts", runnable(picker, task)).hint("r Run both", "r Run"),
        ]);
        solver(picker, task, &mut actions);
        actions.push(submit(picker, task));
    } else {
        puzzle(picker, task, &mut actions);
    }
    let registry = need(picker.data.is_some(), "project not loaded");
    actions.extend([
        key('u', "Reload project", live(picker).or(idle(task))).hint("u Reload", "u Reload"),
        key(
            's',
            "Sync verified stars",
            live(picker).or(idle(task)).or(registry),
        )
        .hint("s Sync stars", "s Sync"),
        benchmark_entry(picker),
        key(
            'R',
            "Rerun last run or test",
            idle(task).or(need(picker.last_target.is_some(), "nothing ran yet")),
        )
        .hint("R Rerun", "R Rerun"),
    ]);
    let shown = if picker.is_dashboard() {
        picker.last_target.map(|target| target.puzzle)
    } else {
        picker.puzzle()
    };
    let stored = need(picker.result_for(shown).is_some(), "no result yet");
    actions.push(key('d', "Show result or diagnostics", stored).hint("d Result", "d Result"));
    actions.push(history(picker, task));
    actions
}

/// Recommend an existing dashboard shortcut. Enter still opens the day list.
pub(super) fn dashboard_primary(picker: &Picker, task: Option<&Task>) -> Option<(KeyCode, String)> {
    let context = context(picker, task);
    let available = |key| {
        context
            .iter()
            .any(|action| action.key == key && action.unavailable.is_none())
    };
    if available(KeyCode::Char('x')) {
        return Some((KeyCode::Char('x'), "Cancel".into()));
    }
    let Some(puzzle) = picker.puzzle() else {
        return available(KeyCode::Char('u'))
            .then(|| (KeyCode::Char('u'), "Reload project".into()));
    };
    let (_, day) = puzzle;
    let session_configured = matches!(
        picker.account(),
        Some(Account::Known { .. } | Account::Unverified)
    );
    let cached = super::calendar::input_cache(picker, puzzle) == Some(true);
    [
        (KeyCode::Char('n'), "Create day", true),
        (KeyCode::Char('r'), "Run day", cached),
        (
            KeyCode::Char('f'),
            "Fetch day",
            session_configured && !cached,
        ),
        (KeyCode::Char('o'), "Read day", true),
        (KeyCode::Enter, "Open day", true),
    ]
    .into_iter()
    .find(|&(key, _, relevant)| relevant && available(key))
    .map(|(key, label, _)| (key, format!("{label} {day:02}")))
}

/// A closed gate only shows the unavailable dialog, which needs no task.
fn submit_idle(picker: &Picker, task: Option<&Task>) -> Option<&'static str> {
    idle(task).filter(|_| picker.submission.live)
}

fn submit(picker: &Picker, task: Option<&Task>) -> Action {
    let open = need(picker.openable(), "puzzle not unlocked");
    let ready = live(picker).or(submit_idle(picker, task)).or(open);
    key('S', "Submit answer", ready)
}

fn history(picker: &Picker, task: Option<&Task>) -> Action {
    key('H', "Submission history", live(picker).or(idle(task)))
}

fn benchmark_entry(picker: &Picker) -> Action {
    let open = need(picker.can_open_benchmark(), "project not loaded");
    key('b', "Open benchmark workspace", open).hint("b Benchmark", "b Bench")
}

fn runnable(picker: &Picker, task: Option<&Task>) -> Option<&'static str> {
    live(picker)
        .or(idle(task))
        .or(need(picker.runnable(), "no runnable solver selected"))
}

/// Solver and input actions of the selected puzzle.
fn solver(picker: &Picker, task: Option<&Task>, actions: &mut Vec<Action>) {
    let ready = live(picker).or(idle(task));
    let unlocked = ready.or(need(picker.openable(), "puzzle not unlocked"));
    actions.extend([
        key(
            'n',
            "Create solver",
            ready.or(need(picker.creatable(), "nothing to create")),
        )
        .hint("n New", "n New"),
        key('f', "Fetch input", unlocked).hint("f Fetch", "f Fetch"),
        key('F', "Force refresh input", unlocked).hint("F Refresh input", "F Refresh input"),
        key('o', "Open puzzle in browser", unlocked).hint("o Puzzle", "o Puzzle"),
    ]);
}

fn puzzle(picker: &Picker, task: Option<&Task>, actions: &mut Vec<Action>) {
    let days = picker.panel == Panel::Days;
    let runnable = runnable(picker, task);
    let tested = picker.puzzle().is_some_and(|puzzle| {
        picker
            .tests
            .contains_key(&(puzzle, picker.selected_test_part()))
    });
    if days {
        let selected = need(picker.selected().is_some(), "no day selected");
        actions.push(action(KeyCode::Enter, "Open day details", selected));
    } else {
        actions.push(action(KeyCode::Esc, "Back to days", None));
    }
    actions.extend([
        action(KeyCode::Tab, "Switch to dashboard", None),
        key('t', "Run native tests", runnable).hint("t Test", "t Test"),
        key(
            'T',
            "Show last test result",
            runnable.or(need(tested, "not tested yet")),
        )
        .hint("T Test result", "T Test result"),
        if days {
            key('r', "Run both parts", runnable).hint("r Run both", "r Run")
        } else {
            action(KeyCode::Enter, "Run selected part", runnable)
                .hint("Enter Run part", "Enter Run")
        },
    ]);
    solver(picker, task, actions);
    let submit = submit(picker, task);
    actions.push(if days {
        submit
    } else {
        submit.hint("S Submit", "S Submit")
    });
    // The result cards name their own copy keys; keep the footer short.
    let first_copy = actions.len();
    copy(picker, task, actions);
    for action in &mut actions[first_copy..] {
        action.footer = None;
    }
}

fn result(picker: &Picker, task: Option<&Task>, view: ResultView, actions: &mut Vec<Action>) {
    actions.push(action(KeyCode::Esc, "Close result", None));
    if matches!(view, ResultView::Run(..)) {
        actions.push(benchmark_entry(picker));
        let ready = live(picker).or(submit_idle(picker, task));
        actions.push(key('S', "Submit answer", ready).hint("S Submit", "S Submit"));
        actions.push(history(picker, task));
    }
    actions.push(match view {
        ResultView::Run(puzzle, part)
            if picker
                .runs
                .get(&(puzzle, part))
                .is_some_and(|run| run.result.is_err()) =>
        {
            key('R', "Retry", idle(task)).hint("R Retry", "R Retry")
        }
        ResultView::Failure(_) => key('R', "Retry", idle(task)).hint("R Retry", "R Retry"),
        ResultView::Registry => {
            key('R', "Reload registry", idle(task)).hint("R Reload", "R Reload")
        }
        _ => key('R', "Rerun", idle(task)).hint("R Rerun", "R Rerun"),
    });
    copy(picker, task, actions);
}

fn copy(picker: &Picker, task: Option<&Task>, actions: &mut Vec<Action>) {
    let answer = |code| idle(task).or(need(picker.copy_target(code).is_some(), "no answer"));
    if let Some((part, _)) = picker.copy_target(KeyCode::Char('c')) {
        let hint = if part == 1 {
            "c Copy part 1"
        } else {
            "c Copy part 2"
        };
        actions.push(key('c', "Copy answer", idle(task)).hint(hint, hint));
    }
    let mut one = key('1', "Copy part 1 answer", answer(KeyCode::Char('1')));
    let two = key('2', "Copy part 2 answer", answer(KeyCode::Char('2')));
    if two.unavailable.is_none() && one.unavailable.is_none() {
        one = one.hint("1/2 Copy part", "1/2 Copy part");
    }
    actions.extend([one, two]);
}

fn benchmark(picker: &Picker, task: Option<&Task>) -> Vec<Action> {
    let workspace = &picker.benchmark;
    if workspace.warnings_modal.is_some() {
        return vec![action(KeyCode::Esc, "Close warnings", None)];
    }
    if workspace.in_flight.is_some() {
        return vec![key('x', "Cancel benchmark", None)];
    }
    let runnable = workspace
        .puzzle
        .is_some_and(|puzzle| picker.is_puzzle_runnable(puzzle));
    let start = idle(task).or(need(runnable, "no runnable solver"));
    let rerun = idle(task).or(need(workspace.last_config.is_some(), "no previous run"));
    // `s` starts from every tab; Enter means something else outside the run tab.
    let mut actions = vec![
        key('s', "Start benchmark", start),
        key('r', "Rerun previous benchmark", rerun),
        key('b', "Benchmark run tab", None),
        key('h', "Benchmark history", None),
        key('c', "Compare benchmarks", None),
        key('t', "Benchmark trend", None),
    ];
    if workspace.tab == BenchmarkTab::Run {
        let details = need(workspace.last_result.is_some(), "no result yet");
        actions.push(key('d', "Benchmark details", details));
    }
    actions.push(key(
        'w',
        "Benchmark warnings",
        need(!workspace.warnings.is_empty(), "no warnings"),
    ));
    actions.push(action(KeyCode::Esc, "Back", None));
    actions
}
