use crate::cli::commands::tui::theme::Theme;
use std::fmt::Write as _;

use crate::application::benchmark::{BenchmarkError, BenchmarkPhase};
use crate::benchmark::history::{Change, FailureRecord, HistoryStoreError, Percent, RunId};
use crate::benchmark::{BenchmarkFailure, FailureKind, FailureStage};

const MAX_DIAGNOSTIC_CHARS: usize = 600;

/// Formats integer nanoseconds using whole `ns` below 1 us, and 3 truncated
/// fractional digits in `us`, `ms`, or `s` above that.
pub(crate) fn duration(ns: u64) -> String {
    duration_u128(u128::from(ns))
}

/// Formats a signed nanosecond delta with an explicit `+` or `-` prefix.
pub(crate) fn signed_delta(delta_ns: i128) -> String {
    if delta_ns == 0 {
        return "0 ns".to_owned();
    }
    let sign = if delta_ns < 0 { '-' } else { '+' };
    let magnitude = duration_u128(delta_ns.unsigned_abs());
    format!("{sign}{magnitude}")
}

fn duration_u128(ns: u128) -> String {
    let (unit, suffix) = match ns {
        0..=999 => return format!("{ns} ns"),
        1_000..=999_999 => (1_000_u128, "us"),
        1_000_000..=999_999_999 => (1_000_000_u128, "ms"),
        _ => (1_000_000_000_u128, "s"),
    };
    let fraction = (ns % unit) / (unit / 1_000);
    format!("{}.{fraction:03} {suffix}", ns / unit)
}

/// Formats an optional percentage delta (`n/a` when baseline median is zero).
pub(crate) fn percent_label(percent: Option<Percent>) -> String {
    percent.map_or_else(|| "n/a".to_owned(), |pct| pct.to_string())
}

/// Formats a comparison change verdict using both a directional symbol and word.
pub(crate) fn verdict_label(
    theme: Theme,
    verdict: Option<Change>,
) -> std::borrow::Cow<'static, str> {
    theme.chrome(match verdict {
        Some(Change::Faster) => "▼ faster",
        Some(Change::Slower) => "▲ slower",
        Some(Change::Similar) => "= similar",
        None => "— no verdict",
    })
}

/// Formats an RFC 3339 UTC timestamp into a compact `YYYY-MM-DD HH:MM:SS` form.
pub(crate) fn timestamp_compact(rfc3339: &str) -> String {
    let clean = sanitize_single_line(rfc3339);
    if clean.len() >= 19 && clean.is_ascii() {
        let date = &clean[..10];
        let time = &clean[11..19];
        return format!("{date} {time}");
    }
    clean
}

/// Formats a shorter timestamp (`MM-DD HH:MM`) for tight layouts.
pub(crate) fn timestamp_tight(rfc3339: &str) -> String {
    let clean = sanitize_single_line(rfc3339);
    if clean.len() >= 16 && clean.is_ascii() {
        return format!("{} {}", &clean[5..10], &clean[11..16]);
    }
    clean
}

/// Shortens a `RunId` to `YYYYMMDD-hex` for compact tables while keeping it identifiable.
pub(crate) fn short_run_id(run_id: &RunId) -> String {
    let raw = run_id.as_str();
    if raw.len() >= 28 && raw.is_ascii() {
        format!("{}..{}", &raw[..8], &raw[20..28])
    } else {
        raw.to_owned()
    }
}

/// Truncates text to at most `max_chars` Unicode scalar values with a themed truncation marker.
pub(crate) fn truncate_ellipsis(theme: Theme, text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    if max_chars == 1 {
        return theme.icons.ellipsis.to_owned();
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push_str(theme.icons.ellipsis);
    out
}

/// Replaces control characters with spaces so untrusted text cannot inject terminal escapes.
pub(crate) fn sanitize_single_line(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

/// Formats a typed [`BenchmarkFailure`] cleanly without exposing raw inputs or answers.
pub(crate) fn format_benchmark_failure(failure: BenchmarkFailure) -> String {
    if failure.stage == FailureStage::Input && failure.kind == FailureKind::InputUnavailable {
        return "input unavailable".to_owned();
    }
    let kind = failure_kind_label(failure.kind);
    let mut out = format!("{} {kind}", failure.stage);
    match (failure.phase, failure.iteration) {
        (Some(phase), Some(iteration)) => {
            let _ = write!(out, " in {phase} iteration {iteration}");
        }
        (Some(phase), None) => {
            let _ = write!(out, " in {phase}");
        }
        (None, Some(iteration)) => {
            let _ = write!(out, " in iteration {iteration}");
        }
        (None, None) => {}
    }
    if failure.phase.is_some() {
        let iter_word = if failure.completed_iterations == 1 {
            "iteration"
        } else {
            "iterations"
        };
        let _ = write!(
            out,
            " ({} measured {iter_word} completed)",
            failure.completed_iterations
        );
    }
    out
}

/// Formats a stored [`FailureRecord`] cleanly.
pub(crate) fn format_failure_record(failure: &FailureRecord) -> String {
    format_benchmark_failure(BenchmarkFailure {
        stage: failure.stage,
        kind: failure.kind,
        phase: failure.phase,
        iteration: failure.iteration,
        completed_iterations: failure.completed_iterations,
    })
}

const fn failure_kind_label(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::Panic => "panic",
        FailureKind::AnswerMismatch => "answer mismatch",
        FailureKind::InputUnavailable => "input unavailable",
        FailureKind::Internal => "internal error",
    }
}

/// Formats a [`HistoryStoreError`] without exposing absolute filesystem paths.
pub(crate) fn format_store_error_safe(error: &HistoryStoreError) -> String {
    match error {
        HistoryStoreError::InvalidLanguage => "invalid benchmark history language".to_owned(),
        HistoryStoreError::SymbolicLink { .. } => {
            "symbolic link rejected in benchmark history directory".to_owned()
        }
        HistoryStoreError::NotDirectory { .. } => {
            "expected directory in benchmark history storage".to_owned()
        }
        HistoryStoreError::NotRegularFile { .. } => {
            "expected regular file in benchmark history storage".to_owned()
        }
        HistoryStoreError::AlreadyExists { run_id } => {
            format!("benchmark run {run_id} already exists")
        }
        HistoryStoreError::NotFound { run_id } => {
            format!("benchmark run {run_id} was not found")
        }
        HistoryStoreError::LanguageMismatch { expected, actual } => {
            format!(
                "record language `{}` does not match `{}`",
                sanitize_single_line(actual),
                sanitize_single_line(expected)
            )
        }
        HistoryStoreError::RunIdMismatch { file } => {
            format!(
                "run id does not match filename `{}`",
                sanitize_single_line(file)
            )
        }
        HistoryStoreError::Io { source, .. } => {
            format!("history storage I/O error ({})", source.kind())
        }
        HistoryStoreError::Record(record_err) => sanitize_single_line(&record_err.to_string()),
    }
}

/// Formats a [`BenchmarkError`] safely for TUI display without control chars or absolute path leaks.
pub(crate) fn format_benchmark_error_safe(error: &BenchmarkError) -> String {
    match error {
        BenchmarkError::PlanProcess(io_err) => {
            format!("Failed to start benchmark planning ({})", io_err.kind())
        }
        BenchmarkError::RunnerProcess(io_err) => {
            format!("Failed to start benchmark runner ({})", io_err.kind())
        }
        BenchmarkError::ReadReport(io_err) => {
            format!("Cannot read benchmark report ({})", io_err.kind())
        }
        BenchmarkError::PlanExit {
            status,
            diagnostics,
        } => {
            let tail = diagnostic_tail(diagnostics);
            if tail.is_empty() {
                format!("Benchmark planning failed ({status})")
            } else {
                format!("Benchmark planning failed ({status}): {tail}")
            }
        }
        BenchmarkError::RunnerExit {
            status,
            diagnostics,
        } => {
            let tail = diagnostic_tail(diagnostics);
            if tail.is_empty() {
                format!("Benchmark runner failed ({status})")
            } else {
                format!("Benchmark runner failed ({status}): {tail}")
            }
        }
        BenchmarkError::MissingReport {
            status,
            diagnostics,
        } => {
            let tail = diagnostic_tail(diagnostics);
            if tail.is_empty() {
                format!("Benchmark runner wrote no report ({status})")
            } else {
                format!("Benchmark runner wrote no report ({status}): {tail}")
            }
        }
        other => sanitize_single_line(&other.to_string()),
    }
}

fn diagnostic_tail(diagnostics: &str) -> String {
    let sanitized = sanitize_single_line(diagnostics.trim());
    if sanitized.chars().count() <= MAX_DIAGNOSTIC_CHARS {
        return sanitized;
    }
    let skip = sanitized
        .chars()
        .count()
        .saturating_sub(MAX_DIAGNOSTIC_CHARS);
    let tail: String = sanitized.chars().skip(skip).collect();
    format!("…{tail}")
}

/// Formats a live [`BenchmarkPhase`] into an honest status label with no fabricated percentages.
pub(crate) fn format_phase(
    phase: Option<BenchmarkPhase>,
    cancelling: bool,
    theme: Theme,
) -> String {
    if cancelling {
        return theme.chrome("Cancelling benchmark…").into_owned();
    }
    match phase {
        None => theme.chrome("Starting benchmark…").into_owned(),
        Some(BenchmarkPhase::Planning) => theme.chrome("Planning (building runner)…").into_owned(),
        Some(BenchmarkPhase::PreparingInputs) => {
            theme.chrome("Preparing puzzle inputs…").into_owned()
        }
        Some(BenchmarkPhase::Running {
            parts,
            iterations,
            warmup,
        }) => {
            let unit = if parts == 1 { "part" } else { "parts" };
            format!(
                "Running {parts} {unit} ({iterations} iters, {warmup} warmup){}",
                theme.icons.ellipsis
            )
        }
        Some(BenchmarkPhase::Recording) => {
            theme.chrome("Recording benchmark history…").into_owned()
        }
    }
}
