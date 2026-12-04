# Phase 03 — Canonical Architecture Graph

**Goal:** assemble a canonical, normalized and source-backed graph from extracted facts.

## Scope

- Define complete MVP node/edge discriminants and schema version.
- Build physical and logical containment hierarchies.
- Build `Imports` and normalized `DependsOn` edges for resolved references.
- Represent known external packages as `ExternalDependency` nodes.
- Create structured warnings for unresolved/ambiguous/unsupported references.
- Attach evidence, source locations and resolution status.
- Canonicalize ordering and serialize stable graph snapshots.
- Compute graph digest.
- Add basic `Architecture Analysis` algorithms: in/out degree, isolated nodes, dependency cycles, unresolved warning counts and external dependency counts.

## Acceptance criteria

- Graph IDs are deterministic within the declared identity policy.
- All edge endpoints exist and edge direction follows the domain contract.
- Unresolved imports produce warnings, not guessed edges.
- Physical and logical representations derive from the same captured facts.
- Every graph edge has provenance/evidence appropriate to its origin.
- Canonical graph bytes/digest are invariant under discovery/worker ordering.
- Metrics and cycle detection match independently computed fixture expectations.
