//! Analysis warnings and diagnostics.

use crate::architecture::identifiers::{ProjectId, WarningId, WorkspaceId};
use crate::architecture::node::{EvidenceRef, SourceLocation};
use crate::metadata::{MetadataMap, MetadataValue};
use serde::{Deserialize, Serialize};

/// Severity of a warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// Machine-readable warning codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningCode {
    // Import resolution
    UnresolvedImport,
    AmbiguousImport,
    UnsupportedImportSyntax,

    // Manifest
    ManifestConflict,
    MissingManifest,
    MalformedManifest,

    // Snapshot
    SnapshotInvalidated,
    SnapshotConsistencyFailure,

    // Resource limits
    FileTooLarge,
    FileUnreadable,
    /// Binary content excluded from analysis.
    ///
    /// Added in Phase 1 because no existing code describes content that is
    /// readable but not text: `FileUnreadable` would be false and
    /// `ExcludedByIgnoreRule` implies a declared rule, not a content probe.
    BinaryFileSkipped,
    SymlinkNotFollowed,
    ExcludedByIgnoreRule,

    // Parsing
    MalformedSource,
    ParserError,
    UnsupportedLanguageFeature,

    // General
    InternalError,
    NotSupported,
}

impl WarningCode {
    /// Stable machine-readable token for this code.
    ///
    /// Mirrors `#[serde(rename_all = "snake_case")]` and feeds `WarningId`, so the
    /// token never changes when a variant is renamed for display.
    pub fn as_str(&self) -> &'static str {
        match self {
            WarningCode::UnresolvedImport => "unresolved_import",
            WarningCode::AmbiguousImport => "ambiguous_import",
            WarningCode::UnsupportedImportSyntax => "unsupported_import_syntax",
            WarningCode::ManifestConflict => "manifest_conflict",
            WarningCode::MissingManifest => "missing_manifest",
            WarningCode::MalformedManifest => "malformed_manifest",
            WarningCode::SnapshotInvalidated => "snapshot_invalidated",
            WarningCode::SnapshotConsistencyFailure => "snapshot_consistency_failure",
            WarningCode::FileTooLarge => "file_too_large",
            WarningCode::FileUnreadable => "file_unreadable",
            WarningCode::BinaryFileSkipped => "binary_file_skipped",
            WarningCode::SymlinkNotFollowed => "symlink_not_followed",
            WarningCode::ExcludedByIgnoreRule => "excluded_by_ignore_rule",
            WarningCode::MalformedSource => "malformed_source",
            WarningCode::ParserError => "parser_error",
            WarningCode::UnsupportedLanguageFeature => "unsupported_language_feature",
            WarningCode::InternalError => "internal_error",
            WarningCode::NotSupported => "not_supported",
        }
    }

    /// Human-readable description.
    #[allow(dead_code, reason = "api")]
    pub fn description(&self) -> &'static str {
        match self {
            WarningCode::UnresolvedImport => "Import reference could not be resolved to a target",
            WarningCode::AmbiguousImport => "Import reference matches multiple possible targets",
            WarningCode::UnsupportedImportSyntax => {
                "Import syntax not supported by current adapter"
            }
            WarningCode::ManifestConflict => "Conflicting manifest declarations",
            WarningCode::MissingManifest => "Expected manifest not found",
            WarningCode::MalformedManifest => "Manifest file could not be parsed",
            WarningCode::SnapshotInvalidated => "Source snapshot no longer matches workspace",
            WarningCode::SnapshotConsistencyFailure => {
                "Snapshot verification detected inconsistency"
            }
            WarningCode::FileTooLarge => "File exceeds configured size limit",
            WarningCode::FileUnreadable => "File could not be read",
            WarningCode::BinaryFileSkipped => "File content is not text and was excluded",
            WarningCode::SymlinkNotFollowed => "Symlink not followed by policy",
            WarningCode::ExcludedByIgnoreRule => "File excluded by ignore rule",
            WarningCode::MalformedSource => "Source file contains syntax errors",
            WarningCode::ParserError => "Parser encountered an error",
            WarningCode::UnsupportedLanguageFeature => "Language feature not supported by adapter",
            WarningCode::InternalError => "Internal processing error",
            WarningCode::NotSupported => "Feature not supported in current MVP",
        }
    }
}

/// Structured analysis warning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisWarning {
    /// Unique identifier.
    pub id: WarningId,
    /// Machine-readable code.
    pub code: WarningCode,
    /// Severity level.
    pub severity: Severity,
    /// Workspace this warning belongs to.
    pub workspace_id: WorkspaceId,
    /// Project this warning belongs to (if applicable).
    pub project_id: Option<ProjectId>,
    /// File path (workspace-relative) where warning originated.
    pub file_path: Option<String>,
    /// Source location in file.
    pub source_location: Option<SourceLocation>,
    /// Human-readable subject/summary.
    pub subject: String,
    /// Human-readable message.
    pub message: String,
    /// Language adapter that produced this warning.
    pub adapter_id: Option<String>,
    /// Evidence references.
    pub evidence: Vec<EvidenceRef>,
    /// Additional context data: typed values in a defined key order.
    #[serde(default)]
    pub context: MetadataMap,
}

impl AnalysisWarning {
    /// Create a new warning from an already-derived identity.
    ///
    /// The identity is an input and is never derived here: derive it first with
    /// `architecture_ir::identity::warning_id` over the content the warning will
    /// carry, including the file path and source location when they are known.
    /// This crate has no edge to the crate that derives it (DR-001) and holds no
    /// hashing code.
    #[allow(dead_code, reason = "api")]
    pub fn new(
        id: WarningId,
        code: WarningCode,
        severity: Severity,
        workspace_id: WorkspaceId,
        subject: String,
        message: String,
    ) -> Self {
        Self {
            id,
            code,
            severity,
            workspace_id,
            project_id: None,
            file_path: None,
            source_location: None,
            subject,
            message,
            adapter_id: None,
            evidence: Vec::new(),
            context: MetadataMap::new(),
        }
    }

    /// Set project ID.
    #[allow(dead_code, reason = "api")]
    pub fn with_project(mut self, project_id: ProjectId) -> Self {
        self.project_id = Some(project_id);
        self
    }

    /// Set file path.
    ///
    /// The identity is not re-derived: the warning keeps the id it was given. A
    /// caller whose identity inputs include the path derives a fresh id with
    /// `architecture_ir::identity::warning_id` and constructs a new warning.
    pub fn with_file_path(mut self, file_path: String) -> Self {
        self.file_path = Some(file_path);
        self
    }

    /// Set source location.
    ///
    /// Like [`with_file_path`](Self::with_file_path), the given identity is kept.
    #[allow(dead_code, reason = "api")]
    pub fn with_source_location(mut self, location: SourceLocation) -> Self {
        self.source_location = Some(location);
        self
    }

    /// Set adapter ID.
    #[allow(dead_code, reason = "api")]
    pub fn with_adapter(mut self, adapter_id: String) -> Self {
        self.adapter_id = Some(adapter_id);
        self
    }

    /// Add evidence.
    #[allow(dead_code, reason = "api")]
    pub fn with_evidence(mut self, evidence: EvidenceRef) -> Self {
        self.evidence.push(evidence);
        self
    }

    /// Add context.
    #[allow(dead_code, reason = "api")]
    pub fn with_context(mut self, key: String, value: MetadataValue) -> Self {
        self.context.insert(key, value);
        self
    }
}

/// Collection of warnings with deterministic ordering.
///
/// `PartialEq` and not `Eq`: a warning's `context` reaches `MetadataValue::Float`,
/// and `f64` is not `Eq`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WarningCollection {
    warnings: Vec<AnalysisWarning>,
}

impl WarningCollection {
    #[allow(dead_code, reason = "api")]
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(dead_code, reason = "api")]
    pub fn add(&mut self, warning: AnalysisWarning) {
        self.warnings.push(warning);
        self.sort();
    }

    #[allow(dead_code, reason = "api")]
    pub fn extend(&mut self, warnings: Vec<AnalysisWarning>) {
        self.warnings.extend(warnings);
        self.sort();
    }

    #[allow(dead_code, reason = "api")]
    fn sort(&mut self) {
        self.warnings.sort_by(|a, b| a.id.0.cmp(&b.id.0));
    }

    #[allow(dead_code, reason = "api")]
    pub fn iter(&self) -> std::slice::Iter<'_, AnalysisWarning> {
        self.warnings.iter()
    }

    #[allow(dead_code, reason = "api")]
    pub fn len(&self) -> usize {
        self.warnings.len()
    }

    #[allow(dead_code, reason = "api")]
    pub fn is_empty(&self) -> bool {
        self.warnings.is_empty()
    }

    #[allow(dead_code, reason = "api")]
    pub fn by_severity(&self, severity: Severity) -> Vec<&AnalysisWarning> {
        self.warnings
            .iter()
            .filter(|w| w.severity == severity)
            .collect()
    }

    #[allow(dead_code, reason = "api")]
    pub fn by_code(&self, code: WarningCode) -> Vec<&AnalysisWarning> {
        self.warnings.iter().filter(|w| w.code == code).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canonical identities below are the strings
    /// `architecture_ir::identity::warning_id` produces for these contents; this
    /// crate only stores what it is given, so the tests pass identities literally.
    const BASE_IDENTITY: &str = "v1|14:file_too_large|0:|0:|7:subject|7:message";
    const PATH_IDENTITY: &str = "v1|14:file_too_large|11:src/main.rs|0:|7:subject|7:message";

    fn warning(id: &str, subject: &str, message: &str) -> AnalysisWarning {
        AnalysisWarning::new(
            WarningId(id.to_string()),
            WarningCode::FileTooLarge,
            Severity::Warning,
            WorkspaceId::new("/workspace".to_string()),
            subject.to_string(),
            message.to_string(),
        )
    }

    /// Identity is the caller's input: mutating identity-bearing content never
    /// re-derives it behind the caller's back, so a warning keeps the id it was
    /// given and a caller that wants the identity of the new content derives it
    /// explicitly and constructs a new warning.
    #[test]
    fn test_mutating_identity_bearing_content_keeps_the_given_id() {
        let base = warning(BASE_IDENTITY, "subject", "message");
        let mutated = base.clone().with_file_path("src/main.rs".to_string());
        let located = base.clone().with_source_location(SourceLocation {
            file_path: "src/main.rs".to_string(),
            start_line: 5,
            start_column: 0,
            end_line: 5,
            end_column: 10,
        });

        assert_eq!(
            mutated.id, base.id,
            "with_file_path must keep the given identity, not re-derive it"
        );
        assert_eq!(
            located.id, base.id,
            "with_source_location must keep the given identity, not re-derive it"
        );

        let rederived =
            warning(PATH_IDENTITY, "subject", "message").with_file_path("src/main.rs".to_string());

        assert_eq!(
            rederived.id.0, PATH_IDENTITY,
            "a caller that re-derives gets the identity of the new content"
        );
        assert_ne!(rederived.id, mutated.id);
        assert_ne!(rederived.id, base.id);
    }

    /// Collection order follows identity, not insertion order.
    #[test]
    fn test_warning_collection_orders_by_identity() {
        let mut inserted_forward = WarningCollection::new();
        inserted_forward.add(warning("identity-a", "subject a", "message a"));
        inserted_forward.add(warning("identity-b", "subject b", "message b"));

        let mut inserted_backward = WarningCollection::new();
        inserted_backward.add(warning("identity-b", "subject b", "message b"));
        inserted_backward.add(warning("identity-a", "subject a", "message a"));

        let forward: Vec<String> = inserted_forward
            .iter()
            .map(|warning| warning.id.0.clone())
            .collect();
        let backward: Vec<String> = inserted_backward
            .iter()
            .map(|warning| warning.id.0.clone())
            .collect();

        let mut sorted = forward.clone();
        sorted.sort();
        assert_eq!(forward, sorted);
        assert_eq!(forward, backward);
    }
}
