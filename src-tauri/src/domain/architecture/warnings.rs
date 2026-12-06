//! Analysis warnings and diagnostics.

use crate::domain::architecture::identifiers::{ProjectId, WarningId, WorkspaceId};
use crate::domain::architecture::node::{EvidenceRef, SourceLocation};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
    /// Additional context data.
    #[serde(default)]
    pub context: HashMap<String, serde_json::Value>,
}

impl AnalysisWarning {
    /// Create a new warning.
    #[allow(dead_code, reason = "api")]
    pub fn new(
        code: WarningCode,
        severity: Severity,
        workspace_id: WorkspaceId,
        subject: String,
        message: String,
    ) -> Self {
        let id = WarningId::from_content(
            code.as_str(),
            None,
            None,
            subject.as_str(),
            message.as_str(),
        );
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
            context: HashMap::new(),
        }
    }

    /// Deterministic identity for the current content of this warning.
    fn compute_id(&self) -> WarningId {
        let location = self
            .source_location
            .as_ref()
            .map(|location| (location.start_line, location.start_column));
        WarningId::from_content(
            self.code.as_str(),
            self.file_path.as_deref(),
            location,
            &self.subject,
            &self.message,
        )
    }

    /// Re-derive the identity after the warning content changed, so `id` always
    /// names the content it belongs to.
    fn refresh_id(&mut self) {
        self.id = self.compute_id();
    }

    /// Set project ID.
    #[allow(dead_code, reason = "api")]
    pub fn with_project(mut self, project_id: ProjectId) -> Self {
        self.project_id = Some(project_id);
        self
    }

    /// Set file path.
    pub fn with_file_path(mut self, file_path: String) -> Self {
        self.file_path = Some(file_path);
        self.refresh_id();
        self
    }

    /// Set source location.
    #[allow(dead_code, reason = "api")]
    pub fn with_source_location(mut self, location: SourceLocation) -> Self {
        self.source_location = Some(location);
        self.refresh_id();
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
    pub fn with_context(mut self, key: String, value: serde_json::Value) -> Self {
        self.context.insert(key, value);
        self
    }
}

/// Collection of warnings with deterministic ordering.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
    use crate::domain::architecture::identifiers::IDENTITY_SCHEME_VERSION;

    fn warning(subject: &str, message: &str) -> AnalysisWarning {
        AnalysisWarning::new(
            WarningCode::FileTooLarge,
            Severity::Warning,
            WorkspaceId::new("/workspace".to_string()),
            subject.to_string(),
            message.to_string(),
        )
    }

    /// Warning identity is a function of the warning's content, so two runs that
    /// produce the same diagnostic produce the same id.
    #[test]
    fn test_warning_identity_is_deterministic_from_content() {
        let first = warning(
            "File exceeds the size limit",
            "file size 20 exceeds the limit of 10 bytes",
        );
        let second = warning(
            "File exceeds the size limit",
            "file size 20 exceeds the limit of 10 bytes",
        );

        assert_eq!(first.id, second.id);
        assert_eq!(first.id.0, second.id.0);

        // Unrelated warnings built in between must not influence the result either:
        // no counter, clock or other process state may leak into the identity.
        for index in 0..64 {
            let _ = warning("noise", &format!("unrelated message {}", index));
        }
        let third = warning(
            "File exceeds the size limit",
            "file size 20 exceeds the limit of 10 bytes",
        );
        assert_eq!(first.id, third.id);
    }

    /// The identity is the version marker plus five length-prefixed parts and
    /// nothing else. This pins the encoding, so a clock, counter or other
    /// incidental input creeping back into warning identity fails here instead of
    /// silently breaking determinism. Update the expected literal only together
    /// with `IDENTITY_SCHEME_VERSION`.
    #[test]
    fn test_warning_identity_is_the_canonical_content_encoding() {
        let warning = warning("subject", "message");

        assert_eq!(
            warning.id.0,
            format!(
                "v{}|14:file_too_large|0:|0:|7:subject|7:message",
                IDENTITY_SCHEME_VERSION
            )
        );
    }

    /// Every identity input participates: code, path, location, subject, message.
    #[test]
    fn test_warning_identity_covers_code_path_location_and_message() {
        let base = warning("subject", "message");
        let other_code = AnalysisWarning::new(
            WarningCode::FileUnreadable,
            Severity::Warning,
            base.workspace_id.clone(),
            "subject".to_string(),
            "message".to_string(),
        );
        let other_path = base.clone().with_file_path("src/main.rs".to_string());
        let other_line = other_path.clone().with_source_location(SourceLocation::new(
            "src/main.rs".to_string(),
            5,
            0,
            5,
            0,
        ));
        let other_line_start = other_path.clone().with_source_location(SourceLocation::new(
            "src/main.rs".to_string(),
            4,
            0,
            4,
            0,
        ));
        let other_subject = warning("another subject", "message");
        let other_message = warning("subject", "another message");

        assert_ne!(base.id, other_code.id);
        assert_ne!(base.id, other_path.id);
        assert_ne!(other_path.id, other_line.id);
        assert_ne!(other_line.id, other_line_start.id);
        assert_ne!(base.id, other_subject.id);
        assert_ne!(base.id, other_message.id);

        // The identity is recomputed when the content changes, never left stale.
        assert_eq!(other_path.id, other_path.clone().compute_id());
    }

    /// Identity encodes the scheme version, so a construction change can revoke
    /// previously exported identities.
    #[test]
    fn test_warning_identity_is_versioned() {
        let warning = warning("subject", "message");
        assert!(
            warning
                .id
                .0
                .starts_with(&format!("v{}", IDENTITY_SCHEME_VERSION)),
            "unexpected identity: {}",
            warning.id.0
        );
    }

    /// Collection order follows identity, not insertion order.
    #[test]
    fn test_warning_collection_orders_by_identity() {
        let mut inserted_forward = WarningCollection::new();
        inserted_forward.add(warning("subject a", "message a"));
        inserted_forward.add(warning("subject b", "message b"));

        let mut inserted_backward = WarningCollection::new();
        inserted_backward.add(warning("subject b", "message b"));
        inserted_backward.add(warning("subject a", "message a"));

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
