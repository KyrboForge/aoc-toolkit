use std::num::IntErrorKind;

use crate::application::benchmark_history::RecordMode;
use crate::benchmark::{DEFAULT_ITERATIONS, DEFAULT_WARMUP, MAX_ITERATIONS, MAX_WARMUP};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PartChoice {
    #[default]
    Both,
    One,
    Two,
}

impl PartChoice {
    pub(crate) const fn from_part_hint(part: Option<u8>) -> Self {
        match part {
            Some(1) => Self::One,
            Some(2) => Self::Two,
            _ => Self::Both,
        }
    }

    pub(crate) const fn next(self) -> Self {
        match self {
            Self::Both => Self::One,
            Self::One => Self::Two,
            Self::Two => Self::Both,
        }
    }

    pub(crate) const fn prev(self) -> Self {
        match self {
            Self::Both => Self::Two,
            Self::One => Self::Both,
            Self::Two => Self::One,
        }
    }

    pub(crate) const fn as_option_u8(self) -> Option<u8> {
        match self {
            Self::Both => None,
            Self::One => Some(1),
            Self::Two => Some(2),
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Both => "Both parts",
            Self::One => "Part 1",
            Self::Two => "Part 2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfigField {
    Iterations,
    Warmup,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RunFocus {
    #[default]
    Part,
    Iterations,
    Warmup,
    Record,
    Result,
}

impl RunFocus {
    pub(crate) const fn field(self) -> Option<ConfigField> {
        match self {
            Self::Iterations => Some(ConfigField::Iterations),
            Self::Warmup => Some(ConfigField::Warmup),
            Self::Part | Self::Record | Self::Result => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BenchmarkConfigForm {
    pub part: PartChoice,
    pub iterations_text: String,
    pub warmup_text: String,
    pub record: RecordMode,
    pub editing: Option<ConfigField>,
    pub iterations_error: Option<String>,
    pub warmup_error: Option<String>,
}

impl Default for BenchmarkConfigForm {
    fn default() -> Self {
        Self {
            part: PartChoice::Both,
            iterations_text: DEFAULT_ITERATIONS.to_string(),
            warmup_text: DEFAULT_WARMUP.to_string(),
            record: RecordMode::Record,
            editing: None,
            iterations_error: None,
            warmup_error: None,
        }
    }
}

impl BenchmarkConfigForm {
    #[cfg(test)]
    pub(crate) fn set_iterations_text(&mut self, value: impl Into<String>) {
        self.iterations_text = value.into();
        let _ = self.revalidate_iterations();
    }

    #[cfg(test)]
    pub(crate) fn set_warmup_text(&mut self, value: impl Into<String>) {
        self.warmup_text = value.into();
        let _ = self.revalidate_warmup();
    }

    pub(crate) fn push_char(&mut self, field: ConfigField, ch: char) {
        let target = match field {
            ConfigField::Iterations => &mut self.iterations_text,
            ConfigField::Warmup => &mut self.warmup_text,
        };
        if target.chars().count() < 16 {
            target.push(ch);
        }
        self.revalidate_field(field);
    }

    pub(crate) fn pop_char(&mut self, field: ConfigField) {
        let target = match field {
            ConfigField::Iterations => &mut self.iterations_text,
            ConfigField::Warmup => &mut self.warmup_text,
        };
        target.pop();
        self.revalidate_field(field);
    }

    pub(crate) fn clear_field(&mut self, field: ConfigField) {
        match field {
            ConfigField::Iterations => self.iterations_text.clear(),
            ConfigField::Warmup => self.warmup_text.clear(),
        }
        self.revalidate_field(field);
    }

    pub(crate) fn toggle_record(&mut self) {
        self.record = match self.record {
            RecordMode::Record => RecordMode::Skip,
            RecordMode::Skip => RecordMode::Record,
        };
    }

    pub(crate) fn apply_values(
        &mut self,
        part: Option<u8>,
        iterations: u32,
        warmup: u32,
        record: RecordMode,
    ) {
        self.part = PartChoice::from_part_hint(part);
        self.record = record;
        self.iterations_text = iterations.to_string();
        self.warmup_text = warmup.to_string();
        self.editing = None;
        let _ = self.revalidate_iterations();
        let _ = self.revalidate_warmup();
    }

    /// Validates both inputs against [`crate::benchmark::BenchmarkOptions`] limits.
    /// Empty or whitespace-only inputs resolve to `DEFAULT_ITERATIONS` / `DEFAULT_WARMUP`.
    pub(crate) fn validate(&mut self) -> Result<(Option<u8>, u32, u32), ConfigField> {
        let iterations = self.revalidate_iterations();
        let warmup = self.revalidate_warmup();
        match (iterations, warmup) {
            (Ok(iters), Ok(warm)) => Ok((self.part.as_option_u8(), iters, warm)),
            (Err(_), _) => Err(ConfigField::Iterations),
            (Ok(_), Err(_)) => Err(ConfigField::Warmup),
        }
    }

    fn revalidate_field(&mut self, field: ConfigField) {
        match field {
            ConfigField::Iterations => {
                let _ = self.revalidate_iterations();
            }
            ConfigField::Warmup => {
                let _ = self.revalidate_warmup();
            }
        }
    }

    fn revalidate_iterations(&mut self) -> Result<u32, String> {
        let result = parse_u32_field(
            &self.iterations_text,
            DEFAULT_ITERATIONS,
            1,
            MAX_ITERATIONS,
            "Iterations",
        );
        self.iterations_error = result.as_ref().err().cloned();
        result
    }

    fn revalidate_warmup(&mut self) -> Result<u32, String> {
        let result = parse_u32_field(&self.warmup_text, DEFAULT_WARMUP, 0, MAX_WARMUP, "Warmup");
        self.warmup_error = result.as_ref().err().cloned();
        result
    }
}

fn parse_u32_field(
    raw: &str,
    default: u32,
    min: u32,
    max: u32,
    label: &str,
) -> Result<u32, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(default);
    }
    match trimmed.parse::<u32>() {
        Ok(value) if (min..=max).contains(&value) => Ok(value),
        Ok(_) => Err(format!("{label} must be between {min} and {max}")),
        Err(err) if *err.kind() == IntErrorKind::PosOverflow => {
            Err(format!("{label} must be between {min} and {max}"))
        }
        Err(_) => Err(format!("{label} must be a whole number ({min}..={max})")),
    }
}
