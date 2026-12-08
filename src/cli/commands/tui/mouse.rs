//! Mouse input: hit regions recorded while drawing, replayed as keys or selections.

use std::{
    cell::RefCell,
    io,
    time::{Duration, Instant},
};

use crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, Event, KeyCode, MouseButton, MouseEvent,
    MouseEventKind,
};
use ratatui::{
    layout::{Position, Rect},
    text::{Line, Span},
};

use super::{
    Flow,
    benchmark::config::RunFocus,
    dispatch_key,
    picker::{Overlay, Panel, Picker},
    submission::Dialog,
    work::Task,
};

const DOUBLE_CLICK: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Hit {
    /// A tab or footer button; it is exactly the key press.
    Key(KeyCode),
    Day(usize),
    Part(usize),
    PartDetails(usize),
    Palette(usize),
    Setting(usize),
    BenchmarkFocus(RunFocus),
    BenchmarkHistory(usize),
    SubmissionHistory(usize),
    Support(usize),
}

#[derive(Default)]
pub(super) struct Mouse {
    /// Regions of the last drawn frame.
    pub hits: RefCell<Vec<(Rect, Hit)>>,
    last: Option<(Instant, Position, Hit)>,
}

impl Mouse {
    /// Positions the visible chips and records the same cells as action targets.
    pub fn chips<'a>(
        &self,
        area: Rect,
        chips: impl IntoIterator<Item = (Span<'a>, Option<Hit>)>,
    ) -> Line<'a> {
        let mut line = Line::default();
        for (chip, hit) in chips {
            let gap = usize::from(!line.spans.is_empty());
            let start = line.width() + gap;
            if start + chip.width() > usize::from(area.width) {
                continue;
            }
            if let Some(hit) = hit.filter(|hit| !matches!(hit, Hit::Key(code) if !clickable(*code)))
            {
                let x = u16::try_from(start).unwrap_or(area.width);
                let width = u16::try_from(chip.width()).unwrap_or_default();
                self.region(
                    Rect::new(area.x + x, area.y, width, 1).intersection(area),
                    hit,
                );
            }
            if gap > 0 {
                line.spans.push(Span::raw(" "));
            }
            line.spans.push(chip);
        }
        line
    }

    pub fn clear(&self) {
        self.hits.borrow_mut().clear();
    }

    pub fn region(&self, area: Rect, hit: Hit) {
        if !area.is_empty() {
            self.hits.borrow_mut().push((area, hit));
        }
    }

    /// One-line list rows from `offset`; rows mapped to `None` are not clickable.
    pub fn rows(&self, area: Rect, offset: usize, len: usize, hit: impl Fn(usize) -> Option<Hit>) {
        for (y, index) in (area.y..area.bottom()).zip(offset..len) {
            if let Some(hit) = hit(index) {
                self.region(
                    Rect {
                        y,
                        height: 1,
                        ..area
                    },
                    hit,
                );
            }
        }
    }
}

/// Records the footer buttons; `lines` hold `key, action, separator` spans.
pub(super) fn footer(picker: &Picker, area: Rect, lines: &[Line<'_>]) {
    for (line, y) in lines.iter().zip(area.y..area.bottom()) {
        let mut x = area.x;
        for spans in line.spans.chunks(3) {
            if let Some(code) = button(picker, &spans[0].content) {
                let region = Rect::new(x, y, cells(&spans[..spans.len().min(2)]), 1);
                picker
                    .mouse
                    .region(region.intersection(area), Hit::Key(code));
            }
            x = x.saturating_add(cells(spans));
        }
    }
}

fn cells(spans: &[Span<'_>]) -> u16 {
    u16::try_from(spans.iter().map(Span::width).sum::<usize>()).unwrap_or(u16::MAX)
}

/// The key a footer label stands for, unless a click must not press it.
fn button(picker: &Picker, label: &str) -> Option<KeyCode> {
    let code = match label {
        "Enter" => KeyCode::Enter,
        "Esc" => KeyCode::Esc,
        "Tab" => KeyCode::Tab,
        "Home" => KeyCode::Home,
        "End/f" => KeyCode::End,
        "Space" => KeyCode::Char(' '),
        "s/Enter" => KeyCode::Char('s'),
        _ => {
            let mut chars = label.chars();
            let first = chars.next().filter(char::is_ascii)?;
            chars.next().is_none().then_some(KeyCode::Char(first))?
        }
    };
    let allowed = match picker.overlay {
        // Dialogs that lead to a submission are answered by keyboard only.
        Some(Overlay::Submission(_)) => {
            code == KeyCode::Esc || (code == KeyCode::Char('q') && !picker.is_typing())
        }
        // `Enter` would run whatever is selected, including a submission.
        Some(Overlay::Palette(_)) => code == KeyCode::Esc,
        _ => clickable(code),
    };
    allowed.then_some(code)
}

/// Keys that confirm or start submission work are never clicked.
pub(super) fn clickable(code: KeyCode) -> bool {
    !matches!(code, KeyCode::Char('y' | 'S' | 'H'))
}

/// Events that can never change the screen, such as pointer movement.
pub(super) fn is_noise(event: &Event) -> bool {
    matches!(event, Event::Mouse(mouse) if !matches!(
        mouse.kind,
        MouseEventKind::Down(MouseButton::Left)
            | MouseEventKind::ScrollUp
            | MouseEventKind::ScrollDown
    ))
}

pub(super) fn dispatch(
    picker: &mut Picker,
    task: Option<&Task>,
    event: MouseEvent,
    now: Instant,
    copy: impl FnOnce(&str) -> bool,
) -> Flow {
    let nothing = Flow::Continue(None);
    if !picker.settings.saved.mouse {
        return nothing;
    }
    let code = match event.kind {
        MouseEventKind::ScrollUp if scrolls(picker) => KeyCode::Up,
        MouseEventKind::ScrollDown if scrolls(picker) => KeyCode::Down,
        MouseEventKind::Down(MouseButton::Left) => {
            let position = Position::new(event.column, event.row);
            return click(picker, task, position, now, copy);
        }
        _ => return nothing,
    };
    dispatch_key(picker, task, code.into(), copy)
}

/// Where Up/Down move or scroll rather than edit or dismiss something.
fn scrolls(picker: &Picker) -> bool {
    !picker.confirm_create
        && !picker.benchmark.is_editing()
        && !matches!(
            picker.overlay,
            Some(Overlay::Submission(Dialog::Entry { .. }))
        )
}

fn click(
    picker: &mut Picker,
    task: Option<&Task>,
    position: Position,
    now: Instant,
    copy: impl FnOnce(&str) -> bool,
) -> Flow {
    let nothing = Flow::Continue(None);
    let hit = picker
        .mouse
        .hits
        .borrow()
        .iter()
        .find(|(area, _)| area.contains(position))
        .map(|&(_, hit)| hit);
    let Some(hit) = hit else {
        return nothing;
    };
    // The second half of a double-click must not act again, even if the layout moved.
    let double = picker.mouse.last.is_some_and(|(at, place, previous)| {
        now.duration_since(at) < DOUBLE_CLICK && (place == position || previous == hit)
    });
    picker.mouse.last = Some((now, position, hit));
    if double {
        return nothing;
    }
    let code = match hit {
        Hit::Key(code) => code,
        Hit::Day(index) => {
            if picker.day.selected() != Some(index) {
                picker.day.select(Some(index));
                picker.part.select(Some(0));
            }
            if !picker.is_dashboard() {
                picker.panel = Panel::Days;
            }
            return nothing;
        }
        Hit::Part(index) | Hit::PartDetails(index) => {
            picker.panel = Panel::Parts;
            picker.part.select(Some(index));
            if matches!(hit, Hit::PartDetails(_)) {
                KeyCode::Char('d')
            } else {
                return nothing;
            }
        }
        Hit::Palette(index) => {
            let Some(Overlay::Palette(palette)) = &mut picker.overlay else {
                return nothing;
            };
            palette.select(index);
            KeyCode::Enter
        }
        Hit::Setting(row) => {
            picker.overlay = Some(Overlay::Settings(row));
            KeyCode::Enter
        }
        Hit::BenchmarkFocus(focus) => {
            picker.benchmark.run_focus = focus;
            return nothing;
        }
        Hit::BenchmarkHistory(index) => {
            picker.benchmark.history.list_state.select(Some(index));
            return nothing;
        }
        Hit::SubmissionHistory(index) => {
            if let Some(Overlay::Submission(Dialog::History(history))) = &mut picker.overlay {
                history.select(index);
            }
            return nothing;
        }
        Hit::Support(index) => {
            let Some(Overlay::Support(support)) = &mut picker.overlay else {
                return nothing;
            };
            support.selected = index;
            KeyCode::Enter
        }
    };
    if !clickable(code)
        || (matches!(picker.overlay, Some(Overlay::Submission(_)))
            && !(code == KeyCode::Esc || (code == KeyCode::Char('q') && !picker.is_typing())))
    {
        return nothing;
    }
    dispatch_key(picker, task, code.into(), copy)
}

/// Turns terminal mouse reporting on or off.
pub(super) fn capture(enabled: bool) -> io::Result<()> {
    if enabled {
        crossterm::execute!(io::stdout(), EnableMouseCapture)
    } else {
        crossterm::execute!(io::stdout(), DisableMouseCapture)
    }
}

/// Ratatui's panic hook restores the screen but leaves mouse reporting on.
pub(super) fn release_on_panic() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Fails only where capture was never enabled, so there is nothing to undo.
        let _ = capture(false);
        previous(info);
    }));
}
