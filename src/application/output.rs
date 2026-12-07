use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_LINES: usize = 2000;
const MAX_BYTES: usize = 256 * 1024;
const MAX_LINE_BYTES: usize = 4 * 1024;
const MAX_ESCAPE_CHARS: usize = 4096;

static NEXT_ATTEMPT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OutputStream {
    Stdout,
    Stderr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OutputStatus {
    Running,
    Finished,
    Failed,
    Cancelled,
}

#[derive(Clone)]
pub(crate) struct OutputLog(Arc<Mutex<Buffer>>);

pub(crate) struct OutputLine {
    pub(crate) sequence: u64,
    #[allow(
        dead_code,
        reason = "The live console view labels streams in the next slice"
    )]
    pub(crate) stream: OutputStream,
    pub(crate) text: String,
}

#[allow(
    dead_code,
    reason = "The live console view consumes this read API in the next slice"
)]
pub(crate) struct OutputView<'a> {
    pub(crate) attempt: u64,
    pub(crate) started: Instant,
    pub(crate) elapsed: Duration,
    pub(crate) status: OutputStatus,
    pub(crate) lines: &'a VecDeque<OutputLine>,
    pub(crate) omitted_lines: u64,
    pub(crate) revision: u64,
}

impl OutputView<'_> {
    #[allow(
        dead_code,
        reason = "The live console view renders this marker in the next slice"
    )]
    pub(crate) fn omission_marker(&self) -> Option<String> {
        (self.omitted_lines > 0)
            .then(|| format!("[earlier output omitted: {} lines]", self.omitted_lines))
    }
}

struct Buffer {
    attempt: u64,
    started: Instant,
    ended: Option<Duration>,
    status: OutputStatus,
    lines: VecDeque<OutputLine>,
    bytes: usize,
    next_line: u64,
    omitted_lines: u64,
    revision: u64,
    stdout: StreamState,
    stderr: StreamState,
}

impl OutputLog {
    #[allow(
        dead_code,
        reason = "The live console worker creates attempts in the next slice"
    )]
    pub(crate) fn new() -> Self {
        Self(Arc::new(Mutex::new(Buffer {
            attempt: NEXT_ATTEMPT.fetch_add(1, Ordering::Relaxed),
            started: Instant::now(),
            ended: None,
            status: OutputStatus::Running,
            lines: VecDeque::new(),
            bytes: 0,
            next_line: 0,
            omitted_lines: 0,
            revision: 0,
            stdout: StreamState::default(),
            stderr: StreamState::default(),
        })))
    }

    pub(crate) fn push(&self, stream: OutputStream, bytes: &[u8]) -> bool {
        let mut buffer = self.0.lock().unwrap();
        if buffer.ended.is_some() {
            return false;
        }
        let mut state = std::mem::take(match stream {
            OutputStream::Stdout => &mut buffer.stdout,
            OutputStream::Stderr => &mut buffer.stderr,
        });
        for &byte in bytes {
            state.push_byte(stream, &mut buffer, byte);
        }
        match stream {
            OutputStream::Stdout => buffer.stdout = state,
            OutputStream::Stderr => buffer.stderr = state,
        }
        true
    }

    pub(crate) fn end_stream(&self, stream: OutputStream) {
        let mut buffer = self.0.lock().unwrap();
        if buffer.ended.is_none() {
            let mut state = std::mem::take(match stream {
                OutputStream::Stdout => &mut buffer.stdout,
                OutputStream::Stderr => &mut buffer.stderr,
            });
            state.finish(stream, &mut buffer);
        }
    }

    /// Closes the attempt. A second finish leaves the first outcome intact.
    pub(crate) fn finish(&self, status: OutputStatus) {
        assert_ne!(status, OutputStatus::Running);
        let mut buffer = self.0.lock().unwrap();
        if buffer.ended.is_none() {
            let mut stdout = std::mem::take(&mut buffer.stdout);
            let mut stderr = std::mem::take(&mut buffer.stderr);
            stdout.finish(OutputStream::Stdout, &mut buffer);
            stderr.finish(OutputStream::Stderr, &mut buffer);
            buffer.status = status;
            buffer.ended = Some(buffer.started.elapsed());
            buffer.revision += 1;
        }
    }

    /// Borrows the retained lines without copying. The callback holds the log lock.
    #[allow(
        dead_code,
        reason = "The live console view consumes this read API in the next slice"
    )]
    pub(crate) fn read<R>(&self, render: impl FnOnce(OutputView<'_>) -> R) -> R {
        let buffer = self.0.lock().unwrap();
        render(OutputView {
            attempt: buffer.attempt,
            started: buffer.started,
            elapsed: buffer.ended.unwrap_or_else(|| buffer.started.elapsed()),
            status: buffer.status,
            lines: &buffer.lines,
            omitted_lines: buffer.omitted_lines,
            revision: buffer.revision,
        })
    }
}

impl Buffer {
    fn append(&mut self, line: &mut Option<u64>, stream: OutputStream, character: Option<char>) {
        let size = character.map_or(0, char::len_utf8);
        let existing = line.and_then(|sequence| {
            let offset = sequence.checked_sub(self.lines.front()?.sequence)?;
            self.lines
                .get_mut(usize::try_from(offset).ok()?)
                .filter(|entry| entry.text.len() + size <= MAX_LINE_BYTES)
        });
        let entry = if let Some(entry) = existing {
            entry
        } else {
            *line = Some(self.next_line);
            self.lines.push_back(OutputLine {
                sequence: self.next_line,
                stream,
                text: String::new(),
            });
            self.next_line += 1;
            self.lines.back_mut().unwrap()
        };
        if let Some(character) = character {
            entry.text.push(character);
        }
        self.bytes += size;
        while self.lines.len() > MAX_LINES || self.bytes > MAX_BYTES {
            let dropped = self.lines.pop_front().unwrap();
            self.bytes -= dropped.text.len();
            self.omitted_lines += 1;
        }
        self.revision += 1;
    }
}

#[derive(Default)]
struct StreamState {
    line: Option<u64>,
    after_cr: bool,
    utf8: [u8; 4],
    pending: usize,
    escape: Escape,
    escape_chars: usize,
}

impl StreamState {
    fn push_byte(&mut self, stream: OutputStream, buffer: &mut Buffer, byte: u8) {
        if self.pending == 0 && byte.is_ascii() {
            self.character(stream, buffer, char::from(byte));
            return;
        }
        self.utf8[self.pending] = byte;
        self.pending += 1;
        loop {
            match std::str::from_utf8(&self.utf8[..self.pending]) {
                Ok(decoded) => {
                    let character = decoded.chars().next().unwrap();
                    self.pending = 0;
                    self.character(stream, buffer, character);
                    break;
                }
                Err(error) => {
                    let Some(length) = error.error_len() else {
                        // Reserve the first byte's position even if another stream prints
                        // before the rest of the character arrives.
                        if self.line.is_none() && self.escape == Escape::Ground {
                            buffer.append(&mut self.line, stream, None);
                        }
                        break;
                    };
                    self.utf8.copy_within(length..self.pending, 0);
                    self.pending -= length;
                    self.character(stream, buffer, char::REPLACEMENT_CHARACTER);
                    if self.pending == 0 {
                        break;
                    }
                }
            }
        }
    }

    fn finish(&mut self, stream: OutputStream, buffer: &mut Buffer) {
        if self.pending > 0 {
            self.character(stream, buffer, char::REPLACEMENT_CHARACTER);
        }
    }

    fn character(&mut self, stream: OutputStream, buffer: &mut Buffer, character: char) {
        if self.escape != Escape::Ground {
            self.escape_chars += 1;
            if self.escape_chars <= MAX_ESCAPE_CHARS && !matches!(character, '\r' | '\n') {
                self.escape = self.escape.advance(character);
                return;
            }
            self.escape = Escape::Ground;
        }
        self.escape_chars = 0;
        match character {
            '\u{1b}' => self.escape = Escape::Start,
            '\u{9b}' => self.escape = Escape::Csi,
            '\u{9d}' => self.escape = Escape::Osc,
            '\u{90}' | '\u{98}' | '\u{9e}' | '\u{9f}' => self.escape = Escape::String,
            '\r' | '\n' => {
                if character == '\r' || !self.after_cr {
                    if self.line.is_none() {
                        buffer.append(&mut self.line, stream, None);
                    }
                    self.line = None;
                }
                self.after_cr = character == '\r';
            }
            '\t' => {
                self.after_cr = false;
                for _ in 0..4 {
                    buffer.append(&mut self.line, stream, Some(' '));
                }
            }
            character if !character.is_control() => {
                self.after_cr = false;
                buffer.append(&mut self.line, stream, Some(character));
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Escape {
    #[default]
    Ground,
    Start,
    Intermediate,
    Csi,
    Osc,
    String,
    StringEnd,
}

impl Escape {
    fn advance(self, character: char) -> Self {
        match (self, character) {
            (Self::Start, '[') | (Self::Csi, ' '..='?') => Self::Csi,
            (Self::Start, ']') => Self::Osc,
            (Self::Start | Self::Intermediate, ' '..='/') => Self::Intermediate,
            (Self::Osc, '\u{7}')
            | (Self::Osc | Self::String | Self::StringEnd, '\u{9c}')
            | (Self::StringEnd, '\\') => Self::Ground,
            (Self::Osc | Self::String | Self::StringEnd, '\u{1b}') => Self::StringEnd,
            (Self::Osc | Self::String, _) => self,
            (Self::Start, 'P' | 'X' | '^' | '_') | (Self::StringEnd, _) => Self::String,
            (_, '\u{1b}') => Self::Start,
            _ => Self::Ground,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{OutputStatus::*, OutputStream::*, *};

    #[test]
    fn partial_lines_keep_first_byte_order_and_stream_identity() {
        let log = OutputLog::new();
        assert!(log.push(Stdout, b"\xe2"));
        assert!(log.push(Stderr, b"err"));
        assert!(log.push(Stdout, b"\x82\xac-tab\tvalue\r"));
        assert!(log.push(Stdout, b"\nnext\rpart\xe2"));
        assert!(log.push(Stderr, b"or\n\xff"));
        log.read(|view| {
            assert_eq!(view.status, Running);
            assert_eq!(
                view.lines
                    .iter()
                    .map(|line| (line.stream, line.text.as_str()))
                    .collect::<Vec<_>>(),
                [
                    (Stdout, "€-tab    value"),
                    (Stderr, "error"),
                    (Stdout, "next"),
                    (Stdout, "part"),
                    (Stderr, "�")
                ]
            );
        });
        log.finish(Finished);
        let (attempt, revision, elapsed) = log.read(|view| {
            assert_eq!(view.status, Finished);
            assert_eq!(view.lines[3].text, "part�");
            assert!(view.elapsed <= view.started.elapsed());
            (view.attempt, view.revision, view.elapsed)
        });
        log.finish(Failed);
        assert!(!log.clone().push(Stderr, b"late"));
        log.read(|view| {
            assert_eq!(
                (view.status, view.revision, view.elapsed),
                (Finished, revision, elapsed)
            );
        });
        let newer = OutputLog::new();
        newer.read(|view| {
            assert!(view.attempt > attempt);
            assert!(view.lines.is_empty());
        });
    }

    #[test]
    fn strips_split_escape_sequences_and_recovers_from_unterminated_sequences() {
        let log = OutputLog::new();
        log.push(Stdout, b"start\x1b[3");
        log.push(Stderr, b"untouched");
        log.push(Stdout, b"1m\x1b]title\x1b");
        log.push(Stdout, b"\\\x1b(0\x1bPprivate\x1b\\\x00\x08\x7f-end\n");
        log.push(Stdout, b"\x1b]unterminated\nrecovered\n\x1b]");
        log.push(Stdout, &vec![b'x'; MAX_ESCAPE_CHARS - 1]);
        log.push(Stdout, b"visible");
        log.read(|view| {
            assert_eq!(
                view.lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>(),
                ["start-end", "untouched", "", "recovered", "visible"]
            );
        });
    }

    #[test]
    fn bounds_long_lines_and_evicts_oldest_with_stable_sequence_numbers() {
        let log = OutputLog::new();
        for _ in 0..MAX_LINES + 3 {
            log.push(Stdout, b"x\n");
        }
        log.read(|view| {
            assert_eq!(view.lines.len(), MAX_LINES);
            assert_eq!(view.lines[0].sequence, 3);
            assert_eq!(
                view.omission_marker().as_deref(),
                Some("[earlier output omitted: 3 lines]")
            );
        });
        log.push(Stderr, "é".repeat(MAX_BYTES).as_bytes());
        log.read(|view| {
            assert!(
                view.lines
                    .iter()
                    .all(|line| line.text.len() <= MAX_LINE_BYTES)
            );
            assert_eq!(
                view.lines.iter().map(|line| line.text.len()).sum::<usize>(),
                MAX_BYTES
            );
            assert_eq!(view.lines[0].sequence, view.omitted_lines);
        });
    }
}
