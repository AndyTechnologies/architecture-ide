//! Architecture edge definitions.
//!
//! Edges represent directed, typed relationships between architecture nodes.
//! Their direction and semantics must be documented per edge kind and remain
//! consistent in all projections.

use crate::architecture::identifiers::{EdgeId, NodeId};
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
    /// Canonical token of this kind: the only form that enters an edge identity.
    ///
    /// The value is frozen by `test_edge_kind_canonical_tokens` and it reproduces
    /// the token the pre-relocation implementation produced with
    /// `format!("{:?}", kind).to_lowercase()`, so every existing edge digest stays
    /// byte-identical. `DependsOn` is therefore `"dependson"` and **not** the serde
    /// snake_case `"depends_on"`: passing a serialized form to the identity
    /// function would silently change every edge identity in the workspace.
    pub fn canonical_token(&self) -> &'static str {
        match self {
            EdgeKind::Contains => "contains",
            EdgeKind::Imports => "imports",
            EdgeKind::DependsOn => "dependson",
            EdgeKind::Calls => "calls",
            EdgeKind::Implements => "implements",
            EdgeKind::Extends => "extends",
        }
    }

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
    /// Create a new edge from an already-derived identity.
    ///
    /// The identity is an input and is never derived here: derive it first with
    /// `architecture_ir::identity::edge_id` over the source and target digests and
    /// [`EdgeKind::canonical_token`], because this crate has no edge to the crate
    /// that derives it (DR-001) and holds no hashing code.
    pub fn new(
        id: EdgeId,
        source: NodeId,
        target: NodeId,
        kind: EdgeKind,
        resolution: ResolutionStatus,
        evidence_kind: super::node::EvidenceKind,
        source_location: Option<super::node::SourceLocation>,
    ) -> Self {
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

    /// Create a confirmed resolved edge from an already-derived identity.
    pub fn resolved(
        id: EdgeId,
        source: NodeId,
        target: NodeId,
        kind: EdgeKind,
        evidence_kind: super::node::EvidenceKind,
        source_location: Option<super::node::SourceLocation>,
    ) -> Self {
        Self::new(
            id,
            source,
            target,
            kind,
            ResolutionStatus::Resolved,
            evidence_kind,
            source_location,
        )
    }

    /// Create an external dependency edge from an already-derived identity.
    pub fn external(
        id: EdgeId,
        source: NodeId,
        target: NodeId,
        kind: EdgeKind,
        evidence_kind: super::node::EvidenceKind,
        source_location: Option<super::node::SourceLocation>,
    ) -> Self {
        Self::new(
            id,
            source,
            target,
            kind,
            ResolutionStatus::External,
            evidence_kind,
            source_location,
        )
    }

    /// Create an unresolved edge (becomes a warning) from an already-derived identity.
    pub fn unresolved(
        id: EdgeId,
        source: NodeId,
        target: NodeId,
        kind: EdgeKind,
        evidence_kind: super::node::EvidenceKind,
        source_location: Option<super::node::SourceLocation>,
    ) -> Self {
        Self::new(
            id,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every edge kind has one explicit canonical token, and this table is the
    /// contract: the values reproduce the `Debug`-lowercase form the identity
    /// derivation used before it moved to `architecture-ir`, so renaming a variant
    /// can never silently change an edge identity. `DependsOn` is `dependson`, not
    /// the serde snake_case `depends_on`.
    #[test]
    fn test_edge_kind_canonical_tokens() {
        assert_eq!(EdgeKind::Contains.canonical_token(), "contains");
        assert_eq!(EdgeKind::Imports.canonical_token(), "imports");
        assert_eq!(EdgeKind::DependsOn.canonical_token(), "dependson");
        assert_eq!(EdgeKind::Calls.canonical_token(), "calls");
        assert_eq!(EdgeKind::Implements.canonical_token(), "implements");
        assert_eq!(EdgeKind::Extends.canonical_token(), "extends");
    }

    /// The tokens are pairwise distinct, so two kinds can never collide on one edge
    /// identity, and the serialized `depends_on` form is not among them.
    #[test]
    fn test_edge_kind_canonical_tokens_are_distinct() {
        let kinds = [
            EdgeKind::Contains,
            EdgeKind::Imports,
            EdgeKind::DependsOn,
            EdgeKind::Calls,
            EdgeKind::Implements,
            EdgeKind::Extends,
        ];
        let total = kinds.len();
        let mut tokens: Vec<&str> = kinds.iter().map(EdgeKind::canonical_token).collect();
        tokens.sort_unstable();
        tokens.dedup();

        assert_eq!(
            tokens.len(),
            total,
            "two edge kinds share a canonical token"
        );
        assert!(tokens.contains(&"dependson"));
        assert!(!tokens.contains(&"depends_on"));
    }
}
