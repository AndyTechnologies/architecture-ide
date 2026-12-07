//! Architecture domain - canonical models for architecture analysis.
//!
//! This module contains the core domain types that are independent of
//! Tauri, Tree-sitter, React Flow, SQLite, and any particular renderer.
//!
//! All types in this module are public API for downstream consumers (application,
//! infrastructure, commands). dead_code is allowed because these types are
//! intended to be used by downstream crates, not within this crate itself.
#![allow(dead_code, reason = "public API domain layer")]

pub mod edge;
pub mod graph;
pub mod graph_repository;
pub mod identifiers;
pub mod node;
pub mod session;
pub mod snapshot;
pub mod warnings;

// Re-export commonly used types
pub use edge::{ArchitectureEdge, EdgeKind, ResolutionStatus};
pub use graph::{ArchitectureGraph, GraphIssue, GraphProjection, GraphVerification};
pub use graph_repository::{
    ArchitectureGraphRepository, EdgeWrite, GraphBatch, GraphCounts, GraphDiff, GraphElement,
    GraphHandle, GraphRepositoryError, NodeWrite,
};
pub use identifiers::{
    EdgeId, IdParseError, NodeId, PackageId, ProjectId, SessionId, SnapshotId, WarningId,
    WorkspaceId,
};
pub use node::{
    AbstractionLevel, ArchitectureNode, EvidenceKind, EvidenceRef, NodeAttributes, NodeKind,
    Projection, SourceLocation, Viewpoint,
};
pub use session::{
    CancellationToken, IndexingConfig, IndexingProgress, IndexingSession, IndexingStatus,
    SessionResult,
};
pub use snapshot::{SnapshotFileEntry, SnapshotVerification, SourceSnapshot, ValidatedSnapshot};
pub use warnings::{AnalysisWarning, Severity, WarningCode, WarningCollection};
