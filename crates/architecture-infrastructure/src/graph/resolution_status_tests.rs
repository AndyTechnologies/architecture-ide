//! Tests for the five `ResolutionStatus` states (T5, Specs S2, S8).
//!
//! Each state is exercised through a real repository backend — `PetgraphGraphRepository`
//! and `LegacyGraphRepository` — not through fixtures: a graph is built, nodes and
//! edges with each `ResolutionStatus` are inserted, and the snapshot, the query
//! methods (`unresolved_edges`, `ambiguous_edges`, `external_edges`) and the counts
//! (`counts()`) are verified.

use crate::graph::repositories::{LegacyGraphRepository, PetgraphGraphRepository};
use architecture_domain::{
    ArchitectureEdge, ArchitectureGraphRepository, ArchitectureNode, EdgeId, EdgeKind,
    EvidenceKind, GraphHandle, NodeAttributes, NodeId, NodeKind, ResolutionStatus, WorkspaceId,
};

fn workspace() -> WorkspaceId {
    WorkspaceId::new("/resolution-test-workspace".to_string())
}

fn node_id(seed: u8) -> NodeId {
    NodeId::from_bytes([seed; 32])
}

fn edge_id(seed: u8) -> EdgeId {
    EdgeId::from_bytes([seed; 32])
}

fn make_node(seed: u8, name: &str, kind: NodeKind, workspace: &WorkspaceId) -> ArchitectureNode {
    ArchitectureNode::new(
        node_id(seed),
        kind,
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

fn make_edge(
    seed: u8,
    source: NodeId,
    target: NodeId,
    kind: EdgeKind,
    resolution: ResolutionStatus,
) -> ArchitectureEdge {
    ArchitectureEdge::new(
        edge_id(seed),
        source,
        target,
        kind,
        resolution,
        EvidenceKind::Manifest,
        None,
    )
}

/// Build a graph with the given nodes and edges on `repository`, returning its handle.
fn build_graph(
    repository: &dyn ArchitectureGraphRepository,
    workspace: &WorkspaceId,
    nodes: &[ArchitectureNode],
    edges: &[ArchitectureEdge],
) -> GraphHandle {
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
    handle
}

// ---------------------------------------------------------------------------
// S2 — each single state through a real backend
// ---------------------------------------------------------------------------

/// Resolved: an edge resolved to a concrete internal node is confirmed, appears in
/// the snapshot with `Resolved`, and is reported by none of the warning/external lists.
fn resolved_state(repository: &dyn ArchitectureGraphRepository) {
    let workspace = workspace();
    let source = make_node(1, "main.rs", NodeKind::File, &workspace);
    let target = make_node(2, "lib", NodeKind::Module, &workspace);
    let edge = make_edge(
        10,
        source.id,
        target.id,
        EdgeKind::Imports,
        ResolutionStatus::Resolved,
    );

    let handle = build_graph(
        repository,
        &workspace,
        &[source.clone(), target.clone()],
        std::slice::from_ref(&edge),
    );

    let snapshot = repository.snapshot(&handle).expect("snapshot");
    assert_eq!(snapshot.node_count(), 2);
    assert_eq!(snapshot.edge_count(), 1);

    let stored = snapshot.edges.get(&edge.id).expect("edge is stored");
    assert_eq!(stored.resolution, ResolutionStatus::Resolved);
    assert!(stored.resolution.is_confirmed(), "Resolved is confirmed");

    assert!(snapshot.unresolved_edges().is_empty());
    assert!(snapshot.ambiguous_edges().is_empty());
    assert!(snapshot.external_edges().is_empty());

    let counts = repository.counts(&handle).expect("counts");
    assert_eq!(counts.nodes, 2);
    assert_eq!(counts.edges, 1);
}

/// External: an edge to an out-of-workspace dependency is confirmed, appears in the
/// snapshot with `External`, and is reported by `external_edges()` only.
fn external_state(repository: &dyn ArchitectureGraphRepository) {
    let workspace = workspace();
    let source = make_node(1, "main.rs", NodeKind::File, &workspace);
    let target = make_node(2, "serde", NodeKind::ExternalDependency, &workspace);
    let edge = make_edge(
        10,
        source.id,
        target.id,
        EdgeKind::DependsOn,
        ResolutionStatus::External,
    );

    let handle = build_graph(
        repository,
        &workspace,
        &[source.clone(), target.clone()],
        std::slice::from_ref(&edge),
    );

    let snapshot = repository.snapshot(&handle).expect("snapshot");
    assert_eq!(snapshot.node_count(), 2);
    assert_eq!(snapshot.edge_count(), 1);

    let stored = snapshot.edges.get(&edge.id).expect("edge is stored");
    assert_eq!(stored.resolution, ResolutionStatus::External);
    assert!(stored.resolution.is_confirmed(), "External is confirmed");

    assert!(snapshot.unresolved_edges().is_empty());
    assert!(snapshot.ambiguous_edges().is_empty());
    assert_eq!(snapshot.external_edges().len(), 1);
    assert_eq!(snapshot.external_edges()[0].id, edge.id);

    let counts = repository.counts(&handle).expect("counts");
    assert_eq!(counts.nodes, 2);
    assert_eq!(counts.edges, 1);
}

/// Unresolved: an edge whose target could not be determined appears in the snapshot
/// with `Unresolved` and is reported by `unresolved_edges()` only.
fn unresolved_state(repository: &dyn ArchitectureGraphRepository) {
    let workspace = workspace();
    let source = make_node(1, "main.rs", NodeKind::File, &workspace);
    let target = make_node(2, "missing", NodeKind::Module, &workspace);
    let edge = make_edge(
        10,
        source.id,
        target.id,
        EdgeKind::Imports,
        ResolutionStatus::Unresolved,
    );

    let handle = build_graph(
        repository,
        &workspace,
        &[source.clone(), target.clone()],
        std::slice::from_ref(&edge),
    );

    let snapshot = repository.snapshot(&handle).expect("snapshot");
    assert_eq!(snapshot.node_count(), 2);
    assert_eq!(snapshot.edge_count(), 1);

    let stored = snapshot.edges.get(&edge.id).expect("edge is stored");
    assert_eq!(stored.resolution, ResolutionStatus::Unresolved);
    assert!(
        !stored.resolution.is_confirmed(),
        "Unresolved is not confirmed"
    );

    assert_eq!(snapshot.unresolved_edges().len(), 1);
    assert_eq!(snapshot.unresolved_edges()[0].id, edge.id);
    assert!(snapshot.ambiguous_edges().is_empty());
    assert!(snapshot.external_edges().is_empty());

    let counts = repository.counts(&handle).expect("counts");
    assert_eq!(counts.nodes, 2);
    assert_eq!(counts.edges, 1);
}

/// Ambiguous: an edge with multiple candidate targets appears in the snapshot with
/// `Ambiguous` and is reported by `ambiguous_edges()` only.
fn ambiguous_state(repository: &dyn ArchitectureGraphRepository) {
    let workspace = workspace();
    let source = make_node(1, "main.rs", NodeKind::File, &workspace);
    let target_a = make_node(2, "lib_a", NodeKind::Module, &workspace);
    let target_b = make_node(3, "lib_b", NodeKind::Module, &workspace);
    let edge = make_edge(
        10,
        source.id,
        target_a.id,
        EdgeKind::Imports,
        ResolutionStatus::Ambiguous,
    );

    let handle = build_graph(
        repository,
        &workspace,
        &[source.clone(), target_a.clone(), target_b.clone()],
        std::slice::from_ref(&edge),
    );

    let snapshot = repository.snapshot(&handle).expect("snapshot");
    assert_eq!(snapshot.node_count(), 3);
    assert_eq!(snapshot.edge_count(), 1);

    let stored = snapshot.edges.get(&edge.id).expect("edge is stored");
    assert_eq!(stored.resolution, ResolutionStatus::Ambiguous);
    assert!(
        !stored.resolution.is_confirmed(),
        "Ambiguous is not confirmed"
    );

    assert!(snapshot.unresolved_edges().is_empty());
    assert_eq!(snapshot.ambiguous_edges().len(), 1);
    assert_eq!(snapshot.ambiguous_edges()[0].id, edge.id);
    assert!(snapshot.external_edges().is_empty());

    let counts = repository.counts(&handle).expect("counts");
    assert_eq!(counts.nodes, 3);
    assert_eq!(counts.edges, 1);
}

/// Unsupported: an edge the resolver cannot handle appears in the snapshot with
/// `Unsupported` and is reported by none of the specialized lists.
fn unsupported_state(repository: &dyn ArchitectureGraphRepository) {
    let workspace = workspace();
    let source = make_node(1, "main.rs", NodeKind::File, &workspace);
    let target = make_node(2, "lib", NodeKind::Module, &workspace);
    let edge = make_edge(
        10,
        source.id,
        target.id,
        EdgeKind::Calls,
        ResolutionStatus::Unsupported,
    );

    let handle = build_graph(
        repository,
        &workspace,
        &[source.clone(), target.clone()],
        std::slice::from_ref(&edge),
    );

    let snapshot = repository.snapshot(&handle).expect("snapshot");
    assert_eq!(snapshot.node_count(), 2);
    assert_eq!(snapshot.edge_count(), 1);

    let stored = snapshot.edges.get(&edge.id).expect("edge is stored");
    assert_eq!(stored.resolution, ResolutionStatus::Unsupported);
    assert!(
        !stored.resolution.is_confirmed(),
        "Unsupported is not confirmed"
    );

    assert!(snapshot.unresolved_edges().is_empty());
    assert!(snapshot.ambiguous_edges().is_empty());
    assert!(snapshot.external_edges().is_empty());

    let counts = repository.counts(&handle).expect("counts");
    assert_eq!(counts.nodes, 2);
    assert_eq!(counts.edges, 1);
}

// ---------------------------------------------------------------------------
// S8 — all five states together: counts and per-state filtering
// ---------------------------------------------------------------------------

/// All five states coexist in one graph: `snapshot()` reflects each resolution,
/// each query method returns exactly its own state, and `counts()` reports the
/// totals.
fn all_five_states(repository: &dyn ArchitectureGraphRepository) {
    let workspace = workspace();
    let source = make_node(1, "main.rs", NodeKind::File, &workspace);
    let resolved_target = make_node(2, "lib", NodeKind::Module, &workspace);
    let external_target = make_node(3, "serde", NodeKind::ExternalDependency, &workspace);
    let unresolved_target = make_node(4, "missing", NodeKind::Module, &workspace);
    let ambiguous_target = make_node(5, "candidate", NodeKind::Module, &workspace);
    let unsupported_target = make_node(6, "other", NodeKind::Module, &workspace);

    let resolved = make_edge(
        10,
        source.id,
        resolved_target.id,
        EdgeKind::Imports,
        ResolutionStatus::Resolved,
    );
    let external = make_edge(
        11,
        source.id,
        external_target.id,
        EdgeKind::DependsOn,
        ResolutionStatus::External,
    );
    let unresolved = make_edge(
        12,
        source.id,
        unresolved_target.id,
        EdgeKind::Imports,
        ResolutionStatus::Unresolved,
    );
    let ambiguous = make_edge(
        13,
        source.id,
        ambiguous_target.id,
        EdgeKind::Imports,
        ResolutionStatus::Ambiguous,
    );
    let unsupported = make_edge(
        14,
        source.id,
        unsupported_target.id,
        EdgeKind::Calls,
        ResolutionStatus::Unsupported,
    );

    let handle = build_graph(
        repository,
        &workspace,
        &[
            source.clone(),
            resolved_target.clone(),
            external_target.clone(),
            unresolved_target.clone(),
            ambiguous_target.clone(),
            unsupported_target.clone(),
        ],
        &[
            resolved.clone(),
            external.clone(),
            unresolved.clone(),
            ambiguous.clone(),
            unsupported.clone(),
        ],
    );

    let snapshot = repository.snapshot(&handle).expect("snapshot");
    assert_eq!(snapshot.node_count(), 6);
    assert_eq!(snapshot.edge_count(), 5);

    // Every edge carries the resolution it was inserted with.
    assert_eq!(
        snapshot.edges.get(&resolved.id).expect("edge").resolution,
        ResolutionStatus::Resolved
    );
    assert_eq!(
        snapshot.edges.get(&external.id).expect("edge").resolution,
        ResolutionStatus::External
    );
    assert_eq!(
        snapshot.edges.get(&unresolved.id).expect("edge").resolution,
        ResolutionStatus::Unresolved
    );
    assert_eq!(
        snapshot.edges.get(&ambiguous.id).expect("edge").resolution,
        ResolutionStatus::Ambiguous
    );
    assert_eq!(
        snapshot
            .edges
            .get(&unsupported.id)
            .expect("edge")
            .resolution,
        ResolutionStatus::Unsupported
    );

    // Each query method returns exactly its own state, one edge each.
    assert_eq!(snapshot.unresolved_edges().len(), 1);
    assert_eq!(snapshot.unresolved_edges()[0].id, unresolved.id);
    assert_eq!(snapshot.ambiguous_edges().len(), 1);
    assert_eq!(snapshot.ambiguous_edges()[0].id, ambiguous.id);
    assert_eq!(snapshot.external_edges().len(), 1);
    assert_eq!(snapshot.external_edges()[0].id, external.id);

    // Confirmed states are exactly Resolved and External.
    let confirmed: Vec<_> = snapshot
        .edges
        .values()
        .filter(|e| e.resolution.is_confirmed())
        .collect();
    assert_eq!(confirmed.len(), 2);
    assert!(confirmed.iter().any(|e| e.id == resolved.id));
    assert!(confirmed.iter().any(|e| e.id == external.id));

    let counts = repository.counts(&handle).expect("counts");
    assert_eq!(counts.nodes, 6);
    assert_eq!(counts.edges, 5);
}

// ---------------------------------------------------------------------------
// Backend runners: the same semantics through Petgraph and Legacy
// ---------------------------------------------------------------------------

#[test]
fn resolved_state_petgraph() {
    resolved_state(&PetgraphGraphRepository::new());
}

#[test]
fn resolved_state_legacy() {
    resolved_state(&LegacyGraphRepository::new());
}

#[test]
fn external_state_petgraph() {
    external_state(&PetgraphGraphRepository::new());
}

#[test]
fn external_state_legacy() {
    external_state(&LegacyGraphRepository::new());
}

#[test]
fn unresolved_state_petgraph() {
    unresolved_state(&PetgraphGraphRepository::new());
}

#[test]
fn unresolved_state_legacy() {
    unresolved_state(&LegacyGraphRepository::new());
}

#[test]
fn ambiguous_state_petgraph() {
    ambiguous_state(&PetgraphGraphRepository::new());
}

#[test]
fn ambiguous_state_legacy() {
    ambiguous_state(&LegacyGraphRepository::new());
}

#[test]
fn unsupported_state_petgraph() {
    unsupported_state(&PetgraphGraphRepository::new());
}

#[test]
fn unsupported_state_legacy() {
    unsupported_state(&LegacyGraphRepository::new());
}

#[test]
fn all_five_states_petgraph() {
    all_five_states(&PetgraphGraphRepository::new());
}

#[test]
fn all_five_states_legacy() {
    all_five_states(&LegacyGraphRepository::new());
}
