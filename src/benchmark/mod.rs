//! Shared benchmark options, timing statistics, and report protocol.

#[cfg(feature = "cli")]
pub mod history;
mod options;
mod report;
mod stats;

pub use options::{
    BenchmarkOptions, BenchmarkOptionsError, DEFAULT_ITERATIONS, DEFAULT_WARMUP, MAX_ITERATIONS,
    MAX_WARMUP,
};
pub use report::{
    BENCHMARK_REPORT_VERSION, BenchmarkFailure, BenchmarkReport, BenchmarkReportError,
    DayBenchmark, DayBenchmarkOutcome, ExpectedBenchmark, ExpectedBenchmarkDay, FailureKind,
    FailurePhase, FailureStage, PartBenchmark, PartBenchmarkOutcome,
};
pub use stats::{MAX_SAMPLE_NS, Statistics, StatisticsError};
