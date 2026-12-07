//! Crate-private mapping between domain identifiers and petgraph indices.
//!
//! This layer is two ordered maps and nothing else — insert on add, delete on
//! removal — and that is a measured decision, not a preference. The F0.2 evaluation
//! (`docs/rfc/f0.2/PETGRAPH-EVALUATION.md`) ran both petgraph structures against this
//! exact contract:
//!
//! * With `Graph`, one node removal swap-removed a survivor and silently re-pointed 3
//!   of 6 stored edge handles at *different* edges (§3.2), and `remove_edge` through a
//!   stale handle removed a different edge and answered `Some(1004)` instead of the
//!   requested edge (§3.3).
//! * With `StableGraph`, survivors kept addressing the same elements, a stale handle
//!   read back `None`, and the same local patch (`REPAIR A`: delete removed ids, add
//!   new ids) left 0 of 8 entries inconsistent, while `Graph` needed a full O(V+E)
//!   rebuild (`REPAIR B`) to reach the same state (§3.4).
//!
//! So the delete-on-removal/insert-on-add invariant below is sufficient *because* the
//! storage is a `StableGraph`, and the rebuild path the Legacy backend pays for is the
//! cost this backend must not inherit (§6, §7).
//!
//! Two rules keep the mapping honest:
//!
//! * An entry exists only while its element is live: removal deletes it, and a later
//!   insertion may therefore reuse the freed slot without the mapping ever addressing
//!   a different element.
//! * No index escapes this module's users: the backend keeps the maps private and
//!   never hands a `NodeIndex`/`EdgeIndex` out of the crate, so a caller can only
//!   speak in `NodeId`/`EdgeId`.

use ::petgraph::stable_graph::{EdgeIndex, NodeIndex};
use architecture_domain::{EdgeId, NodeId};
use std::collections::BTreeMap;

/// The only place a petgraph index is stored or read.
#[derive(Debug, Clone, Default)]
pub(crate) struct IndexMapping {
    nodes: BTreeMap<NodeId, NodeIndex>,
    edges: BTreeMap<EdgeId, EdgeIndex>,
}

impl IndexMapping {
    /// An empty mapping.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The stored index of a node, if the mapping has one.
    pub(crate) fn node(&self, node: &NodeId) -> Option<NodeIndex> {
        self.nodes.get(node).copied()
    }

    /// The stored index of an edge, if the mapping has one.
    pub(crate) fn edge(&self, edge: &EdgeId) -> Option<EdgeIndex> {
        self.edges.get(edge).copied()
    }

    /// Record the index `add_node` assigned to `node`.
    ///
    /// An entry for the same identifier can only exist while its element is live, so
    /// a call here either adds a new entry or replaces one whose element is gone.
    pub(crate) fn insert_node(&mut self, node: NodeId, index: NodeIndex) {
        self.nodes.insert(node, index);
    }

    /// Record the index `add_edge` assigned to `edge`.
    pub(crate) fn insert_edge(&mut self, edge: EdgeId, index: EdgeIndex) {
        self.edges.insert(edge, index);
    }

    /// Forget a removed node and hand back the index it had.
    pub(crate) fn remove_node(&mut self, node: &NodeId) -> Option<NodeIndex> {
        self.nodes.remove(node)
    }

    /// Forget a removed edge and hand back the index it had.
    pub(crate) fn remove_edge(&mut self, edge: &EdgeId) -> Option<EdgeIndex> {
        self.edges.remove(edge)
    }
}

#[cfg(test)]
mod tests {
    use super::IndexMapping;
    use ::petgraph::stable_graph::{EdgeIndex, NodeIndex};
    use architecture_domain::{EdgeId, NodeId};

    fn node_id(seed: u8) -> NodeId {
        NodeId::from_bytes([seed; 32])
    }

    fn edge_id(seed: u8) -> EdgeId {
        EdgeId::from_bytes([seed; 32])
    }

    /// An insertion is recorded under the domain identifier, and nothing else is.
    #[test]
    fn test_insert_records_the_assigned_index() {
        let mut mapping = IndexMapping::new();
        mapping.insert_node(node_id(1), NodeIndex::new(0));
        mapping.insert_node(node_id(2), NodeIndex::new(1));
        mapping.insert_edge(edge_id(10), EdgeIndex::new(0));

        assert_eq!(mapping.node(&node_id(1)), Some(NodeIndex::new(0)));
        assert_eq!(mapping.node(&node_id(2)), Some(NodeIndex::new(1)));
        assert_eq!(mapping.edge(&edge_id(10)), Some(EdgeIndex::new(0)));
        assert_eq!(mapping.node(&node_id(3)), None);
        assert_eq!(mapping.edge(&edge_id(11)), None);
    }

    /// A removal deletes the entry and hands back the index it had, so the mapping
    /// never keeps an entry for an element that is gone.
    #[test]
    fn test_removal_deletes_the_entry() {
        let mut mapping = IndexMapping::new();
        mapping.insert_node(node_id(1), NodeIndex::new(0));
        mapping.insert_edge(edge_id(10), EdgeIndex::new(0));

        assert_eq!(mapping.remove_node(&node_id(1)), Some(NodeIndex::new(0)));
        assert_eq!(mapping.remove_edge(&edge_id(10)), Some(EdgeIndex::new(0)));
        assert_eq!(mapping.node(&node_id(1)), None);
        assert_eq!(mapping.edge(&edge_id(10)), None);
        assert_eq!(mapping.remove_node(&node_id(1)), None);
        assert_eq!(mapping.remove_edge(&edge_id(10)), None);
    }

    /// `StableGraph` reuses a freed slot, so a reinsertion must replace the mapping
    /// entry instead of adding a second one: after delete-then-insert the identifier
    /// addresses the new element and only the new element.
    #[test]
    fn test_reinsert_after_removal_replaces_the_stale_index() {
        let mut mapping = IndexMapping::new();
        mapping.insert_node(node_id(1), NodeIndex::new(0));
        mapping.insert_node(node_id(2), NodeIndex::new(1));
        assert_eq!(mapping.remove_node(&node_id(2)), Some(NodeIndex::new(1)));

        mapping.insert_node(node_id(2), NodeIndex::new(4));
        assert_eq!(mapping.node(&node_id(2)), Some(NodeIndex::new(4)));
        assert_eq!(mapping.node(&node_id(1)), Some(NodeIndex::new(0)));
    }
}
