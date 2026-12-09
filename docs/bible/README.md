# architecture-ide — Technical Bible v1.0

**Status:** MVP architecture specification  
**Version:** 1.0  
**Product:** `architecture-ide`  
**Implementation baseline inspected:** `main` at `bd7ab7547961bfda86c84be5a360c0efa540ec32`  
**Scope:** product and engineering contract for the first usable MVP

> **Historical document in its index: it describes the repository before the refactor.** The
> reading order below was written against `main` at `bd7ab754`, on 2026-12-03, when the backend was
> a single crate under `src-tauri/src/` and business traffic ran over Tauri IPC — which is why entry
> 6 still reads "session lifecycle and Tauri communication" and entry 0 presents a baseline audit
> as the current implementation. The pointer to `docs/ARCHITECTURE.md` at the end of "Authority and
> change control" is the other stale claim, and its correction sits beside it. The index and that
> pointer are what is outdated, not the contract: the Bible remains the product contract the tree
> grew to satisfy.
>
> For the state as it is, read the root `README.md` (what is implemented, in progress and planned),
> `docs/LAYERS.md` (the four layers, with a gate for each rule) and `docs/PRODUCT_BOUNDARY.md` (the
> engine/consumer boundary). The body is kept as written apart from that one dated correction: a
> historical record is still evidence.

This directory is the authoritative product and technical specification for `architecture-ide` v1.0. It records decisions made during product planning and defines the intended MVP boundaries, subsystem responsibilities, invariants, and phase exit criteria.

## Reading order

0. [Repository Baseline Audit](BASELINE.md) — current implementation inspected at the recorded commit.
1. [Project Bible](PROJECT_BIBLE.md) — product definition, principles, scope, stack and overall architecture.
2. [Domain Model](DOMAIN_MODEL.md) — entities, graph nodes, edges, identity, evidence and warnings.
3. [Indexing & Language Adapters](INDEXING_AND_LANGUAGE_ADAPTERS.md) — workspace discovery, manifests, file filtering, parsing, extraction and resolution.
4. [Determinism & Source Snapshots](DETERMINISM_AND_SNAPSHOTS.md) — reproducibility contract and consistency protocol.
5. [Graph, Layout & UI](GRAPH_LAYOUT_AND_UI.md) — graph projections, deterministic layout and the desktop experience.
6. [Data, Persistence & IPC](DATA_PERSISTENCE_AND_IPC.md) — RON, SQLite, session lifecycle and Tauri communication.
7. [Testing, Performance & Security](TESTING_PERFORMANCE_SECURITY.md) — quality strategy and scalability requirements.
8. [MVP Roadmap](ROADMAP.md) — implementation phases and acceptance gates.
9. [Decision Register](DECISIONS.md) — accepted choices, deferred choices and constraints.

Detailed phase contracts live in [`phases/`](phases/). Architecture Decision Records are maintained under [`decisions/`](decisions/), with an [ADR template](decisions/ADR-TEMPLATE.md).

## Status vocabulary

- **Accepted:** explicitly decided and part of the v1.0 contract.
- **MVP:** required for the first usable release.
- **Deferred:** intentionally excluded from the MVP; preserve extension points where stated.
- **Provisional implementation choice:** recommended default to validate with a focused technical spike before locking a dependency or low-level implementation.
- **Open implementation detail:** may be decided during a phase provided the documented invariants and acceptance criteria remain intact.

## Authority and change control

If implementation details conflict with this Bible, the Bible is the intended product contract. If implementation evidence shows that a decision is technically unsound, the agent must document the evidence and propose an ADR before changing it. Do not silently weaken determinism, evidence traceability, platform support, security or phase acceptance criteria.

This is a v1.0 planning specification, not a claim that the MVP features are already implemented. The repository's existing `docs/ARCHITECTURE.md` continues to describe the current Tauri/React/Rust foundation and its integration conventions; this Bible describes the product that foundation will grow into. *(Corrected 2026-12-09: that file now carries its own historical banner and describes the pre-refactor single-crate tree, not the current foundation.)*
