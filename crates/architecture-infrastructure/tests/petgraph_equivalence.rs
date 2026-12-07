//! Level A equivalence: Legacy (`BTreeMap`) versus Petgraph (`StableGraph`).
//!
//! The 18-function contract suite is run against each backend by its own unit test
//! module (`graph::repositories::legacy_repository`,
//! `graph::repositories::petgraph_repository`), so each backend is proved by the same
//! assertions. This file proves the other half of S11: that the two backends hold
//! *identical logical content* and produce one byte-identical canonical snapshot, so
//! the abstraction is real rather than theoretical.
//!
//! Three properties are checked:
//!
//! 1. **Snapshot equivalence.** The same content, built through the same calls,
//!    encodes to the same bytes. `ron` is the encoding the contract suite already
//!    uses for "identical snapshot"; it is an existing dependency and no new one is
//!    added for the test.
//! 2. **Insertion-order independence, cross-backend.** The same content built in
//!    several orders — including deterministic pseudo-random permutations — produces
//!    one identical snapshot on each backend and the same snapshot across backends.
//!    The F0.2 evaluation (§3.7, §8) observed that raw `edges_directed` order and
//!    `algo::toposort` order both changed with insertion order, so this test would
//!    catch a backend that let library order reach the encoding.
//! 3. **Behavioural equivalence under churn.** The same operation sequence — updates,
//!    a node removal that returns incident edges, a reinsertion into a freed slot, an
//!    endpoint change, a self-loop and a ``replace_with`` batch — produces the same
//!    returned values, the same counts, the same `verify` result and the same
//!    snapshot bytes after every single step.
//!
//! Nothing here selects a backend: choosing between them belongs to the composition
//! root, so both are constructed explicitly.

use architecture_domain::{
    ArchitectureEdge, ArchitectureGraph, ArchitectureGraphRepository, ArchitectureNode, EdgeId,
    EdgeKind, EvidenceKind, GraphBatch, GraphRepositoryError, GraphVerification, NodeAttributes,
    NodeId, NodeKind, WorkspaceId,
};
use architecture_infrastructure::graph::repositories::{
    LegacyGraphRepository, PetgraphGraphRepository,
};

/// The production workspace of one scenario, shared by both backends so the
/// snapshots differ only in storage.
fn workspace() -> WorkspaceId {
    WorkspaceId::new("/equivalence".to_string())
}

/// Node identifier with a distinct digest per seed.
fn node_id(seed: u8) -> NodeId {
    NodeId::from_bytes([seed; 32])
}

/// Edge identifier with a distinct digest per seed.
fn edge_id(seed: u8) -> EdgeId {
    EdgeId::from_bytes([seed; 32])
}

/// A node shaped like a real one.
fn node(seed: u8, name: &str) -> ArchitectureNode {
    ArchitectureNode::new(
        node_id(seed),
        NodeKind::File,
        name.to_string(),
        None,
        workspace(),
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

/// The canonical encoding, which is what "byte-identical snapshot" means here.
fn encoded(graph: &ArchitectureGraph) -> String {
    ron::ser::to_string(graph).expect("the canonical snapshot is serialisable")
}

/// Eight nodes and twelve edges: all six `EdgeKind`s, a parallel pair (`10`/`11`),
/// a cycle (`10`, `12`, `13`) and a self-referential `Contains` edge (`17`).
fn corpus() -> (Vec<ArchitectureNode>, Vec<ArchitectureEdge>) {
    let nodes = [
        (1, "workspace"),
        (2, "crate-a"),
        (3, "crate-b"),
        (4, "module-a"),
        (5, "module-b"),
        (6, "file-a"),
        (7, "file-b"),
        (8, "external"),
    ]
    .into_iter()
    .map(|(seed, name)| node(seed, name))
    .collect();

    let edges = vec![
        edge(10, 1, 2, EdgeKind::Imports),
        edge(11, 1, 2, EdgeKind::Imports),
        edge(12, 2, 3, EdgeKind::Contains),
        edge(13, 3, 1, EdgeKind::DependsOn),
        edge(14, 4, 5, EdgeKind::Calls),
        edge(15, 5, 6, EdgeKind::Implements),
        edge(16, 6, 7, EdgeKind::Extends),
        edge(17, 7, 7, EdgeKind::Contains),
        edge(18, 2, 4, EdgeKind::Contains),
        edge(19, 3, 5, EdgeKind::Contains),
        edge(20, 7, 8, EdgeKind::DependsOn),
        edge(21, 8, 1, EdgeKind::DependsOn),
    ];
    (nodes, edges)
}

/// Build the content into a fresh graph of `repository` and encode it.
fn build_and_encode(
    repository: &dyn ArchitectureGraphRepository,
    nodes: &[ArchitectureNode],
    edges: &[ArchitectureEdge],
) -> String {
    let handle = repository.create(&workspace()).expect("graph is created");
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
    encoded(&repository.snapshot(&handle).expect("snapshot is encoded"))
}

/// Deterministic permutation, so the test needs no `rand` dependency and a failure is
/// reproducible from the seed alone.
fn permuted<T: Clone>(items: &[T], seed: u64) -> Vec<T> {
    let mut result = items.to_vec();
    let mut state = seed;
    for index in (1..result.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let swap = (state % (index as u64 + 1)) as usize;
        result.swap(index, swap);
    }
    result
}

/// The same content built through the same calls encodes to the same bytes in both
/// backends, and the encoded bytes are non-trivial.
#[test]
fn identical_content_encodes_byte_identically_in_both_backends() {
    let (nodes, edges) = corpus();
    let legacy = LegacyGraphRepository::new();
    let petgraph = PetgraphGraphRepository::new();

    let legacy_bytes = build_and_encode(&legacy, &nodes, &edges);
    let petgraph_bytes = build_and_encode(&petgraph, &nodes, &edges);

    assert_eq!(
        legacy_bytes, petgraph_bytes,
        "two backends holding the same content encode to identical bytes"
    );
    assert_eq!(nodes.len(), 8);
    assert_eq!(edges.len(), 12);
    assert!(
        legacy_bytes.contains("workspace_id"),
        "the encoding is the canonical snapshot, not an empty string"
    );
}

/// Four build orders — forward, reversed and two deterministic permutations — produce
/// one identical snapshot on each backend and across backends.
#[test]
fn insertion_order_permutations_produce_one_snapshot_on_both_backends() {
    let (nodes, edges) = corpus();
    let mut reversed_nodes = nodes.clone();
    reversed_nodes.reverse();
    let mut reversed_edges = edges.clone();
    reversed_edges.reverse();

    let orders = [
        ("forward", nodes.clone(), edges.clone()),
        ("reversed", reversed_nodes, reversed_edges),
        (
            "permuted-a",
            permuted(&nodes, 0x5eed_0001),
            permuted(&edges, 0x5eed_0002),
        ),
        (
            "permuted-b",
            permuted(&nodes, 0x5eed_0003),
            permuted(&edges, 0x5eed_0004),
        ),
    ];

    let legacy = LegacyGraphRepository::new();
    let petgraph = PetgraphGraphRepository::new();

    let mut reference: Option<String> = None;
    for (label, order_nodes, order_edges) in &orders {
        let legacy_bytes = build_and_encode(&legacy, order_nodes, order_edges);
        let petgraph_bytes = build_and_encode(&petgraph, order_nodes, order_edges);

        assert_eq!(
            legacy_bytes, petgraph_bytes,
            "build order {label}: the backends disagree"
        );
        match &reference {
            None => reference = Some(legacy_bytes),
            Some(expected) => assert_eq!(
                &legacy_bytes, expected,
                "build order {label}: the encoding depended on insertion order"
            ),
        }
    }

    let reference = reference.expect("the loop ran");
    assert!(reference.contains("crate-a"), "the snapshot has content");
}

/// The same operation sequence produces the same answers and the same snapshot bytes
/// after every step, including the removal that returns incident edges and the
/// reinsertion that reuses a freed `StableGraph` slot.
#[test]
fn churn_produces_the_same_trace_in_both_backends() {
    let legacy = LegacyGraphRepository::new();
    let petgraph = PetgraphGraphRepository::new();

    let legacy_trace = churn_trace(&legacy);
    let petgraph_trace = churn_trace(&petgraph);

    assert_eq!(
        legacy_trace, petgraph_trace,
        "the two backends diverged during the operation sequence"
    );
    assert!(
        legacy_trace.len() > 20,
        "the trace records every step of the sequence"
    );
}

/// Run one scripted sequence, recording every observable answer and the encoding
/// after each step, so the two backends can be compared step by step.
fn churn_trace(repository: &dyn ArchitectureGraphRepository) -> Vec<String> {
    let workspace = workspace();
    let handle = repository.create(&workspace).expect("graph is created");
    let mut trace = Vec::new();

    let record = |trace: &mut Vec<String>, step: &str, detail: String| {
        trace.push(format!("{step}: {detail}"));
    };

    for (seed, name) in [(1, "one"), (2, "two"), (3, "three"), (4, "four")] {
        let outcome = repository
            .upsert_node(&handle, node(seed, name))
            .expect("node is written");
        record(&mut trace, "upsert_node", format!("{seed} {outcome:?}"));
    }

    for (seed, source, target, kind) in [
        (10, 1, 2, EdgeKind::Imports),
        (11, 2, 3, EdgeKind::Contains),
        (12, 3, 1, EdgeKind::DependsOn),
        (13, 1, 4, EdgeKind::Calls),
        (14, 4, 4, EdgeKind::Contains),
        (15, 1, 2, EdgeKind::Imports),
    ] {
        let outcome = repository
            .insert_edge(&handle, edge(seed, source, target, kind))
            .expect("edge is written");
        record(&mut trace, "insert_edge", format!("{seed} {outcome:?}"));
    }
    record(
        &mut trace,
        "counts",
        format!("{:?}", repository.counts(&handle).expect("counts")),
    );
    record(
        &mut trace,
        "snapshot",
        encoded(&repository.snapshot(&handle).expect("snapshot")),
    );

    // Removing a node collects its incident edges first, in both directions, and the
    // self-loop at node 4 must not be reported (or removed) twice.
    let removed = repository
        .remove_node(&handle, &node_id(2))
        .expect("node is removed");
    record(&mut trace, "remove_node", format!("{removed:?}"));
    for removed_edge in &removed {
        record(
            &mut trace,
            "removed_edge_read",
            format!(
                "{removed_edge:?} {:?}",
                repository.edge(&handle, removed_edge)
            ),
        );
    }

    // Reinsert the node and one of its edges. On `StableGraph` this reuses the slot
    // the removal freed, which is exactly where a stale mapping entry would alias.
    let outcome = repository
        .upsert_node(&handle, node(2, "two again"))
        .expect("node is written again");
    record(&mut trace, "reinsert_node", format!("{outcome:?}"));
    let outcome = repository
        .insert_edge(&handle, edge(11, 2, 3, EdgeKind::Contains))
        .expect("edge is written again");
    record(&mut trace, "reinsert_edge", format!("{outcome:?}"));
    record(
        &mut trace,
        "outgoing_after_reinsert",
        format!("{:?}", repository.outgoing(&handle, &node_id(2))),
    );

    // An endpoint change replaces the element behind the same `EdgeId`.
    let outcome = repository
        .insert_edge(&handle, edge(13, 2, 4, EdgeKind::Calls))
        .expect("the endpoint change is written");
    record(&mut trace, "endpoint_change", format!("{outcome:?}"));
    record(
        &mut trace,
        "incoming_after_change",
        format!(
            "1 {:?} 2 {:?} 4 {:?}",
            repository.incoming(&handle, &node_id(1)),
            repository.incoming(&handle, &node_id(2)),
            repository.incoming(&handle, &node_id(4))
        ),
    );

    // Every kind, and the whole content, after the churn.
    for kind in [
        EdgeKind::Contains,
        EdgeKind::Imports,
        EdgeKind::DependsOn,
        EdgeKind::Calls,
        EdgeKind::Implements,
        EdgeKind::Extends,
    ] {
        record(
            &mut trace,
            "edges_of_kind",
            format!("{kind:?} {:?}", repository.edges_of_kind(&handle, kind)),
        );
    }
    let verification: GraphVerification = repository.verify(&handle).expect("verify runs");
    record(&mut trace, "verify", format!("{verification:?}"));
    assert!(verification.is_valid());
    record(
        &mut trace,
        "snapshot_after_churn",
        encoded(&repository.snapshot(&handle).expect("snapshot")),
    );

    // A bulk replacement, then the diff of an unchanged batch, in both backends.
    let batch = GraphBatch::replacement(
        vec![node(1, "one"), node(2, "two again"), node(3, "three")],
        vec![
            edge(11, 2, 3, EdgeKind::Contains),
            edge(12, 3, 1, EdgeKind::DependsOn),
            edge(16, 3, 1, EdgeKind::Imports),
        ],
    );
    let diff = repository
        .replace_with(&handle, batch.clone())
        .expect("the batch is ingested");
    record(&mut trace, "diff", format!("{diff:?}"));
    let repeat = repository
        .replace_with(&handle, batch)
        .expect("the unchanged batch is ingested");
    record(&mut trace, "diff_repeat", format!("{repeat:?}"));
    record(
        &mut trace,
        "counts_after_batch",
        format!("{:?}", repository.counts(&handle).expect("counts")),
    );

    // A removal through the mapping after the swap: the mapping must have been
    // rebuilt from the new graph, not carried over.
    repository
        .remove_edge(&handle, &edge_id(16))
        .expect("edge is removed");
    record(
        &mut trace,
        "remove_edge",
        format!("{:?}", repository.snapshot(&handle).expect("snapshot")),
    );
    record(
        &mut trace,
        "missing_edge",
        format!(
            "{:?}",
            repository
                .remove_edge(&handle, &edge_id(16))
                .expect_err("the edge is gone")
        ),
    );
    record(
        &mut trace,
        "missing_node",
        format!(
            "{:?}",
            repository
                .remove_node(&handle, &node_id(4))
                .expect_err("the node is gone")
        ),
    );
    record(
        &mut trace,
        "final_snapshot",
        encoded(&repository.snapshot(&handle).expect("snapshot")),
    );

    trace
}

/// A handle issued by one backend is refused by the other, so the two backends never
/// address each other's storage.
#[test]
fn a_handle_from_one_backend_is_rejected_by_the_other() {
    let legacy = LegacyGraphRepository::new();
    let petgraph = PetgraphGraphRepository::new();

    let legacy_handle = legacy.create(&workspace()).expect("legacy graph");
    let petgraph_handle = petgraph.create(&workspace()).expect("petgraph graph");

    assert_eq!(
        petgraph
            .open(&legacy_handle)
            .expect_err("the Petgraph backend refuses a Legacy handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        legacy
            .open(&petgraph_handle)
            .expect_err("the Legacy backend refuses a Petgraph handle"),
        GraphRepositoryError::InvalidHandle
    );
    assert_eq!(
        petgraph
            .counts(&legacy_handle)
            .expect_err("the refusal is not a partial read"),
        GraphRepositoryError::InvalidHandle
    );
    petgraph
        .open(&petgraph_handle)
        .expect("each backend still opens its own graph");
    legacy
        .open(&legacy_handle)
        .expect("each backend still opens its own graph");
}
