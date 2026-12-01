//! Shared benchmark options, timing statistics, and report protocol.

mod options;
mod report;
mod stats;

pub use options::{
    BenchmarkOptions, BenchmarkOptionsError, DEFAULT_ITERATIONS, DEFAULT_WARMUP, MAX_ITERATIONS,
    MAX_WARMUP,
};
pub use report::{
    BENCHMARK_REPORT_VERSION, BenchmarkFailureKind, BenchmarkReport, BenchmarkReportError,
    DayBenchmark, DayBenchmarkOutcome, ExpectedBenchmark, ExpectedBenchmarkDay,
    MAX_FAILURE_MESSAGE_BYTES, PartBenchmark,
};
pub use stats::{MAX_SAMPLE_NS, Statistics, StatisticsError};
