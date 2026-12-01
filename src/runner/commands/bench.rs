use std::cell::Cell;
use std::fs::{self, File};
use std::hint::black_box;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clap::Args;

use crate::benchmark::{
    BENCHMARK_REPORT_VERSION, BenchmarkFailure, BenchmarkOptions, BenchmarkReport,
    DEFAULT_ITERATIONS, DEFAULT_WARMUP, DayBenchmark, DayBenchmarkOutcome, FailureKind,
    FailurePhase, FailureStage, MAX_SAMPLE_NS, PartBenchmark, PartBenchmarkOutcome,
};
use crate::core::{Day, Part, RegisteredDay};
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

#[derive(Clone, Copy)]
struct MeasureProgress {
    stage: FailureStage,
    phase: FailurePhase,
    iteration: u32,
    completed_iterations: u32,
}

impl MeasureProgress {
    const fn initial(has_warmup: bool) -> Self {
        Self {
            stage: FailureStage::Construction,
            phase: if has_warmup {
                FailurePhase::Warmup
            } else {
                FailurePhase::Measured
            },
            iteration: 1,
            completed_iterations: 0,
        }
    }

    const fn into_panic_failure(self) -> BenchmarkFailure {
        BenchmarkFailure {
            stage: self.stage,
            kind: FailureKind::Panic,
            phase: Some(self.phase),
            iteration: Some(self.iteration),
            completed_iterations: self.completed_iterations,
        }
    }

    fn set(
        progress: &Cell<Self>,
        stage: FailureStage,
        phase: FailurePhase,
        iteration: u32,
        completed_iterations: u32,
    ) {
        progress.set(Self {
            stage,
            phase,
            iteration,
            completed_iterations,
        });
    }
}

fn teardown_solver(
    solver: Box<dyn Day>,
    progress: &Cell<MeasureProgress>,
    phase: FailurePhase,
    iteration: u32,
    completed_iterations: u32,
) {
    MeasureProgress::set(
        progress,
        FailureStage::Teardown,
        phase,
        iteration,
        completed_iterations,
    );
    drop(solver);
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
            return DayBenchmarkOutcome::InputFailed {
                failure: BenchmarkFailure {
                    stage: FailureStage::Input,
                    kind: FailureKind::InputUnavailable,
                    phase: None,
                    iteration: None,
                    completed_iterations: 0,
                },
            };
        }
    };

    let parts = parts
        .iter()
        .map(|&part| {
            let progress = Cell::new(MeasureProgress::initial(options.warmup() > 0));
            let outcome =
                match catch_solver_panic(|| measure_part(day, &input, part, options, &progress)) {
                    Ok(Ok(outcome)) => outcome,
                    Ok(Err(failure)) => PartBenchmarkOutcome::Failed { failure },
                    Err(_) => PartBenchmarkOutcome::Failed {
                        failure: progress.get().into_panic_failure(),
                    },
                };
            PartBenchmark {
                part: part as u8,
                outcome,
            }
        })
        .collect();

    DayBenchmarkOutcome::Measured { parts }
}

fn measure_part(
    day: &RegisteredDay,
    input: &str,
    part: Part,
    options: BenchmarkOptions,
    progress: &Cell<MeasureProgress>,
) -> Result<PartBenchmarkOutcome, BenchmarkFailure> {
    let iterations = options.iterations();
    let warmup = options.warmup();
    let mut parse_ns = Vec::with_capacity(iterations as usize);
    let mut execute_ns = Vec::with_capacity(iterations as usize);
    let mut first_answer = None;

    for iteration in 1..=warmup {
        run_warmup_iteration(day, input, part, iteration, &mut first_answer, progress)?;
    }

    for iteration in 1..=iterations {
        let (parse_sample, execute_sample) =
            run_measured_iteration(day, input, part, iteration, &mut first_answer, progress)?;
        parse_ns.push(parse_sample);
        execute_ns.push(execute_sample);
    }

    Ok(PartBenchmarkOutcome::Completed {
        parse_ns,
        execute_ns,
    })
}

fn run_warmup_iteration(
    day: &RegisteredDay,
    input: &str,
    part: Part,
    iteration: u32,
    first_answer: &mut Option<String>,
    progress: &Cell<MeasureProgress>,
) -> Result<(), BenchmarkFailure> {
    MeasureProgress::set(
        progress,
        FailureStage::Construction,
        FailurePhase::Warmup,
        iteration,
        0,
    );
    let mut solver = day.new_solver();
    let input = input.to_owned();

    MeasureProgress::set(
        progress,
        FailureStage::Parse,
        FailurePhase::Warmup,
        iteration,
        0,
    );
    solver.parse(input);

    MeasureProgress::set(
        progress,
        FailureStage::Execute,
        FailurePhase::Warmup,
        iteration,
        0,
    );
    let answer = black_box(part.execute(solver.as_ref()));

    teardown_solver(solver, progress, FailurePhase::Warmup, iteration, 0);

    MeasureProgress::set(
        progress,
        FailureStage::Verification,
        FailurePhase::Warmup,
        iteration,
        0,
    );
    verify_answer(first_answer, answer, FailurePhase::Warmup, iteration, 0)
}

fn run_measured_iteration(
    day: &RegisteredDay,
    input: &str,
    part: Part,
    iteration: u32,
    first_answer: &mut Option<String>,
    progress: &Cell<MeasureProgress>,
) -> Result<(u64, u64), BenchmarkFailure> {
    let completed_iterations = iteration - 1;
    MeasureProgress::set(
        progress,
        FailureStage::Construction,
        FailurePhase::Measured,
        iteration,
        completed_iterations,
    );
    let mut solver = day.new_solver();
    let input = input.to_owned();

    MeasureProgress::set(
        progress,
        FailureStage::Parse,
        FailurePhase::Measured,
        iteration,
        completed_iterations,
    );
    let start = Instant::now();
    solver.parse(input);
    let parse_time = start.elapsed();
    let parse_sample = match sample_ns(
        parse_time,
        FailureStage::Parse,
        iteration,
        completed_iterations,
    ) {
        Ok(ns) => ns,
        Err(failure) => {
            teardown_solver(
                solver,
                progress,
                FailurePhase::Measured,
                iteration,
                completed_iterations,
            );
            return Err(failure);
        }
    };

    MeasureProgress::set(
        progress,
        FailureStage::Execute,
        FailurePhase::Measured,
        iteration,
        completed_iterations,
    );
    let start = Instant::now();
    let answer = black_box(part.execute(solver.as_ref()));
    let execute_time = start.elapsed();
    let execute_sample = sample_ns(
        execute_time,
        FailureStage::Execute,
        iteration,
        completed_iterations,
    );

    teardown_solver(
        solver,
        progress,
        FailurePhase::Measured,
        iteration,
        completed_iterations,
    );
    let execute_sample = execute_sample?;

    MeasureProgress::set(
        progress,
        FailureStage::Verification,
        FailurePhase::Measured,
        iteration,
        completed_iterations,
    );
    verify_answer(
        first_answer,
        answer,
        FailurePhase::Measured,
        iteration,
        completed_iterations,
    )?;

    Ok((parse_sample, execute_sample))
}

fn verify_answer(
    first_answer: &mut Option<String>,
    answer: String,
    phase: FailurePhase,
    iteration: u32,
    completed_iterations: u32,
) -> Result<(), BenchmarkFailure> {
    if let Some(first) = first_answer.as_ref() {
        if first != &answer {
            return Err(BenchmarkFailure {
                stage: FailureStage::Verification,
                kind: FailureKind::AnswerMismatch,
                phase: Some(phase),
                iteration: Some(iteration),
                completed_iterations,
            });
        }
    } else {
        *first_answer = Some(answer);
    }
    Ok(())
}

fn sample_ns(
    elapsed: Duration,
    stage: FailureStage,
    iteration: u32,
    completed_iterations: u32,
) -> Result<u64, BenchmarkFailure> {
    u64::try_from(elapsed.as_nanos())
        .ok()
        .filter(|&ns| ns <= MAX_SAMPLE_NS)
        .ok_or(BenchmarkFailure {
            stage,
            kind: FailureKind::Internal,
            phase: Some(FailurePhase::Measured),
            iteration: Some(iteration),
            completed_iterations,
        })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{MAX_SAMPLE_NS, sample_ns};
    use crate::benchmark::{BenchmarkFailure, FailureKind, FailurePhase, FailureStage};

    #[test]
    fn sample_ns_reports_internal_measured_failure_when_exceeding_max() {
        assert_eq!(
            sample_ns(
                Duration::from_nanos(MAX_SAMPLE_NS),
                FailureStage::Parse,
                2,
                1
            ),
            Ok(MAX_SAMPLE_NS)
        );
        assert_eq!(
            sample_ns(
                Duration::from_nanos(MAX_SAMPLE_NS + 1),
                FailureStage::Parse,
                2,
                1,
            ),
            Err(BenchmarkFailure {
                stage: FailureStage::Parse,
                kind: FailureKind::Internal,
                phase: Some(FailurePhase::Measured),
                iteration: Some(2),
                completed_iterations: 1,
            })
        );
        assert_eq!(
            sample_ns(Duration::MAX, FailureStage::Execute, 3, 2),
            Err(BenchmarkFailure {
                stage: FailureStage::Execute,
                kind: FailureKind::Internal,
                phase: Some(FailurePhase::Measured),
                iteration: Some(3),
                completed_iterations: 2,
            })
        );
    }
}
