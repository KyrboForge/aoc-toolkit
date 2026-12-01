/// Default number of measured iterations per part.
pub const DEFAULT_ITERATIONS: u32 = 100;
/// Default number of warmup iterations per part.
pub const DEFAULT_WARMUP: u32 = 10;
/// Maximum number of measured iterations per part.
pub const MAX_ITERATIONS: u32 = 100_000;
/// Maximum number of warmup iterations per part.
pub const MAX_WARMUP: u32 = 10_000;

/// Validated iteration counts for a benchmark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchmarkOptions {
    iterations: u32,
    warmup: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BenchmarkOptionsError {
    #[error("--iterations must be between 1 and {MAX_ITERATIONS}")]
    InvalidIterations,
    #[error("--warmup must be between 0 and {MAX_WARMUP}")]
    InvalidWarmup,
}

impl BenchmarkOptions {
    /// Validates and stores the measured and warmup iteration counts.
    ///
    /// # Errors
    ///
    /// Returns an error when `iterations` is outside `1..=MAX_ITERATIONS`
    /// or `warmup` exceeds [`MAX_WARMUP`].
    pub fn new(iterations: u32, warmup: u32) -> Result<Self, BenchmarkOptionsError> {
        if !(1..=MAX_ITERATIONS).contains(&iterations) {
            return Err(BenchmarkOptionsError::InvalidIterations);
        }
        if warmup > MAX_WARMUP {
            return Err(BenchmarkOptionsError::InvalidWarmup);
        }
        Ok(Self { iterations, warmup })
    }

    #[must_use]
    pub const fn iterations(&self) -> u32 {
        self.iterations
    }

    #[must_use]
    pub const fn warmup(&self) -> u32 {
        self.warmup
    }
}

impl Default for BenchmarkOptions {
    fn default() -> Self {
        Self {
            iterations: DEFAULT_ITERATIONS,
            warmup: DEFAULT_WARMUP,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BenchmarkOptions, BenchmarkOptionsError, MAX_ITERATIONS, MAX_WARMUP};

    #[test]
    fn accepts_defaults_and_inclusive_bounds() {
        assert_eq!(
            BenchmarkOptions::default(),
            BenchmarkOptions::new(100, 10).unwrap()
        );
        let min = BenchmarkOptions::new(1, 0).unwrap();
        assert_eq!((min.iterations(), min.warmup()), (1, 0));
        let max = BenchmarkOptions::new(MAX_ITERATIONS, MAX_WARMUP).unwrap();
        assert_eq!((max.iterations(), max.warmup()), (100_000, 10_000));
    }

    #[test]
    fn rejects_invalid_iterations_and_names_the_range() {
        for iterations in [0, MAX_ITERATIONS + 1] {
            let error = BenchmarkOptions::new(iterations, 0).unwrap_err();
            assert_eq!(error, BenchmarkOptionsError::InvalidIterations);
            assert_eq!(
                error.to_string(),
                "--iterations must be between 1 and 100000"
            );
        }
    }

    #[test]
    fn rejects_invalid_warmup_and_names_the_range() {
        let error = BenchmarkOptions::new(1, MAX_WARMUP + 1).unwrap_err();
        assert_eq!(error, BenchmarkOptionsError::InvalidWarmup);
        assert_eq!(error.to_string(), "--warmup must be between 0 and 10000");
    }
}
