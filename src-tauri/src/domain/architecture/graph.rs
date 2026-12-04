//! Architecture graph - canonical graph structure with deterministic ordering.

use crate::domain::architecture::edge::{ArchitectureEdge, EdgeKind, ResolutionStatus};
use crate::domain::architecture::identifiers::{EdgeId, NodeId, SnapshotId, WorkspaceId};
use crate::domain::architecture::node::{ArchitectureNode, NodeKind, Projection};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Canonical architecture graph with deterministic ordering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchitectureGraph {
    /// Workspace this graph belongs to.
    pub workspace_id: WorkspaceId,
    /// Snapshot identifier for reproducibility.
    pub snapshot_id: SnapshotId,
    /// Schema version of the graph format.
    pub schema_version: u32,
    /// Analyzer version that produced this graph.
    pub analyzer_version: String,
    /// Nodes indexed by ID (BTreeMap for deterministic ordering).
    pub nodes: BTreeMap<NodeId, ArchitectureNode>,
    /// Edges indexed by ID (BTreeMap for deterministic ordering).
    pub edges: BTreeMap<EdgeId, ArchitectureEdge>,
    /// Outgoing edges per node (for traversal).
    #[serde(skip)]
    outgoing: BTreeMap<NodeId, BTreeSet<EdgeId>>,
    /// Incoming edges per node (for traversal).
    #[serde(skip)]
    incoming: BTreeMap<NodeId, BTreeSet<EdgeId>>,
}

impl ArchitectureGraph {
    pub const CURRENT_SCHEMA_VERSION: u32 = 1;

    /// Create a new empty graph for a workspace.
    pub fn new(
        workspace_id: WorkspaceId,
        snapshot_id: SnapshotId,
        analyzer_version: String,
    ) -> Self {
        Self {
            workspace_id,
            snapshot_id,
            schema_version: Self::CURRENT_SCHEMA_VERSION,
            analyzer_version,
            nodes: BTreeMap::new(),
            edges: BTreeMap::new(),
            outgoing: BTreeMap::new(),
            incoming: BTreeMap::new(),
        }
    }

    /// Add a node to the graph.
    pub fn add_node(&mut self, node: ArchitectureNode) -> NodeId {
        let id = node.id;
        self.nodes.insert(id, node);
        self.outgoing.entry(id).or_default();
        self.incoming.entry(id).or_default();
        id
    }

    /// Add an edge to the graph.
    pub fn add_edge(&mut self, edge: ArchitectureEdge) -> EdgeId {
        let id = edge.id;
        self.edges.insert(id, edge.clone());
        self.outgoing.entry(edge.source).or_default().insert(id);
        self.incoming.entry(edge.target).or_default().insert(id);
        id
    }

    /// Get a node by ID.
    pub fn get_node(&self, id: &NodeId) -> Option<&ArchitectureNode> {
        self.nodes.get(id)
    }

    /// Get an edge by ID.
    pub fn get_edge(&self, id: &EdgeId) -> Option<&ArchitectureEdge> {
        self.edges.get(id)
    }

    /// Get outgoing edges for a node.
    pub fn outgoing_edges(&self, node_id: &NodeId) -> Vec<&ArchitectureEdge> {
        self.outgoing
            .get(node_id)
            .map(|ids| ids.iter().filter_map(|eid| self.edges.get(eid)).collect())
            .unwrap_or_default()
    }

    /// Get incoming edges for a node.
    pub fn incoming_edges(&self, node_id: &NodeId) -> Vec<&ArchitectureEdge> {
        self.incoming
            .get(node_id)
            .map(|ids| ids.iter().filter_map(|eid| self.edges.get(eid)).collect())
            .unwrap_or_default()
    }

    /// Get all nodes of a specific kind.
    pub fn nodes_by_kind(&self, kind: NodeKind) -> Vec<&ArchitectureNode> {
        self.nodes.values().filter(|n| n.kind == kind).collect()
    }

    /// Get all edges of a specific kind.
    pub fn edges_by_kind(&self, kind: EdgeKind) -> Vec<&ArchitectureEdge> {
        self.edges.values().filter(|e| e.kind == kind).collect()
    }

    /// Get nodes for a specific projection.
    pub fn nodes_for_projection(&self, projection: Projection) -> Vec<&ArchitectureNode> {
        self.nodes
            .values()
            .filter(|n| n.is_rendered_in(projection))
            .collect()
    }

    /// Get edges for a specific projection.
    pub fn edges_for_projection(&self, projection: Projection) -> Vec<&ArchitectureEdge> {
        self.edges
            .values()
            .filter(|e| e.is_rendered_in(projection))
            .collect()
    }

    /// Get unresolved edges (for warnings).
    pub fn unresolved_edges(&self) -> Vec<&ArchitectureEdge> {
        self.edges
            .values()
            .filter(|e| e.resolution == ResolutionStatus::Unresolved)
            .collect()
    }

    /// Get ambiguous edges (for warnings).
    pub fn ambiguous_edges(&self) -> Vec<&ArchitectureEdge> {
        self.edges
            .values()
            .filter(|e| e.resolution == ResolutionStatus::Ambiguous)
            .collect()
    }

    /// Get external dependency edges.
    pub fn external_edges(&self) -> Vec<&ArchitectureEdge> {
        self.edges
            .values()
            .filter(|e| e.resolution == ResolutionStatus::External)
            .collect()
    }

    /// Count incoming edges per node (for fan-in).
    pub fn incoming_count(&self, node_id: &NodeId) -> usize {
        self.incoming.get(node_id).map(|s| s.len()).unwrap_or(0)
    }

    /// Count outgoing edges per node (for fan-out).
    pub fn outgoing_count(&self, node_id: &NodeId) -> usize {
        self.outgoing.get(node_id).map(|s| s.len()).unwrap_or(0)
    }

    /// Total node count.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Total edge count.
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// Rebuild indices (call after deserialization).
    pub fn rebuild_indices(&mut self) {
        self.outgoing.clear();
        self.incoming.clear();
        for node_id in self.nodes.keys() {
            self.outgoing.entry(*node_id).or_default();
            self.incoming.entry(*node_id).or_default();
        }
        for edge in self.edges.values() {
            self.outgoing
                .entry(edge.source)
                .or_default()
                .insert(edge.id);
            self.incoming
                .entry(edge.target)
                .or_default()
                .insert(edge.id);
        }
    }

    /// Verify graph consistency.
    pub fn verify(&self) -> GraphVerification {
        let mut issues = Vec::new();

        // Check all edge endpoints exist
        for edge in self.edges.values() {
            if !self.nodes.contains_key(&edge.source) {
                issues.push(GraphIssue::MissingSourceNode {
                    edge_id: edge.id,
                    source_id: edge.source,
                });
            }
            if !self.nodes.contains_key(&edge.target) {
                issues.push(GraphIssue::MissingTargetNode {
                    edge_id: edge.id,
                    target_id: edge.target,
                });
            }
        }

        // Check for duplicate node IDs (should be impossible with BTreeMap)
        // Check for self-referential edges if not allowed
        for edge in self.edges.values() {
            if edge.source == edge.target && edge.kind != EdgeKind::Contains {
                issues.push(GraphIssue::SelfReference { edge_id: edge.id });
            }
        }

        GraphVerification { issues }
    }
}

/// Graph verification result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphVerification {
    pub issues: Vec<GraphIssue>,
}

impl GraphVerification {
    pub fn is_valid(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Graph consistency issue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GraphIssue {
    MissingSourceNode { edge_id: EdgeId, source_id: NodeId },
    MissingTargetNode { edge_id: EdgeId, target_id: NodeId },
    SelfReference { edge_id: EdgeId },
}

/// Graph projection for a specific view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphProjection {
    pub projection: Projection,
    pub nodes: Vec<ArchitectureNode>,
    pub edges: Vec<ArchitectureEdge>,
}

impl GraphProjection {
    pub fn from_graph(graph: &ArchitectureGraph, projection: Projection) -> Self {
        let nodes = graph
            .nodes_for_projection(projection)
            .into_iter()
            .cloned()
            .collect();
        let edges = graph
            .edges_for_projection(projection)
            .into_iter()
            .cloned()
            .collect();
        Self {
            projection,
            nodes,
            edges,
        }
    }
}
