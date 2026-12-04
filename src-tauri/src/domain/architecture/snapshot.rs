//! Source Snapshot - verified inventory of analyzed content.

use crate::domain::architecture::graph::ArchitectureGraph;
use crate::domain::architecture::identifiers::{SnapshotId, WorkspaceId};
use crate::domain::architecture::warnings::WarningCollection;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::SystemTime;

/// File entry in a source snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotFileEntry {
    /// Workspace-relative path.
    pub path: String,
    /// BLAKE3 hash of the exact content analyzed.
    pub content_hash: [u8; 32],
    /// File size in bytes.
    pub size: u64,
    /// Last modified timestamp (for quick change detection).
    pub modified: SystemTime,
    /// Language detected for this file.
    pub language: Option<String>,
    /// Whether this file was included in parsing.
    pub parsed: bool,
    /// Reason if not parsed.
    pub skip_reason: Option<String>,
}

impl SnapshotFileEntry {
    #[allow(dead_code, reason = "api")]
    pub fn new(path: String, content_hash: [u8; 32], size: u64, modified: SystemTime) -> Self {
        Self {
            path,
            content_hash,
            size,
            modified,
            language: None,
            parsed: true,
            skip_reason: None,
        }
    }

    #[allow(dead_code, reason = "api")]
    pub fn skipped(path: String, reason: String) -> Self {
        Self {
            path,
            content_hash: [0; 32],
            size: 0,
            modified: SystemTime::UNIX_EPOCH,
            language: None,
            parsed: false,
            skip_reason: Some(reason),
        }
    }
}

/// Source snapshot - complete inventory of a workspace at a point in time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceSnapshot {
    /// Snapshot identifier (deterministic over content).
    pub id: SnapshotId,
    /// Workspace this snapshot belongs to.
    pub workspace_id: WorkspaceId,
    /// Schema version.
    pub schema_version: u32,
    /// Analyzer version that produced this snapshot.
    pub analyzer_version: String,
    /// Configuration hash (for invalidation).
    pub config_hash: [u8; 32],
    /// File inventory (BTreeMap for deterministic ordering).
    pub files: BTreeMap<String, SnapshotFileEntry>,
    /// Total files in inventory.
    pub total_files: usize,
    /// Files successfully parsed.
    pub parsed_files: usize,
    /// Files skipped.
    pub skipped_files: usize,
    /// Creation timestamp.
    pub created_at: SystemTime,
    /// Source snapshot version for migrations.
    pub snapshot_version: u32,
}

impl SourceSnapshot {
    #[allow(dead_code, reason = "api")]
    pub const CURRENT_VERSION: u32 = 1;

    #[allow(dead_code, reason = "api")]
    pub fn new(
        workspace_id: WorkspaceId,
        analyzer_version: String,
        config_hash: [u8; 32],
        files: BTreeMap<String, SnapshotFileEntry>,
    ) -> Self {
        let total_files = files.len();
        let parsed_files = files.values().filter(|f| f.parsed).count();
        let skipped_files = total_files - parsed_files;

        let file_hashes: Vec<[u8; 32]> = files
            .values()
            .filter(|f| f.parsed)
            .map(|f| f.content_hash)
            .collect();

        let snapshot_id = SnapshotId::from_parts(&workspace_id, &file_hashes, &analyzer_version);
        let created_at = SystemTime::now();

        Self {
            id: snapshot_id,
            workspace_id,
            schema_version: 1,
            analyzer_version,
            config_hash,
            files,
            total_files,
            parsed_files,
            skipped_files,
            created_at,
            snapshot_version: Self::CURRENT_VERSION,
        }
    }

    /// Verify this snapshot against current workspace state.
    /// Returns verification result with any discrepancies.
    #[allow(dead_code, reason = "api")]
    pub fn verify(
        &self,
        current_files: &BTreeMap<String, SnapshotFileEntry>,
    ) -> SnapshotVerification {
        let mut issues = Vec::new();

        // Check for missing files
        for (path, entry) in &self.files {
            if entry.parsed {
                match current_files.get(path) {
                    Some(current) => {
                        if current.content_hash != entry.content_hash {
                            issues.push(SnapshotIssue::ContentChanged {
                                path: path.clone(),
                                expected_hash: entry.content_hash,
                                actual_hash: current.content_hash,
                            });
                        }
                        if current.size != entry.size {
                            issues.push(SnapshotIssue::SizeChanged {
                                path: path.clone(),
                                expected_size: entry.size,
                                actual_size: current.size,
                            });
                        }
                    }
                    None => {
                        issues.push(SnapshotIssue::FileRemoved { path: path.clone() });
                    }
                }
            }
        }

        // Check for new files
        for (path, current) in current_files {
            if current.parsed && !self.files.contains_key(path) {
                issues.push(SnapshotIssue::FileAdded {
                    path: path.clone(),
                    hash: current.content_hash,
                });
            }
        }

        SnapshotVerification {
            snapshot_id: self.id,
            is_consistent: issues.is_empty(),
            issues,
        }
    }

    /// Get the hash of a file.
    #[allow(dead_code, reason = "api")]
    pub fn file_hash(&self, path: &str) -> Option<[u8; 32]> {
        self.files.get(path).map(|f| f.content_hash)
    }

    /// Get all parsed file hashes (for graph ID computation).
    #[allow(dead_code, reason = "api")]
    pub fn parsed_file_hashes(&self) -> Vec<[u8; 32]> {
        self.files
            .values()
            .filter(|f| f.parsed)
            .map(|f| f.content_hash)
            .collect()
    }
}

/// Snapshot verification result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotVerification {
    pub snapshot_id: SnapshotId,
    pub is_consistent: bool,
    pub issues: Vec<SnapshotIssue>,
}

impl SnapshotVerification {
    #[allow(dead_code, reason = "api")]
    pub fn has_critical_changes(&self) -> bool {
        self.issues.iter().any(|i| {
            matches!(
                i,
                SnapshotIssue::ContentChanged { .. }
                    | SnapshotIssue::FileRemoved { .. }
                    | SnapshotIssue::FileAdded { .. }
            )
        })
    }
}

/// Snapshot verification issue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub enum SnapshotIssue {
    ContentChanged {
        path: String,
        expected_hash: [u8; 32],
        actual_hash: [u8; 32],
    },
    SizeChanged {
        path: String,
        expected_size: u64,
        actual_size: u64,
    },
    FileRemoved {
        path: String,
    },
    FileAdded {
        path: String,
        hash: [u8; 32],
    },
}

/// Validated snapshot with graph - ready for publication.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub struct ValidatedSnapshot {
    pub snapshot: SourceSnapshot,
    pub graph: ArchitectureGraph,
    pub warnings: WarningCollection,
}
