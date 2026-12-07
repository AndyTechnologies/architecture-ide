//! Source Snapshot - verified inventory of analyzed content.

use crate::architecture::graph::ArchitectureGraph;
use crate::architecture::identifiers::{SnapshotId, WorkspaceId};
use crate::architecture::warnings::WarningCollection;
use crate::time::Timestamp;
use crate::workspace::FileClassification;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    ///
    /// The same instant type as every other instant in this crate: a millisecond
    /// count filled from file metadata at the boundary, never read from a clock
    /// here.
    pub modified: Timestamp,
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
        modified: Timestamp,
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
            modified: Timestamp::EPOCH,
            language: None,
            parsed: false,
            classification,
            admitted: false,
            skip_reason: Some(reason),
        }
    }
}

/// Source snapshot - complete inventory of a workspace at a point in time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Creation timestamp (metadata, not part of identity), as injected by the caller.
    pub created_at: Timestamp,
    /// Source snapshot version for migrations.
    pub snapshot_version: u32,
}

impl SourceSnapshot {
    #[allow(dead_code, reason = "api")]
    pub const CURRENT_VERSION: u32 = 1;

    /// Create a snapshot from an already-derived identity.
    ///
    /// The identity is an input and is never derived here: derive it first with
    /// `architecture_ir::identity::snapshot_id` over
    /// [`identity_entries`](Self::identity_entries) of the same inventory, because
    /// this crate has no edge to the crate that derives it (DR-001) and holds no
    /// hashing code. `created_at` is an input for the same reason: this crate reads
    /// no clock, so the instant arrives from the boundary.
    #[allow(dead_code, reason = "api")]
    pub fn new(
        id: SnapshotId,
        workspace_id: WorkspaceId,
        analyzer_version: String,
        config_hash: [u8; 32],
        adapter_versions: Vec<(String, String)>,
        files: BTreeMap<String, SnapshotFileEntry>,
        created_at: Timestamp,
    ) -> Self {
        let total_files = files.len();
        let parsed_files = files.values().filter(|f| f.parsed).count();
        let skipped_files = files.values().filter(|f| !f.parsed).count();
        let admitted_files = files.values().filter(|f| f.admitted).count();

        Self {
            id,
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

    /// Canonical identity inputs of an inventory: (path, content hash,
    /// classification discriminant, admitted flag) per file.
    ///
    /// Snapshot identity is derived from exactly this projection and nothing else.
    /// A caller maps these entries into `architecture_ir::identity::SnapshotFileIdentity`
    /// (`SnapshotFileIdentity::new(path, hash, classification, admitted)`) and
    /// derives the id there before constructing the snapshot. Size, timestamps,
    /// language, parse state and skip reason are metadata and never appear here.
    pub fn identity_entries(
        files: &BTreeMap<String, SnapshotFileEntry>,
    ) -> Vec<(String, [u8; 32], u8, bool)> {
        files
            .values()
            .map(|f| {
                (
                    f.path.clone(),
                    f.content_hash,
                    f.classification as u8,
                    f.admitted,
                )
            })
            .collect()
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
            Timestamp::EPOCH,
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
        snapshot_at(files, Timestamp::from_millis(1_700_000_000_000))
    }

    fn snapshot_at(files: Vec<SnapshotFileEntry>, created_at: Timestamp) -> SourceSnapshot {
        let workspace_id = WorkspaceId::new("/workspace".to_string());
        let analyzer_version = "0.1.0".to_string();
        let config_hash = [0u8; 32];
        let adapter_versions = vec![("cargo".to_string(), "0.1.0".to_string())];
        let inventory = inventory(files);
        // The identity is the caller's input and never derived in this crate, so
        // these verification tests only need a stable id.
        let id = SnapshotId::from_bytes([0x5a; 32]);
        SourceSnapshot::new(
            id,
            workspace_id,
            analyzer_version,
            config_hash,
            adapter_versions,
            inventory,
            created_at,
        )
    }

    /// A snapshot is a value over its inputs: the same inventory with the same
    /// injected `created_at` is the same snapshot. This could not hold while the
    /// constructor read the wall clock.
    #[test]
    fn test_snapshot_with_the_same_created_at_twice_is_equal() {
        let created_at = Timestamp::from_millis(1_700_000_000_000);
        let files = || vec![entry("src/a.rs", [1; 32], 10, true)];

        let first = snapshot_at(files(), created_at);
        let second = snapshot_at(files(), created_at);

        assert_eq!(first, second);
        assert_eq!(first.created_at, created_at);
        assert_eq!(second.created_at, created_at);

        // A plain millisecond integer on the wire, where a standard-library timestamp
        // encoded as a struct of seconds and nanoseconds: the deliberate format
        // change.
        assert_eq!(
            serde_json::to_value(&first).unwrap()["created_at"],
            serde_json::json!(1_700_000_000_000_u64)
        );

        // The instant is the only difference and it does change the value.
        let later = snapshot_at(files(), Timestamp::from_millis(1_700_000_000_001));
        assert_ne!(first, later);
        assert_ne!(first.created_at, later.created_at);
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

    /// `modified` speaks the same instant type as every other instant in the
    /// crate: a plain millisecond integer on the wire. While the field was a
    /// standard-library timestamp it encoded as a struct of seconds and
    /// nanoseconds.
    #[test]
    fn test_snapshot_file_entry_modified_is_a_millisecond_integer() {
        let entry = entry("src/a.rs", [1; 32], 10, true);

        let encoded = serde_json::to_value(&entry).unwrap();
        assert_eq!(encoded["modified"], serde_json::json!(0_u64));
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

    /// The canonical projection is exactly (path, content hash, classification,
    /// admission): the metadata fields a snapshot carries were never identity
    /// inputs, and this is the only place the derivation gets its material from.
    #[test]
    fn test_snapshot_identity_entries_are_the_canonical_projection() {
        let base = entry("src/a.rs", [1; 32], 10, true);
        let base_entries = SourceSnapshot::identity_entries(&inventory(vec![base.clone()]));

        assert_eq!(
            base_entries,
            vec![("src/a.rs".to_string(), [1; 32], 1, true)]
        );

        // Metadata never reaches the projection.
        let mut metadata_changed = base.clone();
        metadata_changed.size = 999;
        metadata_changed.modified = Timestamp::from_millis(3_600_000);
        metadata_changed.language = Some("rust".to_string());
        metadata_changed.parsed = false;
        metadata_changed.skip_reason = Some("metadata only".to_string());
        assert_eq!(
            base_entries,
            SourceSnapshot::identity_entries(&inventory(vec![metadata_changed]))
        );

        // Every identity field does participate.
        let mut unadmitted = base.clone();
        unadmitted.admitted = false;
        assert_ne!(
            base_entries,
            SourceSnapshot::identity_entries(&inventory(vec![unadmitted]))
        );

        let mut reclassified = entry("src/a.rs", [1; 32], 10, true);
        reclassified.classification = FileClassification::Manifest;
        assert_ne!(
            base_entries,
            SourceSnapshot::identity_entries(&inventory(vec![reclassified]))
        );

        assert_ne!(
            base_entries,
            SourceSnapshot::identity_entries(&inventory(vec![entry(
                "src/b.rs", [1; 32], 10, true
            )]))
        );
        assert_ne!(
            base_entries,
            SourceSnapshot::identity_entries(&inventory(vec![entry(
                "src/a.rs", [2; 32], 10, true
            )]))
        );
    }
}
