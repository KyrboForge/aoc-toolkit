mod actions;
mod benchmark;
mod calendar;
mod cards;
mod components;
mod console;
mod dashboard;
mod mouse;
mod palette;
mod picker;
mod result;
mod settings;
mod submission;
mod support;
mod theme;
mod view;
mod watch;
mod welcome;
mod work;

use std::io::{self, IsTerminal};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers,
};
use ratatui::DefaultTerminal;

use crate::cli::error::CliError;
use crate::project::{Project, ProjectError};

use picker::Picker;
use watch::MonitorTask;
use work::{Request, Task, Update};

pub(crate) fn execute(demo: bool) -> Result<(), CliError> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(CliError::TuiTerminalRequired);
    }

    let project = if demo {
        None
    } else {
        let cwd = std::env::current_dir().map_err(CliError::CurrentDirectory)?;
        let project = match Project::discover(&cwd) {
            Ok(project) => project,
            Err(ProjectError::NotFound { .. }) => {
                let Some(privacy_hooks) = welcome::choose_init(&cwd)? else {
                    return Ok(());
                };
                if let Some(error) = super::init::execute_current(privacy_hooks)?
                    && !welcome::continue_without_hooks(&error)?
                {
                    return Ok(());
                }
                Project::discover(&cwd)?
            }
            Err(error) => return Err(error.into()),
        };
        Some(Arc::new(project))
    };
    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(error) => {
            ratatui::restore();
            return Err(CliError::Tui(error));
        }
    };

    release_reporting_on_panic();

    let mut picker = Picker::new(demo);
    picker.settings = settings::Settings::from_user(demo);
    picker.theme = picker.settings.theme();
    if let Some(warning) = &picker.settings.warning {
        picker.notice.clone_from(warning);
    }
    let mut task = None;
    let result = enable_bracketed_paste()
        .and_then(|()| event_loop(&mut terminal, &mut picker, project.as_ref(), &mut task));
    let monitor = stop_work(&mut picker, task.as_ref());
    release_reporting();
    let restored = ratatui::try_restore();
    finish_work(task, monitor);

    result.and(restored).map_err(CliError::Tui)
}

fn enable_bracketed_paste() -> io::Result<()> {
    match crossterm::execute!(io::stdout(), EnableBracketedPaste) {
        Err(error) if cfg!(windows) && error.kind() == io::ErrorKind::Unsupported => Ok(()),
        result => result,
    }
}

fn release_reporting() {
    // Restore reporting before leaving raw mode, which can restore Windows console flags.
    let _ = crossterm::execute!(io::stdout(), DisableBracketedPaste);
    let _ = mouse::capture(false);
}

fn release_reporting_on_panic() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        release_reporting();
        previous(info);
    }));
}

fn stop_work(picker: &mut Picker, task: Option<&Task>) -> Option<MonitorTask> {
    if let Some(task) = task {
        task.cancel();
    }
    Some(picker.watch.take()?.prepared?.monitor)
}

fn finish_work(task: Option<Task>, monitor: Option<MonitorTask>) {
    // Both workers can be joined after restoring the user's terminal.
    if let Some(monitor) = monitor {
        monitor.finish();
    }
    if let Some(task) = task
        && let Ok(Update::WatchReady(prepared)) = task.finish()
    {
        prepared.monitor.finish();
    }
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    picker: &mut Picker,
    project: Option<&Arc<Project>>,
    task: &mut Option<Task>,
) -> io::Result<()> {
    if let Some(project) = project {
        *task = Some(start_task(picker, project, Request::Load)?);
    }

    // Keep ownership of copied text while the TUI is open on X11 and Wayland.
    let mut clipboard = None;
    let mut captured = false;
    loop {
        poll_watch(picker, task.as_ref());
        if let Some(active) = &task {
            for update in active.drain_updates() {
                picker.apply(Ok(update));
            }
        }
        if task.as_ref().is_some_and(Task::is_finished)
            && let Some(finished) = task.take()
        {
            for update in finished.drain_updates() {
                picker.apply(Ok(update));
            }
            picker.finish_task(finished);
        }
        // Keys typed before a confirmation appeared must not answer it.
        if std::mem::take(&mut picker.submission.flush_input) {
            while event::poll(Duration::ZERO)? {
                event::read()?;
            }
        }
        if captured != picker.settings.saved.mouse {
            captured = picker.settings.saved.mouse;
            mouse::capture(captured)?;
        }
        terminal.draw(|frame| view::draw(frame, picker, task.as_ref()))?;

        let timeout = (task.is_some() || picker.watch.is_some()).then(|| {
            if task.is_none() && picker.watch.as_ref().is_some_and(watch::Watch::is_ready) {
                Duration::ZERO
            } else {
                Duration::from_millis(100)
            }
        });
        let Some(event) = next_event(timeout)? else {
            if let Some(watch) = &mut picker.watch
                && let Some(request) = watch.next(task.as_ref())
                && let Some(project) = project
            {
                *task = Some(start_task(picker, project, request)?);
            }
            continue;
        };
        // A source change that arrived while waiting wins over this input.
        if poll_watch(picker, task.as_ref()) {
            continue;
        }
        let copy = |answer: &str| copy_answer(&mut clipboard, answer).is_ok();
        let flow = match event {
            Event::Key(key) => {
                // Without bracketed paste, pasted characters can arrive in separate reads.
                let pending = picker.is_confirmation_character(key)
                    && event::poll(Duration::from_millis(15))?;
                dispatch_terminal_key(picker, task.as_ref(), key, pending, copy)
            }
            Event::Paste(text) => {
                picker.paste_text(&text, task.as_ref());
                continue;
            }
            Event::Mouse(event) => {
                mouse::dispatch(picker, task.as_ref(), event, Instant::now(), copy)
            }
            _ => continue,
        };
        let request = match flow {
            Flow::Quit => return Ok(()),
            Flow::Continue(request) => request,
        };
        if let Some(request) = request
            && task.is_none()
            && let Some(project) = project
        {
            *task = Some(start_task(picker, project, request)?);
        }
    }
}

/// Polls the watch. True when a pending rerun has just discarded a prefilled answer.
fn poll_watch(picker: &mut Picker, task: Option<&Task>) -> bool {
    let Some(watch) = &mut picker.watch else {
        return false;
    };
    watch.poll(task);
    if !watch.is_pending() {
        return false;
    }
    let target = watch.target;
    let prefilled = picker.has_prefill();
    picker.invalidate_prefill(Some(target));
    prefilled && !picker.has_prefill()
}

/// Waits for an event worth a redraw; `None` once `timeout` has passed.
fn next_event(timeout: Option<Duration>) -> io::Result<Option<Event>> {
    let deadline = timeout.map(|timeout| Instant::now() + timeout);
    loop {
        if let Some(deadline) = deadline
            && !event::poll(deadline.saturating_duration_since(Instant::now()))?
        {
            return Ok(None);
        }
        let event = event::read()?;
        if !mouse::is_noise(&event) {
            return Ok(Some(event));
        }
        // Pointer movement must not starve the task and watch ticks.
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Ok(None);
        }
    }
}

enum Flow {
    Quit,
    Continue(Option<Request>),
}

fn dispatch_terminal_key(
    picker: &mut Picker,
    task: Option<&Task>,
    key: KeyEvent,
    pending: bool,
    copy: impl FnOnce(&str) -> bool,
) -> Flow {
    if pending && picker.is_confirmation_character(key) {
        picker.clear_confirmation_text();
        return Flow::Continue(None);
    }
    dispatch_key(picker, task, key, copy)
}

/// The single path for keyboard input, including palette and clicked actions.
fn dispatch_key(
    picker: &mut Picker,
    task: Option<&Task>,
    key: KeyEvent,
    copy: impl FnOnce(&str) -> bool,
) -> Flow {
    let Some(key) = picker.route_input(key, task) else {
        return Flow::Continue(None);
    };
    // `q` is text in the answer and confirmation fields; Ctrl+C still quits.
    if should_quit(key) && !(key.code == KeyCode::Char('q') && picker.is_typing()) {
        return Flow::Quit;
    }
    if task.is_none() && handle_copy(picker, key, copy) {
        return Flow::Continue(None);
    }
    Flow::Continue(handle_task_key(picker, task, key))
}

fn start_task(picker: &mut Picker, project: &Arc<Project>, request: Request) -> io::Result<Task> {
    let task = Task::spawn(Arc::clone(project), request)?;
    picker.task_started(&task);
    Ok(task)
}

fn handle_task_key(picker: &mut Picker, task: Option<&Task>, key: KeyEvent) -> Option<Request> {
    if let Some(active) =
        task.filter(|task| picker.overlay.is_none() && should_cancel_task(&task.request, key))
    {
        active.cancel();
        if active.request.is_benchmark() {
            picker.benchmark.mark_cancelling();
        }
        if active.request.is_watched()
            && let Some(watch) = &mut picker.watch
        {
            watch.poll(Some(active));
            watch.clear_pending();
        }
    }

    let request = picker.handle_key(key, task.is_some());
    if picker.watch.is_none()
        && let Some(active) = task.filter(|task| task.request.is_watch())
    {
        active.cancel();
    }
    request
}

fn handle_copy(picker: &mut Picker, key: KeyEvent, copy: impl FnOnce(&str) -> bool) -> bool {
    if key.kind != KeyEventKind::Press || !key.modifiers.is_empty() || picker.overlay.is_some() {
        return false;
    }
    let Some((part, answer)) = picker.copy_target(key.code) else {
        return false;
    };
    let copied = copy(answer);
    picker.copy_feedback(part, copied);
    true
}

fn copy_answer(
    clipboard: &mut Option<arboard::Clipboard>,
    answer: &str,
) -> Result<(), arboard::Error> {
    let clipboard = match clipboard {
        Some(clipboard) => clipboard,
        None => clipboard.insert(arboard::Clipboard::new()?),
    };
    clipboard.set_text(answer)
}

fn should_cancel_task(request: &Request, key: KeyEvent) -> bool {
    if key.kind != KeyEventKind::Press || !request.can_cancel() {
        return false;
    }
    if request.is_benchmark() {
        key.modifiers.is_empty() && matches!(key.code, KeyCode::Esc | KeyCode::Char('c' | 'x'))
    } else {
        key.code == KeyCode::Char('x')
    }
}

fn should_quit(key: KeyEvent) -> bool {
    key.kind == KeyEventKind::Press
        && (key.code == KeyCode::Char('q')
            || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)))
}

#[cfg(test)]
mod tests;
