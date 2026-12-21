# RFC-004 — Resolution and populated graph: facts become real edges

## 1. Metadata

| Field | Value |
| --- | --- |
| Id | RFC-004 |
| Title | Resolution and populated graph — facts become real edges, queryable by RPC |
| Status | Proposed |
| Date | 2026-12-18 |
| Reference commit | `d16033889040150a43c9aa53a0a7d31629357e35` (`main` = `origin/main` = `d16033889040150a43c9aa53a0a7d31629357e35`, HEAD at the time of writing) |
| Branch | `main` |
| Owner | RFC-004. Ownership boundaries: `docs/rfc/RFC-SERIES-MAP.md` §3 (resolution and ambiguity semantics, graph query structure, indices, analysis backend, derived-relation registry) |
| Series position | third document of the analysis series; consumes RFC-002 and RFC-003; per `RFC-SERIES-MAP.md` §4 its resolution semantics and derived-relation registry block RFC-005 roll-up and level aggregation |
| Relations to RFC-002 | consumes without re-deriving: §8.3 relation core (six kept, seven deferred), §8.4 evidence record, §8.6 version axes, §8.7 identity (resolution is not an identity input), §8.8 exclusions, §8.12 typed attributes |
| Relations to RFC-003 | consumes capability descriptors and the emitted kind set (§8.2, §8.4, §8.5); answers DR-LF-03 — the resolution contract that gates `Calls` and `Creates`; RFC-003's frontend never resolves (its §8.8), so resolution and ambiguity semantics stay RFC-004's own |
| Relations to RFC-001 / ADR-030..034 | crate graph per RFC-001 §6.2 and ADR-031; ADR-030 (graph value object + repository) constrains where the graph lives (`architecture-infrastructure`); transport and the refactor schedule stay with RFC-001/F0.2 |
| F0.2 ids used | `C1` (graph value object + repository; graph analysis deferred to this series), `ADR-030` |
| Decision requests | DR-LF-03 (RFC-003 §12: the resolution contract the two gated kinds need) — answered in §5 |
| In scope | the five `ResolutionStatus` states and their semantics; the MVP node set (8 `NodeKind`, S4); the MVP edge set (`Contains`, `Imports`, `Implements`, `Declares`, `Calls`, `Creates`, `DependsOn`, `Extends`, S5) and the out-of-MVP set (`References`, `Composes`, `DelegatesTo`, `Emits`, `SubscribesTo`, S6); the resolution contract (S1, DR-LF-03); the `graph_service` contract that ends `InvalidState("not implemented yet")` and serves the graph over RPC (S2) |
| Out of scope | parser and grammar choices (RFC-003); projection API, roll-up and scalability (RFC-005); transport and the refactor schedule (RFC-001, F0.2); rule/detection engine (RFC-004's later remit per `RFC-SERIES-MAP.md` §3, not decided here) |

## 2. Executive summary

Issue #25 (S1): "El grafo se puebla desde hechos y las referencias se resuelven a aristas reales, consultables por RPC." Today that is false in two ways. First, `graph_service` is a stub (`crates/architecture-application/src/application.rs:276-298`) that returns `InvalidState("not implemented yet")` for both `get_graph_projection` and `get_full_graph`, so nothing answers a graph query. Second, RFC-003 emits references it cannot resolve (`rust:unresolved_reference` attributes, §8.5) but nothing decides when a reference names a far end well enough to become a real edge, what happens to ambiguity, or which of the five domain resolution states mean what.

RFC-004 decides exactly that, and nothing more:

- It publishes the **resolution contract**: a reference becomes at most one edge whose both ends are `NodeId`s, and only when the resolution adapter can name the far end — an internal node or a known external package/dependency (DR-LF-03, answered in §5).
- It fixes the semantics of the five `ResolutionStatus` states (`Resolved`, `External`, `Unresolved`, `Ambiguous`, `Unsupported`) already in `crates/architecture-domain/src/architecture/edge.rs:87-98`, and states the invariant that resolution is not an edge-identity input (RFC-002 FR-IR-016: changing resolution preserves the id, changing the kind changes it).
- It declares the **MVP sets**: 8 node kinds (`Workspace`, `Project`, `Package`, `Directory`, `File`, `Module`, `ExternalDependency`, `Symbol`, S4) and 8 edge kinds — core `Contains`, `Imports`, `Implements`, `Declares`; core `Calls`, `Creates` gated on this issue's resolution; extended `DependsOn`, `Extends` admitted to the MVP by user decision (S5); and the out-of-MVP set `References`, `Composes`, `DelegatesTo`, `Emits`, `SubscribesTo` (S6).
- It states the **`graph_service` contract**: after this RFC, `get_graph_projection` and `get_full_graph` query the real graph repository (petgraph via repositories, implemented in `architecture-infrastructure`) instead of returning `InvalidState`, and a graph RPC service in `architecture-transport-grpc` (following the `indexing.rs` pattern, registered in `lib.rs`) serves projections over RPC (S2, T2, T3).

Layers are preserved: `architecture-domain` and `architecture-ir` are layer 0, `architecture-application` and `architecture-infrastructure` are layer 1 (`docs/LAYERS.md` §2); the port lives in `architecture-application::ports`, the implementation in `architecture-infrastructure`, no parser outside Infrastructure, and `architecture-ir` depends on neither a parser nor a workspace crate (S9).

## 3. Current state: verified versus documented

### 3.1 Verified in the repository at `d16033889040150a43c9aa53a0a7d31629357e35`

| Area | Verified fact | Evidence |
| --- | --- | --- |
| Node vocabulary | `NodeKind` 8 variants: `Workspace`, `Project`, `Package`, `Directory`, `File`, `Module`, `ExternalDependency`, `Symbol`; `canonical_token` ("workspace", "project", "package", "directory", "file", "module", "externaldependency", "symbol"); `is_mvp_rendered()` true for everything except `Symbol` | `crates/architecture-domain/src/architecture/node.rs:13-22`, `:46/59/71`, `:98-101` |
| Edge vocabulary | `EdgeKind` 6 variants: `Contains`, `Imports`, `DependsOn`, `Calls`, `Implements`, `Extends`; `canonical_token` ("contains", "imports", "dependson", "calls", "implements", "extends"); `direction_description` per kind; `is_mvp()` true for `Contains`, `Imports`, `DependsOn` only | `crates/architecture-domain/src/architecture/edge.rs:13-27` |
| Resolution status | `ResolutionStatus` 5 states: `Resolved`, `External`, `Unresolved`, `Ambiguous`, `Unsupported`; `is_confirmed()` true for `Resolved` \| `External` | `crates/architecture-domain/src/architecture/edge.rs:87-98`, `:105-108` |
| Graph service | `graph_service` stub: `get_graph_projection` and `get_full_graph` both return `ApplicationError::InvalidState { message: "not implemented yet" }`; `get_warnings` returns an empty collection | `crates/architecture-application/src/application.rs:276-298` |
| Layers | layer 0: `architecture-domain`, `architecture-ir`; layer 1: `architecture-application`, `architecture-infrastructure`; the adapter → port edge already exists and is allowed | `docs/LAYERS.md` §2 |

### 3.2 Documented but not verified

| Claim | Status |
| --- | --- |
| A real workspace yields code-derived nodes and edges, not fixtures | **NOT VERIFIED — deferred to T4** (issue #25 §Alcance, S2 criterion of done) |
| The five resolution states have decided and tested semantics | **NOT VERIFIED — deferred to T5** (tests in `crates/architecture-infrastructure/src/graph/`) |
| `graph_service` answers by RPC instead of `InvalidState` | **NOT VERIFIED — deferred to T2/T3** |

### 3.3 Verified gaps against the target (S4–S6)

| Target expectation (spec) | Present in domain today | Absent |
| --- | --- | --- |
| MVP nodes: 8 kinds incl. `Symbol` | all 8 exist as `NodeKind` (`node.rs:13-22`) | none in vocabulary; `Symbol` has `is_mvp_rendered() == false` (`node.rs:98-101`) |
| MVP edges: `Contains`, `Imports`, `Implements`, `Declares` | `Contains`, `Imports`, `Implements` exist (`edge.rs:13-27`) | `Declares` does not exist as an `EdgeKind` |
| MVP edges: `Calls`, `Creates` (core, gated on resolution) | `Calls` exists | `Creates` does not exist as an `EdgeKind` |
| MVP edges: `DependsOn`, `Extends` (extended, admitted by user decision) | both exist | none |
| Out of MVP: `References`, `Composes`, `DelegatesTo`, `Emits`, `SubscribesTo` | none exist | — (deliberately absent, S6) |
| Edge resolution states | all 5 exist (`edge.rs:87-98`) | no decided semantics, no contract, no tests |

These gaps are the reason the spec exists; this document specifies the target, and T2–T5 close the implementation gaps.

## 4. Problem statement

The engine cannot yet answer "what does this workspace's architecture graph look like?" because:

1. **No graph service exists.** `graph_service.get_graph_projection` and `get_full_graph` return `InvalidState("not implemented yet")` (`application.rs:276-298`), so no RPC or in-process caller can obtain a graph.
2. **References cannot become edges.** RFC-003 frontends emit unresolved references as attributes (raw spelling + construct + referring identity, `RFC-003 §8.5`) precisely because a guessed target would corrupt content identity (`RFC-002 §8.7`). Nothing decides when a reference is "resolved enough to name the far end" (DR-LF-03, `RFC-003 §12`), so `Calls` and `Creates` stay gated forever and no reference turns into a consultable edge.
3. **Resolution semantics are undecided.** The five `ResolutionStatus` states exist (`edge.rs:87-98`) with no documented meaning, no edge effect, and no test; ambiguity and external targets are unhandled.
4. **The MVP edge vocabulary is incomplete in code.** `Declares` and `Creates` (S5 core) do not exist as `EdgeKind` today; they must be added as part of populating the graph (T2–T4).

None of this is fixable downstream: RFC-003 must not resolve (`RFC-003 §8.8`), RFC-005 can only project what resolution produces, and nothing serves anything over RPC until `graph_service` stops returning `InvalidState`.

## 5. Resolution contract (S1, DR-LF-03)

### 5.1 What resolution means here

A reference is the output of a frontend that could not name both ends of a relation: raw spelling, the construct it appeared in, and the referring declaration's identity, recorded as a namespaced attribute (`rust:unresolved_reference`, `RFC-003 §8.4/§8.5`), never as a relation. Resolution is the separate, later step that attempts to turn that reference into an edge.

**Resolution happens over facts, never over syntax.** The resolver receives the reference attribute and the current graph snapshot (workspace-scoped, content-derived ids). It may not re-parse, guess, or invent nodes; the frontend contract (`RFC-003 §8.8`) forbids it, and identity rules forbid keying an edge on how a name happens to be spelled (`RFC-002 §8.7`).

**"Resolved enough to name the far end" (DR-LF-03 answer).** A reference is resolved exactly when the resolution adapter maps its spelling to **exactly one** known target in the snapshot:

- an internal node of any MVP kind (`Symbol`, `Module`, `File`, `Package`, `Project`, `Directory`, `Workspace`, `ExternalDependency`), or
- a known external package/dependency already registered for the workspace (an `ExternalDependency` node).

Only then does an edge exist, directed per kind (`§7`), carrying `ResolutionStatus::Resolved` (internal target) or `ResolutionStatus::External` (external target). In every other outcome there is **no edge**, and the reference stays an attribute or is reported, never silently dropped.

### 5.2 The five resolution states and their edge effect

| State | Meaning | Edge effect | Example |
| --- | --- | --- | --- |
| `Resolved` | the spelling maps to one known internal node | real edge, target = that node | `use std::collections::HashMap;` where `std::collections` module is indexed |
| `External` | the spelling maps to one known external package/dependency | real edge, target = the `ExternalDependency` node | `use serde::Serialize;` where `serde` is a manifest dependency |
| `Unresolved` | the source reference exists, but no target can be determined | **no edge**; the raw spelling stays a `rust:unresolved_reference` attribute on the referrer | `use crate::maybe::NotThere;` with no such module |
| `Ambiguous` | several candidate targets remain after matching | **no edge**; ambiguity is reported to the consumer, not picked arbitrarily | an import spelling matches two same-named symbols in different scopes |
| `Unsupported` | the reference mechanism is outside this adapter's capability | **no edge**; recorded as unsupported, not as unresolved | a language feature the resolver was not built to handle |

### 5.3 Invariants

1. **At most one edge per reference.** A reference resolves to zero or one target; multiple candidates mean `Ambiguous`, never a fan-out of edges.
2. **No edge without confirmation.** Only `Resolved` and `External` (`ResolutionStatus::is_confirmed()`, `edge.rs:105-108`) produce an edge; `Unresolved`, `Ambiguous`, `Unsupported` produce none.
3. **Resolution is not an identity input.** `EdgeId` derives from source + target + kind (`edge.rs:121`, RFC-002 FR-IR-016): changing resolution preserves the id, changing the kind changes it. A reference that moves from `Unresolved` to `Resolved` gets the same edge id it would have had if resolved at emission.
4. **Stored state is unchanged on rejection.** Rejecting an unresolvable reference leaves the graph, its nodes, edges and counters untouched; only the attribute or the report records the failure.
5. **The frontend never resolves.** `RFC-003 §8.8` is the enforcement point: resolution semantics (this section) belong to RFC-004 alone (`RFC-SERIES-MAP.md` §3).

## 6. MVP nodes (S4)

The MVP graph is built over the 8 existing `NodeKind` values of `architecture-domain` (`node.rs:13-22`). `Symbol` is included per S4 and per L1/L2 (it arrived via luis's PR and some older RFCs omit it, but it is in the domain and in this MVP).

| Kind | canonical_token | Abstraction level | Viewpoints | `is_mvp_rendered()` |
| --- | --- | --- | --- | --- |
| `Workspace` | `workspace` | Orchestration | Physical, Logical | true |
| `Project` | `project` | Project | Physical, Logical | true |
| `Package` | `package` | Project | Logical | true |
| `Directory` | `directory` | Module | Physical | true |
| `File` | `file` | Module | Physical, Logical | true |
| `Module` | `module` | Module | Logical | true |
| `ExternalDependency` | `externaldependency` | Project | Logical | true |
| `Symbol` | `symbol` | Symbol | Logical | false |

**Observed state vs spec target.** `Symbol` is an MVP node per S4 although `NodeKind::is_mvp_rendered()` returns `false` for it (`node.rs:98-101`): membership in the MVP set and rendering in MVP views are distinct concerns, and the rendering gate is left exactly as it is. This document records it; it changes nothing in domain.

## 7. MVP edges (S5)

The MVP carries 8 edge kinds. Direction is fixed per kind and documented verbatim from `edge.rs` (`direction_description`, `edge.rs:13-27`).

| Kind | Direction | canonical_token | Class | Role per S5 |
| --- | --- | --- | --- | --- |
| `Contains` | container → contained | `contains` | core | emittable today |
| `Imports` | importing → imported | `imports` | core | emittable today (target may be a package entity the manifest side already names) |
| `Implements` | implementing → implemented | `implements` | core | emittable today |
| `Declares` | declaring scope → declared symbol | `declares` | core | **emittable today per S5; absent from `edge.rs` today — must be added (see §15)** |
| `Calls` | caller → callee | `calls` | core | gated on this issue's resolution (§5); exists in `edge.rs` |
| `Creates` | creator → created struct | `creates` | core | gated on this issue's resolution (§5); **absent from `edge.rs` today — must be added (see §15)** |
| `DependsOn` | consumer → provider | `dependson` | extended | enters the MVP by user decision (L1/L2); exists in `edge.rs` |
| `Extends` | derived → base | `extends` | extended | enters the MVP by user decision (L1/L2); exists in `edge.rs` |

**Observed state vs spec target.** Domain's `EdgeKind::is_mvp()` (`edge.rs`) returns `true` only for `Contains`, `Imports`, `DependsOn`, while S5 places `Calls`, `Creates`, `Declares` (core) and `Extends` (extended) in the MVP too; and `Declares`/`Creates` do not exist as variants at all. The spec target stands; code changes (T2–T4) close the gaps. No variant is removed: the seven deferred kinds of `RFC-002 §8.3` keep their spelling behind the extension path, and `DependsOn`/`Extends` remain nameable.

## 8. Edges out of the MVP (S6)

`References`, `Composes`, `DelegatesTo`, `Emits`, `SubscribesTo` stay out of the MVP:

- `References`: every identifier is a candidate; without resolution it is noise keyed on spelling, not content identity (`RFC-002 §8.3`, `RFC-003 §8.2`). It remains deferred, not removed, and becomes addressable only once RFC-004's resolver attributes it — still outside the MVP set.
- `Composes`: Rust fields do not outlive their owner, so the "part outlives the whole" semantics of `Composes` are not provable from syntax (`RFC-003 §8.2`).
- `DelegatesTo`, `Emits`, `SubscribesTo`: require framework or runtime knowledge a syntax tree does not carry (`RFC-003 §8.2`).

None of these is an `EdgeKind` today, none is added by this RFC, and none may be smuggled into the core through the extended-kind tier (`RFC-002 §8.3`, `RFC-003 §8.8`).

## 9. graph_service contract and the RPC surface (S2, T2, T3)

### 9.1 Contract

`graph_service` exposes two queries per workspace:

- `get_graph_projection(state, workspace_id, projection) -> GraphProjection`
- `get_full_graph(state, workspace_id) -> ArchitectureGraph`

Today both return `ApplicationError::InvalidState { message: "not implemented yet" }` (`application.rs:276-298`). The contract this RFC establishes: after this RFC they query **the real graph repository** (petgraph via `repositories`, built by T2–T4 over code-derived nodes and edges, not fixtures), and a graph RPC service in `crates/architecture-transport-grpc/src/services/graph.rs` — following the pattern of `services/indexing.rs` and registered in `lib.rs` (T3) — serves projections over RPC.

### 9.2 What the consumer can ask

A projection request carries a `Projection` (viewpoint + abstraction level, `node.rs` `Projection`). The response contains nodes and edges; every edge carries its `ResolutionStatus` so consumers can distinguish confirmed links (`Resolved`, `External`) from unresolved ones, and can render ambiguity and unsupported references instead of hiding them.

### 9.3 Layers and dependency rules (S9)

- `architecture-domain` / `architecture-ir`: layer 0. `architecture-ir` depends on no parser and no workspace crate; domain depends on no crate outside itself except `serde` (`RFC-002 §7.2`, DR-001/DR-004).
- `architecture-application`: layer 1. Owns the port (`architecture-application::ports`) and the IR → `ArchitectureGraph` assembly; depends on domain (+ ir), never on infrastructure or transport.
- `architecture-infrastructure`: layer 1. Implements the graph repository and the resolution service; depends on application and domain; no parser type crosses the port (`RFC-003 §7.2`, FR-LF-002).
- `architecture-transport-grpc`: layer 2 surface. Hosts the graph RPC service and the `smoke` example; depends on application and domain only.

Nothing constructs its own producer: the graph repository and resolution service are built once at the composition root (`apps/desktop`) and injected.

## 10. Resolution status semantics — to be tested (T5)

Each of the five states gets a deterministic test asserting: (a) the edge exists or not exactly as §5.2 prescribes; (b) the edge's `resolution` field equals the state; (c) rejected input leaves stored nodes, edges and counters unchanged; (d) `EdgeId` is unchanged when only resolution changes (invariant 3, §5.3). Fixtures: internal import → `Resolved`; manifest dependency import → `External`; dangling import → `Unresolved` with the attribute intact; ambiguous spelling → `Ambiguous` with no edge and no arbitrary choice; unsupported construct → `Unsupported`. Tests live in `crates/architecture-infrastructure/src/graph/` (T5).

## 11. Versioning

Resolution adds no identity axis: `EdgeId`, `NodeId` and `SnapshotId` inputs are unchanged (`RFC-002 §8.7`). A resolver version is tracked like any producer version (`RFC-002 §8.6` adapters axis) and changes the snapshot identity, never fact or edge ids.

## 12. Decision requests

| Id | Question | Disposition |
| --- | --- | --- |
| DR-LF-03 (`RFC-003 §12`) | What does "resolved enough to name the far end" mean for `Calls`/`Creates`? | Answered in §5: exactly one known target in the snapshot (internal node or registered external dependency); otherwise no edge. |

No other decision request is raised here. `RFC-003`'s DR-LF-01/DR-LF-02 and `DR-LF-04` are answered by their owning documents (`RFC-002`, ROADMAP) and are not restated.

## 13. Verification

Exact commands (S3), run one at a time in the foreground:

```text
cargo test -p architecture-infrastructure -p architecture-transport-grpc
cargo run -p architecture-transport-grpc --example smoke   # optional, per S3
```

Additionally, until T2–T5 land, the domain-level contract is checkable with:

```text
cargo test -p architecture-domain
```

This RFC adds no code; its verification is the green suite above plus the T2–T5 commits it gates.

## 14. References

- `docs/rfc/RFC-002-canonical-ir.md` — §8.3 relation core and its review condition, §8.4 evidence record, §8.6 version axes, §8.7 identity and prohibited inputs, §8.8 exclusions, §8.12 typed attributes, §7.2 crate edge table, FR-IR-016
- `docs/rfc/RFC-003-parsing-and-language-frontends.md` — §8.2 emitted kinds and the defer/keep outcome, §8.4 attribute namespaces, §8.5 unresolved references are attributes, §8.8 frontend refusal list, §12 DR-LF-03
- `docs/rfc/RFC-SERIES-MAP.md` — §2 RFC-004 remit, §3 ownership, §4 decision dependency graph
- `docs/LAYERS.md` — §2 layer 0/1 crate assignment
- `docs/rfc/RFC-001-refactor-grpc.md` §6.2 and `docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md` — crate graph
- `docs/rfc/f0.2/` — `C1` (graph value object + repository), `ADR-030`
- `crates/architecture-domain/src/architecture/node.rs:13-22, 46/59/71, 98-101` — `NodeKind`, canonical tokens, `is_mvp_rendered`
- `crates/architecture-domain/src/architecture/edge.rs:13-27, 87-98, 105-108` — `EdgeKind`, `ResolutionStatus`, `is_confirmed`
- `crates/architecture-application/src/application.rs:276-298` — `graph_service` stub returning `InvalidState("not implemented yet")`
- `odd/tasks/rfc-004-resolucion-grafo.md` — S1, S2, S3, S4–S6, S9, T1–T7, L1–L2

## 15. Deviations of this document from the verified tree

This document specifies the S4–S6 target and records, without changing, these deviations between `architecture-domain` at `d1603388...` and the spec:

1. `Declares` and `Creates` are core MVP edges per S5 but do not exist as `EdgeKind` variants in `edge.rs:13-27` today (domain has 6: `Contains`, `Imports`, `DependsOn`, `Calls`, `Implements`, `Extends`). They are added by T2–T4, not by this document.
2. `EdgeKind::is_mvp()` returns `true` only for `Contains`, `Imports`, `DependsOn`; S5 places `Calls`, `Creates`, `Declares` (core) and `Extends` (extended) in the MVP. Left unchanged; rendering/membership gating is out of scope for T1.
3. `NodeKind::is_mvp_rendered()` returns `false` for `Symbol` although S4 lists `Symbol` among MVP nodes. Left unchanged; see §6 note.

Nothing in this document reopens `RFC-002`, `RFC-003`, or `RFC-SERIES-MAP.md` decisions; where the code lags the spec, the spec is authoritative and the code gap is named above.
