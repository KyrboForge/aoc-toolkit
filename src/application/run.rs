#[derive(Debug, Default, Clone, Copy)]
pub struct RunOptions {
    pub year: Option<usize>,
    pub day: Option<u8>,
    pub part: Option<u8>,
    pub all: bool,
}