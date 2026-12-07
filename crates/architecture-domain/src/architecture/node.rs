//! Architecture node definitions.
//!
//! Nodes represent structural elements in the architecture graph.
//! Physical and logical models are separate projections over the same workspace data.

use crate::architecture::identifiers::{NodeId, PackageId, ProjectId, WorkspaceId};
use crate::metadata::MetadataMap;
use serde::{Deserialize, Serialize};

/// Kind of architecture node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Workspace,
    Project,
    Package,
    Directory,
    File,
    Module,
    ExternalDependency,
    Symbol,
}

impl NodeKind {
    /// Canonical token of this kind: the only form that enters a node identity.
    ///
    /// The value is frozen by `test_node_kind_canonical_tokens` and it reproduces
    /// the token the pre-relocation implementation produced with
    /// `format!("{:?}", kind).to_lowercase()`, so every existing node digest stays
    /// byte-identical. `ExternalDependency` is therefore `"externaldependency"`
    /// and **not** the serde snake_case `"external_dependency"`.
    pub fn canonical_token(&self) -> &'static str {
        match self {
            NodeKind::Workspace => "workspace",
            NodeKind::Project => "project",
            NodeKind::Package => "package",
            NodeKind::Directory => "directory",
            NodeKind::File => "file",
            NodeKind::Module => "module",
            NodeKind::ExternalDependency => "externaldependency",
            NodeKind::Symbol => "symbol",
        }
    }

    /// Returns true if this node kind is rendered in MVP views.
    pub fn is_mvp_rendered(&self) -> bool {
        matches!(
            self,
            NodeKind::Project
                | NodeKind::Package
                | NodeKind::Directory
                | NodeKind::File
                | NodeKind::Module
                | NodeKind::ExternalDependency
        )
    }

    /// Returns the abstraction level this node primarily belongs to.
    pub fn primary_level(&self) -> AbstractionLevel {
        match self {
            NodeKind::Workspace => AbstractionLevel::Orchestration,
            NodeKind::Project | NodeKind::Package => AbstractionLevel::Project,
            NodeKind::Directory | NodeKind::File => AbstractionLevel::Module,
            NodeKind::Module => AbstractionLevel::Module,
            NodeKind::ExternalDependency => AbstractionLevel::Project,
            NodeKind::Symbol => AbstractionLevel::Symbol,
        }
    }

    /// Returns the viewpoints this node can appear in.
    pub fn viewpoints(&self) -> Vec<Viewpoint> {
        match self {
            NodeKind::Workspace => vec![Viewpoint::Physical, Viewpoint::Logical],
            NodeKind::Project => vec![Viewpoint::Physical, Viewpoint::Logical],
            NodeKind::Package => vec![Viewpoint::Logical],
            NodeKind::Directory => vec![Viewpoint::Physical],
            NodeKind::File => vec![Viewpoint::Physical, Viewpoint::Logical],
            NodeKind::Module => vec![Viewpoint::Logical],
            NodeKind::ExternalDependency => vec![Viewpoint::Logical],
            NodeKind::Symbol => vec![Viewpoint::Logical],
        }
    }
}

/// Abstraction levels for architecture views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbstractionLevel {
    Orchestration,
    Project,
    Module,
    Symbol,
}

/// Viewpoints for architecture projections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Viewpoint {
    Physical,
    Logical,
}

/// Projection combines viewpoint and abstraction level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Projection {
    pub viewpoint: Viewpoint,
    pub abstraction: AbstractionLevel,
}

impl Projection {
    #[allow(dead_code, reason = "api")]
    pub const PHYSICAL_PROJECT: Self = Self {
        viewpoint: Viewpoint::Physical,
        abstraction: AbstractionLevel::Project,
    };
    #[allow(dead_code, reason = "api")]
    pub const PHYSICAL_MODULE: Self = Self {
        viewpoint: Viewpoint::Physical,
        abstraction: AbstractionLevel::Module,
    };
    #[allow(dead_code, reason = "api")]
    pub const LOGICAL_PROJECT: Self = Self {
        viewpoint: Viewpoint::Logical,
        abstraction: AbstractionLevel::Project,
    };
    #[allow(dead_code, reason = "api")]
    pub const LOGICAL_MODULE: Self = Self {
        viewpoint: Viewpoint::Logical,
        abstraction: AbstractionLevel::Module,
    };

    #[allow(dead_code, reason = "api")]
    pub fn all_mvp() -> [Self; 4] {
        [
            Self::PHYSICAL_PROJECT,
            Self::PHYSICAL_MODULE,
            Self::LOGICAL_PROJECT,
            Self::LOGICAL_MODULE,
        ]
    }
}

/// Source location in a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLocation {
    /// Workspace-relative file path.
    pub file_path: String,
    /// Zero-based start line.
    pub start_line: u32,
    /// Zero-based start column.
    pub start_column: u32,
    /// Zero-based end line.
    pub end_line: u32,
    /// Zero-based end column.
    pub end_column: u32,
}

impl SourceLocation {
    #[allow(dead_code, reason = "api")]
    pub fn new(
        file_path: String,
        start_line: u32,
        start_column: u32,
        end_line: u32,
        end_column: u32,
    ) -> Self {
        Self {
            file_path,
            start_line,
            start_column,
            end_line,
            end_column,
        }
    }

    /// Convert to one-based for editor display.
    #[allow(dead_code, reason = "api")]
    pub fn to_one_based(&self) -> SourceLocationOneBased {
        SourceLocationOneBased {
            file_path: self.file_path.clone(),
            start_line: self.start_line + 1,
            start_column: self.start_column + 1,
            end_line: self.end_line + 1,
            end_column: self.end_column + 1,
        }
    }
}

/// Source location with one-based coordinates (for editor display).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(dead_code, reason = "api")]
pub struct SourceLocationOneBased {
    pub file_path: String,
    pub start_line: u32,
    pub start_column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

/// Evidence reference for traceability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceRef {
    /// Type of evidence.
    pub kind: EvidenceKind,
    /// Source location of the evidence.
    pub location: SourceLocation,
    /// Adapter that produced this evidence.
    pub adapter_id: Option<String>,
    /// Additional context.
    pub context: Option<String>,
}

/// Kind of evidence supporting a node or edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    Syntax,
    Manifest,
    Configuration,
    Semantic,
}

/// Typed attributes for nodes. Avoids unbounded JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct NodeAttributes {
    /// Language of the source (for files/modules).
    pub language: Option<String>,
    /// File extension.
    pub extension: Option<String>,
    /// Package ecosystem (for external dependencies).
    pub ecosystem: Option<String>,
    /// Version constraint (for external dependencies).
    pub version: Option<String>,
    /// Whether this is a workspace root package.
    pub is_workspace_root: Option<bool>,
    /// Cargo features (for Rust packages).
    pub features: Option<Vec<String>>,
    /// Additional namespaced metadata: typed values in a defined key order.
    #[serde(flatten)]
    pub extra: MetadataMap,
}

/// Canonical architecture node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchitectureNode {
    /// Deterministic identifier.
    pub id: NodeId,
    /// Kind of node.
    pub kind: NodeKind,
    /// Display name.
    pub name: String,
    /// Qualified name (e.g., module path, package name).
    pub qualified_name: Option<String>,
    /// Workspace this node belongs to.
    pub workspace_id: WorkspaceId,
    /// Project this node belongs to (if applicable).
    pub project_id: Option<ProjectId>,
    /// Package this node belongs to (if applicable).
    pub package_id: Option<PackageId>,
    /// Parent in the containment hierarchy.
    pub parent_id: Option<NodeId>,
    /// Source location for evidence navigation.
    pub source_location: Option<SourceLocation>,
    /// Evidence references for traceability.
    pub provenance: Vec<EvidenceRef>,
    /// Typed attributes.
    pub attributes: NodeAttributes,
}

impl ArchitectureNode {
    /// Create a new node from an already-derived identity.
    ///
    /// The identity is an input and is never derived here: derive it first with
    /// `architecture_ir::identity::node_id` over [`NodeKind::canonical_token`] and
    /// the rest of the canonical inputs, so a mutation can never change the
    /// identity behind the caller's back. This crate has no edge to the crate that
    /// derives identity (DR-001) and holds no hashing code.
    #[allow(clippy::too_many_arguments)]
    #[allow(dead_code, reason = "api")]
    pub fn new(
        id: NodeId,
        kind: NodeKind,
        name: String,
        qualified_name: Option<String>,
        workspace_id: WorkspaceId,
        project_id: Option<ProjectId>,
        package_id: Option<PackageId>,
        parent_id: Option<NodeId>,
        source_location: Option<SourceLocation>,
        attributes: NodeAttributes,
    ) -> Self {
        Self {
            id,
            kind,
            name,
            qualified_name,
            workspace_id,
            project_id,
            package_id,
            parent_id,
            source_location,
            provenance: Vec::new(),
            attributes,
        }
    }

    #[allow(dead_code, reason = "api")]
    pub fn is_rendered_in(&self, projection: Projection) -> bool {
        self.kind.viewpoints().contains(&projection.viewpoint)
            && self.kind.primary_level() == projection.abstraction
    }

    /// Add evidence reference.
    #[allow(dead_code, reason = "api")]
    pub fn add_evidence(&mut self, evidence: EvidenceRef) {
        self.provenance.push(evidence);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every node kind has one explicit canonical token. The table reproduces the
    /// `Debug`-lowercase form the identity derivation used before it moved to
    /// `architecture-ir`, so renaming a variant can never silently change a node
    /// identity. `ExternalDependency` is `externaldependency`, not the serde
    /// snake_case `external_dependency`.
    #[test]
    fn test_node_kind_canonical_tokens() {
        assert_eq!(NodeKind::Workspace.canonical_token(), "workspace");
        assert_eq!(NodeKind::Project.canonical_token(), "project");
        assert_eq!(NodeKind::Package.canonical_token(), "package");
        assert_eq!(NodeKind::Directory.canonical_token(), "directory");
        assert_eq!(NodeKind::File.canonical_token(), "file");
        assert_eq!(NodeKind::Module.canonical_token(), "module");
        assert_eq!(
            NodeKind::ExternalDependency.canonical_token(),
            "externaldependency"
        );
        assert_eq!(NodeKind::Symbol.canonical_token(), "symbol");
    }

    /// The tokens are pairwise distinct, so two kinds can never collide on one node
    /// identity, and the serialized snake_case form is not among them.
    #[test]
    fn test_node_kind_canonical_tokens_are_distinct() {
        let kinds = [
            NodeKind::Workspace,
            NodeKind::Project,
            NodeKind::Package,
            NodeKind::Directory,
            NodeKind::File,
            NodeKind::Module,
            NodeKind::ExternalDependency,
            NodeKind::Symbol,
        ];
        let total = kinds.len();
        let mut tokens: Vec<&str> = kinds.iter().map(NodeKind::canonical_token).collect();
        tokens.sort_unstable();
        tokens.dedup();

        assert_eq!(
            tokens.len(),
            total,
            "two node kinds share a canonical token"
        );
        assert!(tokens.contains(&"externaldependency"));
        assert!(!tokens.contains(&"external_dependency"));
    }
}
