# ADR-030 — Graph abstraction: value object plus a single repository contract

- **Status:** Accepted (2026-12-08)
- **Date:** 2026-12-06
- **Accepted:** 2026-12-08 — this design is implemented in `main`, not a proposal. F1
  created the workspace it lives in, F2 added the contract and the Legacy backend
  (`07abb75`), F3 added the Petgraph backend (`6c2803d`), and both backends are
  interchangeable behind that one contract today. Measured: the contract is
  `crates/architecture-domain/src/architecture/graph_repository.rs:226@sha256:6f77ea6e6f965c25`, the two
  implementations are
  `crates/architecture-infrastructure/src/graph/repositories/legacy_repository.rs` and
  `.../petgraph_repository.rs`, one Level A suite runs against both
  (`crates/architecture-infrastructure/src/graph/contract_suite.rs`), decision 5 holds
  (`grep -n "pub trait" crates/architecture-domain/src/architecture/graph.rs` prints
  nothing) and decision 4 holds (`grep -rln -e NodeIndex -e EdgeIndex crates --include=*.rs`
  matches only files under `architecture-infrastructure`). One consequence is not yet
  observable: no application or transport consumer exists
  (`grep -rln ArchitectureGraphRepository crates` lists only `architecture-domain` and
  `architecture-infrastructure`), because `GraphService` is still deferred — see
  Follow-up.
- **Amended:** 2026-12-06 — decision 1 reworded by DR-003 (`docs/rfc/RFC-002-canonical-ir.md` §14.2 CF-03 / §14.3; log entry L7 in `odd/tasks/refactor-grpc-and-layering.md`).
- **Amended:** 2026-12-06 — domain purity consequence recorded by DR-004 (`docs/rfc/RFC-002-canonical-ir.md` §7.2 / §14.3; log entry L8 in `odd/tasks/refactor-grpc-and-layering.md`). `architecture-domain` depends on no crate outside itself except `serde` with `derive`, recorded as the single deliberate exception because the domain value objects need a stable canonical encoding; identity derivation (`NodeId::from_canonical_identity`, `EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content`) is owned by `architecture-ir`, which carries `blake3` and `hex`, so the graph value object's ids arrive as opaque domain types computed above; `chrono` is replaced by `Timestamp(u64)` epoch milliseconds supplied by the caller. Every original sentence above and in the decision remains as written.
- **Amended:** 2026-12-06 — domain metadata recorded as a typed closed model by DR-005 (`docs/rfc/RFC-002-canonical-ir.md` §8.12 / §14.3; log entry L9 in `odd/tasks/refactor-grpc-and-layering.md`). Domain metadata is not a JSON blob: it is `MetadataMap` over `BTreeMap<String, MetadataValue>` with a closed value enum (`String`, `Int`, `Float`, `Bool`, `List`, `Nested`, explicit `Null`), finite floats only and a `METADATA_SCHEMA_VERSION` constant, and the JSON conversion lives at the `architecture-models` boundary, so `serde_json` is 0 uses inside `architecture-domain`. Every original sentence above and in the decision remains as written.
- **Decision owners:** architecture-ide maintainers
- **Related docs:** `docs/rfc/RFC-001-refactor-grpc.md`,
  `docs/rfc/f0.2/GRAPH-REPOSITORY-DESIGN.md`,
  `docs/rfc/f0.2/PETGRAPH-EVALUATION.md`, `docs/bible/decisions/ADR-002-canonical-domain-graph.md`

## Context

`ArchitectureGraph` is a concrete struct (`domain/architecture/graph.rs:11-29`)
with `nodes: BTreeMap<NodeId, ArchitectureNode>` (22), `edges: BTreeMap<EdgeId,
ArchitectureEdge>` (24), private serde-skipped `outgoing`/`incoming` adjacency
(25, 28) rebuilt by `rebuild_indices` (198). Every operation that needs adjacency,
counts or traversal materialises the whole value object. The only trait in the
crate is `ManifestAdapter` (`domain/project/mod.rs:242`), so the storage choice is
not polymorphic, and the repository must gain a second backend (Petgraph)
without dropping the existing `BTreeMap` implementation during the migration.

The user constraint requires that `petgraph` is retained and that Legacy is not
removed during the migration.

## Decision

1. `ArchitectureGraph` remains an **immutable value object** in
   `architecture-domain`; it is the canonical snapshot and transfer type.
   **Amended 2026-12-06 by DR-003:** the graph is **not** the canonical source.
   The IR is the single canonical source of information, and `ArchitectureGraph`
   is a **canonical encoding derived from that IR**, used for snapshot and
   transfer, never the source of truth. The original sentence is kept so the
   rewording stays auditable; decisions 2–6 are unchanged.
2. The only polymorphic graph contract is
   `trait ArchitectureGraphRepository: Send + Sync`, with lifecycle
   (`create`, `open`, `drop_graph`, `list`), mutation by **domain ID**
   (`upsert_node`, `remove_node`, `insert_edge`, `remove_edge`), owned-value reads
   (`node`, `edge`, `outgoing`, `incoming`, `edges_of_kind`, `counts`), bulk
   ingestion `replace_with(handle, GraphBatch) -> GraphDiff`, and
   `verify`/`snapshot`/`projection`.
3. Hybrid B: the repository **is** the graph engine and holds its own indices.
   `ArchitectureGraph` is materialised only by `snapshot`; bulk ingestion never
   round-trips through a `BTreeMap` graph.
4. `GraphHandle` is opaque. `index_mapping` is crate-private, `NodeIndex` and
   `EdgeIndex` appear in no public signature, and a CI gate greps for them outside
   `architecture-infrastructure`.
5. There is **no trait for the graph itself**.
6. The Petgraph backend uses the stable-index variant (preliminary: `StableGraph`)
   because the contract makes node and edge removal first-class.

## Alternatives considered

- **A trait for the graph** (`trait Graph`) with the value object and a
  Petgraph-backed graph as implementations. Rejected: the graph is a serialised,
  ordered value consumed as a whole by the snapshot path; every polymorphic need in
  the repository is engine selection, not graph algebra. A graph trait would add a
  vtable to the snapshot path, duplicate `rebuild_indices`/`verify` invariants
  across implementations, and make determinism depend on each implementor's
  iteration order.
- **Design A: store whole-graph snapshots only** (load, mutate, store the whole
  `ArchitectureGraph`; originally described as "store canonical snapshots only").
  Rejected: it materialises and re-serialises the graph per mutation, reduces a
  Petgraph backend to a copy source, makes the observed state ambiguous under
  concurrent writers, and cannot express `replace_with` without the round trip
  that hybrid B exists to remove.
- **Petgraph types in the domain contract** (`NodeIndex`/`EdgeIndex` in
  signatures). Rejected: it would make domain depend on `petgraph` (forbidden) and
  leak storage indices to consumers that must use domain IDs.
- **Keep the concrete `ArchitectureGraph` as the only API** (no contract at all).
  Rejected: the second backend and the shared contract suite would be impossible,
  so Legacy/Petgraph equivalence could not be proven.

## Consequences

- Application and transport consume graphs through the repository; the existing
  `graph_service` stub (`application/mod.rs:179-207`) only gains behaviour in F4.
- The Legacy repository is the deterministic `BTreeMap` implementation promoted to
  a repository; it stays available and is not removed during the migration.
- `replace_with` becomes the ingestion path; all-or-nothing semantics are part of
  the contract.
- Two implementations must be kept equivalent, which costs a shared suite and a
  permutation test forever.
- Consumers must not hold indices or references; every read clones an owned value,
  which removes a class of lock-lifetime APIs.

## Verification

- One Level A contract suite compiled against both repositories: empty graph,
  isolated nodes, cycles, parallel edges, every `EdgeKind`, `incoming`/`outgoing`,
  `edges_of_kind`, projections, removals and reinsertions, duplicate IDs, orphan
  references, index consistency after many operations, `verify`, orphan batch
  rejected with no partial write, identical snapshots.
- Insertion-order permutation test producing byte-identical serialised snapshots
  on both backends.
- CI gates: `NodeIndex`/`EdgeIndex` appear only under
  `architecture-infrastructure`; `index_mapping` is not public.
- Real-data equivalence over the 11 fixture trees under `tests/fixtures/`.

## Follow-up

- **OPEN EXECUTION ITEM, measured 2026-12-08 — DR-002 is decided and not executed.**
  DR-002 (option (a), `docs/rfc/RFC-002-canonical-ir.md` §14.2 CF-02 / §14.3; log entry
  L7) moved `ManifestAdapter` and `ManifestRegistry` out of Domain into
  `architecture-application::ports`, split into smaller capabilities. It was never
  carried out: the trait is still in
  `crates/architecture-domain/src/project/mod.rs`, line 242, and its four implementations are
  still registered into the domain registry at
  `crates/architecture-infrastructure/src/manifest.rs:6,431@sha256:f07b3a029822a993`. This ADR's
  Context sentence — "The only trait in the crate is `ManifestAdapter`
  (`domain/project/mod.rs:242`)" — is therefore still literally true, and remains true
  only while that move is unexecuted. Recorded here as an open item; nothing was moved,
  because relocating a port is code work with its own authorization.

  **Closed 2026-12-08.** The measurement above was correct on the day it was taken and
  the move landed afterwards, the same day (issue #37; `164678f`; log entry L37): the port is
  `crates/architecture-application/src/ports.rs:221@sha256:0beb7dcd38a86450` and `ManifestRegistry` is
  `crates/architecture-infrastructure/src/manifest.rs:436@sha256:eba2f7df071723bb`. The Context sentence is
  therefore no longer literally true and no longer waits on an unexecuted move: the
  crate has no `ManifestAdapter`, and its only trait is `ArchitectureGraphRepository`
  (`crates/architecture-domain/src/architecture/graph_repository.rs:226@sha256:6f77ea6e6f965c25`).
- F2 fixes `DomainError` and the exact contract signatures; F3 confirms
  `StableGraph` versus `Graph` from evidence and implements the Petgraph
  repository.
- `GraphService` remains deferred until F2/F3 stabilise and F4 produces real use
  cases; the current stub has no behaviour to migrate.
- Session-record eviction and snapshot persistence remain out of scope.
