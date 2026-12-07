//! `architecture-domain` — the business core of the Architecture IDE.
//!
//! Responsibility: the canonical architecture graph value objects, the domain
//! identifiers, the `ArchitectureGraphRepository` business contract and the
//! domain error type. It owns business rules and nothing else: no I/O, no
//! serialisation format, no transport, no framework, and no identity derivation —
//! the canonical identity functions live in `architecture-ir`, which derives them
//! from primitives-only inputs and returns raw digests this crate wraps through its
//! `from_bytes` seam.
//!
//! Permitted dependency direction: **no workspace crate**, and no edge to
//! `architecture-ir` in either direction (DR-001; log entry L7). The permitted
//! third-party surface is `serde` (with `derive`, the recorded DR-004 exception) —
//! the crate has exactly one normal dependency. `serde_json` is a dev-dependency
//! only, for the tests that round-trip a [`Timestamp`] through a real JSON
//! implementation, so it is absent from the runtime manifest and from the
//! dependency graph a consumer of this crate compiles against. Domain metadata is
//! [`MetadataMap`], a typed, key-ordered, versioned model; converting it to JSON is
//! a frontier concern owned by `architecture-models`. The crate holds no clock and
//! no formatter — [`Timestamp`] is a plain millisecond count, every instant a value
//! carries (a workspace's, a session's, a snapshot's) is an input read at the
//! boundary, and reading or rendering one is a boundary concern. It also invents no
//! session identity: a session is an event, so the boundary generates its unique
//! string. The crate must never depend on
//! `architecture-models`, `architecture-application`,
//! `architecture-infrastructure`, `architecture-transport-grpc` or the desktop
//! host, nor on `tauri`, `petgraph`, `prost`, `tonic`, `rayon` or `ron`.

//! Domain layer - core business logic independent of infrastructure.
//!
//! This layer contains the canonical domain models, entities, value objects,
//! and domain services. It has no dependencies on Tauri, Tree-sitter,
//! SQLite, React Flow, or any specific infrastructure.

pub mod architecture;
pub mod metadata;
pub mod project;
pub mod time;
pub mod workspace;

// Re-export core domain types
#[allow(unused_imports, reason = "public API exports for downstream consumers")]
pub use architecture::{
    AbstractionLevel, AnalysisWarning, ArchitectureEdge, ArchitectureGraph,
    ArchitectureGraphRepository, ArchitectureNode, CancellationToken, EdgeId, EdgeKind, EdgeWrite,
    EvidenceKind, EvidenceRef, GraphBatch, GraphCounts, GraphDiff, GraphElement, GraphHandle,
    GraphIssue, GraphProjection, GraphRepositoryError, GraphVerification, IdParseError,
    IndexingConfig, IndexingProgress, IndexingSession, IndexingStatus, NodeAttributes, NodeId,
    NodeKind, NodeWrite, PackageId, ProjectId, Projection, ResolutionStatus, SessionId,
    SessionResult, Severity, SnapshotFileEntry, SnapshotId, SnapshotVerification, SourceLocation,
    SourceSnapshot, ValidatedSnapshot, Viewpoint, WarningCode, WarningCollection, WarningId,
    WorkspaceId,
};

#[allow(unused_imports, reason = "public API exports for downstream consumers")]
pub use workspace::{
    DEFAULT_ARCHIDE_IGNORE, FileClassification, GlobalConfig, IgnoreConfig, ProjectRef, Workspace,
};

#[allow(unused_imports, reason = "public API exports for downstream consumers")]
pub use metadata::{
    FiniteFloat, METADATA_SCHEMA_VERSION, MetadataError, MetadataMap, MetadataValue,
};

#[allow(unused_imports, reason = "public API exports for downstream consumers")]
pub use time::Timestamp;

#[allow(unused_imports, reason = "public API exports for downstream consumers")]
pub use project::{
    DependencyKind, ManifestAdapter, ManifestInputs, ManifestRegistry, Package, PackageDependency,
    Project, ProjectKind,
};
