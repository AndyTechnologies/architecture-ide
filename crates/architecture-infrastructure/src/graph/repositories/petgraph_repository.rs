//! The Petgraph graph repository: the `StableGraph` backend.
//!
//! This backend is the second implementation of the `ArchitectureGraphRepository`
//! business contract and it is proved by the same Level A suite as the Legacy
//! backend, not by a test of its own. The structure of `StableGraph` is decided by
//! `docs/rfc/f0.2/PETGRAPH-EVALUATION.md` §6: with `petgraph::Graph` a single node
//! removal made 3 of 6 stored edge handles address different edges and let a stale
//! handle remove an edge nobody requested (§3.2, §3.3); `StableGraph` leaves a
//! tombstone and every survivor keeps its index.
//!
//! Concurrency model, deliberately identical to `LegacyGraphRepository`: one
//! `RwLock` around the open graphs. Every read clones the owned value it returns
//! while holding a read lock, so no returned value borrows from the lock.
//! `replace_with` builds the replacement off-lock and swaps it under a write lock, so
//! a reader sees the content before or after the swap and never a half state. A
//! poisoned lock is mapped to [`GraphRepositoryError::Poisoned`] by the two lock
//! helpers below; there is no `unwrap` on a lock in this module.

use crate::graph::petgraph::petgraph_graph::PetgraphGraph;
use architecture_domain::{
    ArchitectureEdge, ArchitectureGraph, ArchitectureGraphRepository, ArchitectureNode, EdgeId,
    EdgeKind, EdgeWrite, GraphBatch, GraphCounts, GraphDiff, GraphHandle, GraphRepositoryError,
    GraphVerification, NodeId, NodeWrite, WorkspaceId,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Lowest token this backend mints.
///
/// The contract requires that a handle issued by one repository is refused by every
/// other repository in the process, whichever backend it belongs to. The Legacy
/// backend mints from a counter starting at 1, and this backend must not reuse those
/// values, so it owns the upper half of the token space. The two ranges are disjoint
/// by construction, which gives the guarantee without changing the Legacy backend.
const FIRST_HANDLE_TOKEN: u64 = 1u64 << 32;

/// Process-wide source of graph handle tokens for this backend.
static NEXT_HANDLE_TOKEN: AtomicU64 = AtomicU64::new(FIRST_HANDLE_TOKEN);

/// Mint the next handle token. Strictly increasing and never repeats.
fn next_handle_token() -> u64 {
    NEXT_HANDLE_TOKEN.fetch_add(1, Ordering::Relaxed)
}

/// One open graph: the workspace it belongs to and its storage.
#[derive(Debug)]
struct GraphSlot {
    workspace: WorkspaceId,
    graph: PetgraphGraph,
}

/// Everything the one lock protects.
#[derive(Debug)]
struct RepositoryState {
    graphs: BTreeMap<GraphHandle, GraphSlot>,
}

/// The Petgraph backend: `StableGraph` storage, one `RwLock`, typed errors only.
pub struct PetgraphGraphRepository {
    state: RwLock<RepositoryState>,
}

impl PetgraphGraphRepository {
    /// Create an empty repository holding no graph.
    pub fn new() -> Self {
        Self {
            state: RwLock::new(RepositoryState {
                graphs: BTreeMap::new(),
            }),
        }
    }
}

impl Default for PetgraphGraphRepository {
    fn default() -> Self {
        Self::new()
    }
}

/// Read the repository state, or report the poison instead of panicking.
fn read_state(
    repository: &PetgraphGraphRepository,
) -> Result<RwLockReadGuard<'_, RepositoryState>, GraphRepositoryError> {
    repository
        .state
        .read()
        .map_err(|_| GraphRepositoryError::Poisoned)
}

/// Write the repository state, or report the poison instead of panicking.
fn write_state(
    repository: &PetgraphGraphRepository,
) -> Result<RwLockWriteGuard<'_, RepositoryState>, GraphRepositoryError> {
    repository
        .state
        .write()
        .map_err(|_| GraphRepositoryError::Poisoned)
}

/// The open graph behind `handle`, or `InvalidHandle` when this repository never
/// issued it (or already dropped it).
fn slot<'a>(
    state: &'a RepositoryState,
    handle: &GraphHandle,
) -> Result<&'a GraphSlot, GraphRepositoryError> {
    state
        .graphs
        .get(handle)
        .ok_or(GraphRepositoryError::InvalidHandle)
}

/// The mutable open graph behind `handle`.
fn slot_mut<'a>(
    state: &'a mut RepositoryState,
    handle: &GraphHandle,
) -> Result<&'a mut GraphSlot, GraphRepositoryError> {
    state
        .graphs
        .get_mut(handle)
        .ok_or(GraphRepositoryError::InvalidHandle)
}

impl ArchitectureGraphRepository for PetgraphGraphRepository {
    fn create(&self, workspace: &WorkspaceId) -> Result<GraphHandle, GraphRepositoryError> {
        let mut state = write_state(self)?;
        let handle = GraphHandle::from_repository_token(next_handle_token());
        state.graphs.insert(
            handle.clone(),
            GraphSlot {
                workspace: workspace.clone(),
                graph: PetgraphGraph::new(workspace.clone()),
            },
        );
        Ok(handle)
    }

    fn open(&self, handle: &GraphHandle) -> Result<(), GraphRepositoryError> {
        let state = read_state(self)?;
        slot(&state, handle).map(|_| ())
    }

    fn drop_graph(&self, handle: &GraphHandle) -> Result<(), GraphRepositoryError> {
        let mut state = write_state(self)?;
        state
            .graphs
            .remove(handle)
            .map(|_| ())
            .ok_or(GraphRepositoryError::InvalidHandle)
    }

    fn list(&self, workspace: &WorkspaceId) -> Result<Vec<GraphHandle>, GraphRepositoryError> {
        let state = read_state(self)?;
        Ok(state
            .graphs
            .iter()
            .filter(|(_, graph)| &graph.workspace == workspace)
            .map(|(handle, _)| handle.clone())
            .collect())
    }

    fn upsert_node(
        &self,
        handle: &GraphHandle,
        node: ArchitectureNode,
    ) -> Result<NodeWrite, GraphRepositoryError> {
        let mut state = write_state(self)?;
        Ok(slot_mut(&mut state, handle)?.graph.upsert_node(node))
    }

    fn remove_node(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let mut state = write_state(self)?;
        slot_mut(&mut state, handle)?.graph.remove_node(node)
    }

    fn insert_edge(
        &self,
        handle: &GraphHandle,
        edge: ArchitectureEdge,
    ) -> Result<EdgeWrite, GraphRepositoryError> {
        let mut state = write_state(self)?;
        slot_mut(&mut state, handle)?.graph.insert_edge(edge)
    }

    fn remove_edge(&self, handle: &GraphHandle, edge: &EdgeId) -> Result<(), GraphRepositoryError> {
        let mut state = write_state(self)?;
        slot_mut(&mut state, handle)?.graph.remove_edge(edge)
    }

    fn node(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Option<ArchitectureNode>, GraphRepositoryError> {
        let state = read_state(self)?;
        Ok(slot(&state, handle)?.graph.node(node).cloned())
    }

    fn edge(
        &self,
        handle: &GraphHandle,
        edge: &EdgeId,
    ) -> Result<Option<ArchitectureEdge>, GraphRepositoryError> {
        let state = read_state(self)?;
        Ok(slot(&state, handle)?.graph.edge(edge).cloned())
    }

    fn outgoing(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let state = read_state(self)?;
        Ok(slot(&state, handle)?.graph.outgoing(node))
    }

    fn incoming(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let state = read_state(self)?;
        Ok(slot(&state, handle)?.graph.incoming(node))
    }

    fn edges_of_kind(
        &self,
        handle: &GraphHandle,
        kind: EdgeKind,
    ) -> Result<Vec<ArchitectureEdge>, GraphRepositoryError> {
        let state = read_state(self)?;
        Ok(slot(&state, handle)?.graph.edges_of_kind(kind))
    }

    fn counts(&self, handle: &GraphHandle) -> Result<GraphCounts, GraphRepositoryError> {
        let state = read_state(self)?;
        Ok(slot(&state, handle)?.graph.counts())
    }

    fn replace_with(
        &self,
        handle: &GraphHandle,
        batch: GraphBatch,
    ) -> Result<GraphDiff, GraphRepositoryError> {
        // The handle and the workspace are read under a read lock; the replacement is
        // then built entirely off-lock, so a rejection cannot have written anything and
        // a reader never observes a half-built graph.
        let workspace = {
            let state = read_state(self)?;
            slot(&state, handle)?.workspace.clone()
        };
        let replacement = PetgraphGraph::from_batch(workspace, &batch)?;

        let mut state = write_state(self)?;
        let target = slot_mut(&mut state, handle)?;
        let diff = PetgraphGraph::diff(&target.graph, &replacement);
        target.graph = replacement;
        Ok(diff)
    }

    fn verify(&self, handle: &GraphHandle) -> Result<GraphVerification, GraphRepositoryError> {
        let state = read_state(self)?;
        Ok(slot(&state, handle)?.graph.verify())
    }

    fn snapshot(&self, handle: &GraphHandle) -> Result<ArchitectureGraph, GraphRepositoryError> {
        let state = read_state(self)?;
        Ok(slot(&state, handle)?.graph.snapshot())
    }
}

#[cfg(test)]
mod tests {
    use super::{PetgraphGraphRepository, read_state, write_state};
    use crate::graph::contract_suite;
    use architecture_domain::{ArchitectureGraphRepository, GraphRepositoryError, WorkspaceId};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    /// The whole Level A contract suite, one test per contract rule. These are the
    /// same 18 functions the Legacy backend runs, called unchanged.
    #[test]
    fn empty_graph_contract() {
        contract_suite::empty_graph(&PetgraphGraphRepository::new());
    }

    #[test]
    fn lifecycle_contract() {
        contract_suite::lifecycle(&PetgraphGraphRepository::new());
    }

    #[test]
    fn unknown_handles_are_rejected_contract() {
        contract_suite::unknown_handles_are_rejected(&PetgraphGraphRepository::new());
    }

    #[test]
    fn handles_are_repository_scoped_contract() {
        let issuer = PetgraphGraphRepository::new();
        let other = PetgraphGraphRepository::new();
        contract_suite::handles_are_repository_scoped(&issuer, &other);
    }

    #[test]
    fn isolated_nodes_contract() {
        contract_suite::isolated_nodes(&PetgraphGraphRepository::new());
    }

    #[test]
    fn upsert_node_is_insert_then_update_contract() {
        contract_suite::upsert_node_is_insert_then_update(&PetgraphGraphRepository::new());
    }

    #[test]
    fn edge_lifecycle_contract() {
        contract_suite::edge_lifecycle(&PetgraphGraphRepository::new());
    }

    #[test]
    fn cycles_and_parallel_edges_contract() {
        contract_suite::cycles_and_parallel_edges(&PetgraphGraphRepository::new());
    }

    #[test]
    fn every_edge_kind_contract() {
        contract_suite::every_edge_kind(&PetgraphGraphRepository::new());
    }

    #[test]
    fn orphan_endpoint_is_rejected_contract() {
        contract_suite::orphan_endpoint_is_rejected(&PetgraphGraphRepository::new());
    }

    #[test]
    fn remove_node_returns_removed_incident_edges_contract() {
        contract_suite::remove_node_returns_removed_incident_edges(&PetgraphGraphRepository::new());
    }

    #[test]
    fn replace_with_reports_the_diff_contract() {
        contract_suite::replace_with_reports_the_diff(&PetgraphGraphRepository::new());
    }

    #[test]
    fn replace_with_is_atomic_contract() {
        contract_suite::replace_with_is_atomic(&PetgraphGraphRepository::new());
    }

    #[test]
    fn batch_validation_contract() {
        contract_suite::batch_validation(&PetgraphGraphRepository::new());
    }

    #[test]
    fn snapshot_is_insertion_order_independent_contract() {
        contract_suite::snapshot_is_insertion_order_independent(&PetgraphGraphRepository::new());
    }

    #[test]
    fn reads_are_owned_values_contract() {
        contract_suite::reads_are_owned_values(&PetgraphGraphRepository::new());
    }

    #[test]
    fn verify_reports_inconsistent_content_contract() {
        contract_suite::verify_reports_inconsistent_content(&PetgraphGraphRepository::new());
    }

    #[test]
    fn index_consistency_after_many_operations_contract() {
        contract_suite::index_consistency_after_many_operations(&PetgraphGraphRepository::new());
    }

    /// The backend is usable through a trait object, which is what the contract suite
    /// and every consumer require: object safe, `Send` and `Sync`.
    #[test]
    fn petgraph_repository_is_an_object_safe_send_sync_contract() {
        fn assert_send_sync<T: Send + Sync + ?Sized>(_: &T) {}

        let boxed: Box<dyn ArchitectureGraphRepository> = Box::new(PetgraphGraphRepository::new());
        assert_send_sync(&boxed);

        let reference: &dyn ArchitectureGraphRepository = boxed.as_ref();
        assert_send_sync(reference);
    }

    /// A writer that panics while holding the lock poisons it; every later call
    /// reports `Poisoned` instead of panicking on the guard. The lock discipline is
    /// the same one the Legacy backend uses, so it is proved the same way.
    #[test]
    fn poisoned_lock_maps_to_typed_error() {
        let repository = PetgraphGraphRepository::new();
        let workspace = WorkspaceId::new("/poisoned-petgraph".to_string());
        let handle = repository
            .create(&workspace)
            .expect("the graph is created before the poison");

        let poisoned = catch_unwind(AssertUnwindSafe(|| {
            let _guard = write_state(&repository).expect("the lock is healthy");
            panic!("poison the lock on purpose");
        }));
        assert!(poisoned.is_err(), "the writer panicked as designed");

        assert_eq!(
            read_state(&repository).expect_err("the lock is poisoned"),
            GraphRepositoryError::Poisoned
        );
        assert_eq!(
            repository
                .counts(&handle)
                .expect_err("a poisoned repository reports the poison"),
            GraphRepositoryError::Poisoned
        );
        assert_eq!(
            repository
                .create(&workspace)
                .expect_err("a poisoned repository reports the poison"),
            GraphRepositoryError::Poisoned
        );
        assert_eq!(
            repository
                .drop_graph(&handle)
                .expect_err("a poisoned repository reports the poison"),
            GraphRepositoryError::Poisoned
        );
    }
}
