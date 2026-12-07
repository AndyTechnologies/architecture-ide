//! Reusable Level A contract suite for [`ArchitectureGraphRepository`].
//!
//! Every function takes a repository reference and asserts one part of the contract
//! through the trait only: nothing here knows which backend it is testing, which
//! storage it uses, or how it indexes. The intended use is one `#[test]` per
//! function in the backend's own test module, so F3 runs exactly this suite against
//! the Petgraph repository and the two backends are compared by the suite, not by a
//! bespoke test each.
//!
//! Covered contract rules:
//!
//! * lifecycle — `create`, `open`, `list`, `drop_graph`, unknown and dropped handles
//! * handle scoping — a handle issued by one repository is rejected by another
//! * nodes and edges — insert, update, remove, counts, point reads
//! * `incoming`/`outgoing`/`edges_of_kind` — ordered by domain identifier, every kind
//! * cycles and parallel edges
//! * an orphan endpoint is rejected and writes nothing
//! * `remove_node` returns exactly the incident edge identifiers it removed
//! * `replace_with` — the reported diff, the duplicate and orphan rejections, and
//!   the all-or-nothing rule
//! * `snapshot` — canonical encoding, insertion-order independence, byte equality
//! * reads are owned values that stay valid after the next mutation
//! * `verify` — consistent content, self-reference reporting
//! * index consistency after a sequence of operations

use architecture_domain::{
    ArchitectureEdge, ArchitectureGraph, ArchitectureGraphRepository, ArchitectureNode, EdgeId,
    EdgeKind, EdgeWrite, EvidenceKind, GraphBatch, GraphCounts, GraphDiff, GraphElement,
    GraphHandle, GraphIssue, GraphRepositoryError, NodeAttributes, NodeId, NodeKind, NodeWrite,
    WorkspaceId,
};

/// Workspace of one suite scenario, so scenarios never share a graph.
fn scenario_workspace(scenario: &str) -> WorkspaceId {
    WorkspaceId::new(format!("/contract-suite/{scenario}"))
}

/// Node identifier with a distinct, content-free digest per seed.
fn node_id(seed: u8) -> NodeId {
    NodeId::from_bytes([seed; 32])
}

/// Edge identifier with a distinct, content-free digest per seed.
fn edge_id(seed: u8) -> EdgeId {
    EdgeId::from_bytes([seed; 32])
}

/// A node shaped like a real one, with the identity supplied as an input.
fn node(workspace: &WorkspaceId, seed: u8, name: &str) -> ArchitectureNode {
    ArchitectureNode::new(
        node_id(seed),
        NodeKind::File,
        name.to_string(),
        None,
        workspace.clone(),
        None,
        None,
        None,
        None,
        NodeAttributes::default(),
    )
}

/// A resolved edge between two node seeds.
fn edge(seed: u8, source: u8, target: u8, kind: EdgeKind) -> ArchitectureEdge {
    ArchitectureEdge::resolved(
        edge_id(seed),
        node_id(source),
        node_id(target),
        kind,
        EvidenceKind::Manifest,
        None,
    )
}

/// The serialised encoding, which is what "identical snapshot" means for two
/// backends: the `ArchitectureGraph` itself, not a structural look-alike.
///
/// `ron` is the serializer that carries domain identifiers as map keys, which JSON
/// cannot do; it is an existing dependency of this crate and no new one is added.
fn encoded(graph: &ArchitectureGraph) -> String {
    ron::ser::to_string(graph).expect("the canonical snapshot is serialisable")
}

/// Build a fresh graph in `workspace` from the given content, in the given order.
fn build(
    repository: &dyn ArchitectureGraphRepository,
    workspace: &WorkspaceId,
    nodes: &[ArchitectureNode],
    edges: &[ArchitectureEdge],
) -> ArchitectureGraph {
    let handle = repository.create(workspace).expect("graph is created");
    for node in nodes {
        repository
            .upsert_node(&handle, node.clone())
            .expect("node is accepted");
    }
    for edge in edges {
        repository
            .insert_edge(&handle, edge.clone())
            .expect("edge is accepted");
    }
    repository.snapshot(&handle).expect("snapshot is encoded")
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

/// A new graph is empty in every read, names its workspace, and encodes with the
/// canonical metadata the boundary assigns — not with one the backend invented.
pub fn empty_graph(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("empty");
    let handle = repository.create(&workspace).expect("graph is created");

    repository.open(&handle).expect("the handle is open");
    assert_eq!(
        repository.counts(&handle).expect("counts are read"),
        GraphCounts { nodes: 0, edges: 0 }
    );
    assert_eq!(repository.node(&handle, &node_id(1)).expect("read"), None);
    assert_eq!(repository.edge(&handle, &edge_id(1)).expect("read"), None);
    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        Vec::new()
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(1)).expect("read"),
        Vec::new()
    );
    assert_eq!(
        repository
            .edges_of_kind(&handle, EdgeKind::Contains)
            .expect("read"),
        Vec::new()
    );
    assert!(
        repository.verify(&handle).expect("verify runs").is_valid(),
        "an empty graph is consistent"
    );

    let snapshot = repository.snapshot(&handle).expect("snapshot");
    assert_eq!(snapshot.workspace_id, workspace);
    assert_eq!(
        snapshot.schema_version,
        ArchitectureGraph::CURRENT_SCHEMA_VERSION
    );
    assert_eq!(snapshot.node_count(), 0);
    assert_eq!(snapshot.edge_count(), 0);
    assert!(
        snapshot.snapshot_id.0.iter().all(|byte| *byte == 0),
        "the encoding carries no snapshot identity of its own"
    );
    assert!(snapshot.analyzer_version.is_empty());

    assert_eq!(
        repository.list(&workspace).expect("list"),
        vec![handle.clone()]
    );
}

/// `create` issues distinct handles, `list` is scoped to its workspace, and
/// `drop_graph` is the only release path: afterwards every method rejects it.
pub fn lifecycle(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("lifecycle");
    assert!(repository.list(&workspace).expect("list").is_empty());

    let first = repository.create(&workspace).expect("first graph");
    let second = repository.create(&workspace).expect("second graph");
    assert_ne!(first, second);

    let mut listed = repository.list(&workspace).expect("list");
    let mut expected = vec![first.clone(), second.clone()];
    listed.sort();
    expected.sort();
    assert_eq!(listed, expected);

    assert!(
        repository
            .list(&scenario_workspace("lifecycle-elsewhere"))
            .expect("list")
            .is_empty(),
        "another workspace lists no graph"
    );

    repository
        .drop_graph(&second)
        .expect("the graph is dropped");
    assert_eq!(
        repository
            .open(&second)
            .expect_err("a dropped handle is gone"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository.list(&workspace).expect("list"),
        vec![first.clone()]
    );
    assert_eq!(
        repository
            .drop_graph(&second)
            .expect_err("dropping twice is rejected"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .counts(&second)
            .expect_err("a dropped handle reads nothing"),
        GraphRepositoryError::InvalidHandle
    );
    repository.open(&first).expect("the survivor is still open");
}

/// Every method rejects a handle this repository never issued, without touching
/// storage. `u64::MAX` is not a token any backend issues in a test run.
pub fn unknown_handles_are_rejected(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("unknown-handle");
    let unknown = GraphHandle::from_repository_token(u64::MAX);

    assert_eq!(
        repository.open(&unknown).expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository.drop_graph(&unknown).expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository.counts(&unknown).expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .node(&unknown, &node_id(1))
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .edge(&unknown, &edge_id(1))
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .outgoing(&unknown, &node_id(1))
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .incoming(&unknown, &node_id(1))
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .edges_of_kind(&unknown, EdgeKind::Imports)
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .upsert_node(&unknown, node(&workspace, 1, "a"))
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .remove_node(&unknown, &node_id(1))
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .insert_edge(&unknown, edge(10, 1, 2, EdgeKind::Imports))
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .remove_edge(&unknown, &edge_id(10))
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository
            .replace_with(&unknown, GraphBatch::replacement(Vec::new(), Vec::new()))
            .expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository.verify(&unknown).expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        repository.snapshot(&unknown).expect_err("unknown handle"),
        GraphRepositoryError::InvalidHandle
    );
}

/// A handle is scoped to the repository instance that issued it, so two backends in
/// one process can never read each other's graph.
pub fn handles_are_repository_scoped(
    issuer: &dyn ArchitectureGraphRepository,
    other: &dyn ArchitectureGraphRepository,
) {
    let workspace = scenario_workspace("scoped-handle");
    let handle = issuer.create(&workspace).expect("graph is created");

    assert_eq!(
        other.open(&handle).expect_err("another repository refuses"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        other
            .counts(&handle)
            .expect_err("another repository refuses"),
        GraphRepositoryError::InvalidHandle
    );
    assert!(
        other.list(&workspace).expect("list").is_empty(),
        "the other repository holds nothing for this workspace"
    );
    issuer
        .open(&handle)
        .expect("the issuing repository still opens it");
}

// ---------------------------------------------------------------------------
// Nodes and edges
// ---------------------------------------------------------------------------

/// Isolated nodes: stored, readable, counted, and connected to nothing.
pub fn isolated_nodes(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("isolated-nodes");
    let handle = repository.create(&workspace).expect("graph is created");

    for seed in 1..=3 {
        assert_eq!(
            repository
                .upsert_node(&handle, node(&workspace, seed, "isolated"))
                .expect("node is written"),
            NodeWrite::Inserted
        );
    }

    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 3, edges: 0 }
    );
    assert_eq!(
        repository.node(&handle, &node_id(2)).expect("read"),
        Some(node(&workspace, 2, "isolated"))
    );
    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        Vec::new()
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(1)).expect("read"),
        Vec::new()
    );
    assert!(repository.verify(&handle).expect("verify").is_valid());
}

/// `upsert_node` reports insert versus update and keeps one node per identifier.
pub fn upsert_node_is_insert_then_update(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("upsert-node");
    let handle = repository.create(&workspace).expect("graph is created");

    let original = node(&workspace, 1, "before");
    assert_eq!(
        repository
            .upsert_node(&handle, original.clone())
            .expect("node is written"),
        NodeWrite::Inserted
    );

    let mut updated = original;
    updated.name = "after".to_string();
    assert_eq!(
        repository
            .upsert_node(&handle, updated.clone())
            .expect("node is written"),
        NodeWrite::Updated
    );

    assert_eq!(
        repository.node(&handle, &node_id(1)).expect("read"),
        Some(updated)
    );
    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 1, edges: 0 }
    );
}

/// One edge: inserted, read back through both directions, updated in place and
/// removed; the second removal is a `NotFound`, not a silent success.
pub fn edge_lifecycle(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("edge-lifecycle");
    let handle = repository.create(&workspace).expect("graph is created");
    repository
        .upsert_node(&handle, node(&workspace, 1, "source"))
        .expect("node is written");
    repository
        .upsert_node(&handle, node(&workspace, 2, "target"))
        .expect("node is written");

    let between = edge(10, 1, 2, EdgeKind::Imports);
    assert_eq!(
        repository
            .insert_edge(&handle, between.clone())
            .expect("edge is written"),
        EdgeWrite::Inserted
    );
    assert_eq!(
        repository.edge(&handle, &edge_id(10)).expect("read"),
        Some(between)
    );
    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        vec![edge_id(10)]
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(2)).expect("read"),
        vec![edge_id(10)]
    );
    assert_eq!(
        repository.outgoing(&handle, &node_id(2)).expect("read"),
        Vec::new()
    );
    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 2, edges: 1 }
    );

    let updated = edge(10, 1, 2, EdgeKind::DependsOn);
    assert_eq!(
        repository
            .insert_edge(&handle, updated.clone())
            .expect("edge is written"),
        EdgeWrite::Updated
    );
    assert_eq!(
        repository.edge(&handle, &edge_id(10)).expect("read"),
        Some(updated.clone())
    );
    assert_eq!(
        repository
            .edges_of_kind(&handle, EdgeKind::Imports)
            .expect("read"),
        Vec::new()
    );
    assert_eq!(
        repository
            .edges_of_kind(&handle, EdgeKind::DependsOn)
            .expect("read"),
        vec![updated]
    );
    assert_eq!(repository.counts(&handle).expect("counts").edges, 1);

    repository
        .remove_edge(&handle, &edge_id(10))
        .expect("edge is removed");
    assert_eq!(repository.edge(&handle, &edge_id(10)).expect("read"), None);
    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        Vec::new()
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(2)).expect("read"),
        Vec::new()
    );
    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 2, edges: 0 }
    );
    assert_eq!(
        repository
            .remove_edge(&handle, &edge_id(10))
            .expect_err("a removed edge is not present"),
        GraphRepositoryError::NotFound(GraphElement::Edge(edge_id(10)))
    );
}

/// Cycles and parallel edges are ordinary content: both parallel edges are
/// addressable and both directions of the cycle are readable.
pub fn cycles_and_parallel_edges(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("cycles-and-parallel-edges");
    let handle = repository.create(&workspace).expect("graph is created");
    for seed in [1, 2] {
        repository
            .upsert_node(&handle, node(&workspace, seed, "n"))
            .expect("node is written");
    }

    repository
        .insert_edge(&handle, edge(10, 1, 2, EdgeKind::Imports))
        .expect("edge is written");
    repository
        .insert_edge(&handle, edge(11, 1, 2, EdgeKind::Imports))
        .expect("parallel edge is written");
    repository
        .insert_edge(&handle, edge(12, 2, 1, EdgeKind::Contains))
        .expect("cycle edge is written");

    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        vec![edge_id(10), edge_id(11)]
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(2)).expect("read"),
        vec![edge_id(10), edge_id(11)]
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(1)).expect("read"),
        vec![edge_id(12)]
    );
    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 2, edges: 3 }
    );
    assert!(repository.verify(&handle).expect("verify").is_valid());
    assert_eq!(
        repository.snapshot(&handle).expect("snapshot").edge_count(),
        3
    );
}

/// `edges_of_kind` returns every kind, ordered by `EdgeId` and filtered exactly.
pub fn every_edge_kind(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("every-edge-kind");
    let handle = repository.create(&workspace).expect("graph is created");
    for seed in [1, 2] {
        repository
            .upsert_node(&handle, node(&workspace, seed, "n"))
            .expect("node is written");
    }

    let kinds = [
        EdgeKind::Contains,
        EdgeKind::Imports,
        EdgeKind::DependsOn,
        EdgeKind::Calls,
        EdgeKind::Implements,
        EdgeKind::Extends,
    ];
    for (index, kind) in kinds.iter().enumerate() {
        let seed = 20 + u8::try_from(index).expect("six kinds fit in a byte");
        repository
            .insert_edge(&handle, edge(seed, 1, 2, *kind))
            .expect("edge is written");
    }

    let mut all_ids = Vec::new();
    for (index, kind) in kinds.iter().enumerate() {
        let seed = 20 + u8::try_from(index).expect("six kinds fit in a byte");
        let found = repository
            .edges_of_kind(&handle, *kind)
            .expect("edges of kind");
        assert_eq!(
            found,
            vec![edge(seed, 1, 2, *kind)],
            "{kind:?} returns exactly its own edge"
        );
        all_ids.push(edge_id(seed));
    }

    all_ids.sort();
    all_ids.dedup();
    assert_eq!(all_ids.len(), kinds.len(), "every kind has its own edge");
}

/// An edge whose endpoint the graph does not hold is rejected, names the missing
/// `NodeId`, and leaves the graph byte-identically untouched.
pub fn orphan_endpoint_is_rejected(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("orphan-endpoint");
    let handle = repository.create(&workspace).expect("graph is created");
    repository
        .upsert_node(&handle, node(&workspace, 1, "only node"))
        .expect("node is written");
    let before = repository.snapshot(&handle).expect("snapshot");

    let missing_target = edge(20, 1, 2, EdgeKind::Imports);
    assert_eq!(
        repository
            .insert_edge(&handle, missing_target)
            .expect_err("the target is not in the graph"),
        GraphRepositoryError::OrphanEndpoint {
            edge_id: edge_id(20),
            missing: node_id(2),
        }
    );
    assert_eq!(repository.edge(&handle, &edge_id(20)).expect("read"), None);
    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 1, edges: 0 }
    );
    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        Vec::new()
    );
    assert_eq!(
        repository.snapshot(&handle).expect("snapshot"),
        before,
        "a rejected edge writes nothing"
    );

    let missing_source = edge(21, 3, 1, EdgeKind::Imports);
    assert_eq!(
        repository
            .insert_edge(&handle, missing_source)
            .expect_err("the source is not in the graph"),
        GraphRepositoryError::OrphanEndpoint {
            edge_id: edge_id(21),
            missing: node_id(3),
        }
    );
    assert_eq!(
        repository.snapshot(&handle).expect("snapshot"),
        before,
        "a rejected edge writes nothing, whichever endpoint is missing"
    );
}

/// `remove_node` returns exactly the incident edge identifiers it removed, and a
/// later read of one of them is `Ok(None)` rather than an error.
pub fn remove_node_returns_removed_incident_edges(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("remove-node");
    let handle = repository.create(&workspace).expect("graph is created");
    for seed in 1..=3 {
        repository
            .upsert_node(&handle, node(&workspace, seed, "n"))
            .expect("node is written");
    }
    repository
        .insert_edge(&handle, edge(10, 1, 2, EdgeKind::Imports))
        .expect("edge is written");
    repository
        .insert_edge(&handle, edge(11, 2, 1, EdgeKind::Imports))
        .expect("edge is written");
    repository
        .insert_edge(&handle, edge(12, 3, 2, EdgeKind::Contains))
        .expect("edge is written");
    repository
        .insert_edge(&handle, edge(13, 1, 3, EdgeKind::DependsOn))
        .expect("edge is written");

    let removed = repository
        .remove_node(&handle, &node_id(2))
        .expect("node is removed");
    assert_eq!(removed, vec![edge_id(10), edge_id(11), edge_id(12)]);
    for removed_edge in &removed {
        assert_eq!(
            repository.edge(&handle, removed_edge).expect("read"),
            None,
            "an edge removed with its node reads as absent"
        );
    }

    assert_eq!(repository.node(&handle, &node_id(2)).expect("read"), None);
    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 2, edges: 1 }
    );
    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        vec![edge_id(13)]
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(3)).expect("read"),
        vec![edge_id(13)]
    );
    assert!(repository.verify(&handle).expect("verify").is_valid());
    assert_eq!(
        repository
            .remove_node(&handle, &node_id(2))
            .expect_err("the node is already gone"),
        GraphRepositoryError::NotFound(GraphElement::Node(node_id(2)))
    );
}

// ---------------------------------------------------------------------------
// Bulk ingestion
// ---------------------------------------------------------------------------

/// `replace_with` replaces the whole content and reports exactly what changed, in
/// domain-identifier order. An unchanged batch reports an empty diff.
pub fn replace_with_reports_the_diff(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("replace-with-diff");
    let handle = repository.create(&workspace).expect("graph is created");
    repository
        .upsert_node(&handle, node(&workspace, 1, "one"))
        .expect("node is written");
    repository
        .upsert_node(&handle, node(&workspace, 2, "two"))
        .expect("node is written");
    repository
        .insert_edge(&handle, edge(10, 1, 2, EdgeKind::Imports))
        .expect("edge is written");

    let renamed = node(&workspace, 1, "one renamed");
    let added = node(&workspace, 3, "three");
    let added_edge = edge(11, 1, 3, EdgeKind::Contains);
    let diff = repository
        .replace_with(
            &handle,
            GraphBatch::replacement(
                vec![renamed.clone(), added.clone()],
                vec![added_edge.clone()],
            ),
        )
        .expect("batch is ingested");

    assert_eq!(diff.added_nodes, vec![node_id(3)]);
    assert_eq!(diff.removed_nodes, vec![node_id(2)]);
    assert_eq!(diff.added_edges, vec![edge_id(11)]);
    assert_eq!(diff.removed_edges, vec![edge_id(10)]);
    assert_eq!(diff.nodes_changed, vec![node_id(1)]);

    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 2, edges: 1 }
    );
    assert_eq!(
        repository.node(&handle, &node_id(1)).expect("read"),
        Some(renamed.clone())
    );
    assert_eq!(
        repository.node(&handle, &node_id(2)).expect("read"),
        None,
        "the previous content is gone"
    );
    assert_eq!(
        repository.edge(&handle, &edge_id(11)).expect("read"),
        Some(added_edge.clone())
    );

    let unchanged = repository
        .replace_with(
            &handle,
            GraphBatch::replacement(vec![renamed, added], vec![added_edge]),
        )
        .expect("batch is ingested");
    assert_eq!(unchanged, GraphDiff::default());
}

/// A rejected batch writes nothing: the previous content still encodes exactly as
/// it did before the call.
pub fn replace_with_is_atomic(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("replace-with-atomic");
    let handle = repository.create(&workspace).expect("graph is created");
    repository
        .upsert_node(&handle, node(&workspace, 1, "one"))
        .expect("node is written");
    repository
        .upsert_node(&handle, node(&workspace, 2, "two"))
        .expect("node is written");
    repository
        .insert_edge(&handle, edge(10, 1, 2, EdgeKind::Imports))
        .expect("edge is written");
    let before = repository.snapshot(&handle).expect("snapshot");

    let rejected = repository
        .replace_with(
            &handle,
            GraphBatch::replacement(
                vec![node(&workspace, 1, "changed")],
                vec![edge(20, 1, 4, EdgeKind::Imports)],
            ),
        )
        .expect_err("the batch names a node it does not contain");
    assert_eq!(
        rejected,
        GraphRepositoryError::BatchElement {
            index: 0,
            problem: Box::new(GraphRepositoryError::OrphanEndpoint {
                edge_id: edge_id(20),
                missing: node_id(4),
            }),
        }
    );

    assert_eq!(
        repository.snapshot(&handle).expect("snapshot"),
        before,
        "the failed batch left the previous content intact"
    );
    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 2, edges: 1 }
    );
    assert_eq!(
        repository.node(&handle, &node_id(1)).expect("read"),
        Some(node(&workspace, 1, "one")),
        "no element of the rejected batch was written"
    );
}

/// Duplicate identifiers and the unsupported incremental mode are rejected, and
/// neither leaves anything written.
pub fn batch_validation(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("batch-validation");
    let handle = repository.create(&workspace).expect("graph is created");
    repository
        .upsert_node(&handle, node(&workspace, 1, "one"))
        .expect("node is written");
    let before = repository.snapshot(&handle).expect("snapshot");

    let duplicate_nodes = repository
        .replace_with(
            &handle,
            GraphBatch::replacement(
                vec![node(&workspace, 1, "a"), node(&workspace, 1, "b")],
                Vec::new(),
            ),
        )
        .expect_err("the batch repeats a node identifier");
    assert_eq!(
        duplicate_nodes,
        GraphRepositoryError::BatchElement {
            index: 1,
            problem: Box::new(GraphRepositoryError::AlreadyExists(GraphElement::Node(
                node_id(1)
            ))),
        }
    );

    let duplicate_edges = repository
        .replace_with(
            &handle,
            GraphBatch::replacement(
                vec![node(&workspace, 1, "one"), node(&workspace, 2, "two")],
                vec![
                    edge(10, 1, 2, EdgeKind::Imports),
                    edge(10, 1, 2, EdgeKind::Imports),
                ],
            ),
        )
        .expect_err("the batch repeats an edge identifier");
    assert_eq!(
        duplicate_edges,
        GraphRepositoryError::BatchElement {
            index: 1,
            problem: Box::new(GraphRepositoryError::AlreadyExists(GraphElement::Edge(
                edge_id(10)
            ))),
        }
    );

    let mut incremental = GraphBatch::replacement(Vec::new(), Vec::new());
    incremental.replace = false;
    assert_eq!(
        repository
            .replace_with(&handle, incremental)
            .expect_err("incremental ingestion is not part of this contract version"),
        GraphRepositoryError::UnsupportedBatch
    );

    assert_eq!(
        repository.snapshot(&handle).expect("snapshot"),
        before,
        "no rejected batch wrote anything"
    );
}

// ---------------------------------------------------------------------------
// Snapshot
// ---------------------------------------------------------------------------

/// The encoding is a function of the content, not of the insertion order: three
/// build orders produce one byte-identical snapshot, ordered strictly by domain
/// identifier.
pub fn snapshot_is_insertion_order_independent(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("snapshot-order");
    let nodes: Vec<ArchitectureNode> = (1..=5).map(|seed| node(&workspace, seed, "n")).collect();
    let edges = vec![
        edge(10, 1, 2, EdgeKind::Imports),
        edge(11, 1, 2, EdgeKind::Imports),
        edge(12, 2, 3, EdgeKind::Contains),
        edge(13, 3, 4, EdgeKind::DependsOn),
        edge(14, 4, 1, EdgeKind::Calls),
        edge(15, 4, 5, EdgeKind::Extends),
    ];

    let forward = build(repository, &workspace, &nodes, &edges);

    let mut reversed_nodes = nodes.clone();
    reversed_nodes.reverse();
    let mut reversed_edges = edges.clone();
    reversed_edges.reverse();
    let reversed = build(repository, &workspace, &reversed_nodes, &reversed_edges);

    let interleaved_nodes = vec![
        nodes[2].clone(),
        nodes[0].clone(),
        nodes[4].clone(),
        nodes[1].clone(),
        nodes[3].clone(),
    ];
    let interleaved_edges = vec![
        edges[3].clone(),
        edges[0].clone(),
        edges[5].clone(),
        edges[2].clone(),
        edges[4].clone(),
        edges[1].clone(),
    ];
    let interleaved = build(
        repository,
        &workspace,
        &interleaved_nodes,
        &interleaved_edges,
    );

    assert_eq!(forward, reversed, "the encoding ignores insertion order");
    assert_eq!(forward, interleaved, "the encoding ignores insertion order");
    assert_eq!(
        encoded(&forward),
        encoded(&reversed),
        "two build orders encode to identical bytes"
    );
    assert_eq!(
        encoded(&forward),
        encoded(&interleaved),
        "two build orders encode to identical bytes"
    );

    assert_eq!(forward.node_count(), 5);
    assert_eq!(forward.edge_count(), 6);

    let node_ids: Vec<NodeId> = forward.nodes.keys().copied().collect();
    let mut sorted_node_ids = node_ids.clone();
    sorted_node_ids.sort();
    assert_eq!(node_ids, sorted_node_ids, "nodes ascend by NodeId");

    let edge_ids: Vec<EdgeId> = forward.edges.keys().copied().collect();
    let mut sorted_edge_ids = edge_ids.clone();
    sorted_edge_ids.sort();
    assert_eq!(edge_ids, sorted_edge_ids, "edges ascend by EdgeId");
}

// ---------------------------------------------------------------------------
// Reads, verify and long-run consistency
// ---------------------------------------------------------------------------

/// Reads hand out owned values: a later mutation never changes a value the caller
/// already holds.
pub fn reads_are_owned_values(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("owned-reads");
    let handle = repository.create(&workspace).expect("graph is created");
    repository
        .upsert_node(&handle, node(&workspace, 1, "before"))
        .expect("node is written");
    repository
        .upsert_node(&handle, node(&workspace, 2, "target"))
        .expect("node is written");

    let read = repository
        .node(&handle, &node_id(1))
        .expect("read")
        .expect("the node exists");
    let mut updated = read.clone();
    updated.name = "after".to_string();
    repository
        .upsert_node(&handle, updated)
        .expect("node is written");
    assert_eq!(
        read.name, "before",
        "the owned value did not change with the next write"
    );
    assert_eq!(
        repository
            .node(&handle, &node_id(1))
            .expect("read")
            .expect("the node exists")
            .name,
        "after"
    );

    let between = edge(10, 1, 2, EdgeKind::Imports);
    repository
        .insert_edge(&handle, between.clone())
        .expect("edge is written");
    let outgoing_before = repository.outgoing(&handle, &node_id(1)).expect("read");
    repository
        .insert_edge(&handle, edge(11, 1, 2, EdgeKind::Contains))
        .expect("edge is written");
    assert_eq!(
        outgoing_before,
        vec![edge_id(10)],
        "the owned list did not change with the next write"
    );
    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        vec![edge_id(10), edge_id(11)]
    );

    let edge_before = repository
        .edge(&handle, &edge_id(10))
        .expect("read")
        .expect("the edge exists");
    repository
        .remove_edge(&handle, &edge_id(10))
        .expect("edge is removed");
    assert_eq!(edge_before, between, "the owned edge outlived the removal");

    let snapshot_before = repository.snapshot(&handle).expect("snapshot");
    repository
        .remove_node(&handle, &node_id(2))
        .expect("node is removed");
    assert_eq!(
        snapshot_before.node_count(),
        2,
        "the owned snapshot did not change with the next write"
    );
    assert_eq!(
        repository.snapshot(&handle).expect("snapshot").node_count(),
        1
    );
}

/// `verify` is valid for content the repository built and reports a
/// self-reference the graph holds; `Contains` is the only kind allowed to be
/// self-referential.
pub fn verify_reports_inconsistent_content(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("verify");
    let handle = repository.create(&workspace).expect("graph is created");
    repository
        .upsert_node(&handle, node(&workspace, 1, "n"))
        .expect("node is written");
    assert!(repository.verify(&handle).expect("verify").is_valid());

    repository
        .insert_edge(&handle, edge(10, 1, 1, EdgeKind::DependsOn))
        .expect("edge is written");
    let verification = repository.verify(&handle).expect("verify");
    assert!(!verification.is_valid());
    assert!(
        verification.issues.contains(&GraphIssue::SelfReference {
            edge_id: edge_id(10)
        }),
        "the self-referencing edge is reported"
    );

    repository
        .insert_edge(&handle, edge(11, 1, 1, EdgeKind::Contains))
        .expect("edge is written");
    assert!(
        !repository
            .verify(&handle)
            .expect("verify")
            .issues
            .iter()
            .any(|issue| matches!(issue, GraphIssue::SelfReference { edge_id: reported } if *reported == edge_id(11))),
        "containment may be self-referential"
    );
}

/// After a sequence of removals, reinsertions and endpoint changes, every index
/// still agrees with the content: the graph equals a fresh build of the same
/// content.
pub fn index_consistency_after_many_operations(repository: &dyn ArchitectureGraphRepository) {
    let workspace = scenario_workspace("index-consistency");
    let handle = repository.create(&workspace).expect("graph is created");
    for seed in 1..=4 {
        repository
            .upsert_node(&handle, node(&workspace, seed, "n"))
            .expect("node is written");
    }
    repository
        .insert_edge(&handle, edge(10, 1, 2, EdgeKind::Imports))
        .expect("edge is written");
    repository
        .insert_edge(&handle, edge(11, 1, 3, EdgeKind::Imports))
        .expect("edge is written");
    repository
        .insert_edge(&handle, edge(12, 2, 3, EdgeKind::Contains))
        .expect("edge is written");
    repository
        .insert_edge(&handle, edge(13, 3, 4, EdgeKind::DependsOn))
        .expect("edge is written");

    let removed = repository
        .remove_node(&handle, &node_id(3))
        .expect("node is removed");
    assert_eq!(removed, vec![edge_id(11), edge_id(12), edge_id(13)]);
    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 3, edges: 1 }
    );
    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        vec![edge_id(10)]
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(2)).expect("read"),
        vec![edge_id(10)]
    );

    repository
        .upsert_node(&handle, node(&workspace, 3, "n"))
        .expect("node is written again");
    repository
        .insert_edge(&handle, edge(12, 2, 3, EdgeKind::Imports))
        .expect("edge is written again");
    assert_eq!(
        repository.outgoing(&handle, &node_id(2)).expect("read"),
        vec![edge_id(12)]
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(3)).expect("read"),
        vec![edge_id(12)]
    );

    assert_eq!(
        repository
            .insert_edge(&handle, edge(10, 1, 4, EdgeKind::Imports))
            .expect("the endpoint change is written"),
        EdgeWrite::Updated
    );
    assert_eq!(
        repository.outgoing(&handle, &node_id(1)).expect("read"),
        vec![edge_id(10)]
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(2)).expect("read"),
        Vec::new(),
        "the previous endpoint no longer lists the edge"
    );
    assert_eq!(
        repository.incoming(&handle, &node_id(4)).expect("read"),
        vec![edge_id(10)]
    );
    assert_eq!(
        repository.counts(&handle).expect("counts"),
        GraphCounts { nodes: 4, edges: 2 }
    );
    assert!(repository.verify(&handle).expect("verify").is_valid());

    let expected = build(
        repository,
        &workspace,
        &[
            node(&workspace, 1, "n"),
            node(&workspace, 2, "n"),
            node(&workspace, 3, "n"),
            node(&workspace, 4, "n"),
        ],
        &[
            edge(10, 1, 4, EdgeKind::Imports),
            edge(12, 2, 3, EdgeKind::Imports),
        ],
    );
    assert_eq!(
        repository.snapshot(&handle).expect("snapshot"),
        expected,
        "the mutated graph encodes like a fresh build of the same content"
    );
}
