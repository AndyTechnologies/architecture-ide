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
        let id = WarningId::new(&format!("{:?}", code).to_lowercase(), None, None);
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

    /// Set project ID.
    #[allow(dead_code, reason = "api")]
    pub fn with_project(mut self, project_id: ProjectId) -> Self {
        self.project_id = Some(project_id);
        self
    }

    /// Set file path.
    #[allow(dead_code, reason = "api")]
    pub fn with_file_path(mut self, file_path: String) -> Self {
        self.file_path = Some(file_path);
        self
    }

    /// Set source location.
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
