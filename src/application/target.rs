use super::run::RunOptions;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Operation {
    Run,
    Test,
}

/// A repeatable solver action: what a rerun repeats, independent of its outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Target {
    pub operation: Operation,
    pub puzzle: (usize, usize),
    pub part: Option<u8>,
}

impl Target {
    pub(crate) fn options(self) -> RunOptions {
        let (year, day) = self.puzzle;
        RunOptions {
            year: Some(year),
            // An out-of-range day becomes 0, which validation rejects.
            day: Some(u8::try_from(day).unwrap_or(0)),
            part: self.part,
            all: false,
        }
    }
}
