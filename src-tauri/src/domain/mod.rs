//! Domain layer - core business logic independent of infrastructure.
//!
//! This layer contains the canonical domain models, entities, value objects,
//! and domain services. It has no dependencies on Tauri, Tree-sitter,
//! SQLite, React Flow, or any specific infrastructure.

pub mod architecture;
pub mod project;
pub mod workspace;

// Re-export core domain types
#[allow(unused_imports, reason = "public API exports for downstream consumers")]
pub use architecture::{
    AbstractionLevel, AnalysisWarning, ArchitectureEdge, ArchitectureGraph, ArchitectureNode,
    CancellationToken, EdgeId, EdgeKind, EvidenceKind, EvidenceRef, GraphProjection,
    GraphVerification, IndexingConfig, IndexingProgress, IndexingSession, IndexingStatus,
    NodeAttributes, NodeId, NodeKind, PackageId, ProjectId, Projection, ResolutionStatus,
    SessionId, SessionResult, Severity, SnapshotFileEntry, SnapshotId, SnapshotVerification,
    SourceLocation, SourceSnapshot, ValidatedSnapshot, Viewpoint, WarningCode, WarningCollection,
    WarningId, WorkspaceId,
};

#[allow(unused_imports, reason = "public API exports for downstream consumers")]
pub use workspace::{
    DEFAULT_ARCHIDE_IGNORE, FileClassification, IgnoreConfig, ProjectRef, Workspace,
};

#[allow(unused_imports, reason = "public API exports for downstream consumers")]
pub use project::{
    DependencyKind, ManifestAdapter, ManifestInputs, ManifestRegistry, Package, PackageDependency,
    Project, ProjectKind,
};
