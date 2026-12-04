//! Architecture edge definitions.
//!
//! Edges represent directed, typed relationships between architecture nodes.
//! Their direction and semantics must be documented per edge kind and remain
//! consistent in all projections.

use crate::domain::architecture::identifiers::{EdgeId, NodeId};
use serde::{Deserialize, Serialize};

/// Kind of architecture edge (relationship).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// Physical or logical containment: container -> contained.
    Contains,
    /// Source-level import/reference: importer -> imported.
    Imports,
    /// Normalized architectural dependency: consumer -> provider.
    DependsOn,
    /// Call relationship: caller -> callee (future).
    Calls,
    /// Implementation: implementing type -> implemented interface/trait (future).
    Implements,
    /// Inheritance/extension: derived -> base (future).
    Extends,
}

impl EdgeKind {
    /// Returns true if this edge kind is part of MVP.
    pub fn is_mvp(&self) -> bool {
        matches!(
            self,
            EdgeKind::Contains | EdgeKind::Imports | EdgeKind::DependsOn
        )
    }

    /// Returns the direction description.
    pub fn direction_description(&self) -> &'static str {
        match self {
            EdgeKind::Contains => "container → contained",
            EdgeKind::Imports => "importing → imported",
            EdgeKind::DependsOn => "consumer → provider",
            EdgeKind::Calls => "caller → callee",
            EdgeKind::Implements => "implementing → implemented",
            EdgeKind::Extends => "derived → base",
        }
    }

    /// Returns the viewpoints this edge can appear in.
    pub fn viewpoints(&self) -> Vec<super::node::Viewpoint> {
        match self {
            EdgeKind::Contains => vec![
                super::node::Viewpoint::Physical,
                super::node::Viewpoint::Logical,
            ],
            EdgeKind::Imports => vec![super::node::Viewpoint::Logical],
            EdgeKind::DependsOn => vec![super::node::Viewpoint::Logical],
            EdgeKind::Calls => vec![super::node::Viewpoint::Logical],
            EdgeKind::Implements => vec![super::node::Viewpoint::Logical],
            EdgeKind::Extends => vec![super::node::Viewpoint::Logical],
        }
    }
}

/// Resolution status of an edge target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionStatus {
    /// Target is mapped to a known internal node.
    Resolved,
    /// Target is mapped to a known external package/dependency.
    External,
    /// Source reference exists, but target cannot be determined.
    Unresolved,
    /// Multiple candidate targets remain.
    Ambiguous,
    /// Syntax/resolution mechanism is outside adapter capability.
    Unsupported,
}

impl ResolutionStatus {
    pub fn is_confirmed(&self) -> bool {
        matches!(
            self,
            ResolutionStatus::Resolved | ResolutionStatus::External
        )
    }
}

/// Canonical architecture edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchitectureEdge {
    /// Deterministic identifier derived from source, target, and kind.
    pub id: EdgeId,
    /// Source node.
    pub source: NodeId,
    /// Target node.
    pub target: NodeId,
    /// Kind of relationship.
    pub kind: EdgeKind,
    /// Resolution status of the target.
    pub resolution: ResolutionStatus,
    /// Kind of evidence supporting this edge.
    pub evidence_kind: super::node::EvidenceKind,
    /// Source location of the evidence.
    pub source_location: Option<super::node::SourceLocation>,
    /// Evidence references for traceability.
    pub provenance: Vec<super::node::EvidenceRef>,
}

impl ArchitectureEdge {
    /// Create a new edge.
    pub fn new(
        source: NodeId,
        target: NodeId,
        kind: EdgeKind,
        resolution: ResolutionStatus,
        evidence_kind: super::node::EvidenceKind,
        source_location: Option<super::node::SourceLocation>,
    ) -> Self {
        let id = EdgeId::from_parts(source, target, &format!("{:?}", kind).to_lowercase());
        Self {
            id,
            source,
            target,
            kind,
            resolution,
            evidence_kind,
            source_location,
            provenance: Vec::new(),
        }
    }

    /// Create a confirmed resolved edge.
    pub fn resolved(
        source: NodeId,
        target: NodeId,
        kind: EdgeKind,
        evidence_kind: super::node::EvidenceKind,
        source_location: Option<super::node::SourceLocation>,
    ) -> Self {
        Self::new(
            source,
            target,
            kind,
            ResolutionStatus::Resolved,
            evidence_kind,
            source_location,
        )
    }

    /// Create an external dependency edge.
    pub fn external(
        source: NodeId,
        target: NodeId,
        kind: EdgeKind,
        evidence_kind: super::node::EvidenceKind,
        source_location: Option<super::node::SourceLocation>,
    ) -> Self {
        Self::new(
            source,
            target,
            kind,
            ResolutionStatus::External,
            evidence_kind,
            source_location,
        )
    }

    /// Create an unresolved edge (becomes a warning).
    pub fn unresolved(
        source: NodeId,
        target: NodeId,
        kind: EdgeKind,
        evidence_kind: super::node::EvidenceKind,
        source_location: Option<super::node::SourceLocation>,
    ) -> Self {
        Self::new(
            source,
            target,
            kind,
            ResolutionStatus::Unresolved,
            evidence_kind,
            source_location,
        )
    }

    /// Check if this edge is rendered in the given projection.
    pub fn is_rendered_in(&self, projection: super::node::Projection) -> bool {
        self.kind.viewpoints().contains(&projection.viewpoint)
    }

    /// Add evidence reference.
    pub fn add_evidence(&mut self, evidence: super::node::EvidenceRef) {
        self.provenance.push(evidence);
    }
}
