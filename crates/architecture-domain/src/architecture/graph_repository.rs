//! `ArchitectureGraphRepository` — the business contract over graph storage.
//!
//! The repository owns the graph. `ArchitectureGraph` is a canonical *encoding*
//! derived from the canonical IR and produced only by [`ArchitectureGraphRepository::snapshot`]
//! for snapshot and transfer; it is never the source of truth and never the storage
//! (DR-003; RFC-002 §14.2, `docs/rfc/f0.2/GRAPH-REPOSITORY-DESIGN.md`).
//!
//! Three properties of this contract are deliberate and load-bearing:
//!
//! 1. **Mutation is by domain identifier.** `NodeId` and `EdgeId` are the only keys
//!    in every read, mutation and bulk call, so a storage engine can swap its own
//!    indices without any of them appearing in a signature.
//! 2. **Reads return owned values.** No signature borrows from the repository, so no
//!    returned reference can outlive a lock and no lock guard leaks through the API.
//! 3. **`replace_with` is all-or-nothing.** A batch is validated before anything is
//!    written, and a rejected element leaves the previous content intact.
//!
//! There is deliberately **no** `projection` method: RFC-002 defers projection APIs
//! and RFC-005 owns their shape, so adding one here would freeze a contract that is
//! not this slice's to decide. There is likewise no trait over the graph itself —
//! every polymorphic need is over the storage engine, not over the graph algebra
//! (ADR-030).

use crate::architecture::edge::{ArchitectureEdge, EdgeKind};
use crate::architecture::graph::{ArchitectureGraph, GraphVerification};
use crate::architecture::identifiers::{EdgeId, NodeId, WorkspaceId};
use crate::architecture::node::ArchitectureNode;
use std::fmt;

/// Opaque handle naming one graph inside the repository that minted it.
///
/// The token inside is private: callers receive a handle from
/// [`ArchitectureGraphRepository::create`] and can only pass it back. A handle is
/// meaningful only in the repository instance that issued it and only while that
/// graph is open; every other handle is rejected with
/// [`GraphRepositoryError::InvalidHandle`] before any storage is touched, so a
/// token minted by hand grants no access.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GraphHandle(u64);

impl GraphHandle {
    /// Repository-side seam: mint the handle a backend implementation issued.
    ///
    /// This exists because a handle can only be constructed where its token is
    /// known, which is inside the repository. It is documented as the single
    /// minting seam and it carries no authority: an unknown or hand-minted token is
    /// answered with [`GraphRepositoryError::InvalidHandle`] by every method.
    ///
    /// Implementations must not mint the same token twice: two repositories in one
    /// process hold disjoint token spaces (a process-wide counter), so a handle is
    /// never accepted by a repository other than the one that issued it.
    pub fn from_repository_token(token: u64) -> Self {
        Self(token)
    }
}

/// How many nodes and edges a graph holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GraphCounts {
    /// Number of live nodes.
    pub nodes: usize,
    /// Number of live edges.
    pub edges: usize,
}

/// Outcome of [`ArchitectureGraphRepository::upsert_node`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeWrite {
    /// The identifier was not in the graph before the call.
    Inserted,
    /// The identifier was already in the graph and its content was replaced.
    Updated,
}

/// Outcome of [`ArchitectureGraphRepository::insert_edge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeWrite {
    /// The identifier was not in the graph before the call.
    Inserted,
    /// The identifier was already in the graph and its content was replaced.
    Updated,
}

/// One bulk ingestion unit for [`ArchitectureGraphRepository::replace_with`].
///
/// `nodes` and `edges` are order-independent, a repeated identifier inside either
/// list is an error, and an edge may name a node from the same batch. `replace`
/// selects the bulk mode: `true` replaces the whole graph content, and `false`
/// (incremental merge) is not supported by the F2 contract.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphBatch {
    /// Nodes to ingest.
    pub nodes: Vec<ArchitectureNode>,
    /// Edges to ingest; their endpoints may be nodes of this same batch.
    pub edges: Vec<ArchitectureEdge>,
    /// `true` replaces the previous content, `false` is unsupported in F2.
    pub replace: bool,
}

impl GraphBatch {
    /// Build a full-replacement batch.
    pub fn replacement(nodes: Vec<ArchitectureNode>, edges: Vec<ArchitectureEdge>) -> Self {
        Self {
            nodes,
            edges,
            replace: true,
        }
    }
}

/// What [`ArchitectureGraphRepository::replace_with`] changed, by domain identifier.
///
/// Every list is ordered by its identifier, so two repositories that applied the
/// same batch report the same diff.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphDiff {
    /// Nodes the batch added.
    pub added_nodes: Vec<NodeId>,
    /// Nodes the batch removed.
    pub removed_nodes: Vec<NodeId>,
    /// Edges the batch added.
    pub added_edges: Vec<EdgeId>,
    /// Edges the batch removed.
    pub removed_edges: Vec<EdgeId>,
    /// Identifiers kept by the batch whose node content changed.
    pub nodes_changed: Vec<NodeId>,
}

/// Which graph element an error names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GraphElement {
    /// A node, by domain identifier.
    Node(NodeId),
    /// An edge, by domain identifier.
    Edge(EdgeId),
}

impl fmt::Display for GraphElement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GraphElement::Node(id) => write!(formatter, "node {}", id.short_hex()),
            GraphElement::Edge(id) => write!(formatter, "edge {}", id.short_hex()),
        }
    }
}

/// Failure of a graph repository operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphRepositoryError {
    /// The handle is not open in this repository: never issued here, dropped, or
    /// issued by another repository instance.
    InvalidHandle,
    /// The named element is not in the graph.
    NotFound(GraphElement),
    /// The named element appears more than once in a batch.
    AlreadyExists(GraphElement),
    /// An edge names a node the graph does not hold; nothing was written.
    OrphanEndpoint {
        /// The rejected edge.
        edge_id: EdgeId,
        /// The endpoint the graph does not hold.
        missing: NodeId,
    },
    /// A batch element was rejected; nothing of the batch was written.
    BatchElement {
        /// Position of the rejected element inside [`GraphBatch::nodes`] for a node
        /// problem, or inside [`GraphBatch::edges`] for an edge problem.
        index: usize,
        /// What was wrong with that element.
        problem: Box<GraphRepositoryError>,
    },
    /// The batch asked for a mode this contract version does not support
    /// (`replace = false`, an incremental merge).
    UnsupportedBatch,
    /// The lock protecting the storage was poisoned by a panicking writer.
    Poisoned,
}

impl fmt::Display for GraphRepositoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GraphRepositoryError::InvalidHandle => {
                formatter.write_str("the graph handle is not open in this repository")
            }
            GraphRepositoryError::NotFound(element) => {
                write!(formatter, "{element} is not in this graph")
            }
            GraphRepositoryError::AlreadyExists(element) => {
                write!(formatter, "{element} appears more than once in the batch")
            }
            GraphRepositoryError::OrphanEndpoint { edge_id, missing } => write!(
                formatter,
                "edge {} names missing node {}",
                edge_id.short_hex(),
                missing.short_hex()
            ),
            GraphRepositoryError::BatchElement { index, problem } => {
                write!(formatter, "batch element {index} was rejected: {problem}")
            }
            GraphRepositoryError::UnsupportedBatch => {
                formatter.write_str("replace_with only accepts a full replacement batch")
            }
            GraphRepositoryError::Poisoned => {
                formatter.write_str("the graph repository lock was poisoned")
            }
        }
    }
}

impl std::error::Error for GraphRepositoryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            GraphRepositoryError::BatchElement { problem, .. } => Some(problem.as_ref()),
            _ => None,
        }
    }
}

/// The only polymorphic business contract over the architecture graph.
///
/// Object safe on purpose (no generics, no `impl Trait`, no `Self` in a return
/// position), so a consumer can be handed a `&dyn ArchitectureGraphRepository` and a
/// contract suite can be compiled against several backends. Every method is
/// `&self`: the repository owns its interior mutability and a single value is shared
/// by all consumers of one workspace.
pub trait ArchitectureGraphRepository: Send + Sync {
    // ---- Lifecycle -------------------------------------------------------

    /// Register a new, empty graph for `workspace` and return its handle.
    fn create(&self, workspace: &WorkspaceId) -> Result<GraphHandle, GraphRepositoryError>;

    /// Confirm that `handle` is open in this repository.
    fn open(&self, handle: &GraphHandle) -> Result<(), GraphRepositoryError>;

    /// Close the graph behind `handle`; it is the only release path.
    fn drop_graph(&self, handle: &GraphHandle) -> Result<(), GraphRepositoryError>;

    /// Every graph this repository holds for `workspace`, in handle order.
    fn list(&self, workspace: &WorkspaceId) -> Result<Vec<GraphHandle>, GraphRepositoryError>;

    // ---- Mutation, by domain identifier ----------------------------------

    /// Insert `node`, or replace the node already stored under its identifier.
    fn upsert_node(
        &self,
        handle: &GraphHandle,
        node: ArchitectureNode,
    ) -> Result<NodeWrite, GraphRepositoryError>;

    /// Remove a node and every edge incident to it, returning the removed edge
    /// identifiers in ascending order. A later read of any of them is `Ok(None)`.
    fn remove_node(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError>;

    /// Insert `edge`, or replace the edge already stored under its identifier. An
    /// endpoint the graph does not hold is rejected and nothing is written.
    fn insert_edge(
        &self,
        handle: &GraphHandle,
        edge: ArchitectureEdge,
    ) -> Result<EdgeWrite, GraphRepositoryError>;

    /// Remove one edge. Removing an edge that is not present is
    /// [`GraphRepositoryError::NotFound`].
    fn remove_edge(&self, handle: &GraphHandle, edge: &EdgeId) -> Result<(), GraphRepositoryError>;

    // ---- Reads, owned values only ----------------------------------------

    /// Read one node: `Ok(None)` when the identifier is not in the graph.
    fn node(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Option<ArchitectureNode>, GraphRepositoryError>;

    /// Read one edge: `Ok(None)` when the identifier is not in the graph.
    fn edge(
        &self,
        handle: &GraphHandle,
        edge: &EdgeId,
    ) -> Result<Option<ArchitectureEdge>, GraphRepositoryError>;

    /// Outgoing edges of a node, ascending by `EdgeId`; empty for an unknown node.
    fn outgoing(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError>;

    /// Incoming edges of a node, ascending by `EdgeId`; empty for an unknown node.
    fn incoming(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError>;

    /// Every edge of `kind`, ascending by `EdgeId`.
    fn edges_of_kind(
        &self,
        handle: &GraphHandle,
        kind: EdgeKind,
    ) -> Result<Vec<ArchitectureEdge>, GraphRepositoryError>;

    /// How many nodes and edges the graph holds.
    fn counts(&self, handle: &GraphHandle) -> Result<GraphCounts, GraphRepositoryError>;

    // ---- Bulk and integrity ----------------------------------------------

    /// Ingest `batch` in one all-or-nothing step and report what changed.
    fn replace_with(
        &self,
        handle: &GraphHandle,
        batch: GraphBatch,
    ) -> Result<GraphDiff, GraphRepositoryError>;

    /// Check the stored content for consistency.
    fn verify(&self, handle: &GraphHandle) -> Result<GraphVerification, GraphRepositoryError>;

    /// Encode the graph as the canonical [`ArchitectureGraph`] snapshot.
    ///
    /// This is the only method that materialises the value object. The encoding
    /// orders nodes by [`NodeId`] and edges by [`EdgeId`], so two repositories that
    /// hold the same logical content encode identically regardless of insertion
    /// order. It carries no snapshot identity of its own: the encoding's
    /// `snapshot_id` is the all-zero digest and its `analyzer_version` is empty,
    /// because identity derivation belongs to `architecture-ir` and is assigned by
    /// the boundary that materialises a snapshot, not invented here.
    fn snapshot(&self, handle: &GraphHandle) -> Result<ArchitectureGraph, GraphRepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn node_id(seed: u8) -> NodeId {
        NodeId::from_bytes([seed; 32])
    }

    fn edge_id(seed: u8) -> EdgeId {
        EdgeId::from_bytes([seed; 32])
    }

    /// A handle is a value: it clones cheaply, compares by token and can key a
    /// hash map, which is what a backend needs from it.
    #[test]
    fn test_graph_handle_is_an_equatable_hashable_value() {
        let handle = GraphHandle::from_repository_token(7);
        let copy = handle.clone();
        assert_eq!(handle, copy);

        let mut handles = HashSet::new();
        handles.insert(handle.clone());
        handles.insert(GraphHandle::from_repository_token(8));
        assert_eq!(handles.len(), 2);
        assert!(handles.contains(&handle));
    }

    /// The orphan-endpoint error names the node that is missing and the edge that
    /// was rejected, in a message a boundary can show.
    #[test]
    fn test_orphan_endpoint_error_names_the_missing_node() {
        let error = GraphRepositoryError::OrphanEndpoint {
            edge_id: edge_id(1),
            missing: node_id(2),
        };

        assert_eq!(
            error.to_string(),
            format!(
                "edge {} names missing node {}",
                edge_id(1).short_hex(),
                node_id(2).short_hex()
            )
        );
        assert!(std::error::Error::source(&error).is_none());
    }

    /// A rejected batch element reports the offending index and keeps the underlying
    /// problem reachable through `Display` and `Error::source`.
    #[test]
    fn test_batch_element_error_reports_index_and_source() {
        let error = GraphRepositoryError::BatchElement {
            index: 3,
            problem: Box::new(GraphRepositoryError::NotFound(GraphElement::Node(node_id(
                4,
            )))),
        };

        assert_eq!(
            error.to_string(),
            format!(
                "batch element 3 was rejected: node {} is not in this graph",
                node_id(4).short_hex()
            )
        );
        assert!(std::error::Error::source(&error).is_some());
    }

    /// The batch constructor is the full-replacement mode; the default is the mode
    /// this contract version rejects, so a caller cannot get one by accident.
    #[test]
    fn test_graph_batch_replacement_sets_replace_true() {
        let batch = GraphBatch::replacement(Vec::new(), Vec::new());
        assert!(batch.replace);
        assert!(!GraphBatch::default().replace);
    }
}
