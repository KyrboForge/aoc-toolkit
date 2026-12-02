use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;
use thiserror::Error;

use super::query::{BaselineSearch, HistoryFilter, PartBaselineResult};
use super::record::{BenchmarkRecord, MAX_RECORD_BYTES, RecordError, RunId, is_valid_language_id};

/// Maximum number of `.json` files inspected by a single [`LocalHistoryStore::query`] call.
pub const MAX_RECORDS_SCANNED: usize = 10_000;

const MAX_DIR_ENTRIES_READ: usize = 100_000;
/// Warnings kept per page; further warnings are only counted.
pub const MAX_WARNINGS_PER_PAGE: usize = 64;
const STATE_DIR_NAME: &str = ".aoc-toolkit";
const BENCHMARKS_DIR_NAME: &str = "benchmarks";
const RUNS_DIR_NAME: &str = "runs";

/// A validated record loaded from local project history along with its project-relative path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRecord {
    pub record: BenchmarkRecord,
    pub relative_path: PathBuf,
}

/// Receipt returned after atomically persisting a [`BenchmarkRecord`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedRecord {
    pub run_id: RunId,
    pub relative_path: PathBuf,
}

/// Non-fatal diagnostic emitted when [`LocalHistoryStore::query`] skips an unusable entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryWarning {
    pub file: String,
    pub reason: HistoryWarningReason,
}

/// Typed reason a file in the history directory was skipped during listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryWarningReason {
    Io(String),
    TooLarge,
    SymbolicLink,
    NotRegularFile,
    InvalidJson,
    UnsupportedSchema(u32),
    InvalidRecord(String),
    LanguageMismatch,
    RunIdMismatch,
}

impl std::fmt::Display for HistoryWarningReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(detail) => write!(f, "cannot read record ({detail})"),
            Self::TooLarge => write!(f, "record exceeds {MAX_RECORD_BYTES} bytes"),
            Self::SymbolicLink => f.write_str("symbolic link rejected"),
            Self::NotRegularFile => f.write_str("not a regular file"),
            Self::InvalidJson => f.write_str("corrupt JSON"),
            Self::UnsupportedSchema(version) => {
                write!(f, "unsupported schema version {version}")
            }
            Self::InvalidRecord(detail) => write!(f, "invalid record ({detail})"),
            Self::LanguageMismatch => f.write_str("record language does not match store"),
            Self::RunIdMismatch => f.write_str("run id does not match filename"),
        }
    }
}

/// Opaque position in newest-first history order; a query resumes strictly after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryCursor(String);

impl HistoryCursor {
    /// Cursor that makes a query start with the records strictly older than `run_id`.
    #[must_use]
    pub fn before_run(run_id: &RunId) -> Self {
        Self(format!("{run_id}.json"))
    }
}

/// Bounded, filtered, newest-first query over local history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryQuery {
    pub filter: HistoryFilter,
    /// Maximum matching records returned (at least 1).
    pub limit: usize,
    /// Maximum files decoded, clamped to [`MAX_RECORDS_SCANNED`].
    pub max_scanned: usize,
    pub cursor: Option<HistoryCursor>,
}

impl HistoryQuery {
    #[must_use]
    pub fn new(filter: HistoryFilter, limit: usize) -> Self {
        Self {
            filter,
            limit,
            max_scanned: MAX_RECORDS_SCANNED,
            cursor: None,
        }
    }
}

/// Why a query or scan stopped before examining all files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryTruncation {
    /// `scanned` files were inspected and older files remain.
    ScanLimit { scanned: usize },
    /// The directory holds more than `limit` entries; the rest were not enumerated.
    DirectoryEntryLimit { limit: usize },
}

impl std::fmt::Display for HistoryTruncation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ScanLimit { scanned } => {
                write!(f, "scan limit reached after {scanned} files")
            }
            Self::DirectoryEntryLimit { limit } => {
                write!(f, "directory entry limit reached ({limit} entries read)")
            }
        }
    }
}

/// One page of history: matching records (newest first), warnings and continuation state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryPage {
    pub records: Vec<StoredRecord>,
    pub warnings: Vec<HistoryWarning>,
    /// Warnings beyond [`MAX_WARNINGS_PER_PAGE`] that were counted but not kept.
    pub suppressed_warnings: usize,
    /// Files decoded to produce this page.
    pub scanned: usize,
    /// Present when older files remain unexamined.
    pub next: Option<HistoryCursor>,
    /// Present when the scan stopped because of a bound rather than the page limit.
    pub truncated: Option<HistoryTruncation>,
}

impl HistoryPage {
    /// Iterates over the decoded [`BenchmarkRecord`] values in page order.
    pub fn iter_records(&self) -> impl Iterator<Item = &BenchmarkRecord> {
        self.records.iter().map(|entry| &entry.record)
    }
}

/// Item produced by [`LocalHistoryStore::scan`].
pub(crate) enum HistoryEntry {
    Record(Box<StoredRecord>),
    Skipped(HistoryWarning),
}

/// Outcome of a [`LocalHistoryStore::scan`].
pub(crate) struct ScanSummary {
    pub scanned: usize,
    pub next: Option<HistoryCursor>,
    pub truncated: Option<HistoryTruncation>,
}

/// Errors returned by [`LocalHistoryStore`] operations.
#[derive(Debug, Error)]
pub enum HistoryStoreError {
    #[error("Invalid benchmark history language identifier")]
    InvalidLanguage,

    #[error("Symbolic link rejected in benchmark history path: {path}")]
    SymbolicLink { path: PathBuf },

    #[error("Expected directory in benchmark history path: {path}")]
    NotDirectory { path: PathBuf },

    #[error("Expected regular file in benchmark history path: {path}")]
    NotRegularFile { path: PathBuf },

    #[error("Benchmark history record `{run_id}` already exists")]
    AlreadyExists { run_id: RunId },

    #[error("Benchmark history record `{run_id}` was not found")]
    NotFound { run_id: RunId },

    #[error("Benchmark history record language `{actual}` does not match store `{expected}`")]
    LanguageMismatch { expected: String, actual: String },

    #[error("Benchmark history record run id does not match filename `{file}`")]
    RunIdMismatch { file: String },

    #[error("Cannot access benchmark history at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error(transparent)]
    Record(#[from] RecordError),
}

/// Project-local, per-language storage for immutable benchmark history records.
///
/// Layout: `<project_root>/.aoc-toolkit/benchmarks/<language>/runs/<run-id>.json`.
#[derive(Debug, Clone)]
pub struct LocalHistoryStore {
    project_root: PathBuf,
    language: String,
}

impl LocalHistoryStore {
    /// Creates a store handle for `project_root` and a validated `language` identifier.
    ///
    /// # Errors
    ///
    /// Returns [`HistoryStoreError::InvalidLanguage`] if `language` does not match
    /// `[a-z0-9_-]{1,32}`.
    pub fn new(project_root: &Path, language: &str) -> Result<Self, HistoryStoreError> {
        if !is_valid_language_id(language) {
            return Err(HistoryStoreError::InvalidLanguage);
        }
        Ok(Self {
            project_root: project_root.to_path_buf(),
            language: language.to_owned(),
        })
    }

    /// Returns the store's validated language identifier.
    #[must_use]
    pub fn language(&self) -> &str {
        &self.language
    }

    /// Returns the project-relative path for a run file (`<state>/benchmarks/<lang>/runs/<id>.json`).
    #[must_use]
    pub fn relative_run_path(&self, run_id: &RunId) -> PathBuf {
        Path::new(STATE_DIR_NAME)
            .join(BENCHMARKS_DIR_NAME)
            .join(&self.language)
            .join(RUNS_DIR_NAME)
            .join(format!("{run_id}.json"))
    }

    /// Validates and atomically persists `record` without clobbering existing files.
    ///
    /// # Errors
    ///
    /// Returns [`HistoryStoreError`] if validation fails, the record already exists,
    /// a symlink is encountered in the store path, or filesystem I/O fails.
    pub fn save(&self, record: &BenchmarkRecord) -> Result<SavedRecord, HistoryStoreError> {
        record.validate()?;
        if record.language != self.language {
            return Err(HistoryStoreError::LanguageMismatch {
                expected: self.language.clone(),
                actual: record.language.clone(),
            });
        }

        let bytes = record.to_json_bytes()?;
        let runs_dir = self.ensure_runs_dir()?;
        let target_path = runs_dir.join(format!("{}.json", record.run_id));

        match fs::symlink_metadata(&target_path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(HistoryStoreError::SymbolicLink { path: target_path });
            }
            Ok(_) => {
                return Err(HistoryStoreError::AlreadyExists {
                    run_id: record.run_id.clone(),
                });
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(source) => return Err(io_error(&target_path, source)),
        }

        let mut temporary =
            NamedTempFile::new_in(&runs_dir).map_err(|source| io_error(&runs_dir, source))?;
        temporary
            .write_all(&bytes)
            .map_err(|source| io_error(&target_path, source))?;
        temporary
            .flush()
            .map_err(|source| io_error(&target_path, source))?;
        temporary
            .as_file()
            .sync_all()
            .map_err(|source| io_error(&target_path, source))?;

        temporary
            .persist_noclobber(&target_path)
            .map_err(|persist_err| {
                if persist_err.error.kind() == ErrorKind::AlreadyExists {
                    HistoryStoreError::AlreadyExists {
                        run_id: record.run_id.clone(),
                    }
                } else {
                    io_error(&target_path, persist_err.error)
                }
            })?;

        // Best-effort directory sync: Unix persists rename metadata, while Windows
        // rejects opening a directory handle with File::open.
        if let Ok(dir) = File::open(&runs_dir) {
            let _ = dir.sync_all();
        }

        Ok(SavedRecord {
            run_id: record.run_id.clone(),
            relative_path: self.relative_run_path(&record.run_id),
        })
    }

    /// Loads and validates a single record by [`RunId`].
    ///
    /// # Errors
    ///
    /// Returns [`HistoryStoreError`] if the record does not exist, exceeds
    /// [`MAX_RECORD_BYTES`], encounters a symlink, or fails validation.
    pub fn load(&self, run_id: &RunId) -> Result<BenchmarkRecord, HistoryStoreError> {
        RunId::parse(run_id.as_str())?;
        let Some(runs_dir) = self.inspect_runs_dir()? else {
            return Err(HistoryStoreError::NotFound {
                run_id: run_id.clone(),
            });
        };

        let file_name = format!("{run_id}.json");
        let path = runs_dir.join(&file_name);
        match read_record_file(&path, run_id.as_str(), &self.language) {
            Ok(record) => Ok(record),
            Err(ReadFileError::NotFound) => Err(HistoryStoreError::NotFound {
                run_id: run_id.clone(),
            }),
            Err(ReadFileError::Store(err)) => Err(err),
        }
    }

    /// Returns one bounded page of matching records, newest first by run id.
    ///
    /// Decodes one file at a time and stops once `limit` records match, or once
    /// `max_scanned` files were decoded (reported as [`HistoryTruncation`] with a
    /// continuation cursor). Invalid files become warnings and are never modified.
    ///
    /// # Errors
    ///
    /// Returns [`HistoryStoreError`] if a directory along the store path is a
    /// symlink or non-directory, or if the runs directory itself cannot be read.
    pub fn query(&self, query: &HistoryQuery) -> Result<HistoryPage, HistoryStoreError> {
        let limit = query.limit.max(1);
        let mut page = HistoryPage::default();
        let summary = self.scan(query.cursor.as_ref(), query.max_scanned, |entry| {
            match entry {
                HistoryEntry::Skipped(warning) => {
                    if page.warnings.len() < MAX_WARNINGS_PER_PAGE {
                        page.warnings.push(warning);
                    } else {
                        page.suppressed_warnings += 1;
                    }
                }
                HistoryEntry::Record(stored) => {
                    if query.filter.matches_record(&stored.record) {
                        page.records.push(*stored);
                        if page.records.len() >= limit {
                            return ControlFlow::Break(());
                        }
                    }
                }
            }
            ControlFlow::Continue(())
        })?;
        page.scanned = summary.scanned;
        page.next = summary.next;
        page.truncated = summary.truncated;
        Ok(page)
    }

    /// Selects a baseline per successful part of `target`, walking from just older than
    /// `target` towards older records and decoding lazily until every part has one.
    ///
    /// Parts still without a baseline when `max_scanned` files were inspected report
    /// `NoBaselineReason::NotFoundWithinScanLimit`, distinct from "no earlier result".
    ///
    /// # Errors
    ///
    /// Returns [`HistoryStoreError`] under the same conditions as [`Self::query`].
    pub fn find_baselines(
        &self,
        target: &BenchmarkRecord,
        filter: &HistoryFilter,
        max_scanned: usize,
    ) -> Result<Vec<PartBaselineResult>, HistoryStoreError> {
        let mut search = BaselineSearch::new(target, filter);
        let cursor = HistoryCursor::before_run(&target.run_id);
        let summary = if search.is_complete() {
            None
        } else {
            Some(self.scan(Some(&cursor), max_scanned, |entry| {
                if let HistoryEntry::Record(stored) = entry {
                    search.observe(&stored.record);
                }
                if search.is_complete() {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            })?)
        };
        let stopped = summary.and_then(|s| s.truncated).and_then(|t| match t {
            HistoryTruncation::ScanLimit { scanned } => Some(scanned),
            HistoryTruncation::DirectoryEntryLimit { .. } => None,
        });
        Ok(search.finish(stopped))
    }

    /// Visits files newest-first (by file name) strictly after `cursor`, decoding one at a time.
    ///
    /// Directory-level warnings are only emitted when starting without a cursor.
    pub(crate) fn scan(
        &self,
        cursor: Option<&HistoryCursor>,
        max_scanned: usize,
        mut visit: impl FnMut(HistoryEntry) -> ControlFlow<()>,
    ) -> Result<ScanSummary, HistoryStoreError> {
        let mut summary = ScanSummary {
            scanned: 0,
            next: None,
            truncated: None,
        };
        let Some(runs_dir) = self.inspect_runs_dir()? else {
            return Ok(summary);
        };
        let max_scanned = max_scanned.clamp(1, MAX_RECORDS_SCANNED);

        let entries = fs::read_dir(&runs_dir).map_err(|source| io_error(&runs_dir, source))?;
        let mut names = Vec::new();
        let mut dir_warnings = Vec::new();
        let mut dir_entries_read = 0usize;

        for entry_result in entries {
            dir_entries_read += 1;
            if dir_entries_read > MAX_DIR_ENTRIES_READ {
                summary.truncated = Some(HistoryTruncation::DirectoryEntryLimit {
                    limit: MAX_DIR_ENTRIES_READ,
                });
                break;
            }

            let entry = match entry_result {
                Ok(entry) => entry,
                Err(error) => {
                    dir_warnings.push(HistoryWarning {
                        file: runs_dir_label(&self.language),
                        reason: HistoryWarningReason::Io(error.kind().to_string()),
                    });
                    continue;
                }
            };

            let os_name = entry.file_name();
            let Some(name) = os_name.to_str() else {
                if Path::new(&os_name).extension() == Some(OsStr::new("json")) {
                    dir_warnings.push(HistoryWarning {
                        file: "<non-utf8>.json".to_owned(),
                        reason: HistoryWarningReason::InvalidRecord(
                            "non-UTF-8 filename".to_owned(),
                        ),
                    });
                }
                continue;
            };

            // Ignore temp files and non-JSON entries while keeping them untouched.
            if name.starts_with('.') || Path::new(name).extension() != Some(OsStr::new("json")) {
                continue;
            }

            names.push(name.to_owned());
        }

        // Newest first: run ids start with a sortable UTC timestamp. Validation pins that
        // timestamp to `recorded_at`, so this equals the `(recorded_at, run_id)` order.
        names.sort_by(|lhs, rhs| rhs.cmp(lhs));
        if let Some(cursor) = cursor {
            names.retain(|name| name.as_str() < cursor.0.as_str());
        } else {
            dir_warnings.sort_by(|lhs, rhs| lhs.file.cmp(&rhs.file));
            for warning in dir_warnings {
                if visit(HistoryEntry::Skipped(warning)).is_break() {
                    return Ok(summary);
                }
            }
        }

        for (index, file_name) in names.iter().enumerate() {
            if summary.scanned >= max_scanned {
                summary.truncated = Some(HistoryTruncation::ScanLimit {
                    scanned: summary.scanned,
                });
                summary.next = Some(HistoryCursor(names[index - 1].clone()));
                return Ok(summary);
            }
            summary.scanned += 1;

            let path = runs_dir.join(file_name);
            let stem = file_name.strip_suffix(".json").unwrap_or(file_name);
            let entry = match read_record_file(&path, stem, &self.language) {
                Ok(record) => {
                    let relative_path = self.relative_run_path(&record.run_id);
                    HistoryEntry::Record(Box::new(StoredRecord {
                        record,
                        relative_path,
                    }))
                }
                Err(ReadFileError::NotFound) => continue,
                Err(ReadFileError::Store(err)) => HistoryEntry::Skipped(HistoryWarning {
                    file: file_name.clone(),
                    reason: warning_reason_from_error(&err),
                }),
            };
            if visit(entry).is_break() {
                if index + 1 < names.len() {
                    summary.next = Some(HistoryCursor(file_name.clone()));
                }
                return Ok(summary);
            }
        }
        Ok(summary)
    }

    fn dir_segments(&self) -> [&str; 4] {
        [
            STATE_DIR_NAME,
            BENCHMARKS_DIR_NAME,
            &self.language,
            RUNS_DIR_NAME,
        ]
    }

    fn ensure_runs_dir(&self) -> Result<PathBuf, HistoryStoreError> {
        verify_existing_dir(&self.project_root)?;
        let mut current = self.project_root.clone();
        for segment in self.dir_segments() {
            current.push(segment);
            ensure_dir_segment(&current)?;
        }
        Ok(current)
    }

    fn inspect_runs_dir(&self) -> Result<Option<PathBuf>, HistoryStoreError> {
        verify_existing_dir(&self.project_root)?;
        let mut current = self.project_root.clone();
        for segment in self.dir_segments() {
            current.push(segment);
            match fs::symlink_metadata(&current) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return Err(HistoryStoreError::SymbolicLink { path: current });
                    }
                    if !meta.is_dir() {
                        return Err(HistoryStoreError::NotDirectory { path: current });
                    }
                }
                Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
                Err(source) => return Err(io_error(&current, source)),
            }
        }
        Ok(Some(current))
    }
}

enum ReadFileError {
    NotFound,
    Store(HistoryStoreError),
}

fn read_record_file(
    path: &Path,
    expected_run_id: &str,
    expected_language: &str,
) -> Result<BenchmarkRecord, ReadFileError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(ReadFileError::NotFound),
        Err(source) => return Err(ReadFileError::Store(io_error(path, source))),
    };
    if meta.file_type().is_symlink() {
        return Err(ReadFileError::Store(HistoryStoreError::SymbolicLink {
            path: path.to_path_buf(),
        }));
    }
    if !meta.is_file() {
        return Err(ReadFileError::Store(HistoryStoreError::NotRegularFile {
            path: path.to_path_buf(),
        }));
    }

    let max_bytes_u64 = u64::try_from(MAX_RECORD_BYTES).expect("MAX_RECORD_BYTES fits in u64");
    if meta.len() > max_bytes_u64 {
        return Err(ReadFileError::Store(HistoryStoreError::Record(
            RecordError::TooLarge,
        )));
    }

    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(ReadFileError::NotFound),
        Err(source) => return Err(ReadFileError::Store(io_error(path, source))),
    };
    let file_meta = file
        .metadata()
        .map_err(|source| ReadFileError::Store(io_error(path, source)))?;
    if !file_meta.is_file() {
        return Err(ReadFileError::Store(HistoryStoreError::NotRegularFile {
            path: path.to_path_buf(),
        }));
    }

    let mut bytes = Vec::new();
    (&file)
        .take(max_bytes_u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| ReadFileError::Store(io_error(path, source)))?;
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(ReadFileError::Store(HistoryStoreError::Record(
            RecordError::TooLarge,
        )));
    }

    let record = BenchmarkRecord::from_json_slice(&bytes)
        .map_err(|err| ReadFileError::Store(HistoryStoreError::Record(err)))?;
    if record.language != expected_language {
        return Err(ReadFileError::Store(HistoryStoreError::LanguageMismatch {
            expected: expected_language.to_owned(),
            actual: record.language,
        }));
    }
    if record.run_id.as_str() != expected_run_id {
        return Err(ReadFileError::Store(HistoryStoreError::RunIdMismatch {
            file: format!("{expected_run_id}.json"),
        }));
    }
    Ok(record)
}

fn verify_existing_dir(path: &Path) -> Result<(), HistoryStoreError> {
    let meta = fs::symlink_metadata(path).map_err(|source| io_error(path, source))?;
    if meta.file_type().is_symlink() {
        return Err(HistoryStoreError::SymbolicLink {
            path: path.to_path_buf(),
        });
    }
    if !meta.is_dir() {
        return Err(HistoryStoreError::NotDirectory {
            path: path.to_path_buf(),
        });
    }
    Ok(())
}

fn ensure_dir_segment(path: &Path) -> Result<(), HistoryStoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(HistoryStoreError::SymbolicLink {
                    path: path.to_path_buf(),
                });
            }
            if !meta.is_dir() {
                return Err(HistoryStoreError::NotDirectory {
                    path: path.to_path_buf(),
                });
            }
            Ok(())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => match fs::create_dir(path) {
            Ok(()) => Ok(()),
            Err(create_err) if create_err.kind() == ErrorKind::AlreadyExists => {
                verify_existing_dir(path)
            }
            Err(source) => Err(io_error(path, source)),
        },
        Err(source) => Err(io_error(path, source)),
    }
}

fn warning_reason_from_error(error: &HistoryStoreError) -> HistoryWarningReason {
    match error {
        HistoryStoreError::SymbolicLink { .. } => HistoryWarningReason::SymbolicLink,
        HistoryStoreError::NotRegularFile { .. } | HistoryStoreError::NotDirectory { .. } => {
            HistoryWarningReason::NotRegularFile
        }
        HistoryStoreError::LanguageMismatch { .. } => HistoryWarningReason::LanguageMismatch,
        HistoryStoreError::RunIdMismatch { .. } => HistoryWarningReason::RunIdMismatch,
        HistoryStoreError::Io { source, .. } => HistoryWarningReason::Io(source.kind().to_string()),
        HistoryStoreError::Record(record_err) => match record_err {
            RecordError::TooLarge => HistoryWarningReason::TooLarge,
            RecordError::Json(_) => HistoryWarningReason::InvalidJson,
            RecordError::UnsupportedSchema { version } => {
                HistoryWarningReason::UnsupportedSchema(*version)
            }
            other => HistoryWarningReason::InvalidRecord(other.to_string()),
        },
        HistoryStoreError::InvalidLanguage
        | HistoryStoreError::AlreadyExists { .. }
        | HistoryStoreError::NotFound { .. } => {
            HistoryWarningReason::InvalidRecord(error.to_string())
        }
    }
}

fn runs_dir_label(language: &str) -> String {
    format!("{STATE_DIR_NAME}/{BENCHMARKS_DIR_NAME}/{language}/{RUNS_DIR_NAME}")
}

fn io_error(path: &Path, source: io::Error) -> HistoryStoreError {
    HistoryStoreError::Io {
        path: path.to_path_buf(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::{Arc, Barrier};
    use std::thread;

    use serde_json::json;
    use tempfile::tempdir;

    use super::*;

    fn list_all(store: &LocalHistoryStore) -> Result<HistoryPage, HistoryStoreError> {
        store.query(&HistoryQuery::new(HistoryFilter::default(), usize::MAX))
    }
    use crate::benchmark::history::record::test_support::{
        stats, timestamp_for_run_id, valid_record,
    };
    use crate::benchmark::history::record::{PhaseRecord, RunId};

    fn runs_dir(root: &Path, language: &str) -> PathBuf {
        root.join(".aoc-toolkit")
            .join("benchmarks")
            .join(language)
            .join("runs")
    }

    #[test]
    fn empty_project_lists_empty_without_creating_directories() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let listing = list_all(&store).unwrap();
        assert_eq!(listing.records, []);
        assert_eq!(listing.warnings, []);
        assert!(!root.path().join(".aoc-toolkit").exists());
    }

    #[test]
    fn saves_loads_orders_and_breaks_same_timestamp_ties_deterministically() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();

        let r1 = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01.000Z");
        let r2_a = valid_record("20261202T000002000Z-0000000a", "2026-12-02T00:00:02.000Z");
        let r2_b = valid_record("20261202T000002000Z-0000000b", "2026-12-02T00:00:02.000Z");

        let saved = store.save(&r1).unwrap();
        assert_eq!(
            saved.relative_path,
            PathBuf::from(".aoc-toolkit/benchmarks/rust/runs/20261202T000001000Z-00000001.json")
        );
        store.save(&r2_a).unwrap();
        store.save(&r2_b).unwrap();

        let loaded = store.load(&r2_a.run_id).unwrap();
        assert_eq!(loaded, r2_a);

        let listing = list_all(&store).unwrap();
        assert_eq!(listing.warnings, []);
        assert_eq!(
            listing
                .iter_records()
                .map(|r| r.run_id.as_str())
                .collect::<Vec<_>>(),
            vec![
                "20261202T000002000Z-0000000b",
                "20261202T000002000Z-0000000a",
                "20261202T000001000Z-00000001",
            ]
        );
    }

    #[test]
    fn rejects_clobber_and_cleans_up_temp_files_on_failed_write() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let first = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z");
        store.save(&first).unwrap();

        let mut modified = first.clone();
        modified.profile = "dev".to_owned();
        assert!(matches!(
            store.save(&modified),
            Err(HistoryStoreError::AlreadyExists { .. })
        ));
        assert_eq!(store.load(&first.run_id).unwrap().profile, "release");

        // Temp file cleanup: failed save due to oversized record leaves zero temp files.
        let mut oversized_record =
            valid_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02Z");
        oversized_record.parts = (0..1500)
            .map(|i| crate::benchmark::history::record::PartRecord {
                year: u16::try_from(2015 + (i / 50)).unwrap(),
                day: u8::try_from(1 + ((i % 50) / 2)).unwrap(),
                part: u8::try_from(1 + (i % 2)).unwrap(),
                parse: PhaseRecord::Measured(stats(100, 110, 112, 140, 100)),
                execute: PhaseRecord::Measured(stats(1_000, 1_100, 1_120, 1_400, 100)),
            })
            .collect();
        oversized_record.selection.year = None;
        oversized_record.selection.day = None;
        oversized_record.selection.part = None;
        oversized_record.selection.all = true;
        oversized_record.summary.parts_total = 1500;
        oversized_record.summary.parts_ok = 1500;
        assert!(matches!(
            store.save(&oversized_record),
            Err(HistoryStoreError::Record(RecordError::TooLarge))
        ));

        let leftover_entries: Vec<_> = fs::read_dir(runs_dir(root.path(), "rust"))
            .unwrap()
            .filter_map(std::result::Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(leftover_entries, vec!["20261202T000001000Z-00000001.json"]);
    }

    #[test]
    fn concurrent_writers_save_all_runs_without_clobber_or_warnings() {
        let root = tempdir().unwrap();
        let dir = Arc::new(root);
        let thread_count = 6;
        let per_thread = 15;
        let barrier = Arc::new(Barrier::new(thread_count));

        let handles: Vec<_> = (0..thread_count)
            .map(|t_idx| {
                let dir = Arc::clone(&dir);
                let barrier = Arc::clone(&barrier);
                thread::spawn(move || {
                    let store = LocalHistoryStore::new(dir.path(), "rust").unwrap();
                    barrier.wait();
                    for i in 0..per_thread {
                        let id = RunId::generate();
                        let mut record =
                            valid_record(id.as_str(), &timestamp_for_run_id(id.as_str()));
                        record.parts[0].execute = PhaseRecord::Measured(stats(
                            u64::try_from(t_idx * 100 + i).unwrap() + 1,
                            u64::try_from(t_idx * 100 + i).unwrap() + 1,
                            u64::try_from(t_idx * 100 + i).unwrap() + 1,
                            u64::try_from(t_idx * 100 + i).unwrap() + 1,
                            100,
                        ));
                        store.save(&record).unwrap();
                    }
                })
            })
            .collect();

        for handle in handles {
            handle.join().unwrap();
        }

        let store = LocalHistoryStore::new(dir.path(), "rust").unwrap();
        let listing = list_all(&store).unwrap();
        assert_eq!(listing.warnings, []);
        assert_eq!(listing.records.len(), thread_count * per_thread);
    }

    #[test]
    fn isolates_languages_ignores_temp_files_and_preserves_invalid_or_unrelated_files() {
        let root = tempdir().unwrap();
        let rust_store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let py_store = LocalHistoryStore::new(root.path(), "python").unwrap();

        let rust_run = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z");
        rust_store.save(&rust_run).unwrap();

        let mut py_run = valid_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02Z");
        py_run.language = "python".to_owned();
        py_store.save(&py_run).unwrap();

        // Cross-language file manually placed in rust/runs must be warned and skipped.
        let misplaced = runs_dir(root.path(), "rust").join("20261202T000003000Z-00000003.json");
        let mut wrong_lang = valid_record("20261202T000003000Z-00000003", "2026-12-02T00:00:03Z");
        wrong_lang.language = "python".to_owned();
        fs::write(&misplaced, wrong_lang.to_json_bytes().unwrap()).unwrap();

        // Corrupt JSON, unsupported schema, invalid stats, oversized file, temp files, unrelated files.
        let rust_runs = runs_dir(root.path(), "rust");
        let corrupt = rust_runs.join("20261202T000004000Z-00000004.json");
        fs::write(&corrupt, b"{not valid json").unwrap();

        let unsupported = rust_runs.join("20261202T000005000Z-00000005.json");
        fs::write(
            &unsupported,
            serde_json::to_vec(&json!({ "schema_version": 99 })).unwrap(),
        )
        .unwrap();

        let mut bad_stats = valid_record("20261202T000006000Z-00000006", "2026-12-02T00:00:06Z");
        bad_stats.parts[0].parse = PhaseRecord::Measured(stats(500, 100, 200, 300, 100));
        let bad_stats_path = rust_runs.join("20261202T000006000Z-00000006.json");
        fs::write(&bad_stats_path, serde_json::to_vec(&bad_stats).unwrap()).unwrap();

        let oversized = rust_runs.join("20261202T000007000Z-00000007.json");
        fs::write(&oversized, vec![b' '; MAX_RECORD_BYTES + 1]).unwrap();

        let temp_file = rust_runs.join(".tmp12345");
        let temp_json = rust_runs.join(".tmp12345.json");
        let unrelated = rust_runs.join("notes.txt");
        fs::write(&temp_file, b"partial").unwrap();
        fs::write(&temp_json, b"partial json").unwrap();
        fs::write(&unrelated, b"keep me").unwrap();

        let listing = list_all(&rust_store).unwrap();
        assert_eq!(listing.records.len(), 1);
        assert_eq!(listing.records[0].record.run_id, rust_run.run_id);
        assert_eq!(listing.warnings.len(), 5);
        assert!(
            listing
                .warnings
                .iter()
                .any(|w| matches!(w.reason, HistoryWarningReason::LanguageMismatch))
        );
        assert!(
            listing
                .warnings
                .iter()
                .any(|w| matches!(w.reason, HistoryWarningReason::InvalidJson))
        );
        assert!(
            listing
                .warnings
                .iter()
                .any(|w| matches!(w.reason, HistoryWarningReason::UnsupportedSchema(99)))
        );
        assert!(
            listing
                .warnings
                .iter()
                .any(|w| matches!(w.reason, HistoryWarningReason::InvalidRecord(_)))
        );
        assert!(
            listing
                .warnings
                .iter()
                .any(|w| matches!(w.reason, HistoryWarningReason::TooLarge))
        );

        // Skipped/unrelated/temp files are never deleted or modified.
        assert_eq!(fs::read(&corrupt).unwrap(), b"{not valid json");
        assert_eq!(fs::read(&unrelated).unwrap(), b"keep me");
        assert!(temp_file.exists());
        assert!(temp_json.exists());

        // Python store remains completely isolated.
        let py_listing = list_all(&py_store).unwrap();
        assert_eq!(py_listing.records.len(), 1);
        assert_eq!(py_listing.records[0].record.run_id, py_run.run_id);
        assert_eq!(py_listing.warnings, []);
    }

    fn tampered_bytes(id: &str, edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let record = valid_record(id, &timestamp_for_run_id(id));
        let mut value: serde_json::Value =
            serde_json::from_slice(&record.to_json_bytes().unwrap()).unwrap();
        edit(&mut value);
        serde_json::to_vec(&value).unwrap()
    }

    fn assert_tampered_records_are_reported_and_preserved(cases: &[(&str, Vec<u8>)]) {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        store
            .save(&valid_record(
                "20261202T000009000Z-00000009",
                "2026-12-02T00:00:09Z",
            ))
            .unwrap();
        let dir = runs_dir(root.path(), "rust");

        for (id, bytes) in cases {
            fs::write(dir.join(format!("{id}.json")), bytes).unwrap();
        }

        let listing = list_all(&store).unwrap();
        assert_eq!(listing.records.len(), 1);
        assert_eq!(listing.warnings.len(), cases.len());
        for (id, bytes) in cases {
            let file = format!("{id}.json");
            assert!(
                listing.warnings.iter().any(|w| w.file == file
                    && matches!(
                        w.reason,
                        HistoryWarningReason::InvalidRecord(_) | HistoryWarningReason::InvalidJson
                    )),
                "missing warning for {file}"
            );
            assert!(store.load(&RunId::parse(id).unwrap()).is_err());
            assert_eq!(&fs::read(dir.join(&file)).unwrap(), bytes);
        }
    }

    #[test]
    fn tampered_phase_mix_and_statistics_are_reported_and_preserved() {
        assert_tampered_records_are_reported_and_preserved(&[
            // Measured/missing mix.
            (
                "20261202T000001000Z-00000001",
                tampered_bytes("20261202T000001000Z-00000001", |v| {
                    v["parts"][0]["execute"] = json!({ "status": "missing" });
                }),
            ),
            // Measured parse next to a failed execute (failed parts discard samples).
            (
                "20261202T000005000Z-00000005",
                tampered_bytes("20261202T000005000Z-00000005", |v| {
                    v["parts"][0]["execute"] = json!({
                        "status": "failed",
                        "failure": {
                            "stage": "execute", "kind": "panic", "phase": "measured",
                            "iteration": 1, "completed_iterations": 0
                        }
                    });
                    v["summary"] = json!({
                        "parts_total": 1, "parts_ok": 0, "parts_failed": 1, "status": "failed"
                    });
                }),
            ),
            // Run id timestamp differs from `recorded_at`.
            (
                "20261202T000006000Z-00000006",
                tampered_bytes("20261202T000006000Z-00000006", |v| {
                    v["recorded_at"] = json!("2026-12-02T00:00:07.000Z");
                }),
            ),
            // Statistics impossible for a single sample.
            (
                "20261202T000002000Z-00000002",
                tampered_bytes("20261202T000002000Z-00000002", |v| {
                    v["selection"]["iterations"] = json!(1);
                    v["parts"][0]["parse"]["samples"] = json!(1);
                    v["parts"][0]["execute"]["samples"] = json!(1);
                }),
            ),
        ]);
    }

    #[test]
    fn tampered_failure_message_and_selection_are_reported_and_preserved() {
        assert_tampered_records_are_reported_and_preserved(&[
            // Legacy free-text failure message.
            (
                "20261202T000003000Z-00000003",
                tampered_bytes("20261202T000003000Z-00000003", |v| {
                    v["parts"][0]["parse"] = json!({
                        "status": "failed",
                        "failure": {
                            "stage": "parse", "kind": "panic", "phase": "measured",
                            "iteration": 1, "completed_iterations": 0, "message": "boom"
                        }
                    });
                }),
            ),
            // Non-`all` selection resolved from defaults but spanning two days.
            (
                "20261202T000007000Z-00000007",
                tampered_bytes("20261202T000007000Z-00000007", |v| {
                    v["selection"]["year"] = json!(null);
                    v["selection"]["day"] = json!(null);
                    v["selection"]["part"] = json!(null);
                    let part = v["parts"][0].clone();
                    let mut other_day = part.clone();
                    other_day["day"] = json!(8);
                    let mut part_two = part.clone();
                    part_two["part"] = json!(2);
                    let mut other_day_two = other_day.clone();
                    other_day_two["part"] = json!(2);
                    v["parts"] = json!([part, part_two, other_day, other_day_two]);
                    v["summary"] = json!({
                        "parts_total": 4, "parts_ok": 4, "parts_failed": 0, "status": "success"
                    });
                }),
            ),
            // Selection claims both parts but only one is present.
            (
                "20261202T000004000Z-00000004",
                tampered_bytes("20261202T000004000Z-00000004", |v| {
                    v["selection"]["part"] = json!(null);
                }),
            ),
        ]);
    }

    #[test]
    fn rejects_unsafe_languages_and_run_id_filename_mismatches() {
        let root = tempdir().unwrap();
        for bad_lang in ["", "Rust", "../evil", "a/b", &"x".repeat(33)] {
            assert!(matches!(
                LocalHistoryStore::new(root.path(), bad_lang),
                Err(HistoryStoreError::InvalidLanguage)
            ));
        }

        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let rec = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z");
        store.save(&rec).unwrap();

        let mismatched_id = RunId::parse("20261202T000002000Z-00000002").unwrap();
        let mismatched_path = runs_dir(root.path(), "rust").join(format!("{mismatched_id}.json"));
        fs::write(&mismatched_path, rec.to_json_bytes().unwrap()).unwrap();
        assert!(matches!(
            store.load(&mismatched_id),
            Err(HistoryStoreError::RunIdMismatch { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_in_store_dirs_and_record_files() {
        use std::os::unix::fs::symlink;

        let outside = tempdir().unwrap();
        let outside_file = outside.path().join("secret.json");
        let rec = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z");
        fs::write(&outside_file, rec.to_json_bytes().unwrap()).unwrap();

        // Symlinked .aoc-toolkit directory is rejected on save, list, and load.
        let root_dir_link = tempdir().unwrap();
        symlink(outside.path(), root_dir_link.path().join(".aoc-toolkit")).unwrap();
        let store = LocalHistoryStore::new(root_dir_link.path(), "rust").unwrap();
        assert!(matches!(
            store.save(&rec),
            Err(HistoryStoreError::SymbolicLink { .. })
        ));
        assert!(matches!(
            list_all(&store),
            Err(HistoryStoreError::SymbolicLink { .. })
        ));
        assert!(matches!(
            store.load(&rec.run_id),
            Err(HistoryStoreError::SymbolicLink { .. })
        ));

        // Symlinked run file inside valid directory is rejected on load and warned on list.
        let root_file_link = tempdir().unwrap();
        let store = LocalHistoryStore::new(root_file_link.path(), "rust").unwrap();
        let dummy = valid_record("20261202T000002000Z-00000002", "2026-12-02T00:00:02Z");
        store.save(&dummy).unwrap();
        let linked_file =
            runs_dir(root_file_link.path(), "rust").join("20261202T000001000Z-00000001.json");
        symlink(&outside_file, &linked_file).unwrap();

        assert!(matches!(
            store.load(&rec.run_id),
            Err(HistoryStoreError::SymbolicLink { .. })
        ));
        let listing = list_all(&store).unwrap();
        assert_eq!(listing.records.len(), 1);
        assert_eq!(listing.warnings.len(), 1);
        assert_eq!(
            listing.warnings[0].reason,
            HistoryWarningReason::SymbolicLink
        );
    }

    #[test]
    fn load_rejects_missing_corrupt_unsupported_and_oversized_records() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let missing_id = RunId::parse("20261202T000001000Z-00000001").unwrap();
        assert!(matches!(
            store.load(&missing_id),
            Err(HistoryStoreError::NotFound { .. })
        ));

        let dummy = valid_record("20261202T000009000Z-00000009", "2026-12-02T00:00:09Z");
        store.save(&dummy).unwrap();
        let dir = runs_dir(root.path(), "rust");

        let corrupt_id = RunId::parse("20261202T000002000Z-00000002").unwrap();
        fs::write(dir.join(format!("{corrupt_id}.json")), b"not json").unwrap();
        assert!(matches!(
            store.load(&corrupt_id),
            Err(HistoryStoreError::Record(RecordError::Json(_)))
        ));

        let v2_id = RunId::parse("20261202T000003000Z-00000003").unwrap();
        fs::write(
            dir.join(format!("{v2_id}.json")),
            serde_json::to_vec(&json!({ "schema_version": 2 })).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            store.load(&v2_id),
            Err(HistoryStoreError::Record(RecordError::UnsupportedSchema {
                version: 2
            }))
        ));

        let oversized_id = RunId::parse("20261202T000004000Z-00000004").unwrap();
        fs::write(
            dir.join(format!("{oversized_id}.json")),
            vec![b' '; MAX_RECORD_BYTES + 1],
        )
        .unwrap();
        assert!(matches!(
            store.load(&oversized_id),
            Err(HistoryStoreError::Record(RecordError::TooLarge))
        ));
    }

    fn save_n(store: &LocalHistoryStore, count: u32) -> Vec<String> {
        (1..=count)
            .map(|n| {
                let id = format!("20261202T0000{n:02}000Z-{n:08x}");
                let record = valid_record(&id, &format!("2026-12-02T00:00:{n:02}Z"));
                store.save(&record).unwrap();
                id
            })
            .collect()
    }

    fn ids(page: &HistoryPage) -> Vec<String> {
        page.iter_records()
            .map(|r| r.run_id.as_str().to_owned())
            .collect()
    }

    #[test]
    fn query_stops_after_limit_without_decoding_older_files() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let saved = save_n(&store, 5);
        // Older corrupt files would warn if they were ever decoded.
        let dir = root.path().join(".aoc-toolkit/benchmarks/rust/runs");
        fs::write(dir.join("20261201T000001000Z-0000000a.json"), b"{corrupt").unwrap();
        fs::write(dir.join("20261201T000002000Z-0000000b.json"), b"{corrupt").unwrap();

        let page = store
            .query(&HistoryQuery::new(HistoryFilter::default(), 2))
            .unwrap();
        assert_eq!(ids(&page), vec![saved[4].clone(), saved[3].clone()]);
        assert_eq!(page.scanned, 2);
        assert_eq!(page.warnings, Vec::new());
        assert!(page.next.is_some());
        assert_eq!(page.truncated, None);
    }

    #[test]
    fn query_filter_is_applied_while_scanning_and_stops_early() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        save_n(&store, 4);
        let dir = root.path().join(".aoc-toolkit/benchmarks/rust/runs");
        fs::write(dir.join("20261201T000001000Z-0000000a.json"), b"{corrupt").unwrap();

        let matching = HistoryFilter {
            language: Some("rust".to_owned()),
            ..HistoryFilter::default()
        };
        let page = store.query(&HistoryQuery::new(matching, 1)).unwrap();
        assert_eq!(page.records.len(), 1);
        assert_eq!(page.scanned, 1);

        let none = HistoryFilter {
            profile: Some("no-such-profile".to_owned()),
            ..HistoryFilter::default()
        };
        let page = store.query(&HistoryQuery::new(none, 1)).unwrap();
        assert_eq!(page.records, Vec::new());
        assert_eq!(page.scanned, 5);
        assert_eq!(page.next, None);
    }

    #[test]
    fn cursor_pages_cover_the_whole_history_once_in_order() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let mut expected = save_n(&store, 7);
        expected.reverse();

        let mut seen = Vec::new();
        let mut query = HistoryQuery::new(HistoryFilter::default(), 3);
        loop {
            let page = store.query(&query).unwrap();
            seen.extend(ids(&page));
            match page.next {
                Some(cursor) => query.cursor = Some(cursor),
                None => break,
            }
        }
        assert_eq!(seen, expected);
    }

    #[test]
    fn scan_limit_truncation_is_typed_and_resumable() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let mut expected = save_n(&store, 5);
        expected.reverse();

        let mut query = HistoryQuery::new(HistoryFilter::default(), 10);
        query.max_scanned = 2;
        let first = store.query(&query).unwrap();
        assert_eq!(ids(&first), expected[..2].to_vec());
        assert_eq!(
            first.truncated,
            Some(HistoryTruncation::ScanLimit { scanned: 2 })
        );

        query.cursor = first.next;
        let second = store.query(&query).unwrap();
        assert_eq!(ids(&second), expected[2..4].to_vec());

        query.cursor = second.next;
        let third = store.query(&query).unwrap();
        assert_eq!(ids(&third), expected[4..].to_vec());
        assert_eq!(third.truncated, None);
        assert_eq!(third.next, None);
    }

    #[test]
    fn corrupt_files_warn_in_newest_first_order_and_are_preserved() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        save_n(&store, 1);
        let dir = root.path().join(".aoc-toolkit/benchmarks/rust/runs");
        let names = [
            "20261202T000009000Z-0000000a.json",
            "20261202T000008000Z-0000000b.json",
        ];
        for name in names {
            fs::write(dir.join(name), b"{corrupt").unwrap();
        }

        let page = store
            .query(&HistoryQuery::new(HistoryFilter::default(), 10))
            .unwrap();
        assert_eq!(page.records.len(), 1);
        assert_eq!(
            page.warnings
                .iter()
                .map(|w| w.file.as_str())
                .collect::<Vec<_>>(),
            names
        );
        assert!(
            page.warnings
                .iter()
                .all(|w| w.reason == HistoryWarningReason::InvalidJson)
        );
        for name in names {
            assert_eq!(fs::read(dir.join(name)).unwrap(), b"{corrupt");
        }
    }

    #[test]
    fn warnings_are_capped_with_a_suppressed_count() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let dir = root.path().join(".aoc-toolkit/benchmarks/rust/runs");
        fs::create_dir_all(&dir).unwrap();
        let total = MAX_WARNINGS_PER_PAGE + 3;
        for n in 0..total {
            fs::write(dir.join(format!("20261202T000000000Z-{n:08x}.json")), b"{").unwrap();
        }
        let page = store
            .query(&HistoryQuery::new(HistoryFilter::default(), 10))
            .unwrap();
        assert_eq!(page.warnings.len(), MAX_WARNINGS_PER_PAGE);
        assert_eq!(page.suppressed_warnings, 3);
    }

    #[test]
    fn baseline_older_than_any_page_is_found_and_scan_cap_is_distinct() {
        use crate::benchmark::history::{NoBaselineReason, PartBaselineOutcome};

        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        store
            .save(&valid_record(
                "20261202T000001000Z-00000001",
                "2026-12-02T00:00:01Z",
            ))
            .unwrap();
        for n in 2..=4 {
            let mut other = valid_record(
                &format!("20261202T00000{n}000Z-0000000{n}"),
                &format!("2026-12-02T00:00:0{n}Z"),
            );
            other.profile = "dev".to_owned();
            store.save(&other).unwrap();
        }
        let target = valid_record("20261202T000005000Z-00000005", "2026-12-02T00:00:05Z");
        store.save(&target).unwrap();
        let filter = HistoryFilter::default();

        let found = store.find_baselines(&target, &filter, 100).unwrap();
        assert!(
            found
                .iter()
                .all(|p| matches!(p.outcome, PartBaselineOutcome::Baseline(_)))
        );

        let capped = store.find_baselines(&target, &filter, 2).unwrap();
        assert!(capped.iter().all(|p| matches!(
            p.outcome,
            PartBaselineOutcome::NoBaseline(NoBaselineReason::NotFoundWithinScanLimit(2))
        )));

        let oldest = valid_record("20261202T000001000Z-00000001", "2026-12-02T00:00:01Z");
        let none = store.find_baselines(&oldest, &filter, 100).unwrap();
        assert!(none.iter().all(|p| matches!(
            p.outcome,
            PartBaselineOutcome::NoBaseline(NoBaselineReason::NoEarlierResult)
        )));
    }

    #[test]
    fn loading_by_id_does_not_need_the_directory_listing() {
        let root = tempdir().unwrap();
        let store = LocalHistoryStore::new(root.path(), "rust").unwrap();
        let ids = save_n(&store, 2);
        // Corrupt sibling files would surface as warnings if the directory were scanned.
        let dir = root.path().join(".aoc-toolkit/benchmarks/rust/runs");
        fs::write(dir.join("20261202T000009000Z-0000000a.json"), b"{").unwrap();
        let loaded = store.load(&RunId::parse(&ids[0]).unwrap()).unwrap();
        assert_eq!(loaded.run_id.as_str(), ids[0]);
    }
}
