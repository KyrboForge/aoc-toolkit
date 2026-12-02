//! Language-agnostic benchmark history models, comparability rules, local
//! storage, querying, and trend extraction.

mod compare;
mod query;
mod record;
mod store;
mod time;
mod trend;

pub use compare::{
    Caveat, Change, Comparability, ComparePolicy, Comparison, MetadataField, NOISE_BASIS_POINTS,
    NOISE_PERCENT, PartComparison, PartKey, Percent, PhaseComparison, PhaseExclusionReason, Reason,
    compare, compare_scoped,
};
pub use query::{
    HistoryFilter, HistoryQueryError, NoBaselineReason, PartBaseline, PartBaselineOutcome,
    PartBaselineResult, filter_records, select_baselines,
};
pub use record::{
    BenchmarkRecord, EnvironmentMetadata, FailureRecord, HISTORY_SCHEMA_VERSION,
    MAX_PARTS_PER_RECORD, MAX_RECORD_BYTES, METHODOLOGY_VERSION, Metadata,
    MetadataUnavailableReason, PartRecord, PhaseKind, PhaseRecord, ProjectScope, RecordError,
    RecordStatus, RecordSummary, RunId, SelectionMetadata, VcsMetadata,
};
pub use store::{
    HistoryListing, HistoryStoreError, HistoryWarning, HistoryWarningReason, LocalHistoryStore,
    MAX_RECORDS_SCANNED, SavedRecord, StoredRecord,
};
pub use trend::{
    ExcludedTrendPoint, TrendExclusion, TrendFilter, TrendPoint, TrendSeries, trend_points,
};
