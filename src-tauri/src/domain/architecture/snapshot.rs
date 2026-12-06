//! Source Snapshot - verified inventory of analyzed content.

use crate::domain::architecture::graph::ArchitectureGraph;
use crate::domain::architecture::identifiers::{SnapshotId, WorkspaceId};
use crate::domain::architecture::warnings::WarningCollection;
use crate::domain::workspace::FileClassification;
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
    /// Classification of this file.
    pub classification: FileClassification,
    /// Whether this file was admitted (not excluded by policy).
    pub admitted: bool,
    /// Reason if not parsed or not admitted.
    pub skip_reason: Option<String>,
}

impl SnapshotFileEntry {
    #[allow(dead_code, reason = "api")]
    pub fn new(
        path: String,
        content_hash: [u8; 32],
        size: u64,
        modified: SystemTime,
        classification: FileClassification,
    ) -> Self {
        Self {
            path,
            content_hash,
            size,
            modified,
            language: None,
            parsed: true,
            classification,
            admitted: true,
            skip_reason: None,
        }
    }

    #[allow(dead_code, reason = "api")]
    pub fn skipped(path: String, reason: String, classification: FileClassification) -> Self {
        Self {
            path,
            content_hash: [0; 32],
            size: 0,
            modified: SystemTime::UNIX_EPOCH,
            language: None,
            parsed: false,
            classification,
            admitted: false,
            skip_reason: Some(reason),
        }
    }
}

/// Source snapshot - complete inventory of a workspace at a point in time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceSnapshot {
    /// Snapshot identifier (deterministic over content and inputs).
    pub id: SnapshotId,
    /// Workspace this snapshot belongs to.
    pub workspace_id: WorkspaceId,
    /// Schema version.
    pub schema_version: u32,
    /// Analyzer version that produced this snapshot.
    pub analyzer_version: String,
    /// Configuration hash (for invalidation).
    pub config_hash: [u8; 32],
    /// Adapter versions used (adapter_id -> version).
    pub adapter_versions: Vec<(String, String)>,
    /// File inventory (BTreeMap for deterministic ordering).
    pub files: BTreeMap<String, SnapshotFileEntry>,
    /// Total files in inventory.
    pub total_files: usize,
    /// Files successfully parsed.
    pub parsed_files: usize,
    /// Files skipped.
    pub skipped_files: usize,
    /// Files admitted.
    pub admitted_files: usize,
    /// Creation timestamp (metadata, not part of identity).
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
        adapter_versions: Vec<(String, String)>,
        files: BTreeMap<String, SnapshotFileEntry>,
    ) -> Self {
        let total_files = files.len();
        let parsed_files = files.values().filter(|f| f.parsed).count();
        let skipped_files = files.values().filter(|f| !f.parsed).count();
        let admitted_files = files.values().filter(|f| f.admitted).count();

        // Build file entries for SnapshotId computation
        let file_entries: Vec<(String, [u8; 32], u8, bool)> = files
            .values()
            .map(|f| {
                (
                    f.path.clone(),
                    f.content_hash,
                    f.classification as u8,
                    f.admitted,
                )
            })
            .collect();

        let snapshot_id = SnapshotId::from_manifest(
            &workspace_id,
            &file_entries,
            config_hash,
            &analyzer_version,
            &adapter_versions,
            Self::CURRENT_VERSION,
        );
        let created_at = SystemTime::now();

        Self {
            id: snapshot_id,
            workspace_id,
            schema_version: 1,
            analyzer_version,
            config_hash,
            adapter_versions,
            files,
            total_files,
            parsed_files,
            skipped_files,
            admitted_files,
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

        // Check for missing or changed files
        for (path, entry) in &self.files {
            if entry.admitted {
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
                        if current.admitted != entry.admitted {
                            issues.push(SnapshotIssue::AdmissionChanged {
                                path: path.clone(),
                                expected_admitted: entry.admitted,
                                actual_admitted: current.admitted,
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
            if current.admitted && !self.files.contains_key(path) {
                issues.push(SnapshotIssue::FileAdded {
                    path: path.clone(),
                    hash: current.content_hash,
                });
            }
        }

        // Check config changes
        // This would require passing current config hash - simplified here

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
                    | SnapshotIssue::AdmissionChanged { .. }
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
    AdmissionChanged {
        path: String,
        expected_admitted: bool,
        actual_admitted: bool,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, content_hash: [u8; 32], size: u64, admitted: bool) -> SnapshotFileEntry {
        let mut entry = SnapshotFileEntry::new(
            path.to_string(),
            content_hash,
            size,
            SystemTime::UNIX_EPOCH,
            FileClassification::SourceCode,
        );
        entry.admitted = admitted;
        entry.parsed = admitted;
        entry
    }

    fn inventory(entries: Vec<SnapshotFileEntry>) -> BTreeMap<String, SnapshotFileEntry> {
        entries
            .into_iter()
            .map(|entry| (entry.path.clone(), entry))
            .collect()
    }

    fn snapshot(files: Vec<SnapshotFileEntry>) -> SourceSnapshot {
        SourceSnapshot::new(
            WorkspaceId::new("/workspace".to_string()),
            "0.1.0".to_string(),
            [0u8; 32],
            vec![("cargo".to_string(), "0.1.0".to_string())],
            inventory(files),
        )
    }

    #[test]
    fn test_verify_reports_file_added() {
        let snapshot = snapshot(vec![entry("src/a.rs", [1; 32], 10, true)]);
        let current = inventory(vec![
            entry("src/a.rs", [1; 32], 10, true),
            entry("src/b.rs", [2; 32], 20, true),
        ]);

        let verification = snapshot.verify(&current);

        assert!(!verification.is_consistent);
        assert_eq!(
            verification.issues,
            vec![SnapshotIssue::FileAdded {
                path: "src/b.rs".to_string(),
                hash: [2; 32],
            }]
        );
        assert!(verification.has_critical_changes());
    }

    #[test]
    fn test_verify_reports_file_removed() {
        let snapshot = snapshot(vec![
            entry("src/a.rs", [1; 32], 10, true),
            entry("src/b.rs", [2; 32], 20, true),
        ]);
        let current = inventory(vec![entry("src/a.rs", [1; 32], 10, true)]);

        let verification = snapshot.verify(&current);

        assert!(!verification.is_consistent);
        assert_eq!(
            verification.issues,
            vec![SnapshotIssue::FileRemoved {
                path: "src/b.rs".to_string(),
            }]
        );
    }

    #[test]
    fn test_verify_reports_content_changed() {
        let snapshot = snapshot(vec![entry("src/a.rs", [1; 32], 10, true)]);
        let current = inventory(vec![entry("src/a.rs", [9; 32], 10, true)]);

        let verification = snapshot.verify(&current);

        assert!(!verification.is_consistent);
        assert_eq!(
            verification.issues,
            vec![SnapshotIssue::ContentChanged {
                path: "src/a.rs".to_string(),
                expected_hash: [1; 32],
                actual_hash: [9; 32],
            }]
        );
    }

    #[test]
    fn test_verify_reports_size_changed() {
        let snapshot = snapshot(vec![entry("src/a.rs", [1; 32], 10, true)]);
        let current = inventory(vec![entry("src/a.rs", [1; 32], 42, true)]);

        let verification = snapshot.verify(&current);

        assert!(!verification.is_consistent);
        assert_eq!(
            verification.issues,
            vec![SnapshotIssue::SizeChanged {
                path: "src/a.rs".to_string(),
                expected_size: 10,
                actual_size: 42,
            }]
        );
    }

    #[test]
    fn test_verify_reports_admission_changed() {
        let snapshot = snapshot(vec![entry("src/a.rs", [1; 32], 10, true)]);
        let current = inventory(vec![entry("src/a.rs", [1; 32], 10, false)]);

        let verification = snapshot.verify(&current);

        assert!(!verification.is_consistent);
        assert_eq!(
            verification.issues,
            vec![SnapshotIssue::AdmissionChanged {
                path: "src/a.rs".to_string(),
                expected_admitted: true,
                actual_admitted: false,
            }]
        );
    }

    /// A consistent inventory produces no issues at all.
    #[test]
    fn test_verify_consistent_inventory_has_no_issues() {
        let files = vec![
            entry("Cargo.toml", [3; 32], 7, true),
            entry("src/a.rs", [1; 32], 10, true),
            entry("asset.bin", [0; 32], 0, false),
        ];
        let snapshot = snapshot(files.clone());
        let current = inventory(files);

        let verification = snapshot.verify(&current);

        assert_eq!(verification.snapshot_id, snapshot.id);
        assert!(
            verification.issues.is_empty(),
            "unexpected issues: {:?}",
            verification.issues
        );
        assert!(verification.is_consistent);
        assert!(!verification.has_critical_changes());
    }

    /// `created_at` is metadata: it never participates in snapshot identity.
    #[test]
    fn test_snapshot_identity_ignores_created_at() {
        let files = vec![
            entry("Cargo.toml", [3; 32], 7, true),
            entry("src/a.rs", [1; 32], 10, true),
        ];

        let mut first = snapshot(files.clone());
        let mut second = snapshot(files);

        first.created_at = SystemTime::UNIX_EPOCH;
        second.created_at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(3_600);

        assert_ne!(first.created_at, second.created_at);
        assert_eq!(first.id, second.id);
    }
}
