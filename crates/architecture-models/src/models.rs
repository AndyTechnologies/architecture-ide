//! The data-transfer objects that carry domain values across a boundary.
//!
//! Moved here verbatim from `src-tauri/src/models/mod.rs` in F1 slice 1.3: same
//! item names, same field names, same serde attributes and the same wire shapes.
//! Each DTO presents one domain type at the frontier and converts through `From`
//! in one direction and `From<Dto>` back where a caller needs to reconstruct the
//! domain value. No business rule lives here, and no DTO becomes the internal
//! model: the domain type stays the source of truth.
//!
//! **The statistics scaffold did not move.** `StatisticsSummaryDTO` and
//! `from_core` belong to the `calculate_statistics` demo, which decision D3 keeps
//! in the desktop host as scaffolding until F9 deletes it, so it must not become
//! product API; it lives in the host's `legacy_statistics` module instead.
//!
//! The domain owns the metadata model and this crate owns its JSON frontier (see
//! [`crate::metadata`]), but no DTO here needs that conversion: the metadata field
//! a DTO carries is a [`MetadataMap`], whose canonical encoding is already a plain
//! JSON object, so wrapping it through `serde_json::Value` would change nothing.

use architecture_domain::{
    AnalysisWarning, FileClassification, IndexingConfig, IndexingProgress, IndexingSession,
    IndexingStatus, MetadataMap, ProjectKind, SessionId, Severity, WarningCode, Workspace,
    WorkspaceId,
};
use serde::{Deserialize, Serialize};

/// DTO for WorkspaceId
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceIdDTO(pub String);

impl From<WorkspaceId> for WorkspaceIdDTO {
    fn from(id: WorkspaceId) -> Self {
        Self(id.0)
    }
}

impl From<WorkspaceIdDTO> for WorkspaceId {
    fn from(dto: WorkspaceIdDTO) -> Self {
        WorkspaceId(dto.0)
    }
}

/// DTO for SessionId
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionIdDTO(pub String);

impl From<SessionId> for SessionIdDTO {
    fn from(id: SessionId) -> Self {
        Self(id.0)
    }
}

impl From<SessionIdDTO> for SessionId {
    fn from(dto: SessionIdDTO) -> Self {
        SessionId(dto.0)
    }
}

/// DTO for Workspace
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDTO {
    pub id: WorkspaceIdDTO,
    pub root_path: String,
    pub name: String,
    pub is_active: bool,
    pub projects: Vec<ProjectRefDTO>,
    pub ignore_config: IgnoreConfigDTO,
    pub created_at: String,
    pub last_indexed_at: Option<String>,
}

impl From<Workspace> for WorkspaceDTO {
    fn from(w: Workspace) -> Self {
        Self {
            id: WorkspaceIdDTO(w.id.0),
            root_path: w.root_path.to_string_lossy().to_string(),
            name: w.name,
            is_active: w.is_active,
            projects: w.projects.into_iter().map(ProjectRefDTO::from).collect(),
            ignore_config: IgnoreConfigDTO::from(w.ignore_config),
            created_at: rfc3339(w.created_at),
            last_indexed_at: w.last_indexed_at.map(rfc3339),
        }
    }
}

/// Render a domain instant as the human-readable RFC3339 form the DTO exposes.
///
/// Formatting is a boundary concern, so `chrono` lives here and not in the
/// domain. Precision is millisecond, which is exactly the precision the domain
/// stores; the calendar cannot represent a value no wall clock produces, so such
/// a value renders as the epoch instead of panicking inside a DTO conversion.
fn rfc3339(timestamp: architecture_domain::Timestamp) -> String {
    i64::try_from(timestamp.as_millis())
        .ok()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .unwrap_or(chrono::DateTime::UNIX_EPOCH)
        .to_rfc3339()
}

/// DTO for ProjectRef
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRefDTO {
    pub id: String,
    pub name: String,
    pub manifest_path: String,
}

impl From<architecture_domain::ProjectRef> for ProjectRefDTO {
    fn from(p: architecture_domain::ProjectRef) -> Self {
        Self {
            id: p.id.0,
            name: p.name,
            manifest_path: p.manifest_path,
        }
    }
}

/// DTO for IgnoreConfig
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreConfigDTO {
    pub use_gitignore: bool,
    pub use_ignore: bool,
    pub use_archide_ignore: bool,
    pub custom_patterns: Vec<String>,
}

impl From<architecture_domain::workspace::IgnoreConfig> for IgnoreConfigDTO {
    fn from(c: architecture_domain::workspace::IgnoreConfig) -> Self {
        Self {
            use_gitignore: c.use_gitignore,
            use_ignore: c.use_ignore,
            use_archide_ignore: c.use_archide_ignore,
            custom_patterns: c.custom_patterns,
        }
    }
}

/// DTO for IndexingConfig
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexingConfigDTO {
    pub max_file_size: usize,
    pub follow_symlinks: bool,
    pub incremental_parsing: bool,
    pub worker_threads: usize,
    pub custom_ignore_patterns: Vec<String>,
    /// Typed, key-ordered language metadata.
    ///
    /// The domain type crosses the IPC boundary as it is: its canonical encoding is
    /// a plain JSON object, so the wire shape is the one this DTO had before, but
    /// the key order is the domain's defined order and the values are typed. No
    /// conversion runs here because none is needed; the JSON frontier conversion
    /// for callers that need a bare `serde_json::Value` lives in
    /// `architecture_models::metadata`.
    pub language_config: MetadataMap,
}

impl From<IndexingConfig> for IndexingConfigDTO {
    fn from(c: IndexingConfig) -> Self {
        Self {
            max_file_size: c.max_file_size,
            follow_symlinks: c.follow_symlinks,
            incremental_parsing: c.incremental_parsing,
            worker_threads: c.worker_threads,
            custom_ignore_patterns: c.custom_ignore_patterns,
            language_config: c.language_config,
        }
    }
}

impl From<IndexingConfigDTO> for IndexingConfig {
    fn from(dto: IndexingConfigDTO) -> Self {
        Self {
            max_file_size: dto.max_file_size,
            follow_symlinks: dto.follow_symlinks,
            incremental_parsing: dto.incremental_parsing,
            worker_threads: dto.worker_threads,
            custom_ignore_patterns: dto.custom_ignore_patterns,
            language_config: dto.language_config,
        }
    }
}

/// DTO for IndexingProgress
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexingProgressDTO {
    pub status: IndexingStatusDTO,
    pub total_files: usize,
    pub processed_files: usize,
    pub current_file: Option<String>,
    pub message: Option<String>,
    pub eta: Option<u64>, // milliseconds
    pub warning_count: usize,
    pub error_count: usize,
}

impl From<IndexingProgress> for IndexingProgressDTO {
    fn from(p: IndexingProgress) -> Self {
        Self {
            status: IndexingStatusDTO::from(p.status),
            total_files: p.total_files,
            processed_files: p.processed_files,
            current_file: p.current_file,
            message: p.message,
            eta: p.eta.map(|d| d.as_millis() as u64),
            warning_count: p.warning_count,
            error_count: p.error_count,
        }
    }
}

/// DTO for IndexingStatus
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndexingStatusDTO {
    Pending,
    Discovering,
    Hashing,
    Parsing,
    Extracting,
    Resolving,
    BuildingGraph,
    Verifying,
    Completed,
    Cancelled,
    Failed,
}

impl From<IndexingStatus> for IndexingStatusDTO {
    fn from(s: IndexingStatus) -> Self {
        match s {
            IndexingStatus::Pending => IndexingStatusDTO::Pending,
            IndexingStatus::Discovering => IndexingStatusDTO::Discovering,
            IndexingStatus::Hashing => IndexingStatusDTO::Hashing,
            IndexingStatus::Parsing => IndexingStatusDTO::Parsing,
            IndexingStatus::Extracting => IndexingStatusDTO::Extracting,
            IndexingStatus::Resolving => IndexingStatusDTO::Resolving,
            IndexingStatus::BuildingGraph => IndexingStatusDTO::BuildingGraph,
            IndexingStatus::Verifying => IndexingStatusDTO::Verifying,
            IndexingStatus::Completed => IndexingStatusDTO::Completed,
            IndexingStatus::Cancelled => IndexingStatusDTO::Cancelled,
            IndexingStatus::Failed => IndexingStatusDTO::Failed,
        }
    }
}

/// DTO for AnalysisWarning
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisWarningDTO {
    pub id: String,
    pub code: WarningCodeDTO,
    pub subject: String,
    pub message: String,
    pub severity: SeverityDTO,
    pub workspace_id: Option<String>,
    pub project_id: Option<String>,
    pub file_path: Option<String>,
    pub adapter_id: Option<String>,
}

impl From<AnalysisWarning> for AnalysisWarningDTO {
    fn from(w: AnalysisWarning) -> Self {
        Self {
            id: w.id.0,
            code: WarningCodeDTO::from(w.code),
            subject: w.subject,
            message: w.message,
            severity: SeverityDTO::from(w.severity),
            workspace_id: Some(w.workspace_id.0),
            project_id: w.project_id.map(|id| id.0),
            file_path: w.file_path,
            adapter_id: w.adapter_id,
        }
    }
}

/// DTO for WarningCode
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningCodeDTO {
    UnresolvedImport,
    AmbiguousImport,
    UnsupportedImportSyntax,
    ManifestConflict,
    MissingManifest,
    MalformedManifest,
    SnapshotInvalidated,
    SnapshotConsistencyFailure,
    FileTooLarge,
    FileUnreadable,
    BinaryFileSkipped,
    SymlinkNotFollowed,
    ExcludedByIgnoreRule,
    MalformedSource,
    ParserError,
    UnsupportedLanguageFeature,
    InternalError,
    NotSupported,
}

impl From<WarningCode> for WarningCodeDTO {
    fn from(w: WarningCode) -> Self {
        match w {
            WarningCode::UnresolvedImport => WarningCodeDTO::UnresolvedImport,
            WarningCode::AmbiguousImport => WarningCodeDTO::AmbiguousImport,
            WarningCode::UnsupportedImportSyntax => WarningCodeDTO::UnsupportedImportSyntax,
            WarningCode::ManifestConflict => WarningCodeDTO::ManifestConflict,
            WarningCode::MissingManifest => WarningCodeDTO::MissingManifest,
            WarningCode::MalformedManifest => WarningCodeDTO::MalformedManifest,
            WarningCode::SnapshotInvalidated => WarningCodeDTO::SnapshotInvalidated,
            WarningCode::SnapshotConsistencyFailure => WarningCodeDTO::SnapshotConsistencyFailure,
            WarningCode::FileTooLarge => WarningCodeDTO::FileTooLarge,
            WarningCode::FileUnreadable => WarningCodeDTO::FileUnreadable,
            WarningCode::BinaryFileSkipped => WarningCodeDTO::BinaryFileSkipped,
            WarningCode::SymlinkNotFollowed => WarningCodeDTO::SymlinkNotFollowed,
            WarningCode::ExcludedByIgnoreRule => WarningCodeDTO::ExcludedByIgnoreRule,
            WarningCode::MalformedSource => WarningCodeDTO::MalformedSource,
            WarningCode::ParserError => WarningCodeDTO::ParserError,
            WarningCode::UnsupportedLanguageFeature => WarningCodeDTO::UnsupportedLanguageFeature,
            WarningCode::InternalError => WarningCodeDTO::InternalError,
            WarningCode::NotSupported => WarningCodeDTO::NotSupported,
        }
    }
}

/// DTO for Severity
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeverityDTO {
    Info,
    Warning,
    Error,
}

impl From<Severity> for SeverityDTO {
    fn from(s: Severity) -> Self {
        match s {
            Severity::Info => SeverityDTO::Info,
            Severity::Warning => SeverityDTO::Warning,
            Severity::Error => SeverityDTO::Error,
        }
    }
}

/// DTO for IndexingSession
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexingSessionDTO {
    pub id: SessionIdDTO,
    pub workspace_id: WorkspaceIdDTO,
    pub config: IndexingConfigDTO,
    pub progress: IndexingProgressDTO,
    pub warnings: Vec<AnalysisWarningDTO>,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub snapshot_id: Option<String>,
}

impl From<IndexingSession> for IndexingSessionDTO {
    fn from(s: IndexingSession) -> Self {
        Self {
            id: SessionIdDTO(s.id.0),
            workspace_id: WorkspaceIdDTO(s.workspace_id.0),
            config: IndexingConfigDTO::from(s.config),
            progress: IndexingProgressDTO::from(s.progress),
            warnings: s
                .warnings
                .iter()
                .cloned()
                .map(AnalysisWarningDTO::from)
                .collect(),
            // The instant is a plain millisecond count in the domain, and the DTO
            // keeps the decimal string of that count it has always carried.
            started_at: s.started_at.as_millis().to_string(),
            completed_at: s
                .completed_at
                .map(|instant| instant.as_millis().to_string()),
            snapshot_id: s.snapshot_id.map(|id| id.hex()),
        }
    }
}

/// DTO for the manifest inputs a project declares.
///
/// Declarations only: patterns and paths are reported verbatim and are never
/// expanded or resolved before they reach the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(
    dead_code,
    reason = "project manifest facts are user-facing once IPC returns full projects"
)]
pub struct ManifestInputsDTO {
    pub workspace_patterns: Vec<String>,
    pub extends: Vec<String>,
    pub references: Vec<String>,
    pub base_url: Option<String>,
    pub path_aliases: Vec<String>,
}

impl From<architecture_domain::ManifestInputs> for ManifestInputsDTO {
    fn from(inputs: architecture_domain::ManifestInputs) -> Self {
        Self {
            workspace_patterns: inputs.workspace_patterns,
            extends: inputs.extends,
            references: inputs.references,
            base_url: inputs.base_url,
            path_aliases: inputs.path_aliases,
        }
    }
}

/// DTO for ProjectKind
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum ProjectKindDTO {
    CargoWorkspace,
    CargoPackage,
    NpmPackage,
    PnpmWorkspace,
    YarnWorkspace,
    TypeScriptProject,
    Inferred,
}

impl From<ProjectKind> for ProjectKindDTO {
    fn from(p: ProjectKind) -> Self {
        match p {
            ProjectKind::CargoWorkspace => ProjectKindDTO::CargoWorkspace,
            ProjectKind::CargoPackage => ProjectKindDTO::CargoPackage,
            ProjectKind::NpmPackage => ProjectKindDTO::NpmPackage,
            ProjectKind::PnpmWorkspace => ProjectKindDTO::PnpmWorkspace,
            ProjectKind::YarnWorkspace => ProjectKindDTO::YarnWorkspace,
            ProjectKind::TypeScriptProject => ProjectKindDTO::TypeScriptProject,
            ProjectKind::Inferred => ProjectKindDTO::Inferred,
        }
    }
}

/// DTO for FileClassification
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum FileClassificationDTO {
    SourceCode,
    Manifest,
    ProjectConfiguration,
    IgnoreConfiguration,
    OtherText,
    Binary,
    Unsupported,
    Oversized,
    Unreadable,
}

impl From<FileClassification> for FileClassificationDTO {
    fn from(f: FileClassification) -> Self {
        match f {
            FileClassification::SourceCode => FileClassificationDTO::SourceCode,
            FileClassification::Manifest => FileClassificationDTO::Manifest,
            FileClassification::ProjectConfiguration => FileClassificationDTO::ProjectConfiguration,
            FileClassification::IgnoreConfiguration => FileClassificationDTO::IgnoreConfiguration,
            FileClassification::OtherText => FileClassificationDTO::OtherText,
            FileClassification::Binary => FileClassificationDTO::Binary,
            FileClassification::Unsupported => FileClassificationDTO::Unsupported,
            FileClassification::Oversized => FileClassificationDTO::Oversized,
            FileClassification::Unreadable => FileClassificationDTO::Unreadable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use architecture_domain::WarningId;
    use architecture_ir::identity::WarningIdentity;

    #[test]
    fn test_workspace_id_dto() {
        let id = WorkspaceId("test-path".to_string());
        let dto: WorkspaceIdDTO = id.clone().into();
        let back: WorkspaceId = dto.into();
        assert_eq!(id, back);
    }

    #[test]
    fn test_session_id_dto() {
        let id = SessionId::from_string("sess-18eecc2ffbfe6a1d-0".to_string());
        let dto: SessionIdDTO = id.clone().into();
        let back: SessionId = dto.into();
        assert_eq!(id, back);
    }

    /// The session DTO still carries the instants as the decimal string of the
    /// millisecond count, exactly as it did when the domain field was a
    /// `SystemTime`, and a session that has not transitioned still carries no
    /// completion instant.
    #[test]
    fn test_indexing_session_dto_keeps_the_millisecond_string_form() {
        let mut session = IndexingSession::new(
            SessionId::from_string("sess-18eecc2ffbfe6a1d-0".to_string()),
            WorkspaceId::new("/workspace".to_string()),
            IndexingConfig::default(),
            architecture_domain::Timestamp::from_millis(1_700_000_000_123),
        );

        assert_eq!(
            IndexingSessionDTO::from(session.clone()).started_at,
            "1700000000123"
        );
        assert_eq!(IndexingSessionDTO::from(session.clone()).completed_at, None);

        session.complete(
            architecture_domain::SnapshotId::from_bytes([0x5a; 32]),
            architecture_domain::Timestamp::from_millis(1_700_000_006_456),
        );

        let dto = IndexingSessionDTO::from(session);
        assert_eq!(dto.started_at, "1700000000123");
        assert_eq!(dto.completed_at, Some("1700000006456".to_string()));
    }

    #[test]
    fn test_indexing_session_dto_carries_sorted_warnings() {
        let mut session = IndexingSession::new(
            SessionId::from_string("sess-18eecc2ffbfe6a1d-0".to_string()),
            WorkspaceId::new("/workspace".to_string()),
            IndexingConfig::default(),
            architecture_domain::Timestamp::from_millis(1_700_000_000_000),
        );
        let warning = |workspace_id: &WorkspaceId, subject: &str, message: &str| {
            AnalysisWarning::new(
                WarningId(architecture_ir::identity::warning_id(&WarningIdentity {
                    code: WarningCode::FileTooLarge.as_str(),
                    file_path: None,
                    location: None,
                    subject,
                    message,
                })),
                WarningCode::FileTooLarge,
                Severity::Warning,
                workspace_id.clone(),
                subject.to_string(),
                message.to_string(),
            )
        };
        let workspace_id = session.workspace_id.clone();
        session.add_warning(warning(&workspace_id, "subject b", "message b"));
        session.add_warning(warning(&workspace_id, "subject a", "message a"));

        let dto = IndexingSessionDTO::from(session);

        assert_eq!(dto.warnings.len(), 2);
        let ids: Vec<&String> = dto.warnings.iter().map(|warning| &warning.id).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(
            ids, sorted,
            "session DTO warnings must be deterministically ordered"
        );
        assert_eq!(dto.progress.warning_count, 2);
    }

    #[test]
    fn test_manifest_inputs_dto_serializes_declared_facts() {
        let inputs = architecture_domain::ManifestInputs {
            workspace_patterns: vec!["packages/*".to_string(), "!packages/legacy".to_string()],
            extends: vec!["./tsconfig.base.json".to_string()],
            references: vec!["../shared".to_string()],
            base_url: Some(".".to_string()),
            path_aliases: vec!["@/*".to_string()],
        };

        let dto = ManifestInputsDTO::from(inputs);
        let json = serde_json::to_string(&dto).unwrap();

        assert!(json.contains("\"workspacePatterns\""));
        assert!(json.contains("\"pathAliases\""));
        assert!(json.contains("!packages/legacy"));
        let recovered: ManifestInputsDTO = serde_json::from_str(&json).unwrap();
        assert_eq!(recovered, dto);
    }

    #[test]
    fn test_indexing_config_dto() {
        let config = IndexingConfig::default();
        let dto: IndexingConfigDTO = config.clone().into();
        let back: IndexingConfig = dto.into();
        assert_eq!(config.max_file_size, back.max_file_size);
        assert_eq!(config.follow_symlinks, back.follow_symlinks);
    }

    /// The domain stores instants as epoch milliseconds; the DTO keeps exposing
    /// the human-readable RFC3339 form it exposed before, rendered by the same
    /// `chrono` call on the same instant.
    #[test]
    fn test_workspace_dto_renders_instants_as_rfc3339() {
        let created_at = architecture_domain::Timestamp::from_millis(1_700_000_000_123);
        let last_indexed_at = architecture_domain::Timestamp::from_millis(1_700_000_001_456);
        let workspace = Workspace {
            id: WorkspaceId::new("/workspace".to_string()),
            root_path: std::path::PathBuf::from("/workspace"),
            name: "workspace".to_string(),
            is_active: true,
            projects: Vec::new(),
            ignore_config: Default::default(),
            created_at,
            last_indexed_at: Some(last_indexed_at),
        };

        let dto = WorkspaceDTO::from(workspace.clone());

        assert_eq!(dto.created_at, "2023-11-14T22:13:20.123+00:00");
        assert_eq!(
            dto.last_indexed_at.as_deref(),
            Some("2023-11-14T22:13:21.456+00:00")
        );
        // The rendering is chrono's RFC3339, exactly what the pre-slice DTO
        // produced for the same instant.
        let chrono_created =
            chrono::DateTime::from_timestamp_millis(i64::try_from(created_at.as_millis()).unwrap())
                .unwrap();
        assert_eq!(dto.created_at, chrono_created.to_rfc3339());

        let never_indexed = Workspace {
            last_indexed_at: None,
            ..workspace
        };
        assert_eq!(WorkspaceDTO::from(never_indexed).last_indexed_at, None);
    }
}
