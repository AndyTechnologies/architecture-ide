//! Storage of the Legacy graph repository.
//!
//! `LegacyGraph` is not a second graph model: it *is* [`ArchitectureGraph`], the
//! existing value object, promoted from a snapshot-only value to the storage of a
//! repository. The value object keeps its shape — ordered `BTreeMap` content,
//! private adjacency indexes, `rebuild_indices` — and this type adds exactly the
//! mutation-by-domain-identifier behaviour the contract needs on top of it:
//! insert-versus-update outcomes, the orphan-endpoint rule, node removal that reports
//! the incident edges it removed, the all-or-nothing batch build and the canonical
//! encoding.
//!
//! Two consequences are deliberate:
//!
//! * The value object's own methods are reused instead of reimplemented:
//!   `add_node`/`add_edge` maintain the private adjacency indexes and
//!   `edges_by_kind`/`outgoing_edges`/`incoming_edges` read them, so no module outside
//!   `architecture-domain` ever touches an index.
//! * Removal and endpoint changes go through `rebuild_indices`, the one existing
//!   function that restores the indexes, rather than a second inline rebuild. That is
//!   the O(V+E) cost the Legacy reference implementation accepts; the Petgraph
//!   backend (F3) keeps its own adjacency end to end.

use architecture_domain::{
    ArchitectureEdge, ArchitectureGraph, ArchitectureNode, EdgeId, EdgeKind, EdgeWrite, GraphBatch,
    GraphCounts, GraphDiff, GraphElement, GraphRepositoryError, GraphVerification, NodeId,
    NodeWrite, SnapshotId, WorkspaceId,
};
use std::collections::BTreeSet;

/// Digest the canonical encoding carries when no boundary has assigned one yet.
///
/// The repository does not invent snapshot identity: `snapshot_id` is derived from
/// the workspace, the file inventory and the analyzer metadata by
/// `architecture-ir`, and the boundary that materialises a snapshot assigns it. The
/// encoding produced here therefore carries the all-zero digest and an empty
/// analyzer version, which is what makes two repositories holding the same content
/// encode byte-identically.
const UNSPECIFIED_SNAPSHOT_DIGEST: [u8; 32] = [0u8; 32];

/// Ordered storage of one graph behind the repository contract.
#[derive(Debug, Clone)]
pub(crate) struct LegacyGraph {
    graph: ArchitectureGraph,
}

impl LegacyGraph {
    /// An empty graph for one workspace.
    pub(crate) fn new(workspace: WorkspaceId) -> Self {
        Self {
            graph: ArchitectureGraph::new(
                workspace,
                SnapshotId::from_bytes(UNSPECIFIED_SNAPSHOT_DIGEST),
                String::new(),
            ),
        }
    }

    /// How many nodes and edges the graph holds.
    pub(crate) fn counts(&self) -> GraphCounts {
        GraphCounts {
            nodes: self.graph.node_count(),
            edges: self.graph.edge_count(),
        }
    }

    /// One stored node, borrowed only inside this crate.
    pub(crate) fn node(&self, node: &NodeId) -> Option<&ArchitectureNode> {
        self.graph.get_node(node)
    }

    /// One stored edge, borrowed only inside this crate.
    pub(crate) fn edge(&self, edge: &EdgeId) -> Option<&ArchitectureEdge> {
        self.graph.get_edge(edge)
    }

    /// Outgoing edge identifiers of a node, ascending by `EdgeId`.
    pub(crate) fn outgoing(&self, node: &NodeId) -> Vec<EdgeId> {
        self.graph
            .outgoing_edges(node)
            .into_iter()
            .map(|edge| edge.id)
            .collect()
    }

    /// Incoming edge identifiers of a node, ascending by `EdgeId`.
    pub(crate) fn incoming(&self, node: &NodeId) -> Vec<EdgeId> {
        self.graph
            .incoming_edges(node)
            .into_iter()
            .map(|edge| edge.id)
            .collect()
    }

    /// Every edge of `kind`, ascending by `EdgeId`.
    pub(crate) fn edges_of_kind(&self, kind: EdgeKind) -> Vec<ArchitectureEdge> {
        self.graph
            .edges_by_kind(kind)
            .into_iter()
            .cloned()
            .collect()
    }

    /// Insert the node, or replace the content stored under its identifier.
    pub(crate) fn upsert_node(&mut self, node: ArchitectureNode) -> NodeWrite {
        let outcome = if self.graph.nodes.contains_key(&node.id) {
            NodeWrite::Updated
        } else {
            NodeWrite::Inserted
        };
        self.graph.add_node(node);
        outcome
    }

    /// Remove a node and the edges incident to it, returning those edge identifiers.
    pub(crate) fn remove_node(
        &mut self,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        if !self.graph.nodes.contains_key(node) {
            return Err(GraphRepositoryError::NotFound(GraphElement::Node(*node)));
        }

        let mut incident = self.outgoing(node);
        incident.extend(self.incoming(node));
        incident.sort_unstable();
        incident.dedup();

        for edge_id in &incident {
            self.graph.edges.remove(edge_id);
        }
        self.graph.nodes.remove(node);
        self.graph.rebuild_indices();

        Ok(incident)
    }

    /// Insert the edge, or replace the content stored under its identifier.
    ///
    /// Both endpoints must already be in the graph; otherwise nothing is written and
    /// the error names the endpoint that is missing.
    pub(crate) fn insert_edge(
        &mut self,
        edge: ArchitectureEdge,
    ) -> Result<EdgeWrite, GraphRepositoryError> {
        let missing = if !self.graph.nodes.contains_key(&edge.source) {
            Some(edge.source)
        } else if !self.graph.nodes.contains_key(&edge.target) {
            Some(edge.target)
        } else {
            None
        };
        if let Some(missing) = missing {
            return Err(GraphRepositoryError::OrphanEndpoint {
                edge_id: edge.id,
                missing,
            });
        }

        let previous = self.graph.edges.get(&edge.id).cloned();
        let outcome = match previous {
            Some(_) => EdgeWrite::Updated,
            None => EdgeWrite::Inserted,
        };
        let endpoints_changed = previous.is_some_and(|previous| {
            previous.source != edge.source || previous.target != edge.target
        });

        self.graph.add_edge(edge);
        if endpoints_changed {
            self.graph.rebuild_indices();
        }
        Ok(outcome)
    }

    /// Remove one edge; an edge that is not present is `NotFound`, never a no-op.
    pub(crate) fn remove_edge(&mut self, edge: &EdgeId) -> Result<(), GraphRepositoryError> {
        if self.graph.edges.remove(edge).is_none() {
            return Err(GraphRepositoryError::NotFound(GraphElement::Edge(*edge)));
        }
        self.graph.rebuild_indices();
        Ok(())
    }

    /// The stored content's consistency, checked by the value object.
    pub(crate) fn verify(&self) -> GraphVerification {
        self.graph.verify()
    }

    /// The canonical encoding of the stored content.
    ///
    /// Built in domain-identifier order through the value object's own insert
    /// methods, so the private adjacency indexes of the encoding are consistent and
    /// the encoding is a function of the content alone, never of insertion order.
    pub(crate) fn snapshot(&self) -> ArchitectureGraph {
        let mut snapshot = ArchitectureGraph::new(
            self.graph.workspace_id.clone(),
            SnapshotId::from_bytes(UNSPECIFIED_SNAPSHOT_DIGEST),
            String::new(),
        );
        for node in self.graph.nodes.values() {
            snapshot.add_node(node.clone());
        }
        for edge in self.graph.edges.values() {
            snapshot.add_edge(edge.clone());
        }
        snapshot
    }

    /// Build a whole graph from a batch before anything is published.
    ///
    /// This is the all-or-nothing path: it runs on a private value, so a rejection at
    /// any element drops that value and the graph already stored is never touched.
    /// Duplicate identifiers and endpoints the batch does not provide are rejected
    /// with the position of the offending element.
    pub(crate) fn from_batch(
        workspace: WorkspaceId,
        batch: &GraphBatch,
    ) -> Result<Self, GraphRepositoryError> {
        if !batch.replace {
            return Err(GraphRepositoryError::UnsupportedBatch);
        }

        let mut graph = Self::new(workspace);

        let mut seen_nodes = BTreeSet::new();
        for (index, node) in batch.nodes.iter().enumerate() {
            if !seen_nodes.insert(node.id) {
                return Err(GraphRepositoryError::BatchElement {
                    index,
                    problem: Box::new(GraphRepositoryError::AlreadyExists(GraphElement::Node(
                        node.id,
                    ))),
                });
            }
            graph.upsert_node(node.clone());
        }

        let mut seen_edges = BTreeSet::new();
        for (index, edge) in batch.edges.iter().enumerate() {
            if !seen_edges.insert(edge.id) {
                return Err(GraphRepositoryError::BatchElement {
                    index,
                    problem: Box::new(GraphRepositoryError::AlreadyExists(GraphElement::Edge(
                        edge.id,
                    ))),
                });
            }
            graph.insert_edge(edge.clone()).map_err(|problem| {
                GraphRepositoryError::BatchElement {
                    index,
                    problem: Box::new(problem),
                }
            })?;
        }

        Ok(graph)
    }

    /// What changed between two stored graphs, in domain-identifier order.
    pub(crate) fn diff(previous: &Self, next: &Self) -> GraphDiff {
        let mut diff = GraphDiff::default();

        for (node_id, node) in &next.graph.nodes {
            match previous.graph.nodes.get(node_id) {
                None => diff.added_nodes.push(*node_id),
                Some(previous_node) if previous_node != node => diff.nodes_changed.push(*node_id),
                Some(_) => {}
            }
        }
        for node_id in previous.graph.nodes.keys() {
            if !next.graph.nodes.contains_key(node_id) {
                diff.removed_nodes.push(*node_id);
            }
        }
        for edge_id in next.graph.edges.keys() {
            if !previous.graph.edges.contains_key(edge_id) {
                diff.added_edges.push(*edge_id);
            }
        }
        for edge_id in previous.graph.edges.keys() {
            if !next.graph.edges.contains_key(edge_id) {
                diff.removed_edges.push(*edge_id);
            }
        }

        diff
    }
}
