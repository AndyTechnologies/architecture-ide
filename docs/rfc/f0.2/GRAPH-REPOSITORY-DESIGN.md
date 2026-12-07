# F0.2 — Graph repository design

- **Phase:** F0.2 (design review; documentation only)
- **Refactor baseline:** `main` = `origin/main` = `33bb4eb`, Phase 1 **merged**;
  branch `refactor/layered-grpc`. Rust content is byte-identical to the old branch
  tip `59be556`, so every line citation still holds.
- **Worktree:** tracked files clean; only the F0.2 documents are untracked
- **Status:** Proposed design. Decided inputs: D2, D2b, P1. Nothing implemented.
- **Related:** RFC-001 §6.3, ADR-002, ADR-030 (graph abstraction), `PETGRAPH-EVALUATION.md`,
  `DEPENDENCY-GRAPH.md`

## 1. Problem

Today the graph is a single concrete value, and today it also acts as the canonical model:

```rust
// domain/architecture/graph.rs:11-29 (unchanged between main and 59be556)
pub struct ArchitectureGraph {
    pub workspace_id: WorkspaceId,
    pub snapshot_id: SnapshotId,
    pub schema_version: u32,
    pub analyzer_version: String,
    pub nodes: BTreeMap<NodeId, ArchitectureNode>,   // 22
    pub edges: BTreeMap<EdgeId, ArchitectureEdge>,   // 24
    #[serde(skip)] outgoing: BTreeMap<NodeId, BTreeSet<EdgeId>>, // 25
    #[serde(skip)] incoming: BTreeMap<NodeId, BTreeSet<EdgeId>>, // 28
}
```

with adjacency rebuilt by `rebuild_indices` (198). Every read path that wants a
neighbour or a count must materialise the whole value object, and a Petgraph
backend cannot be swapped in without copying into `BTreeMap` first. The
repository replaces that: it owns the storage, mutates by domain ID, and produces
`ArchitectureGraph` only when a snapshot is actually needed.

**The graph is never the source of truth.** Per DR-003 (2026-12-06, RFC-002 §14.2
CF-03 / §14.3; log entry L7) the IR is the single canonical source of information
and `ArchitectureGraph` is a **canonical encoding derived from that IR**, used for
snapshot and transfer. `snapshot()` therefore *encodes*; it never becomes the
record.

## 2. The contract

```text
trait ArchitectureGraphRepository: Send + Sync {
    // Lifecycle. GraphHandle is opaque to every caller.
    fn create(&self, workspace: &WorkspaceId) -> Result<GraphHandle, DomainError>;
    fn open(&self, handle: &GraphHandle) -> Result<(), DomainError>;
    fn drop_graph(&self, handle: GraphHandle) -> Result<(), DomainError>;
    fn list(&self, workspace: &WorkspaceId) -> Result<Vec<GraphHandle>, DomainError>;

    // Mutation, by domain ID only.
    fn upsert_node(&self, handle: &GraphHandle, node: ArchitectureNode) -> Result<(), DomainError>;
    fn remove_node(&self, handle: &GraphHandle, node: &NodeId) -> Result<Vec<EdgeId>, DomainError>;
    fn insert_edge(&self, handle: &GraphHandle, edge: ArchitectureEdge) -> Result<(), DomainError>;
    fn remove_edge(&self, handle: &GraphHandle, edge: &EdgeId) -> Result<(), DomainError>;

    // Reads return owned values, never references tied to a lock.
    fn node(&self, handle: &GraphHandle, id: &NodeId) -> Result<Option<ArchitectureNode>, DomainError>;
    fn edge(&self, handle: &GraphHandle, id: &EdgeId) -> Result<Option<ArchitectureEdge>, DomainError>;
    fn outgoing(&self, handle: &GraphHandle, node: &NodeId) -> Result<Vec<EdgeId>, DomainError>;
    fn incoming(&self, handle: &GraphHandle, node: &NodeId) -> Result<Vec<EdgeId>, DomainError>;
    fn edges_of_kind(&self, handle: &GraphHandle, kind: EdgeKind) -> Result<Vec<EdgeId>, DomainError>;
    fn counts(&self, handle: &GraphHandle) -> Result<GraphCounts, DomainError>;

    // Bulk ingestion.
    fn replace_with(&self, handle: &GraphHandle, batch: GraphBatch) -> Result<GraphDiff, DomainError>;

    // Integrity and projection.
    fn verify(&self, handle: &GraphHandle) -> Result<GraphVerification, DomainError>;
    fn snapshot(&self, handle: &GraphHandle) -> Result<ArchitectureGraph, DomainError>;
    fn projection(&self, handle: &GraphHandle, projection: Projection)
        -> Result<GraphProjection, DomainError>;
}
```

`GraphHandle` is opaque: an integer or UUID inside the implementation, never a
`NodeIndex`/`EdgeIndex` and never a `BTreeMap` key type that leaks storage. The
lifecycle set is fixed by F0.2; the precise error variants of `open` (for a handle
that is unknown versus one from another workspace) are fixed by the F2 contract
tests, not invented here.

`GraphBatch` (F0.2 proposal, frozen by the F2 contract):

```text
struct GraphBatch {
    nodes: Vec<ArchitectureNode>,   // order-independent; duplicates are an error
    edges: Vec<ArchitectureEdge>,   // endpoints may refer to nodes in this batch
    replace: bool,                  // true = full replacement, false = unsupported in F2
}

struct GraphDiff {
    added_nodes:   Vec<NodeId>,
    removed_nodes: Vec<NodeId>,
    added_edges:   Vec<EdgeId>,
    removed_edges: Vec<EdgeId>,
    nodes_changed: Vec<NodeId>,     // same ID, different content
}
```

## 3. The seven resolved questions

### 3.1 Who owns the graph and its lifecycle?

The repository. `GraphHandle` is the only lifecycle token, `drop_graph` is the only
release, and `list(workspace)` is the only discovery call. No caller may assume
that a handle survives shutdown; handles are not persisted.

### 3.2 Which operations run natively on the backend?

`upsert_node`, `insert_edge`, `remove_node`, `remove_edge`, `outgoing`,
`incoming`, `edges_of_kind`, `counts`, `verify`, `projection` and the whole
`replace_with` path. Only `snapshot` materialises `ArchitectureGraph`. This is the
core of hybrid B: the hot ingestion path never builds a `BTreeMap` graph, so a
Petgraph backend keeps its own adjacency end to end.

### 3.3 Why is there no `get`?

Point reads return owned values (`Option<ArchitectureNode>`,
`Option<ArchitectureEdge>`), so no returned reference can outlive a lock. A
`get -> &ArchitectureNode` would force either a guard in the signature or a
lifetime tied to a lock, which is exactly the class of API that produces the 22
lock unwraps documented in H4.

### 3.4 What is the concurrency model?

`RwLock` inside the implementation. Reads clone the requested owned value under a
read lock. `replace_with` builds the new graph off-lock from the batch and swaps it
under a write lock, so a reader sees the state before or after the swap and never
a half state. Poison is mapped to a typed error, never `unwrap`.

### 3.5 How is equivalence between backends guaranteed?

Four mechanisms, all testable:

1. `snapshot` orders nodes by `NodeId` and edges by `EdgeId`.
2. IDs are content-derived 32-byte values, so ordering never depends on insertion
   order.
3. One contract suite (`Level A`) is compiled against both implementations.
4. A permutation test builds the same graph in several insertion orders and
   asserts byte-identical serialised snapshots on **both** backends.

### 3.6 What happens to an edge with a missing endpoint?

Outside a batch: `OrphanEndpoint` naming the missing `NodeId`, and nothing is
written. Inside `replace_with`: the whole batch is rejected fail-fast with the
offending index, and the previous graph remains intact — no partial write.

### 3.7 How do domain IDs stay the only public identifiers?

`index_mapping` is crate-private. `NodeIndex`/`EdgeIndex` appear in no public
signature in the workspace, and a CI gate greps for them outside
`architecture-infrastructure`. Domain IDs are the only keys in every read,
mutation and batch.

## 4. Rejected designs

### 4.1 Design A — a store of whole-graph snapshots (originally "canonical snapshots")

*Proposal:* persist `ArchitectureGraph` values only; every mutation loads the
snapshot, modifies the `BTreeMap`s, and stores it again.

*Rejected because:* it materialises and re-serialises the whole graph per
mutation (and per read that needs adjacency), so a Petgraph backend would be
reduced to a copy source. It also makes "which state did the reader see?"
ambiguous when two writers interleave, and it cannot express `replace_with` without
a full snapshot round trip — the exact cost D2b exists to remove.

### 4.2 A trait for the graph itself

*Proposal:* `trait Graph { fn nodes(&self) -> …; fn edges(&self) -> …; }` with
`ArchitectureGraph` and a Petgraph-backed graph as implementations.

*Rejected because:* the graph is a serialised, ordered value consumed as a whole
by the snapshot path; every polymorphic requirement observed in the repository is
a requirement to swap the storage engine, not the graph algebra. A graph trait
would add a vtable to the snapshot path, duplicate invariant handling
(`rebuild_indices`, `verify`) across implementations, and make determinism depend
on each implementor's iteration order. The single repository trait gives the same
extensibility with one place to enforce ordering.

### 4.3 Petgraph types in the domain contract

Rejected: `NodeIndex`/`EdgeIndex` in a domain signature would make the domain
depend on `petgraph`, which S1 forbids, and would leak storage indices into
consumers that must use domain IDs.

## 5. The two implementations

| Responsibility | Legacy repository | Petgraph repository |
| --- | --- | --- |
| Storage | `BTreeMap<NodeId, …>` + `BTreeMap<EdgeId, …>` + adjacency index maps | `petgraph::stable_graph::StableGraph` (pending `PETGRAPH-EVALUATION.md`) with a domain-ID ↔ index side map |
| Determinism | inherent: ordered maps | explicit: sort by `NodeId`/`EdgeId` on snapshot |
| `remove_node` | returns incident `EdgeId`s from the adjacency maps | returns incident `EdgeId`s from the side map, then removes nodes/edges |
| `replace_with` | build new maps, swap | build a new `StableGraph`, swap, rebuild side map |
| `verify` | endpoint existence, self-reference rules | same rules, translated from indices back to IDs |
| `projection` | filter maps | traversal with `Direction`/edge-kind filter |
| Fixture equivalence | reference implementation | must match Legacy byte for byte on the 11 fixture trees |

The Legacy repository is not the "legacy engine": it is the deterministic
`BTreeMap` implementation that already exists in value-object form, promoted to a
repository. Petgraph is added in F3 and must not be introduced earlier. Legacy is
not removed during the migration (binding constraint).

## 6. Equivalence strategy

- **Level A contract suite:** empty graph, isolated nodes, cycles, parallel
  edges, every `EdgeKind`, `incoming`/`outgoing`, `edges_of_kind`, projections,
  removals and reinsertions, duplicate IDs, orphan references, index consistency
  after many operations, `verify`, orphan batch with no partial write, identical
  snapshots between backends.
- **Permutation test:** for each fixture, insert nodes and edges in N deterministic
  orders (sorted, reversed, interleaved, edge-before-node where the contract
  allows), serialise both backends and assert byte equality.
- **Real-data equivalence:** the 11 trees in `tests/fixtures/` (from `3917004`)
  currently have no Rust consumer. F3 should expose them through a
  `CARGO_MANIFEST_DIR`-relative const and use them as the real-data corpus. This
  is a recorded recommendation, not an F0.2 change.
- **Property check (optional, not required):** if a property framework is added,
  it must be authorised separately; F0.2 does not introduce one.

## 7. Consequences and open items

- Application reads graphs through the repository, so `graph_service`'s stub
  (`application/mod.rs:179-207`) acquires a real backend only in F4.
- `ArchitectureGraph` remains serialisable and comparable; no `serde` change is
  proposed.
- `ArchitectureGraph` is a canonical **encoding** derived from the canonical IR,
  never the source of truth (DR-003, 2026-12-06); the repository is the only
  producer of that encoding and holds no independent facts.
- The `GraphDiff` shape is a proposal; the F2 contract may add change kinds. What
  may not change is the rule that `replace_with` is all-or-nothing.
- StableGraph versus Graph is decided by `PETGRAPH-EVALUATION.md`; if `Graph` is
  chosen despite removals, the contract's `remove_node`/`remove_edge` guarantees
  (stable domain IDs after removal) must be enforced by the side map, and the
  equivalence suite must prove it.
