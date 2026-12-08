use std::{collections::VecDeque, ops::RangeBounds};

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::application::output::{OutputLine, OutputLog, OutputStatus, OutputStream};

use super::{
    components,
    theme::Theme,
    work::{Operation, Target},
};

const LABEL_WIDTH: usize = 4;

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Position {
    sequence: u64,
    byte: usize,
}

struct Row<'a> {
    position: Position,
    stream: OutputStream,
    text: &'a str,
}

#[derive(Default)]
struct Viewport {
    revision: Option<u64>,
    lines: VecDeque<OutputLine>,
    omission: Option<(String, u64)>,
    width: usize,
    height: usize,
}

pub(super) struct Console {
    selection: Option<(Target, Option<OutputLog>)>,
    // Absent while following. A byte offset keeps wrapped rows anchored on resize.
    anchor: Option<Position>,
    viewport: Viewport,
}

impl Console {
    pub fn new(selection: Option<(Target, Option<OutputLog>)>) -> Self {
        Self {
            selection,
            anchor: None,
            viewport: Viewport::default(),
        }
    }

    pub fn target(&self) -> Option<Target> {
        self.selection.as_ref().map(|(target, _)| *target)
    }

    pub fn scroll(&mut self, key: KeyCode) {
        let view = &self.viewport;
        self.anchor = Some(match key {
            KeyCode::Home => Position::default(),
            KeyCode::End | KeyCode::Char('f') => {
                self.anchor = None;
                return;
            }
            KeyCode::Up => view.scroll(self.anchor, 1, true),
            KeyCode::Down => view.scroll(self.anchor, 1, false),
            KeyCode::PageUp => view.scroll(self.anchor, view.height.max(1), true),
            KeyCode::PageDown => view.scroll(self.anchor, view.height.max(1), false),
            _ => return,
        });
    }

    pub fn draw(&mut self, theme: Theme, frame: &mut Frame<'_>, area: Rect) {
        let mut area = components::shell_content(area);
        let roomy = area.height >= 20;
        if roomy {
            components::take_top(&mut area, 1);
        }
        let split = area.width >= 36 && area.height >= 9;
        let Some((target, Some(log))) = &self.selection else {
            let lines = if let Some(target) = self.target() {
                vec![
                    Line::styled(target_label(target), theme.accent),
                    Line::raw("No captured output."),
                ]
            } else {
                vec![Line::raw("No execution output yet.")]
            };
            let (header, inner) = console_panels(theme, frame, area, split, roomy, 2);
            frame.render_widget(Paragraph::new(lines), header.unwrap_or(inner));
            return;
        };
        let view = &mut self.viewport;
        let (attempt, status, elapsed) = log.read(|output| {
            if view.revision != Some(output.revision) {
                view.lines.clone_from(output.lines);
                view.omission = output
                    .omission_marker()
                    .map(|marker| (marker, output.omitted_lines));
                view.revision = Some(output.revision);
            }
            (output.attempt, output.status, output.elapsed)
        });
        let content_width = area.width.saturating_sub(if split { 4 } else { 2 });
        let [target, meta] = heading(
            theme,
            *target,
            attempt,
            status,
            elapsed,
            self.anchor.is_none(),
            content_width,
        );
        let single_row =
            content_width >= 76 && target.width() + meta.width() + 2 <= usize::from(content_width);
        let rows = if single_row { 1 } else { 2 };
        let (header, mut inner) = console_panels(theme, frame, area, split, roomy, rows);
        let header = header.unwrap_or_else(|| components::take_top(&mut inner, rows));
        if single_row {
            frame.render_widget(target, header);
            frame.render_widget(meta.right_aligned(), header);
        } else {
            frame.render_widget(Paragraph::new(vec![target, meta]), header);
        }
        let columns = if split {
            components::take_top(&mut inner, 1)
        } else {
            Rect::default()
        };
        let marker = components::take_top(&mut inner, u16::from(view.omission.is_some()));
        let body = inner;
        if split {
            frame.render_widget(
                components::table_header(theme, Line::raw("TAG MESSAGE")),
                columns,
            );
        }
        if let Some((text, count)) = &view.omission {
            let line = if text.len() <= usize::from(marker.width) {
                Line::styled(text.as_str(), theme.warning)
            } else {
                Line::styled(format!("{count} lines omitted"), theme.warning)
            };
            frame.render_widget(Paragraph::new(line), marker);
        }
        view.width = usize::from(body.width).saturating_sub(LABEL_WIDTH).max(1);
        view.height = usize::from(body.height);
        let top = view.top(self.anchor);
        let rows = view
            .rows(view.index(top)..)
            .skip_while(|row| row.position < top);
        for (index, (row, y)) in rows.zip(body.y..body.bottom()).enumerate() {
            let label = match row.stream {
                OutputStream::Stdout => Span::styled("out", theme.surfaces.info_fill),
                OutputStream::Stderr => {
                    Span::styled("err", theme.surfaces.elevated.patch(theme.warning))
                }
            };
            let background = if index % 2 == 0 {
                theme.surfaces.shell
            } else {
                theme.base
            };
            let area = Rect::new(body.x, y, body.width, 1);
            frame.buffer_mut().set_style(area, background);
            frame.render_widget(
                Line::from(vec![label, Span::raw(" "), Span::raw(row.text)]),
                area,
            );
        }
    }
}

fn console_panels(
    theme: Theme,
    frame: &mut Frame<'_>,
    mut area: Rect,
    split: bool,
    roomy: bool,
    rows: u16,
) -> (Option<Rect>, Rect) {
    if !split {
        let block = components::panel(theme, " Console ", true).style(theme.surfaces.surface);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        return (None, inner);
    }

    let execution = components::take_top(&mut area, rows + 2);
    let block = components::filled_panel(theme, " EXECUTION / LIVE CONSOLE ", true);
    let header = block.inner(execution);
    frame.render_widget(block, execution);
    if roomy {
        components::take_top(&mut area, 1);
    }
    let block = components::filled_panel(theme, " OUTPUT ", false);
    let body = block.inner(area);
    frame.render_widget(block, area);
    (Some(header), body)
}

fn target_label(target: Target) -> String {
    let (year, day) = target.puzzle;
    let operation = match target.operation {
        Operation::Run => "Run",
        Operation::Test => "Test",
    };
    let part = target
        .part
        .map_or_else(|| "Both".to_owned(), |part| format!("P{part}"));
    format!("{operation} {year}/{day:02} {part}")
}

fn heading(
    theme: Theme,
    target: Target,
    attempt: u64,
    status: OutputStatus,
    elapsed: std::time::Duration,
    follow: bool,
    width: u16,
) -> [Line<'static>; 2] {
    let separator = theme.icons.separator;
    let (label, tone) = match status {
        OutputStatus::Running => ("Running", components::Status::Running),
        OutputStatus::Finished => ("Finished", components::Status::Success),
        OutputStatus::Failed => ("Failed", components::Status::Error),
        OutputStatus::Cancelled => ("Cancelled", components::Status::Warning),
    };
    let follow = match (follow, width >= 45) {
        (true, true) => "Follow on",
        (false, true) => "Manual scroll",
        (true, false) => "Follow",
        (false, false) => "Manual",
    };
    let status_separator = if width < 32 { " " } else { separator };
    let target = target_label(target);
    let id = if width >= 45 {
        format!("Attempt #{attempt}")
    } else {
        format!("#{attempt}")
    };
    [
        Line::styled(format!("{target}{separator}{id}"), theme.accent),
        Line::from(vec![
            if width >= 38 {
                components::status_chip(theme, tone, label)
            } else {
                Span::styled(label, theme.text().bold())
            },
            Span::styled(
                format!(
                    "{status_separator}{}{elapsed}{status_separator}",
                    if width >= 45 { "Elapsed " } else { "" },
                    elapsed = theme.elapsed(elapsed),
                ),
                theme.muted,
            ),
            Span::styled(follow, theme.surfaces.info_fill.bold()),
        ]),
    ]
}

impl Viewport {
    fn index(&self, position: Position) -> usize {
        self.lines
            .partition_point(|line| line.sequence < position.sequence)
    }

    fn rows(&self, range: impl RangeBounds<usize>) -> impl DoubleEndedIterator<Item = Row<'_>> {
        self.lines.range(range).flat_map(|line| {
            let ends = row_boundaries(&line.text, self.width);
            (0..ends.len() - 1).map(move |index| Row {
                position: Position {
                    sequence: line.sequence,
                    byte: ends[index],
                },
                stream: line.stream,
                text: &line.text[ends[index]..ends[index + 1]],
            })
        })
    }

    fn tail(&self) -> Position {
        self.rows(..)
            .rev()
            .take(self.height.max(1))
            .last()
            .map_or_else(Position::default, |row| row.position)
    }

    fn top(&self, anchor: Option<Position>) -> Position {
        let Some(anchor) = anchor else {
            return self.tail();
        };
        let index = self.index(anchor);
        let Some(line) = self.lines.get(index) else {
            return self.tail();
        };
        self.rows(index..=index)
            .rev()
            .find(|row| row.position <= anchor)
            .map_or(
                Position {
                    sequence: line.sequence,
                    byte: 0,
                },
                |row| row.position,
            )
    }

    fn scroll(&self, anchor: Option<Position>, steps: usize, backwards: bool) -> Position {
        if self.lines.is_empty() {
            return Position::default();
        }
        let top = self.top(anchor);
        let index = self.index(top);
        if backwards {
            self.rows(..=index)
                .rev()
                .skip_while(|row| row.position > top)
                .take(steps + 1)
                .last()
                .map_or(top, |row| row.position)
        } else {
            self.rows(index..)
                .skip_while(|row| row.position < top)
                .take(steps + 1)
                .last()
                .map_or(top, |row| row.position.min(self.tail()).max(top))
        }
    }
}

fn row_boundaries(text: &str, width: usize) -> Vec<usize> {
    let mut starts = vec![0];
    let mut byte = 0;
    let mut columns = 0;
    for grapheme in Span::raw(text).styled_graphemes(Style::default()) {
        let cells = Span::raw(grapheme.symbol).width();
        if columns > 0 && columns + cells > width {
            starts.push(byte);
            columns = 0;
        }
        columns += cells;
        byte += grapheme.symbol.len();
    }
    starts.push(text.len());
    starts
}
