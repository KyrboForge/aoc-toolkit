use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::BuildHasher;
use std::path::Path;
use std::str::FromStr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

use super::time::{
    UtcComponents, is_valid_calendar_hms, parse_ascii_digits_u8, parse_ascii_digits_u16,
    parse_rfc3339_utc_nanos,
};
use crate::benchmark::{
    BenchmarkFailure, FailureKind, FailurePhase, FailureStage, MAX_ITERATIONS, MAX_WARMUP,
    Statistics,
};

/// Schema version of persisted benchmark history records.
pub const HISTORY_SCHEMA_VERSION: u32 = 1;

/// Methodology version describing what a recorded benchmark measures.
pub const METHODOLOGY_VERSION: u32 = 1;

/// Maximum serialized record size in bytes (256 KiB).
pub const MAX_RECORD_BYTES: usize = 256 * 1024;

/// Maximum number of puzzle part records allowed in a single history record.
pub const MAX_PARTS_PER_RECORD: usize = 2048;

const MAX_SHORT_ID_LEN: usize = 64;
const MAX_LANGUAGE_LEN: usize = 32;
const MAX_METADATA_TEXT_LEN: usize = 128;
const RUN_ID_LEN: usize = 28;

/// Unique, filesystem-safe run identifier formatted as
/// `YYYYMMDDTHHMMSSmmmZ-<8 lowercase hex>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunId(String);

impl RunId {
    /// Generates a fresh unique run identifier using the current UTC time and
    /// per-process randomized sequence state.
    #[must_use]
    pub fn generate() -> Self {
        Self::from_components(UtcComponents::now())
    }

    /// Generates a fresh unique run identifier alongside its matching UTC
    /// RFC 3339 timestamp string (`YYYY-MM-DDTHH:MM:SS.mmmZ`).
    #[must_use]
    pub fn generate_with_timestamp() -> (Self, String) {
        let now = UtcComponents::now();
        (Self::from_components(now), now.format_rfc3339())
    }

    /// Generates a unique run identifier stamped with the given Unix millisecond
    /// timestamp.
    #[must_use]
    pub fn from_unix_millis(unix_millis: u64) -> Self {
        Self::from_components(UtcComponents::from_unix_millis(unix_millis))
    }

    fn from_components(components: UtcComponents) -> Self {
        static SALT: OnceLock<u32> = OnceLock::new();
        static SEQUENCE: AtomicU32 = AtomicU32::new(0);

        let salt = *SALT.get_or_init(|| {
            let hash = RandomState::new().hash_one(std::process::id());
            u32::try_from(hash & u64::from(u32::MAX)).expect("masked to 32 bits")
        });
        let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        // Multiply by an odd constant mod 2^32 and XOR with per-process salt:
        // bijective over 2^32 sequence values within the same process.
        let suffix = seq.wrapping_mul(0x9E37_79B1) ^ salt;
        let prefix = components.format_compact_utc();
        Self(format!("{prefix}-{suffix:08x}"))
    }

    /// Parses and strictly validates a run identifier string.
    ///
    /// # Errors
    ///
    /// Returns [`RecordError::InvalidRunId`] if the string does not match the
    /// filesystem-safe `YYYYMMDDTHHMMSSmmmZ-<8 lowercase hex>` grammar or
    /// encodes an invalid calendar date or time.
    pub fn parse(raw: &str) -> Result<Self, RecordError> {
        if !is_valid_run_id(raw) {
            return Err(RecordError::InvalidRunId);
        }
        Ok(Self(raw.to_owned()))
    }

    /// Returns the underlying validated identifier string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for RunId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for RunId {
    type Err = RecordError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl Serialize for RunId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for RunId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Optional metadata field with an explicit typed reason when unavailable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Metadata<T> {
    Available(T),
    Unavailable(MetadataUnavailableReason),
}

impl<T> Metadata<T> {
    /// Returns `true` when metadata was collected and available.
    #[must_use]
    pub const fn is_available(&self) -> bool {
        matches!(self, Self::Available(_))
    }

    /// Returns a reference to the available value, if present.
    #[must_use]
    pub const fn available(&self) -> Option<&T> {
        match self {
            Self::Available(value) => Some(value),
            Self::Unavailable(_) => None,
        }
    }

    /// Returns the unavailability reason when unavailable.
    #[must_use]
    pub const fn unavailable_reason(&self) -> Option<MetadataUnavailableReason> {
        match self {
            Self::Available(_) => None,
            Self::Unavailable(reason) => Some(*reason),
        }
    }
}

/// Typed reasons why a metadata field is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetadataUnavailableReason {
    NotCollected,
    NotSupported,
    NotAvailable,
    CommandFailed,
    TimedOut,
    InvalidOutput,
    Redacted,
    /// The value could not be tied to the toolchain the build actually used.
    Unverified,
}

impl MetadataUnavailableReason {
    /// Returns a concise stable label for presentation layers.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotCollected => "not_collected",
            Self::NotSupported => "not_supported",
            Self::NotAvailable => "not_available",
            Self::CommandFailed => "command_failed",
            Self::TimedOut => "timed_out",
            Self::InvalidOutput => "invalid_output",
            Self::Redacted => "redacted",
            Self::Unverified => "unverified",
        }
    }
}

impl fmt::Display for MetadataUnavailableReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Deterministic project scope identifier without absolute paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectScope {
    pub id: String,
    pub name: Metadata<String>,
}

impl ProjectScope {
    /// Derives a safe deterministic project scope using only the final
    /// directory name of `project_root` (never parent paths).
    #[must_use]
    pub fn from_root(project_root: &Path, name: Metadata<String>) -> Self {
        let raw_name = project_root
            .file_name()
            .and_then(|segment| segment.to_str())
            .unwrap_or("");
        Self {
            id: sanitize_project_id(raw_name),
            name,
        }
    }
}

/// Host environment metadata captured outside measured benchmark intervals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentMetadata {
    pub os: String,
    pub arch: String,
    pub hardware: Metadata<String>,
}

/// Requested puzzle selection and iteration configuration for a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionMetadata {
    pub year: Option<u16>,
    pub day: Option<u8>,
    pub part: Option<u8>,
    pub all: bool,
    pub iterations: u32,
    pub warmup: u32,
}

/// Safe version-control revision state (never remote URLs or file paths).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VcsMetadata {
    pub revision: String,
    pub dirty: bool,
}

/// Solver measurement phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PhaseKind {
    Parse,
    Execute,
}

impl PhaseKind {
    /// Returns the lowercase phase name (`parse` or `execute`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Parse => "parse",
            Self::Execute => "execute",
        }
    }
}

impl fmt::Display for PhaseKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Recorded parse and execute outcomes for a single `(year, day, part)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartRecord {
    pub year: u16,
    pub day: u8,
    pub part: u8,
    pub parse: PhaseRecord,
    pub execute: PhaseRecord,
}

impl PartRecord {
    /// Returns the recorded phase for `phase`.
    #[must_use]
    pub const fn phase(&self, phase: PhaseKind) -> &PhaseRecord {
        match phase {
            PhaseKind::Parse => &self.parse,
            PhaseKind::Execute => &self.execute,
        }
    }

    /// Returns the phase, hiding a `Measured` phase unless the whole part succeeded.
    ///
    /// A failed part discards all of its samples, so a `Measured` phase of a
    /// failed or incomplete part is never a usable measurement.
    #[must_use]
    pub const fn usable_phase(&self, phase: PhaseKind) -> &PhaseRecord {
        match self.phase(phase) {
            PhaseRecord::Measured(_) if !self.is_success() => &PhaseRecord::Missing,
            other => other,
        }
    }

    /// Returns `true` when either phase failed.
    #[must_use]
    pub const fn is_failed(&self) -> bool {
        matches!(self.parse, PhaseRecord::Failed(_))
            || matches!(self.execute, PhaseRecord::Failed(_))
    }

    /// Returns `true` when both the parse and execute phases were measured.
    #[must_use]
    pub const fn is_success(&self) -> bool {
        matches!(self.parse, PhaseRecord::Measured(_))
            && matches!(self.execute, PhaseRecord::Measured(_))
    }
}

/// Recorded outcome of a single benchmark phase (`parse` or `execute`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhaseRecord {
    Measured(Statistics),
    Failed(FailureRecord),
    Missing,
}

impl PhaseRecord {
    /// Returns the timing summary when this phase was measured.
    #[must_use]
    pub const fn measured(&self) -> Option<&Statistics> {
        match self {
            Self::Measured(stats) => Some(stats),
            Self::Failed(_) | Self::Missing => None,
        }
    }

    /// Returns the failure metadata when this phase failed.
    #[must_use]
    pub const fn failure(&self) -> Option<&FailureRecord> {
        match self {
            Self::Failed(failure) => Some(failure),
            Self::Measured(_) | Self::Missing => None,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
enum PhaseRecordRepr {
    Measured {
        samples: usize,
        min_ns: u64,
        median_ns: u64,
        mean_ns: u64,
        max_ns: u64,
    },
    Failed {
        failure: FailureRecord,
    },
    Missing,
}

impl Serialize for PhaseRecord {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let repr = match self {
            Self::Measured(stats) => PhaseRecordRepr::Measured {
                samples: stats.samples,
                min_ns: stats.min_ns,
                median_ns: stats.median_ns,
                mean_ns: stats.mean_ns,
                max_ns: stats.max_ns,
            },
            Self::Failed(failure) => PhaseRecordRepr::Failed {
                failure: failure.clone(),
            },
            Self::Missing => PhaseRecordRepr::Missing,
        };
        repr.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PhaseRecord {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = PhaseRecordRepr::deserialize(deserializer)?;
        Ok(match repr {
            PhaseRecordRepr::Measured {
                samples,
                min_ns,
                median_ns,
                mean_ns,
                max_ns,
            } => Self::Measured(Statistics {
                samples,
                min_ns,
                median_ns,
                mean_ns,
                max_ns,
            }),
            PhaseRecordRepr::Failed { failure } => Self::Failed(failure),
            PhaseRecordRepr::Missing => Self::Missing,
        })
    }
}

/// Typed, answer-free failure metadata stored for failed phases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FailureRecord {
    pub stage: FailureStage,
    pub kind: FailureKind,
    pub phase: Option<FailurePhase>,
    pub iteration: Option<u32>,
    pub completed_iterations: u32,
}

impl From<BenchmarkFailure> for FailureRecord {
    fn from(failure: BenchmarkFailure) -> Self {
        Self {
            stage: failure.stage,
            kind: failure.kind,
            phase: failure.phase,
            iteration: failure.iteration,
            completed_iterations: failure.completed_iterations,
        }
    }
}

impl fmt::Display for FailureRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let typed = BenchmarkFailure {
            stage: self.stage,
            kind: self.kind,
            phase: self.phase,
            iteration: self.iteration,
            completed_iterations: self.completed_iterations,
        };
        write!(f, "{typed}")
    }
}

/// Aggregate part counts and status for a [`BenchmarkRecord`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordSummary {
    pub parts_total: usize,
    pub parts_ok: usize,
    pub parts_failed: usize,
    pub status: RecordStatus,
}

/// Overall run outcome status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordStatus {
    Success,
    Partial,
    Failed,
}

impl RecordStatus {
    /// Returns a lowercase label for the status.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Partial => "partial",
            Self::Failed => "failed",
        }
    }
}

impl fmt::Display for RecordStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Persisted benchmark run summary (never stores raw samples, inputs, or answers).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkRecord {
    pub schema_version: u32,
    pub run_id: RunId,
    pub recorded_at: String,
    pub toolkit_version: String,
    pub methodology_version: u32,
    pub project: ProjectScope,
    pub language: String,
    pub profile: String,
    pub runtime: Metadata<String>,
    pub environment: EnvironmentMetadata,
    pub selection: SelectionMetadata,
    pub vcs: Metadata<VcsMetadata>,
    pub input_identity: Metadata<String>,
    pub parts: Vec<PartRecord>,
    pub summary: RecordSummary,
}

/// Validation and serialization errors for [`BenchmarkRecord`].
#[derive(Debug, Error)]
pub enum RecordError {
    #[error("Invalid benchmark history JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Unsupported benchmark history schema version: {version}")]
    UnsupportedSchema { version: u32 },

    #[error("Invalid benchmark history run id")]
    InvalidRunId,

    #[error("Invalid UTC RFC 3339 timestamp")]
    InvalidTimestamp,

    #[error("Invalid benchmark history field `{field}`")]
    InvalidField { field: &'static str },

    #[error(
        "Benchmark history run id timestamp does not match `recorded_at` at millisecond precision"
    )]
    RunIdTimestampMismatch,

    #[error("Invalid benchmark history selection metadata")]
    InvalidSelection,

    #[error("Invalid benchmark history part list")]
    InvalidParts,

    #[error("Duplicate benchmark history entry for {year} / Day {day:02} / Part {part}")]
    DuplicatePart { year: u16, day: u8, part: u8 },

    #[error("Invalid benchmark statistics for {year} / Day {day:02} / Part {part}")]
    InvalidStatistics { year: u16, day: u8, part: u8 },

    #[error("Invalid failure metadata for {year} / Day {day:02} / Part {part}")]
    InvalidFailure { year: u16, day: u8, part: u8 },

    #[error("Inconsistent benchmark history summary or phase outcome combination")]
    InvalidOutcomeCombination,

    #[error("Benchmark history record exceeds {MAX_RECORD_BYTES} bytes")]
    TooLarge,
}

impl BenchmarkRecord {
    /// Validates all structural, range, timestamp, statistics, and outcome invariants.
    ///
    /// # Errors
    ///
    /// Returns a typed [`RecordError`] describing the first violated invariant.
    pub fn validate(&self) -> Result<(), RecordError> {
        if self.schema_version != HISTORY_SCHEMA_VERSION {
            return Err(RecordError::UnsupportedSchema {
                version: self.schema_version,
            });
        }
        if !is_valid_run_id(self.run_id.as_str()) {
            return Err(RecordError::InvalidRunId);
        }
        if self.recorded_at.len() > MAX_SHORT_ID_LEN {
            return Err(RecordError::InvalidTimestamp);
        }
        let recorded_nanos =
            parse_rfc3339_utc_nanos(&self.recorded_at).ok_or(RecordError::InvalidTimestamp)?;
        // Listing and pagination order by file name (run id); comparison orders
        // by `recorded_at`. Equal millisecond timestamps keep both orders identical.
        if run_id_unix_millis(self.run_id.as_str()) != Some(recorded_nanos / 1_000_000) {
            return Err(RecordError::RunIdTimestampMismatch);
        }
        validate_metadata_header(self)?;
        validate_selection(&self.selection)?;
        validate_parts(&self.parts, &self.selection)?;
        validate_summary(&self.parts, &self.summary)?;
        Ok(())
    }

    /// Decodes a JSON payload into a validated [`BenchmarkRecord`].
    ///
    /// Rejects oversized payloads, unsupported schema versions, unknown fields,
    /// and any invariant violation.
    ///
    /// # Errors
    ///
    /// Returns [`RecordError`] when decoding or validation fails.
    pub fn from_json_slice(bytes: &[u8]) -> Result<Self, RecordError> {
        #[derive(Deserialize)]
        struct Header {
            schema_version: u32,
        }

        if bytes.len() > MAX_RECORD_BYTES {
            return Err(RecordError::TooLarge);
        }

        let header: Header = serde_json::from_slice(bytes)?;
        if header.schema_version != HISTORY_SCHEMA_VERSION {
            return Err(RecordError::UnsupportedSchema {
                version: header.schema_version,
            });
        }

        let record: Self = serde_json::from_slice(bytes)?;
        record.validate()?;
        Ok(record)
    }

    /// Validates and encodes this record as bounded JSON bytes.
    ///
    /// Uses readable pretty JSON when it fits within [`MAX_RECORD_BYTES`],
    /// falling back to compact JSON for larger multi-year runs.
    ///
    /// # Errors
    ///
    /// Returns [`RecordError`] if validation fails, serialization fails, or the
    /// encoded record exceeds [`MAX_RECORD_BYTES`].
    pub fn to_json_bytes(&self) -> Result<Vec<u8>, RecordError> {
        self.validate()?;
        let pretty = serde_json::to_vec_pretty(self)?;
        if pretty.len() <= MAX_RECORD_BYTES {
            return Ok(pretty);
        }
        let compact = serde_json::to_vec(self)?;
        if compact.len() <= MAX_RECORD_BYTES {
            return Ok(compact);
        }
        Err(RecordError::TooLarge)
    }

    /// Looks up a part record by `(year, day, part)`.
    #[must_use]
    pub fn part(&self, year: u16, day: u8, part: u8) -> Option<&PartRecord> {
        self.parts
            .iter()
            .find(|entry| entry.year == year && entry.day == day && entry.part == part)
    }

    /// Parses `recorded_at` into nanoseconds since the Unix epoch.
    #[must_use]
    pub fn recorded_at_epoch_nanos(&self) -> Option<u128> {
        parse_rfc3339_utc_nanos(&self.recorded_at)
    }

    /// Orders two validated records chronologically by `(recorded_at, run_id)`.
    #[must_use]
    pub fn cmp_chronological(&self, other: &Self) -> std::cmp::Ordering {
        let lhs = (self.recorded_at_epoch_nanos(), &self.run_id);
        let rhs = (other.recorded_at_epoch_nanos(), &other.run_id);
        lhs.cmp(&rhs)
    }
}

pub(crate) fn is_valid_language_id(language: &str) -> bool {
    !language.is_empty()
        && language.len() <= MAX_LANGUAGE_LEN
        && language.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

pub(crate) fn is_valid_run_id(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != RUN_ID_LEN || bytes.len() > MAX_SHORT_ID_LEN {
        return false;
    }
    if !bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return false;
    }
    if bytes[8] != b'T' || bytes[18] != b'Z' || bytes[19] != b'-' {
        return false;
    }

    let Some(year) = parse_ascii_digits_u16(&bytes[0..4]) else {
        return false;
    };
    let Some(month) = parse_ascii_digits_u8(&bytes[4..6]) else {
        return false;
    };
    let Some(day) = parse_ascii_digits_u8(&bytes[6..8]) else {
        return false;
    };
    let Some(hour) = parse_ascii_digits_u8(&bytes[9..11]) else {
        return false;
    };
    let Some(minute) = parse_ascii_digits_u8(&bytes[11..13]) else {
        return false;
    };
    let Some(second) = parse_ascii_digits_u8(&bytes[13..15]) else {
        return false;
    };
    if parse_ascii_digits_u16(&bytes[15..18]).is_none() {
        return false;
    }
    if !is_valid_calendar_hms(year, month, day, hour, minute, second) {
        return false;
    }

    bytes[20..28]
        .iter()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
}

fn sanitize_project_id(raw: &str) -> String {
    let mut sanitized = String::with_capacity(raw.len().min(MAX_SHORT_ID_LEN));
    let mut last_dash = false;
    for ch in raw.chars() {
        if sanitized.len() >= MAX_SHORT_ID_LEN {
            break;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-') {
            sanitized.push(ch);
            last_dash = ch == '-';
        } else if !last_dash && !sanitized.is_empty() {
            sanitized.push('-');
            last_dash = true;
        }
    }
    while sanitized.ends_with('-') {
        sanitized.pop();
    }
    if sanitized.is_empty() {
        "project".to_owned()
    } else {
        sanitized
    }
}

fn validate_metadata_header(record: &BenchmarkRecord) -> Result<(), RecordError> {
    if record.methodology_version == 0 {
        return Err(RecordError::InvalidField {
            field: "methodology_version",
        });
    }
    if !is_safe_bounded_text(&record.toolkit_version, MAX_SHORT_ID_LEN)
        || record.toolkit_version.contains(['/', '\\'])
    {
        return Err(RecordError::InvalidField {
            field: "toolkit_version",
        });
    }
    if !is_safe_identifier(&record.project.id, MAX_SHORT_ID_LEN) {
        return Err(RecordError::InvalidField {
            field: "project.id",
        });
    }
    if let Metadata::Available(name) = &record.project.name
        && (!is_safe_bounded_text(name, MAX_METADATA_TEXT_LEN) || looks_like_absolute_path(name))
    {
        return Err(RecordError::InvalidField {
            field: "project.name",
        });
    }
    if !is_valid_language_id(&record.language) {
        return Err(RecordError::InvalidField { field: "language" });
    }
    if !is_safe_identifier(&record.profile, MAX_SHORT_ID_LEN) {
        return Err(RecordError::InvalidField { field: "profile" });
    }
    if let Metadata::Available(runtime) = &record.runtime
        && (!is_safe_bounded_text(runtime, MAX_METADATA_TEXT_LEN)
            || looks_like_absolute_path(runtime))
    {
        return Err(RecordError::InvalidField { field: "runtime" });
    }
    if !is_valid_language_id(&record.environment.os) {
        return Err(RecordError::InvalidField {
            field: "environment.os",
        });
    }
    if !is_valid_language_id(&record.environment.arch) {
        return Err(RecordError::InvalidField {
            field: "environment.arch",
        });
    }
    if let Metadata::Available(hardware) = &record.environment.hardware
        && (!is_safe_bounded_text(hardware, MAX_METADATA_TEXT_LEN)
            || looks_like_absolute_path(hardware))
    {
        return Err(RecordError::InvalidField {
            field: "environment.hardware",
        });
    }
    if let Metadata::Available(vcs) = &record.vcs
        && (!(4..=MAX_SHORT_ID_LEN).contains(&vcs.revision.len())
            || !vcs.revision.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        return Err(RecordError::InvalidField {
            field: "vcs.revision",
        });
    }
    if let Metadata::Available(identity) = &record.input_identity
        && (!is_safe_identifier(identity, MAX_SHORT_ID_LEN) || looks_like_absolute_path(identity))
    {
        return Err(RecordError::InvalidField {
            field: "input_identity",
        });
    }
    Ok(())
}

fn validate_selection(selection: &SelectionMetadata) -> Result<(), RecordError> {
    if selection
        .year
        .is_some_and(|year| !(2015..=9999).contains(&year))
    {
        return Err(RecordError::InvalidSelection);
    }
    if selection.day.is_some_and(|day| !(1..=25).contains(&day)) {
        return Err(RecordError::InvalidSelection);
    }
    if selection.part.is_some_and(|part| !(1..=2).contains(&part)) {
        return Err(RecordError::InvalidSelection);
    }
    if selection.all && (selection.day.is_some() || selection.part.is_some()) {
        return Err(RecordError::InvalidSelection);
    }
    if selection.year.is_some() && selection.part.is_some() && selection.day.is_none() {
        return Err(RecordError::InvalidSelection);
    }
    if !(1..=MAX_ITERATIONS).contains(&selection.iterations) || selection.warmup > MAX_WARMUP {
        return Err(RecordError::InvalidSelection);
    }
    Ok(())
}

fn validate_parts(parts: &[PartRecord], selection: &SelectionMetadata) -> Result<(), RecordError> {
    if parts.is_empty() || parts.len() > MAX_PARTS_PER_RECORD {
        return Err(RecordError::InvalidParts);
    }

    let mut seen = HashSet::with_capacity(parts.len());
    for entry in parts {
        if !(2015..=9999).contains(&entry.year)
            || !(1..=25).contains(&entry.day)
            || !(1..=2).contains(&entry.part)
        {
            return Err(RecordError::InvalidParts);
        }
        if selection.year.is_some_and(|year| year != entry.year)
            || selection.day.is_some_and(|day| day != entry.day)
            || selection.part.is_some_and(|part| part != entry.part)
        {
            return Err(RecordError::InvalidParts);
        }
        if !seen.insert((entry.year, entry.day, entry.part)) {
            return Err(RecordError::DuplicatePart {
                year: entry.year,
                day: entry.day,
                part: entry.part,
            });
        }

        validate_part_phases(entry, selection)?;
    }
    validate_selection_completeness(parts, selection, &seen)
}

/// Milliseconds since the Unix epoch encoded by a validated run id prefix.
fn run_id_unix_millis(raw: &str) -> Option<u128> {
    let bytes = raw.as_bytes();
    let year = parse_ascii_digits_u16(bytes.get(0..4)?)?;
    let month = parse_ascii_digits_u8(bytes.get(4..6)?)?;
    let day = parse_ascii_digits_u8(bytes.get(6..8)?)?;
    let hour = parse_ascii_digits_u8(bytes.get(9..11)?)?;
    let minute = parse_ascii_digits_u8(bytes.get(11..13)?)?;
    let second = parse_ascii_digits_u8(bytes.get(13..15)?)?;
    let millis = parse_ascii_digits_u16(bytes.get(15..18)?)?;
    let iso = format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z");
    Some(parse_rfc3339_utc_nanos(&iso)? / 1_000_000 + u128::from(millis))
}

/// Without `all`, a record describes exactly one resolved `(year, day)`: one part
/// when a part filter is set, otherwise both parts. Explicit selectors must match
/// (unset ones were resolved from project defaults). `all` records may span days
/// but every recorded day needs both parts.
fn validate_selection_completeness(
    parts: &[PartRecord],
    selection: &SelectionMetadata,
    seen: &HashSet<(u16, u8, u8)>,
) -> Result<(), RecordError> {
    if (selection.all || selection.part.is_none())
        && parts
            .iter()
            .any(|entry| !seen.contains(&(entry.year, entry.day, 3 - entry.part)))
    {
        return Err(RecordError::InvalidParts);
    }
    if selection.all {
        return Ok(());
    }
    let first = &parts[0];
    let expected = if selection.part.is_some() { 1 } else { 2 };
    if parts.len() != expected
        || parts
            .iter()
            .any(|entry| (entry.year, entry.day) != (first.year, first.day))
    {
        return Err(RecordError::InvalidParts);
    }
    Ok(())
}

fn validate_part_phases(
    entry: &PartRecord,
    selection: &SelectionMetadata,
) -> Result<(), RecordError> {
    // A failed part discards all of its samples (runner contract), so only:
    // - success: parse and execute both Measured;
    // - parse Failed (stage input, construction or parse) with execute Missing;
    // - parse Missing with execute Failed (stage execute, teardown or verification).
    // Everything else (any Measured next to a failure or Missing, Missing/Missing,
    // double failure) is rejected.
    let consistent = match (&entry.parse, &entry.execute) {
        (PhaseRecord::Measured(_), PhaseRecord::Measured(_)) => true,
        (PhaseRecord::Failed(failure), PhaseRecord::Missing) => matches!(
            failure.stage,
            FailureStage::Input | FailureStage::Construction | FailureStage::Parse
        ),
        (PhaseRecord::Missing, PhaseRecord::Failed(failure)) => matches!(
            failure.stage,
            FailureStage::Execute | FailureStage::Teardown | FailureStage::Verification
        ),
        _ => false,
    };
    if !consistent {
        return Err(RecordError::InvalidOutcomeCombination);
    }

    for phase in [&entry.parse, &entry.execute] {
        match phase {
            PhaseRecord::Measured(stats) => {
                validate_statistics(
                    stats,
                    entry.year,
                    entry.day,
                    entry.part,
                    selection.iterations,
                )?;
            }
            PhaseRecord::Failed(failure) => {
                validate_failure(failure, entry.year, entry.day, entry.part, selection)?;
            }
            PhaseRecord::Missing => {}
        }
    }
    Ok(())
}

fn validate_statistics(
    stats: &Statistics,
    year: u16,
    day: u8,
    part: u8,
    expected_iterations: u32,
) -> Result<(), RecordError> {
    let invalid = || RecordError::InvalidStatistics { year, day, part };
    if stats.samples != expected_iterations as usize {
        return Err(invalid());
    }
    if !stats.is_consistent() {
        return Err(invalid());
    }
    Ok(())
}

fn validate_failure(
    failure: &FailureRecord,
    year: u16,
    day: u8,
    part: u8,
    selection: &SelectionMetadata,
) -> Result<(), RecordError> {
    let invalid = || RecordError::InvalidFailure { year, day, part };

    if failure.stage == FailureStage::Input {
        if failure.kind != FailureKind::InputUnavailable
            || failure.phase.is_some()
            || failure.iteration.is_some()
            || failure.completed_iterations != 0
        {
            return Err(invalid());
        }
        return Ok(());
    }

    let valid_kind = match failure.kind {
        FailureKind::Panic => matches!(
            failure.stage,
            FailureStage::Construction
                | FailureStage::Parse
                | FailureStage::Execute
                | FailureStage::Teardown
        ),
        FailureKind::AnswerMismatch => failure.stage == FailureStage::Verification,
        FailureKind::Internal => {
            matches!(failure.stage, FailureStage::Parse | FailureStage::Execute)
        }
        FailureKind::InputUnavailable => false,
    };
    if !valid_kind {
        return Err(invalid());
    }

    let Some(phase) = failure.phase else {
        return Err(invalid());
    };
    if failure.kind == FailureKind::Internal && phase != FailurePhase::Measured {
        return Err(invalid());
    }
    let Some(iteration) = failure.iteration else {
        return Err(invalid());
    };

    let valid_iteration = match phase {
        FailurePhase::Warmup => selection.warmup > 0 && (1..=selection.warmup).contains(&iteration),
        FailurePhase::Measured => (1..=selection.iterations).contains(&iteration),
    };
    if !valid_iteration {
        return Err(invalid());
    }

    let expected_completed = match phase {
        FailurePhase::Warmup => 0,
        FailurePhase::Measured => iteration - 1,
    };
    if failure.completed_iterations != expected_completed {
        return Err(invalid());
    }

    Ok(())
}

fn validate_summary(parts: &[PartRecord], summary: &RecordSummary) -> Result<(), RecordError> {
    let parts_ok = parts.iter().filter(|part| part.is_success()).count();
    let parts_failed = parts.iter().filter(|part| part.is_failed()).count();
    if summary.parts_total != parts.len()
        || summary.parts_ok != parts_ok
        || summary.parts_failed != parts_failed
        || parts_ok + parts_failed != summary.parts_total
    {
        return Err(RecordError::InvalidOutcomeCombination);
    }

    let expected_status = if parts_failed == 0 {
        RecordStatus::Success
    } else if parts_ok > 0 {
        RecordStatus::Partial
    } else {
        RecordStatus::Failed
    };
    if summary.status != expected_status {
        return Err(RecordError::InvalidOutcomeCombination);
    }
    Ok(())
}

fn is_safe_bounded_text(value: &str, max_len: usize) -> bool {
    !value.is_empty() && value.len() <= max_len && !value.chars().any(char::is_control)
}

fn is_safe_identifier(value: &str, max_len: usize) -> bool {
    !value.is_empty()
        && value.len() <= max_len
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

pub(crate) fn looks_like_absolute_path(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.starts_with(b"/") || bytes.starts_with(b"\\\\") {
        return true;
    }
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
    {
        return true;
    }
    value.contains("://")
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub(crate) fn stats(min: u64, median: u64, mean: u64, max: u64, samples: usize) -> Statistics {
        Statistics {
            samples,
            min_ns: min,
            median_ns: median,
            mean_ns: mean,
            max_ns: max,
        }
    }

    /// RFC 3339 timestamp that agrees with the millisecond stamp in `run_id`.
    pub(crate) fn timestamp_for_run_id(run_id: &str) -> String {
        format!(
            "{}-{}-{}T{}:{}:{}.{}Z",
            &run_id[0..4],
            &run_id[4..6],
            &run_id[6..8],
            &run_id[9..11],
            &run_id[11..13],
            &run_id[13..15],
            &run_id[15..18]
        )
    }

    pub(crate) fn valid_record(run_id: &str, recorded_at: &str) -> BenchmarkRecord {
        BenchmarkRecord {
            schema_version: HISTORY_SCHEMA_VERSION,
            run_id: RunId::parse(run_id).unwrap(),
            recorded_at: recorded_at.to_owned(),
            toolkit_version: "0.1.0-alpha.5".to_owned(),
            methodology_version: METHODOLOGY_VERSION,
            project: ProjectScope {
                id: "synthetic-project".to_owned(),
                name: Metadata::Unavailable(MetadataUnavailableReason::NotAvailable),
            },
            language: "rust".to_owned(),
            profile: "release".to_owned(),
            runtime: Metadata::Available("rustc 1.92.0 (synthetic)".to_owned()),
            environment: EnvironmentMetadata {
                os: "linux".to_owned(),
                arch: "x86_64".to_owned(),
                hardware: Metadata::Available("8 logical cpus".to_owned()),
            },
            selection: SelectionMetadata {
                year: Some(2024),
                day: Some(7),
                part: Some(1),
                all: false,
                iterations: 100,
                warmup: 10,
            },
            vcs: Metadata::Available(VcsMetadata {
                revision: "0123456789ab".to_owned(),
                dirty: false,
            }),
            input_identity: Metadata::Unavailable(MetadataUnavailableReason::NotCollected),
            parts: vec![PartRecord {
                year: 2024,
                day: 7,
                part: 1,
                parse: PhaseRecord::Measured(stats(100, 110, 112, 140, 100)),
                execute: PhaseRecord::Measured(stats(1_000, 1_100, 1_120, 1_400, 100)),
            }],
            summary: RecordSummary {
                parts_total: 1,
                parts_ok: 1,
                parts_failed: 0,
                status: RecordStatus::Success,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::Path;

    use serde_json::{Value, json};

    use super::test_support::{stats, valid_record};
    use super::*;
    use crate::benchmark::MAX_SAMPLE_NS;

    #[test]
    fn generates_unique_valid_run_ids() {
        let mut seen = HashSet::new();
        for _ in 0..500 {
            let id = RunId::generate();
            assert!(RunId::parse(id.as_str()).is_ok());
            assert!(seen.insert(id));
        }
    }

    #[test]
    fn rejects_invalid_and_unsafe_run_ids() {
        for invalid in [
            "",
            "../evil",
            "20261202T003710000Z-ABCDEF12",
            "20261202T003710000Z-1234567",
            "20261202T003710000Z-123456789",
            "20260229T003710123Z-01234567",
            "20261202T243710123Z-01234567",
            "20261202T003710000Z_01234567",
            "20261202t003710123Z-01234567",
            "20261202T003710000Z-0123456g",
        ] {
            assert!(
                matches!(RunId::parse(invalid), Err(RecordError::InvalidRunId)),
                "expected {invalid:?} to fail"
            );
        }
    }

    #[test]
    fn project_scope_uses_only_final_directory_name_without_paths() {
        let scope = ProjectScope::from_root(
            Path::new("/Users/synthetic-user/private/my.aoc repo!"),
            Metadata::Unavailable(MetadataUnavailableReason::NotAvailable),
        );
        assert_eq!(scope.id, "my-aoc-repo");
        assert!(!scope.id.contains("synthetic-user"));
        assert!(!scope.id.contains('/'));

        let root_scope = ProjectScope::from_root(
            Path::new("/"),
            Metadata::Unavailable(MetadataUnavailableReason::NotAvailable),
        );
        assert_eq!(root_scope.id, "project");
    }

    #[test]
    fn round_trips_valid_record_and_rejects_unknown_fields_and_schemas() {
        let record = valid_record("20261202T003710123Z-01234567", "2026-12-02T00:37:10.123Z");
        let bytes = record.to_json_bytes().unwrap();
        let decoded = BenchmarkRecord::from_json_slice(&bytes).unwrap();
        assert_eq!(decoded, record);

        let mut value: Value = serde_json::from_slice(&bytes).unwrap();
        value["schema_version"] = json!(2);
        value["future_field"] = json!("ignored until schema check");
        let v2_bytes = serde_json::to_vec(&value).unwrap();
        assert!(matches!(
            BenchmarkRecord::from_json_slice(&v2_bytes),
            Err(RecordError::UnsupportedSchema { version: 2 })
        ));

        let mut with_unknown: Value = serde_json::from_slice(&bytes).unwrap();
        with_unknown["extra"] = json!(1);
        assert!(matches!(
            BenchmarkRecord::from_json_slice(&serde_json::to_vec(&with_unknown).unwrap()),
            Err(RecordError::Json(_))
        ));

        let mut metadata_unknown: Value = serde_json::from_slice(&bytes).unwrap();
        metadata_unknown["runtime"]["extra"] = json!(true);
        assert!(matches!(
            BenchmarkRecord::from_json_slice(&serde_json::to_vec(&metadata_unknown).unwrap()),
            Err(RecordError::Json(_))
        ));
    }

    #[test]
    fn rejects_invalid_statistics_timestamps_and_outcome_combinations() {
        let mut bad_stats = valid_record("20261202T003710000Z-01234567", "2026-12-02T00:37:10Z");
        bad_stats.parts[0].parse = PhaseRecord::Measured(stats(200, 100, 150, 300, 100));
        assert!(matches!(
            bad_stats.validate(),
            Err(RecordError::InvalidStatistics { .. })
        ));

        let mut wrong_samples = bad_stats.clone();
        wrong_samples.parts[0].parse = PhaseRecord::Measured(stats(100, 110, 110, 120, 99));
        assert!(matches!(
            wrong_samples.validate(),
            Err(RecordError::InvalidStatistics { .. })
        ));

        let mut oversized_sample =
            valid_record("20261202T003710000Z-01234567", "2026-12-02T00:37:10Z");
        oversized_sample.parts[0].execute =
            PhaseRecord::Measured(stats(1, 2, 2, MAX_SAMPLE_NS + 1, 100));
        assert!(matches!(
            oversized_sample.validate(),
            Err(RecordError::InvalidStatistics { .. })
        ));

        let mut bad_ts = valid_record("20261202T003710000Z-01234567", "not-a-timestamp");
        assert!(matches!(
            bad_ts.validate(),
            Err(RecordError::InvalidTimestamp)
        ));
        bad_ts.recorded_at = "2026-12-02T00:37:10+01:00".to_owned();
        assert!(matches!(
            bad_ts.validate(),
            Err(RecordError::InvalidTimestamp)
        ));

        let mut bad_summary = valid_record("20261202T003710000Z-01234567", "2026-12-02T00:37:10Z");
        bad_summary.summary.status = RecordStatus::Partial;
        assert!(matches!(
            bad_summary.validate(),
            Err(RecordError::InvalidOutcomeCombination)
        ));

        let mut missing_both = valid_record("20261202T003710000Z-01234567", "2026-12-02T00:37:10Z");
        missing_both.parts[0].parse = PhaseRecord::Missing;
        missing_both.parts[0].execute = PhaseRecord::Missing;
        assert!(matches!(
            missing_both.validate(),
            Err(RecordError::InvalidOutcomeCombination)
        ));
    }

    #[test]
    fn rejects_absolute_paths_and_control_chars_in_metadata() {
        let mut record = valid_record("20261202T003710000Z-01234567", "2026-12-02T00:37:10Z");
        record.runtime = Metadata::Available("/Users/secret/.rustup/rustc".to_owned());
        assert!(matches!(
            record.validate(),
            Err(RecordError::InvalidField { field: "runtime" })
        ));

        record.runtime = Metadata::Available("rustc\n1.92.0".to_owned());
        assert!(matches!(
            record.validate(),
            Err(RecordError::InvalidField { field: "runtime" })
        ));
    }

    const RUN: &str = "20261202T003710000Z-01234567";
    const TS: &str = "2026-12-02T00:37:10Z";

    fn failure(stage: FailureStage, kind: FailureKind) -> FailureRecord {
        FailureRecord {
            stage,
            kind,
            phase: Some(FailurePhase::Measured),
            iteration: Some(1),
            completed_iterations: 0,
        }
    }

    fn with_phases(parse: PhaseRecord, execute: PhaseRecord) -> BenchmarkRecord {
        let mut record = valid_record(RUN, TS);
        record.parts[0].parse = parse;
        record.parts[0].execute = execute;
        record.summary = RecordSummary {
            parts_total: 1,
            parts_ok: 0,
            parts_failed: 1,
            status: RecordStatus::Failed,
        };
        record
    }

    #[test]
    fn rejects_measured_missing_mixes_and_inconsistent_failures() {
        let m = || PhaseRecord::Measured(stats(100, 110, 112, 140, 100));
        let panic = |stage| PhaseRecord::Failed(failure(stage, FailureKind::Panic));
        let mut record = valid_record(RUN, TS);
        for (parse, execute) in [
            (m(), PhaseRecord::Missing),
            (PhaseRecord::Missing, m()),
            (PhaseRecord::Missing, PhaseRecord::Missing),
            (panic(FailureStage::Parse), m()),
            (panic(FailureStage::Parse), panic(FailureStage::Execute)),
            (m(), panic(FailureStage::Parse)),
            // A failed part discards all samples: no Measured phase next to a failure.
            (m(), panic(FailureStage::Execute)),
            (m(), panic(FailureStage::Teardown)),
            (panic(FailureStage::Execute), PhaseRecord::Missing),
            (PhaseRecord::Missing, panic(FailureStage::Construction)),
        ] {
            record.parts[0].parse = parse;
            record.parts[0].execute = execute;
            assert!(
                matches!(
                    record.validate(),
                    Err(RecordError::InvalidOutcomeCombination)
                ),
                "{:?}",
                record.parts[0]
            );
        }
    }

    #[test]
    fn accepts_failures_consistent_with_their_stage() {
        let panic = |stage| PhaseRecord::Failed(failure(stage, FailureKind::Panic));
        for (parse, execute) in [
            (panic(FailureStage::Parse), PhaseRecord::Missing),
            (panic(FailureStage::Construction), PhaseRecord::Missing),
            (PhaseRecord::Missing, panic(FailureStage::Execute)),
            (PhaseRecord::Missing, panic(FailureStage::Teardown)),
            (
                PhaseRecord::Missing,
                PhaseRecord::Failed(failure(
                    FailureStage::Verification,
                    FailureKind::AnswerMismatch,
                )),
            ),
        ] {
            assert!(with_phases(parse, execute).validate().is_ok());
        }
    }

    #[test]
    fn partial_success_is_not_counted_as_success() {
        let mut part = valid_record(RUN, TS).parts.remove(0);
        part.execute = PhaseRecord::Missing;
        assert!(!part.is_success());
    }

    #[test]
    fn rejects_incomplete_or_mismatched_selection_parts() {
        let part_two = |record: &BenchmarkRecord| {
            let mut extra = record.parts[0].clone();
            extra.part = 2;
            extra
        };

        let mut missing_part = valid_record(RUN, TS);
        missing_part.selection.part = None;
        assert!(matches!(
            missing_part.validate(),
            Err(RecordError::InvalidParts)
        ));

        let mut all_incomplete = valid_record(RUN, TS);
        all_incomplete.selection = SelectionMetadata {
            year: None,
            day: None,
            part: None,
            all: true,
            ..all_incomplete.selection
        };
        assert!(matches!(
            all_incomplete.validate(),
            Err(RecordError::InvalidParts)
        ));

        let mut other_day = valid_record(RUN, TS);
        let mut extra = part_two(&other_day);
        extra.day = 8;
        other_day.selection.part = None;
        other_day.parts.push(part_two(&other_day));
        other_day.parts.push(extra);
        other_day.summary.parts_total = 3;
        other_day.summary.parts_ok = 3;
        assert!(matches!(
            other_day.validate(),
            Err(RecordError::InvalidParts)
        ));

        let mut single_with_extra = valid_record(RUN, TS);
        single_with_extra.parts.push(part_two(&single_with_extra));
        assert!(matches!(
            single_with_extra.validate(),
            Err(RecordError::InvalidParts)
        ));

        let mut complete = valid_record(RUN, TS);
        complete.selection.part = None;
        complete.parts.push(part_two(&complete));
        complete.summary.parts_total = 2;
        complete.summary.parts_ok = 2;
        assert!(complete.validate().is_ok());
    }

    #[test]
    fn rejects_statistics_that_could_not_come_from_the_samples() {
        let mut record = valid_record(RUN, TS);
        record.selection.iterations = 3;
        for bad in [
            stats(10, 20, 21, 30, 3),
            stats(10, 20, 20, MAX_SAMPLE_NS + 1, 3),
            stats(10, 40, 20, 30, 3),
            stats(10, 20, 31, 30, 3),
            stats(5, 5, 6, 5, 3),
            stats(10, 10, 10, 11, 0),
        ] {
            record.parts[0].parse = PhaseRecord::Measured(bad);
            assert!(
                matches!(
                    record.validate(),
                    Err(RecordError::InvalidStatistics { .. })
                ),
                "{bad:?}"
            );
        }

        let mut one = valid_record(RUN, TS);
        one.selection.iterations = 1;
        one.parts[0].parse = PhaseRecord::Measured(stats(5, 5, 6, 7, 1));
        assert!(matches!(
            one.validate(),
            Err(RecordError::InvalidStatistics { .. })
        ));

        let mut two = valid_record(RUN, TS);
        two.selection.iterations = 2;
        two.parts[0].parse = PhaseRecord::Measured(stats(1, 2, 2, 4, 2));
        assert!(matches!(
            two.validate(),
            Err(RecordError::InvalidStatistics { .. })
        ));
        two.parts[0].parse = PhaseRecord::Measured(stats(1, 3, 3, 4, 2));
        two.parts[0].execute = PhaseRecord::Measured(stats(1, 3, 3, 4, 2));
        assert!(two.validate().is_ok());
    }

    #[test]
    fn rejects_persisted_failure_message_field() {
        let record = with_phases(
            PhaseRecord::Failed(failure(FailureStage::Parse, FailureKind::Panic)),
            PhaseRecord::Missing,
        );
        let bytes = record.to_json_bytes().unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("message"));
        assert_eq!(BenchmarkRecord::from_json_slice(&bytes).unwrap(), record);

        let mut value: Value = serde_json::from_slice(&bytes).unwrap();
        value["parts"][0]["parse"]["failure"]["message"] = json!("boom");
        assert!(matches!(
            BenchmarkRecord::from_json_slice(&serde_json::to_vec(&value).unwrap()),
            Err(RecordError::Json(_))
        ));
    }

    #[test]
    fn rejects_run_id_timestamp_that_differs_from_recorded_at() {
        for recorded_at in [
            "2026-12-02T00:37:10.124Z",
            "2026-12-02T00:37:11.000Z",
            "2026-12-03T00:37:10.000Z",
        ] {
            assert!(matches!(
                valid_record(RUN, recorded_at).validate(),
                Err(RecordError::RunIdTimestampMismatch)
            ));
        }
        for recorded_at in [
            TS,
            "2026-12-02T00:37:10.000Z",
            "2026-12-02T00:37:10.000000Z",
        ] {
            assert!(valid_record(RUN, recorded_at).validate().is_ok());
        }
        let run = "20261202T003710123Z-01234567";
        assert!(
            valid_record(run, "2026-12-02T00:37:10.123Z")
                .validate()
                .is_ok()
        );
        assert!(
            valid_record(run, "2026-12-02T00:37:10.123999Z")
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn run_id_order_matches_chronological_order() {
        let early = valid_record("20261202T000001000Z-ffffffff", "2026-12-02T00:00:01Z");
        let late = valid_record("20261202T000001001Z-00000000", "2026-12-02T00:00:01.001Z");
        assert_eq!(
            early.run_id.cmp(&late.run_id),
            early.cmp_chronological(&late)
        );
    }

    #[test]
    fn rejects_non_all_records_that_do_not_describe_one_day() {
        let extra = |record: &BenchmarkRecord, day: u8, part: u8| {
            let mut entry = record.parts[0].clone();
            entry.day = day;
            entry.part = part;
            entry
        };
        let resolve = |record: &mut BenchmarkRecord| {
            record.selection.year = None;
            record.selection.day = None;
            record.summary.parts_total = record.parts.len();
            record.summary.parts_ok = record.parts.len();
        };

        // Two different days, selectors resolved from defaults.
        let mut two_days = valid_record(RUN, TS);
        two_days.selection.part = None;
        resolve(&mut two_days);
        two_days.parts.push(extra(&two_days, 7, 2));
        two_days.parts.push(extra(&two_days, 8, 1));
        two_days.parts.push(extra(&two_days, 8, 2));
        resolve(&mut two_days);
        assert!(matches!(
            two_days.validate(),
            Err(RecordError::InvalidParts)
        ));

        // Explicit day with parts of another day.
        let mut explicit_day = two_days.clone();
        explicit_day.selection.day = Some(7);
        assert!(matches!(
            explicit_day.validate(),
            Err(RecordError::InvalidParts)
        ));

        // Single-part selection with two parts and unresolved year/day.
        let mut single_two = valid_record(RUN, TS);
        single_two.parts.push(extra(&single_two, 7, 2));
        resolve(&mut single_two);
        assert!(matches!(
            single_two.validate(),
            Err(RecordError::InvalidParts)
        ));

        // Whole-day selection with part 2 missing.
        let mut missing_two = valid_record(RUN, TS);
        missing_two.selection.part = None;
        resolve(&mut missing_two);
        assert!(matches!(
            missing_two.validate(),
            Err(RecordError::InvalidParts)
        ));

        // Part filter that does not match the recorded part.
        let mut wrong_part = valid_record(RUN, TS);
        wrong_part.selection.part = Some(2);
        assert!(matches!(
            wrong_part.validate(),
            Err(RecordError::InvalidParts)
        ));
    }

    #[test]
    fn accepts_resolved_one_day_and_all_batch_records() {
        let mut entry2 = valid_record(RUN, TS).parts[0].clone();
        entry2.part = 2;

        let mut whole_day = valid_record(RUN, TS);
        whole_day.selection.year = None;
        whole_day.selection.day = None;
        whole_day.selection.part = None;
        whole_day.parts.push(entry2.clone());
        whole_day.summary.parts_total = 2;
        whole_day.summary.parts_ok = 2;
        assert!(whole_day.validate().is_ok());

        let mut single = valid_record(RUN, TS);
        single.selection.year = None;
        single.selection.day = None;
        assert!(single.validate().is_ok());

        let mut batch = whole_day.clone();
        batch.selection.all = true;
        for day in [8, 9] {
            for part in [1, 2] {
                let mut entry = entry2.clone();
                entry.day = day;
                entry.part = part;
                batch.parts.push(entry);
            }
        }
        batch.summary.parts_total = 6;
        batch.summary.parts_ok = 6;
        assert!(batch.validate().is_ok());
    }

    #[test]
    fn usable_phase_hides_measurements_of_failed_or_incomplete_parts() {
        let m = || PhaseRecord::Measured(stats(100, 110, 112, 140, 100));
        let mut part = valid_record(RUN, TS).parts.remove(0);
        assert!(part.usable_phase(PhaseKind::Parse).measured().is_some());
        part.execute = PhaseRecord::Missing;
        part.parse = m();
        assert!(part.usable_phase(PhaseKind::Parse).measured().is_none());
        part.execute = PhaseRecord::Failed(failure(FailureStage::Execute, FailureKind::Panic));
        assert!(part.usable_phase(PhaseKind::Parse).measured().is_none());
    }
}
