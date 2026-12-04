//! Architecture node definitions.
//!
//! Nodes represent structural elements in the architecture graph.
//! Physical and logical models are separate projections over the same workspace data.

use crate::domain::architecture::identifiers::{NodeId, PackageId, ProjectId, WorkspaceId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
    /// Additional namespaced metadata.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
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
    /// Create a new node with the given identity inputs.
    #[allow(clippy::too_many_arguments)]
    #[allow(dead_code, reason = "api")]
    pub fn new(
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
        // Build canonical identity string for deterministic ID
        let identity = Self::build_identity_string(
            kind,
            &name,
            qualified_name.as_deref(),
            &workspace_id,
            project_id.as_ref(),
            package_id.as_ref(),
        );
        let id = NodeId::from_canonical_identity(&identity);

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
    fn build_identity_string(
        kind: NodeKind,
        name: &str,
        qualified_name: Option<&str>,
        workspace_id: &WorkspaceId,
        project_id: Option<&ProjectId>,
        package_id: Option<&PackageId>,
    ) -> String {
        let mut parts = vec![
            format!(
                "v{}",
                crate::domain::architecture::identifiers::IDENTITY_SCHEME_VERSION
            ),
            format!("{:?}", kind).to_lowercase(),
            workspace_id.0.clone(),
            name.to_string(),
        ];
        if let Some(qn) = qualified_name {
            parts.push(qn.to_string());
        }
        if let Some(pid) = project_id {
            parts.push(pid.0.clone());
        }
        if let Some(pkg) = package_id {
            parts.push(pkg.0.clone());
        }
        parts.join("|")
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
