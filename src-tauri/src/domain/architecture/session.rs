//! Indexing session management.

use crate::domain::architecture::identifiers::{SessionId, SnapshotId, WorkspaceId};
use crate::domain::architecture::warnings::{AnalysisWarning, WarningCollection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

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
#[derive(Debug, Clone, Serialize, Deserialize)]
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
    /// Language-specific configuration.
    pub language_config: HashMap<String, serde_json::Value>,
}

impl Default for IndexingConfig {
    fn default() -> Self {
        Self {
            max_file_size: 10 * 1024 * 1024,
            follow_symlinks: false,
            incremental_parsing: false,
            worker_threads: 0,
            custom_ignore_patterns: Vec::new(),
            language_config: HashMap::new(),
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
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexingSession {
    /// Session identifier.
    pub id: SessionId,
    /// Workspace being indexed.
    pub workspace_id: WorkspaceId,
    /// Session configuration.
    pub config: IndexingConfig,
    /// Current progress.
    pub progress: IndexingProgress,
    /// Warnings collected.
    pub warnings: WarningCollection,
    /// Started timestamp.
    pub started_at: SystemTime,
    /// Completed timestamp (if terminal).
    pub completed_at: Option<SystemTime>,
    /// Resulting snapshot ID (if completed successfully).
    pub snapshot_id: Option<SnapshotId>,
}

impl IndexingSession {
    #[allow(dead_code, reason = "api")]
    pub fn new(workspace_id: WorkspaceId, config: IndexingConfig) -> Self {
        Self {
            id: SessionId::new(),
            workspace_id,
            config,
            progress: IndexingProgress::default(),
            warnings: WarningCollection::new(),
            started_at: SystemTime::now(),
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

    #[allow(dead_code, reason = "api")]
    pub fn complete(&mut self, snapshot_id: SnapshotId) {
        self.progress.status = IndexingStatus::Completed;
        self.progress.processed_files = self.progress.total_files;
        self.completed_at = Some(SystemTime::now());
        self.snapshot_id = Some(snapshot_id);
    }

    #[allow(dead_code, reason = "api")]
    pub fn fail(&mut self, error: String) {
        self.progress.status = IndexingStatus::Failed;
        self.progress.message = Some(error);
        self.completed_at = Some(SystemTime::now());
    }

    #[allow(dead_code, reason = "api")]
    pub fn cancel(&mut self) {
        self.progress.status = IndexingStatus::Cancelled;
        self.completed_at = Some(SystemTime::now());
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
