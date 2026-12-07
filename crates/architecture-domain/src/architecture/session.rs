//! Indexing session management.

use crate::architecture::identifiers::{SessionId, SnapshotId, WorkspaceId};
use crate::architecture::warnings::{AnalysisWarning, WarningCollection};
use crate::metadata::MetadataMap;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Status of an indexing session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndexingStatus {
    /// Session created, not yet started.
    Pending,
    /// Discovering workspace structure.
    Discovering,
    /// Reading and hashing files.
    Hashing,
    /// Parsing source files.
    Parsing,
    /// Extracting symbols and relationships.
    Extracting,
    /// Resolving imports and dependencies.
    Resolving,
    /// Building canonical graph.
    BuildingGraph,
    /// Verifying snapshot consistency.
    Verifying,
    /// Completed successfully.
    Completed,
    /// Cancelled by user or system.
    Cancelled,
    /// Failed with error.
    Failed,
}

impl IndexingStatus {
    #[allow(dead_code, reason = "api")]
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            IndexingStatus::Completed | IndexingStatus::Cancelled | IndexingStatus::Failed
        )
    }

    #[allow(dead_code, reason = "api")]
    pub fn is_active(&self) -> bool {
        !self.is_terminal()
    }
}

/// Progress information for an indexing session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexingProgress {
    /// Current status.
    pub status: IndexingStatus,
    /// Total files discovered.
    pub total_files: usize,
    /// Files processed so far.
    pub processed_files: usize,
    /// Current file being processed (workspace-relative path).
    pub current_file: Option<String>,
    /// Current phase detail message.
    pub message: Option<String>,
    /// Estimated time remaining (if available).
    pub eta: Option<Duration>,
    /// Warnings collected so far.
    pub warning_count: usize,
    /// Error count.
    pub error_count: usize,
}

impl Default for IndexingProgress {
    fn default() -> Self {
        Self {
            status: IndexingStatus::Pending,
            total_files: 0,
            processed_files: 0,
            current_file: None,
            message: None,
            eta: None,
            warning_count: 0,
            error_count: 0,
        }
    }
}

/// Configuration for an indexing session.
///
/// `PartialEq` and not `Eq`: `language_config` reaches `MetadataValue::Float`,
/// and `f64` is not `Eq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexingConfig {
    /// Maximum file size to process (bytes).
    pub max_file_size: usize,
    /// Follow symlinks.
    pub follow_symlinks: bool,
    /// Enable Tree-sitter incremental parsing.
    pub incremental_parsing: bool,
    /// Number of worker threads (0 = auto).
    pub worker_threads: usize,
    /// Custom ignore patterns.
    pub custom_ignore_patterns: Vec<String>,
    /// Language-specific configuration: typed values in a defined key order.
    pub language_config: MetadataMap,
}

impl Default for IndexingConfig {
    fn default() -> Self {
        Self {
            max_file_size: 10 * 1024 * 1024,
            follow_symlinks: false,
            incremental_parsing: false,
            worker_threads: 0,
            custom_ignore_patterns: Vec::new(),
            language_config: MetadataMap::new(),
        }
    }
}

/// Cancellation token for cooperative cancellation.
#[derive(Debug, Clone)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    #[allow(dead_code, reason = "api")]
    pub fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Check if cancellation has been requested.
    #[allow(dead_code, reason = "api")]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Request cancellation.
    #[allow(dead_code, reason = "api")]
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Create a child token that is cancelled when parent is cancelled.
    #[allow(dead_code, reason = "api")]
    pub fn child(&self) -> Self {
        Self {
            cancelled: Arc::clone(&self.cancelled),
        }
    }
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

/// Indexing session state.
///
/// Every instant and the identity are inputs: this crate holds no clock and
/// invents no session identity, so a value here depends only on what the caller
/// passed in. Two sessions built from the same inputs are the same value.
///
/// `PartialEq` and not `Eq`: the configuration reaches `MetadataValue::Float`,
/// and `f64` is not `Eq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexingSession {
    /// Session identifier, generated by the boundary.
    pub id: SessionId,
    /// Workspace being indexed.
    pub workspace_id: WorkspaceId,
    /// Session configuration.
    pub config: IndexingConfig,
    /// Current progress.
    pub progress: IndexingProgress,
    /// Warnings collected.
    pub warnings: WarningCollection,
    /// Started timestamp, as injected by the caller.
    pub started_at: Timestamp,
    /// Completed timestamp (if terminal), as injected by the caller.
    pub completed_at: Option<Timestamp>,
    /// Resulting snapshot ID (if completed successfully).
    pub snapshot_id: Option<SnapshotId>,
}

impl IndexingSession {
    /// Build a session from an identity and a start instant taken at the boundary.
    ///
    /// Neither is derived here. The identity is not content-derived — two sessions
    /// over the same workspace must stay distinguishable — and the crate reads no
    /// clock, so both arrive as parameters.
    #[allow(dead_code, reason = "api")]
    pub fn new(
        id: SessionId,
        workspace_id: WorkspaceId,
        config: IndexingConfig,
        started_at: Timestamp,
    ) -> Self {
        Self {
            id,
            workspace_id,
            config,
            progress: IndexingProgress::default(),
            warnings: WarningCollection::new(),
            started_at,
            completed_at: None,
            snapshot_id: None,
        }
    }

    #[allow(dead_code, reason = "api")]
    pub fn mark_started(&mut self) {
        self.progress.status = IndexingStatus::Discovering;
    }

    #[allow(dead_code, reason = "api")]
    pub fn update_progress(&mut self, progress: IndexingProgress) {
        self.progress = progress;
    }

    #[allow(dead_code, reason = "api")]
    pub fn add_warning(&mut self, warning: AnalysisWarning) {
        self.warnings.add(warning);
        self.progress.warning_count = self.warnings.len();
    }

    /// Mark the session completed, recording the instant it happened.
    #[allow(dead_code, reason = "api")]
    pub fn complete(&mut self, snapshot_id: SnapshotId, completed_at: Timestamp) {
        self.progress.status = IndexingStatus::Completed;
        self.progress.processed_files = self.progress.total_files;
        self.completed_at = Some(completed_at);
        self.snapshot_id = Some(snapshot_id);
    }

    /// Mark the session failed, recording the instant it happened.
    #[allow(dead_code, reason = "api")]
    pub fn fail(&mut self, error: String, completed_at: Timestamp) {
        self.progress.status = IndexingStatus::Failed;
        self.progress.message = Some(error);
        self.completed_at = Some(completed_at);
    }

    /// Mark the session cancelled, recording the instant it happened.
    #[allow(dead_code, reason = "api")]
    pub fn cancel(&mut self, completed_at: Timestamp) {
        self.progress.status = IndexingStatus::Cancelled;
        self.completed_at = Some(completed_at);
    }

    #[allow(dead_code, reason = "api")]
    pub fn is_terminal(&self) -> bool {
        self.progress.status.is_terminal()
    }
}

/// Session result for IPC.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub struct SessionResult {
    pub session_id: SessionId,
    pub status: IndexingStatus,
    pub snapshot_id: Option<SnapshotId>,
    pub warnings: WarningCollection,
    pub progress: IndexingProgress,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session_id() -> SessionId {
        SessionId::from_string("sess-18eecc2ffbfe6a1d-0".to_string())
    }

    fn started_at() -> Timestamp {
        Timestamp::from_millis(1_700_000_000_000)
    }

    fn session(id: SessionId, started_at: Timestamp) -> IndexingSession {
        IndexingSession::new(
            id,
            WorkspaceId::new("/workspace".to_string()),
            IndexingConfig::default(),
            started_at,
        )
    }

    fn default_session() -> IndexingSession {
        session(session_id(), started_at())
    }

    /// The determinism the injected inputs buy: identical inputs, including the
    /// same id and the same instant, produce the same value — compared as values,
    /// not as their encoding. Before the injection this could not hold, because the
    /// constructor read the wall clock and invented a new identity each time.
    #[test]
    fn test_two_sessions_with_identical_inputs_are_equal() {
        let first = default_session();
        let second = default_session();

        // The value itself, not its serialised form: this is the claim, and it is
        // now expressible because the session derives `PartialEq`.
        assert_eq!(first, second);
        assert_eq!(first.id, second.id);
        assert_eq!(first.workspace_id, second.workspace_id);
        assert_eq!(first.started_at, second.started_at);
        assert_eq!(first.completed_at, second.completed_at);

        // The encoded instant is a plain millisecond integer. While the field was a
        // standard-library timestamp it encoded as a struct of seconds and
        // nanoseconds, so this is the deliberate format change of this slice, pinned
        // here.
        let encoded = serde_json::to_value(&first).unwrap();
        assert_eq!(
            encoded["started_at"],
            serde_json::json!(1_700_000_000_000_u64)
        );
        assert_eq!(encoded["completed_at"], serde_json::Value::Null);
    }

    /// The inputs are the only source of variation: a different id or a
    /// different instant is a different session value.
    #[test]
    fn test_session_identity_and_start_instant_come_from_the_inputs() {
        let other_id = session(
            SessionId::from_string("sess-18eecc2ffbfe6a1d-1".to_string()),
            started_at(),
        );
        let other_instant = session(session_id(), Timestamp::from_millis(1_700_000_000_001));

        assert_ne!(default_session().id, other_id.id);
        assert_ne!(default_session().started_at, other_instant.started_at);
        assert_ne!(
            serde_json::to_value(default_session()).unwrap(),
            serde_json::to_value(other_instant).unwrap()
        );
    }

    /// A new session records exactly the instant it was handed and no completion
    /// instant, because no transition has happened yet.
    #[test]
    fn test_new_session_records_the_injected_start_and_no_completion() {
        let injected = Timestamp::from_millis(1_700_000_000_000);
        let session = session(session_id(), injected);

        assert_eq!(session.started_at, injected);
        assert_eq!(session.completed_at, None);
        assert_eq!(session.progress.status, IndexingStatus::Pending);
        assert_eq!(session.snapshot_id, None);
    }

    /// Every transition records exactly the instant it was given, never a clock
    /// read, and keeps the effects it already had.
    #[test]
    fn test_complete_records_the_injected_instant() {
        let transition = Timestamp::from_millis(1_700_000_006_000);
        let snapshot_id = SnapshotId::from_bytes([0x5a; 32]);
        let mut session = default_session();
        session.progress.total_files = 7;

        session.complete(snapshot_id, transition);

        assert_eq!(session.completed_at, Some(transition));
        assert_eq!(session.started_at, started_at());
        assert_eq!(session.progress.status, IndexingStatus::Completed);
        assert_eq!(session.snapshot_id, Some(snapshot_id));
        assert_eq!(session.progress.processed_files, 7);
        assert!(session.is_terminal());
    }

    #[test]
    fn test_fail_records_the_injected_instant() {
        let transition = Timestamp::from_millis(1_700_000_007_000);
        let mut session = default_session();

        session.fail("boom".to_string(), transition);

        assert_eq!(session.completed_at, Some(transition));
        assert_eq!(session.started_at, started_at());
        assert_eq!(session.progress.status, IndexingStatus::Failed);
        assert_eq!(session.progress.message.as_deref(), Some("boom"));
        assert_eq!(session.snapshot_id, None);
        assert!(session.is_terminal());
    }

    #[test]
    fn test_cancel_records_the_injected_instant() {
        let transition = Timestamp::from_millis(1_700_000_008_000);
        let mut session = default_session();

        session.cancel(transition);

        assert_eq!(session.completed_at, Some(transition));
        assert_eq!(session.started_at, started_at());
        assert_eq!(session.progress.status, IndexingStatus::Cancelled);
        assert_eq!(session.snapshot_id, None);
        assert!(session.is_terminal());
    }

    /// The instant is recorded verbatim, never compared with the start instant or
    /// clamped to it: the two are independent inputs.
    #[test]
    fn test_transition_instant_is_recorded_verbatim() {
        let transition = Timestamp::from_millis(1_700_000_000_000);
        let mut before_start = session(session_id(), Timestamp::from_millis(1_700_000_000_500));

        before_start.complete(SnapshotId::from_bytes([0x5a; 32]), transition);

        assert_eq!(before_start.completed_at, Some(transition));
        assert_eq!(
            before_start.started_at,
            Timestamp::from_millis(1_700_000_000_500)
        );
        assert!(before_start.completed_at.unwrap() < before_start.started_at);
    }
}
