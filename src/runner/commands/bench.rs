use std::fs::{self, File};
use std::hint::black_box;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clap::Args;

use crate::benchmark::{
    BENCHMARK_REPORT_VERSION, BenchmarkFailureKind, BenchmarkOptions, BenchmarkReport,
    DEFAULT_ITERATIONS, DEFAULT_WARMUP, DayBenchmark, DayBenchmarkOutcome, MAX_SAMPLE_NS,
    PartBenchmark,
};
use crate::core::{Part, RegisteredDay};
use crate::runner::commands::result::CommandOutput;
use crate::runner::commands::selection::Selection;
use crate::runner::commands::{Command, CommandResult};
use crate::runner::context::CommandContext;
use crate::runner::error::CommandError;
use crate::runner::panic::catch_solver_panic;

#[derive(Args)]
pub struct Bench {
    #[command(flatten)]
    pub selection: Selection,

    /// Measured iterations per part
    #[arg(long, default_value_t = DEFAULT_ITERATIONS)]
    iterations: u32,

    /// Warmup iterations per part
    #[arg(long, default_value_t = DEFAULT_WARMUP)]
    warmup: u32,

    #[arg(long, hide = true)]
    input_dir: Option<PathBuf>,

    #[arg(long, hide = true)]
    report_file: Option<PathBuf>,
}

impl Command for Bench {
    fn execute(self, ctx: &CommandContext<'_>) -> CommandResult {
        let options = BenchmarkOptions::new(self.iterations, self.warmup)?;
        let input_dir = self
            .input_dir
            .as_deref()
            .ok_or(CommandError::MissingInputDirectory)?;
        let report_file = self
            .report_file
            .or_else(|| {
                std::env::var_os("AOC_TOOLKIT_RUNNER_BENCHMARK_REPORT_FILE")
                    .filter(|path| !path.is_empty())
                    .map(PathBuf::from)
            })
            .ok_or(CommandError::MissingBenchmarkReport)?;
        let part = self.selection.part()?;
        let parts = [Part::One, Part::Two];
        let parts = part.as_ref().map_or(parts.as_slice(), std::slice::from_ref);
        let days = self
            .selection
            .resolve_days(ctx.registry)?
            .into_iter()
            .map(|day| {
                let key = u16::try_from(day.year)
                    .and_then(|year| u8::try_from(day.day).map(|day| (year, day)));
                let (year, number) = key.map_err(|_| CommandError::InvalidBenchmarkDay {
                    year: day.year,
                    day: day.day,
                })?;
                Ok((year, number, day))
            })
            .collect::<Result<Vec<_>, CommandError>>()?;

        let report = BenchmarkReport {
            schema_version: BENCHMARK_REPORT_VERSION,
            iterations: options.iterations(),
            warmup: options.warmup(),
            days: days
                .into_iter()
                .map(|(year, number, day)| DayBenchmark {
                    year,
                    day: number,
                    outcome: benchmark_day(input_dir, day, parts, options),
                })
                .collect(),
        };
        let json = serde_json::to_vec(&report)
            .map_err(|error| CommandError::WriteBenchmarkReport(io::Error::other(error)))?;
        File::create_new(report_file)
            .and_then(|mut file| file.write_all(&json))
            .map_err(CommandError::WriteBenchmarkReport)?;
        Ok(CommandOutput::Benchmark(report))
    }
}

fn benchmark_day(
    input_dir: &Path,
    day: &RegisteredDay,
    parts: &[Part],
    options: BenchmarkOptions,
) -> DayBenchmarkOutcome {
    let path = input_dir
        .join(day.year.to_string())
        .join(format!("{}.txt", day.day));
    let input = match fs::read_to_string(path) {
        Ok(input) if !input.trim().is_empty() => input,
        _ => {
            return DayBenchmarkOutcome::Failed {
                part: None,
                kind: BenchmarkFailureKind::Runner,
                message: "Puzzle input missing or unreadable".to_owned(),
            };
        }
    };

    let mut timings = Vec::with_capacity(parts.len());
    for &part in parts {
        let result = catch_solver_panic(|| measure_part(day, &input, part, options));
        let failure = match result {
            Ok(Ok(samples)) => {
                timings.push(samples);
                continue;
            }
            Ok(Err(failure)) => failure,
            Err(_) => PartFailure {
                kind: BenchmarkFailureKind::Panic,
                message: "Solver panicked",
            },
        };
        return DayBenchmarkOutcome::Failed {
            part: Some(part as u8),
            kind: failure.kind,
            message: failure.message.to_owned(),
        };
    }

    DayBenchmarkOutcome::Completed { parts: timings }
}

struct PartFailure {
    kind: BenchmarkFailureKind,
    message: &'static str,
}

fn measure_part(
    day: &RegisteredDay,
    input: &str,
    part: Part,
    options: BenchmarkOptions,
) -> Result<PartBenchmark, PartFailure> {
    let iterations = options.iterations() as usize;
    let mut timings = PartBenchmark {
        part: part as u8,
        parse_ns: Vec::with_capacity(iterations),
        execute_ns: Vec::with_capacity(iterations),
    };
    let mut first_answer = None;

    for iteration in 0..options.warmup() + options.iterations() {
        let mut solver = day.new_solver();
        let input = input.to_owned();
        let answer = if iteration < options.warmup() {
            solver.parse(input);
            black_box(part.execute(solver.as_ref()))
        } else {
            let start = Instant::now();
            solver.parse(input);
            let parse_time = start.elapsed();

            let start = Instant::now();
            let answer = black_box(part.execute(solver.as_ref()));
            let execute_time = start.elapsed();

            timings.parse_ns.push(sample_ns(parse_time)?);
            timings.execute_ns.push(sample_ns(execute_time)?);
            answer
        };

        if let Some(first) = &first_answer {
            if first != &answer {
                return Err(PartFailure {
                    kind: BenchmarkFailureKind::Nondeterministic,
                    message: "Solver returned different answers across iterations",
                });
            }
        } else {
            first_answer = Some(answer);
        }
    }

    Ok(timings)
}

fn sample_ns(elapsed: Duration) -> Result<u64, PartFailure> {
    u64::try_from(elapsed.as_nanos())
        .ok()
        .filter(|&ns| ns <= MAX_SAMPLE_NS)
        .ok_or(PartFailure {
            kind: BenchmarkFailureKind::Runner,
            message: "Benchmark sample exceeds the maximum duration",
        })
}
