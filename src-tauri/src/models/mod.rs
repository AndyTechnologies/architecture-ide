use crate::core::Statistics;
use crate::domain::{
    AnalysisWarning, FileClassification, IndexingConfig, IndexingProgress, IndexingSession,
    IndexingStatus, ProjectKind, SessionId, Severity, WarningCode, Workspace, WorkspaceId,
};
use serde::{Deserialize, Serialize};
use std::time::SystemTime;

/// DTO serializable para la respuesta IPC `calculate_statistics`.
/// `#[serde(rename_all = "camelCase")]` asegura que las claves sean camelCase
/// (count, sum, mean, median, min, max, stdDev) en lugar de snake_case.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatisticsSummaryDTO {
    pub count: usize,
    pub sum: f64,
    pub mean: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
    pub std_dev: f64,
}

impl From<Statistics> for StatisticsSummaryDTO {
    fn from(s: Statistics) -> Self {
        StatisticsSummaryDTO {
            count: s.count,
            sum: s.sum,
            mean: s.mean,
            median: s.median,
            min: s.min,
            max: s.max,
            std_dev: s.std_dev,
        }
    }
}

/// Convierte un `core::Statistics` en `StatisticsSummaryDTO`.
/// La conversión no puede fallar actualmente, pero la firma permite extenderla.
pub fn from_core(stats: Statistics) -> Result<StatisticsSummaryDTO, &'static str> {
    Ok(StatisticsSummaryDTO {
        count: stats.count,
        sum: stats.sum,
        mean: stats.mean,
        median: stats.median,
        min: stats.min,
        max: stats.max,
        std_dev: stats.std_dev,
    })
}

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
            created_at: w.created_at.to_rfc3339(),
            last_indexed_at: w.last_indexed_at.map(|t| t.to_rfc3339()),
        }
    }
}

/// DTO for ProjectRef
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRefDTO {
    pub id: String,
    pub name: String,
    pub manifest_path: String,
}

impl From<crate::domain::ProjectRef> for ProjectRefDTO {
    fn from(p: crate::domain::ProjectRef) -> Self {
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

impl From<crate::domain::workspace::IgnoreConfig> for IgnoreConfigDTO {
    fn from(c: crate::domain::workspace::IgnoreConfig) -> Self {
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
    pub language_config: std::collections::HashMap<String, serde_json::Value>,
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
            started_at: s
                .started_at
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_millis()
                .to_string(),
            completed_at: s.completed_at.map(|t| {
                t.duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_millis()
                    .to_string()
            }),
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

impl From<crate::domain::ManifestInputs> for ManifestInputsDTO {
    fn from(inputs: crate::domain::ManifestInputs) -> Self {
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
    use crate::core::summarize;

    #[test]
    fn test_dto_from_core() {
        let stats = summarize(&[1.0, 2.0, 3.0]).unwrap();
        let dto = from_core(stats.clone()).unwrap();
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains("\"count\""));
        assert!(!json.contains("\"count_\""));
        let parsed: StatisticsSummaryDTO = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.count, 3);
        assert_eq!(parsed.sum, 6.0);
        assert_eq!(parsed.mean, 2.0);
        assert_eq!(parsed.median, 2.0);
        assert_eq!(parsed.min, 1.0);
        assert_eq!(parsed.max, 3.0);
        assert!((parsed.std_dev - (2.0_f64 / 3.0).sqrt()).abs() < f64::EPSILON);
    }

    #[test]
    fn test_dto_roundtrip() {
        let original = StatisticsSummaryDTO {
            count: 4,
            sum: 10.0,
            mean: 2.5,
            median: 2.5,
            min: 1.0,
            max: 4.0,
            std_dev: 1.25,
        };
        let json = serde_json::to_string(&original).unwrap();
        let recovered: StatisticsSummaryDTO = serde_json::from_str(&json).unwrap();
        assert_eq!(recovered, original);
    }

    #[test]
    fn test_workspace_id_dto() {
        let id = WorkspaceId("test-path".to_string());
        let dto: WorkspaceIdDTO = id.clone().into();
        let back: WorkspaceId = dto.into();
        assert_eq!(id, back);
    }

    #[test]
    fn test_session_id_dto() {
        let id = SessionId::new();
        let dto: SessionIdDTO = id.clone().into();
        let back: SessionId = dto.into();
        assert_eq!(id, back);
    }

    #[test]
    fn test_indexing_session_dto_carries_sorted_warnings() {
        let mut session = IndexingSession::new(
            WorkspaceId::new("/workspace".to_string()),
            IndexingConfig::default(),
        );
        let warning = |workspace_id: &WorkspaceId, subject: &str, message: &str| {
            AnalysisWarning::new(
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
        let inputs = crate::domain::ManifestInputs {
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
}
