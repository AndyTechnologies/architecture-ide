//! Storage of the Petgraph graph repository.
//!
//! `PetgraphGraph` owns a `StableGraph` and the crate-private index mapping that
//! translates domain identifiers to petgraph indices. The choice of `StableGraph`
//! over `Graph` is recorded evidence, not taste: the F0.2 evaluation
//! (`docs/rfc/f0.2/PETGRAPH-EVALUATION.md` §3.2, §3.3, verdict §6) ran both against
//! this contract and observed that `Graph` swap-removes, re-pointing stored edge
//! handles at different edges and letting a stale handle delete an edge nobody asked
//! to remove, while `StableGraph` leaves a tombstone and the survivor's handle still
//! addresses the same element.
//!
//! Three consequences shape this file:
//!
//! * The graph is the source of truth for adjacency: `edges_directed` answers
//!   `incoming`/`outgoing` directly, so unlike the Legacy backend nothing here
//!   rebuilds an index after a mutation. There is no `rebuild_indices` call and no
//!   O(V+E) repair path; the mapping's delete-on-removal rule is what keeps it
//!   correct (§7 of the evaluation is the evidence for that claim).
//! * `replace_with` builds a fresh `StableGraph` in one pass over the batch, in batch
//!   order, and swaps it in. It never materialises an `ArchitectureGraph`, never
//!   sorts into a `BTreeMap`, and never copies the Legacy shape — building natively is
//!   the point of having a second backend (S3).
//! * Every read is expressed in domain identifiers and returns owned values, so no
//!   `NodeIndex`/`EdgeIndex` leaves this module.

use crate::graph::petgraph::index_mapping::IndexMapping;
use ::petgraph::Direction;
use ::petgraph::stable_graph::{EdgeIndex, NodeIndex, StableGraph};
use ::petgraph::visit::EdgeRef;
use architecture_domain::{
    ArchitectureEdge, ArchitectureGraph, ArchitectureNode, EdgeId, EdgeKind, EdgeWrite, GraphBatch,
    GraphCounts, GraphDiff, GraphElement, GraphIssue, GraphRepositoryError, GraphVerification,
    NodeId, NodeWrite, SnapshotId, WorkspaceId,
};
use std::collections::BTreeSet;

/// Digest the canonical encoding carries when no boundary has assigned one yet.
///
/// Identical to the Legacy constant on purpose: `snapshot` must be the single
/// encoding point of both backends, so the same content produces the same bytes.
const UNSPECIFIED_SNAPSHOT_DIGEST: [u8; 32] = [0u8; 32];

/// One graph stored in a `StableGraph`, addressed only by domain identifier.
#[derive(Debug)]
pub(crate) struct PetgraphGraph {
    workspace: WorkspaceId,
    graph: StableGraph<ArchitectureNode, ArchitectureEdge>,
    indices: IndexMapping,
}

impl PetgraphGraph {
    /// An empty graph for one workspace.
    pub(crate) fn new(workspace: WorkspaceId) -> Self {
        Self {
            workspace,
            graph: StableGraph::new(),
            indices: IndexMapping::new(),
        }
    }

    /// How many nodes and edges the graph holds.
    pub(crate) fn counts(&self) -> GraphCounts {
        // `node_count`/`edge_count` count live elements; the tombstoned index bound is
        // a different question and is never used as a size (evaluation §9.3).
        GraphCounts {
            nodes: self.graph.node_count(),
            edges: self.graph.edge_count(),
        }
    }

    /// One stored node, borrowed only inside this crate.
    pub(crate) fn node(&self, node: &NodeId) -> Option<&ArchitectureNode> {
        self.node_index(node)
            .and_then(|index| self.graph.node_weight(index))
    }

    /// One stored edge, borrowed only inside this crate.
    pub(crate) fn edge(&self, edge: &EdgeId) -> Option<&ArchitectureEdge> {
        self.edge_index(edge)
            .and_then(|index| self.graph.edge_weight(index))
    }

    /// Outgoing edge identifiers of a node, ascending by `EdgeId`.
    pub(crate) fn outgoing(&self, node: &NodeId) -> Vec<EdgeId> {
        self.incident(node, Direction::Outgoing)
    }

    /// Incoming edge identifiers of a node, ascending by `EdgeId`.
    pub(crate) fn incoming(&self, node: &NodeId) -> Vec<EdgeId> {
        self.incident(node, Direction::Incoming)
    }

    /// Every edge of `kind`, ascending by `EdgeId`.
    pub(crate) fn edges_of_kind(&self, kind: EdgeKind) -> Vec<ArchitectureEdge> {
        let mut edges: Vec<ArchitectureEdge> = self
            .live_edges()
            .filter(|edge| edge.kind == kind)
            .cloned()
            .collect();
        edges.sort_unstable_by_key(|edge| edge.id);
        edges
    }

    /// Insert the node, or replace the content stored under its identifier.
    pub(crate) fn upsert_node(&mut self, node: ArchitectureNode) -> NodeWrite {
        let id = node.id;
        if let Some(index) = self.indices.node(&id)
            && let Some(stored) = self.graph.node_weight_mut(index)
        {
            *stored = node;
            return NodeWrite::Updated;
        }

        let index = self.graph.add_node(node);
        self.indices.insert_node(id, index);
        NodeWrite::Inserted
    }

    /// Remove a node and the edges incident to it, returning those edge identifiers.
    pub(crate) fn remove_node(
        &mut self,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let index = self
            .node_index(node)
            .ok_or(GraphRepositoryError::NotFound(GraphElement::Node(*node)))?;

        // `remove_node` returns only the node weight, in this backend exactly as in
        // `Graph` (evaluation §3.2, C13), so the incident edges are collected first.
        // `StableGraph` keeps them addressable: removing them by the index collected
        // here cannot touch a different element, which is the failure the evaluation
        // observed with `Graph` (§3.3).
        let mut incident: Vec<(EdgeId, EdgeIndex)> = [Direction::Incoming, Direction::Outgoing]
            .into_iter()
            .flat_map(|direction| self.graph.edges_directed(index, direction))
            .map(|edge| (edge.weight().id, edge.id()))
            .collect();
        incident.sort_unstable_by_key(|(edge_id, _)| *edge_id);
        incident.dedup_by(|left, right| left.0 == right.0);

        for (edge_id, edge_index) in &incident {
            self.graph.remove_edge(*edge_index);
            self.indices.remove_edge(edge_id);
        }
        self.graph.remove_node(index);
        self.indices.remove_node(node);

        Ok(incident.into_iter().map(|(edge_id, _)| edge_id).collect())
    }

    /// Insert the edge, or replace the content stored under its identifier.
    pub(crate) fn insert_edge(
        &mut self,
        edge: ArchitectureEdge,
    ) -> Result<EdgeWrite, GraphRepositoryError> {
        let source = self
            .node_index(&edge.source)
            .ok_or(GraphRepositoryError::OrphanEndpoint {
                edge_id: edge.id,
                missing: edge.source,
            })?;
        let target = self
            .node_index(&edge.target)
            .ok_or(GraphRepositoryError::OrphanEndpoint {
                edge_id: edge.id,
                missing: edge.target,
            })?;

        if let Some(index) = self.edge_index(&edge.id) {
            let endpoints_changed = self
                .graph
                .edge_weight(index)
                .is_some_and(|stored| stored.source != edge.source || stored.target != edge.target);
            if endpoints_changed {
                // `StableGraph` has no "change the endpoints" operation, so the element
                // is replaced and the mapping follows the new index. It is never
                // trusted to keep addressing the old one.
                self.graph.remove_edge(index);
                let id = edge.id;
                let new_index = self.graph.add_edge(source, target, edge);
                self.indices.insert_edge(id, new_index);
            } else if let Some(stored) = self.graph.edge_weight_mut(index) {
                *stored = edge;
            }
            return Ok(EdgeWrite::Updated);
        }

        let id = edge.id;
        let index = self.graph.add_edge(source, target, edge);
        self.indices.insert_edge(id, index);
        Ok(EdgeWrite::Inserted)
    }

    /// Remove one edge; an edge that is not present is `NotFound`, never a no-op.
    pub(crate) fn remove_edge(&mut self, edge: &EdgeId) -> Result<(), GraphRepositoryError> {
        // Driven by the mapping, never by a cached index: `remove_edge` on a vacant
        // slot is silently `None` (evaluation §9.6), so the absence of a mapping entry
        // is what makes this a `NotFound`.
        let index = self
            .edge_index(edge)
            .ok_or(GraphRepositoryError::NotFound(GraphElement::Edge(*edge)))?;

        self.graph.remove_edge(index);
        self.indices.remove_edge(edge);
        Ok(())
    }

    /// The stored content's consistency.
    pub(crate) fn verify(&self) -> GraphVerification {
        let mut issues = Vec::new();
        let edges = self.edges_in_id_order();

        for edge in &edges {
            if self.node_index(&edge.source).is_none() {
                issues.push(GraphIssue::MissingSourceNode {
                    edge_id: edge.id,
                    source_id: edge.source,
                });
            }
            if self.node_index(&edge.target).is_none() {
                issues.push(GraphIssue::MissingTargetNode {
                    edge_id: edge.id,
                    target_id: edge.target,
                });
            }
        }
        for edge in &edges {
            if edge.source == edge.target && edge.kind != EdgeKind::Contains {
                issues.push(GraphIssue::SelfReference { edge_id: edge.id });
            }
        }

        GraphVerification { issues }
    }

    /// The canonical encoding of the stored content.
    ///
    /// The same encoding point as the Legacy backend: nodes ascending by `NodeId`,
    /// edges ascending by `EdgeId`, metadata the boundary owns — so equal content
    /// encodes to identical bytes whichever backend holds it.
    pub(crate) fn snapshot(&self) -> ArchitectureGraph {
        let mut snapshot = ArchitectureGraph::new(
            self.workspace.clone(),
            SnapshotId::from_bytes(UNSPECIFIED_SNAPSHOT_DIGEST),
            String::new(),
        );

        let mut nodes: Vec<ArchitectureNode> = self.live_nodes().cloned().collect();
        nodes.sort_unstable_by_key(|node| node.id);
        for node in nodes {
            snapshot.add_node(node);
        }
        for edge in self.edges_in_id_order() {
            snapshot.add_edge(edge);
        }

        snapshot
    }

    /// Build a whole graph from a batch before anything is published.
    ///
    /// One pass over the batch in batch order: nodes are added to the `StableGraph`
    /// and the mapping is filled as they are, then edges resolve against the mapping
    /// that was just built. Nothing is materialised as an `ArchitectureGraph` and no
    /// `BTreeMap` of content is filled on the way, which is exactly what a second
    /// backend is for (S3) — and unlike the Legacy backend there is no index rebuild
    /// afterwards, because a `StableGraph` index never moves (evaluation §3.4, §7).
    pub(crate) fn from_batch(
        workspace: WorkspaceId,
        batch: &GraphBatch,
    ) -> Result<Self, GraphRepositoryError> {
        if !batch.replace {
            return Err(GraphRepositoryError::UnsupportedBatch);
        }

        let mut graph = Self::new(workspace);

        let mut seen_nodes = BTreeSet::new();
        for (position, node) in batch.nodes.iter().enumerate() {
            if !seen_nodes.insert(node.id) {
                return Err(GraphRepositoryError::BatchElement {
                    index: position,
                    problem: Box::new(GraphRepositoryError::AlreadyExists(GraphElement::Node(
                        node.id,
                    ))),
                });
            }
            graph.upsert_node(node.clone());
        }

        let mut seen_edges = BTreeSet::new();
        for (position, edge) in batch.edges.iter().enumerate() {
            if !seen_edges.insert(edge.id) {
                return Err(GraphRepositoryError::BatchElement {
                    index: position,
                    problem: Box::new(GraphRepositoryError::AlreadyExists(GraphElement::Edge(
                        edge.id,
                    ))),
                });
            }
            graph.insert_edge(edge.clone()).map_err(|problem| {
                GraphRepositoryError::BatchElement {
                    index: position,
                    problem: Box::new(problem),
                }
            })?;
        }

        Ok(graph)
    }

    /// What changed between two stored graphs, in domain-identifier order.
    pub(crate) fn diff(previous: &Self, next: &Self) -> GraphDiff {
        let mut diff = GraphDiff::default();

        for node in next.live_nodes() {
            match previous.node(&node.id) {
                None => diff.added_nodes.push(node.id),
                Some(previous_node) if previous_node != node => diff.nodes_changed.push(node.id),
                Some(_) => {}
            }
        }
        for node in previous.live_nodes() {
            if next.node(&node.id).is_none() {
                diff.removed_nodes.push(node.id);
            }
        }
        for edge in next.live_edges() {
            if previous.edge(&edge.id).is_none() {
                diff.added_edges.push(edge.id);
            }
        }
        for edge in previous.live_edges() {
            if next.edge(&edge.id).is_none() {
                diff.removed_edges.push(edge.id);
            }
        }

        // The diff is part of the contract, so its lists ascend by domain identifier
        // rather than by the backend's storage order.
        diff.added_nodes.sort_unstable();
        diff.removed_nodes.sort_unstable();
        diff.nodes_changed.sort_unstable();
        diff.added_edges.sort_unstable();
        diff.removed_edges.sort_unstable();
        diff
    }

    /// The stored index of a node, in this crate only.
    ///
    /// The mapping's delete-on-removal rule already guarantees the entry is current;
    /// the liveness read is the cheap second check the evaluation asks for (§7: never
    /// trust a stored index without confirming the element is live).
    fn node_index(&self, node: &NodeId) -> Option<NodeIndex> {
        let index = self.indices.node(node)?;
        self.graph.node_weight(index).map(|_| index)
    }

    /// The stored index of an edge, in this crate only.
    fn edge_index(&self, edge: &EdgeId) -> Option<EdgeIndex> {
        let index = self.indices.edge(edge)?;
        self.graph.edge_weight(index).map(|_| index)
    }

    /// One direction's incident edge identifiers, ascending by `EdgeId`.
    fn incident(&self, node: &NodeId, direction: Direction) -> Vec<EdgeId> {
        let Some(index) = self.node_index(node) else {
            return Vec::new();
        };
        let mut incident: Vec<EdgeId> = self
            .graph
            .edges_directed(index, direction)
            .map(|edge| edge.weight().id)
            .collect();
        incident.sort_unstable();
        incident
    }

    /// Every live node, in storage order.
    fn live_nodes(&self) -> impl Iterator<Item = &ArchitectureNode> + '_ {
        self.graph
            .node_indices()
            .filter_map(|index| self.graph.node_weight(index))
    }

    /// Every live edge, in storage order.
    fn live_edges(&self) -> impl Iterator<Item = &ArchitectureEdge> + '_ {
        self.graph
            .edge_indices()
            .filter_map(|index| self.graph.edge_weight(index))
    }

    /// Every live edge, ascending by `EdgeId`.
    fn edges_in_id_order(&self) -> Vec<ArchitectureEdge> {
        let mut edges: Vec<ArchitectureEdge> = self.live_edges().cloned().collect();
        edges.sort_unstable_by_key(|edge| edge.id);
        edges
    }
}
