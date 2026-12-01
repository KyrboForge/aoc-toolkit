mod dashboard;
mod picker;
mod result;
mod view;
mod work;

use std::io::{self, IsTerminal};
use std::sync::Arc;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::DefaultTerminal;

use crate::cli::error::CliError;
use crate::project::Project;

use picker::Picker;
use work::{Request, Task};

pub(crate) fn execute(demo: bool) -> Result<(), CliError> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(CliError::TuiTerminalRequired);
    }

    let project = if demo {
        None
    } else {
        let cwd = std::env::current_dir().map_err(CliError::CurrentDirectory)?;
        Some(Arc::new(Project::discover(&cwd)?))
    };
    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(error) => {
            ratatui::restore();
            return Err(CliError::Tui(error));
        }
    };

    let mut picker = Picker::new(demo);
    let mut task = None;
    let result = event_loop(&mut terminal, &mut picker, project.as_ref(), &mut task);
    if let Some(task) = &task {
        task.cancel();
    }
    let restored = ratatui::try_restore();
    if let Some(task) = task {
        // Restore the user's terminal before waiting for a worker to finish.
        let _ = task.finish();
    }

    result.and(restored).map_err(CliError::Tui)
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    picker: &mut Picker,
    project: Option<&Arc<Project>>,
    task: &mut Option<Task>,
) -> io::Result<()> {
    if let Some(project) = project {
        *task = Some(Task::spawn(Arc::clone(project), Request::Load)?);
    }

    loop {
        if task.as_ref().is_some_and(Task::is_finished)
            && let Some(finished) = task.take()
        {
            picker.apply(finished.finish());
        }
        terminal.draw(|frame| view::draw(frame, picker, task.as_ref()))?;

        if task.is_some() && !event::poll(Duration::from_millis(100))? {
            continue;
        }
        if let Event::Key(key) = event::read()? {
            if should_quit(key) {
                return Ok(());
            }
            if key.kind == KeyEventKind::Press
                && key.code == KeyCode::Char('x')
                && let Some(active) = &task
                && active.request.can_cancel()
            {
                active.cancel();
            }
            if let Some(request) = picker.handle_key(key, task.is_some())
                && let Some(project) = project
            {
                *task = Some(Task::spawn(Arc::clone(project), request)?);
                picker.started(request);
            }
        }
    }
}

fn should_quit(key: KeyEvent) -> bool {
    key.kind == KeyEventKind::Press
        && (key.code == KeyCode::Char('q')
            || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)))
}

#[cfg(test)]
mod tests;
