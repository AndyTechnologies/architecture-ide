# ADR-007 — Renderer-independent graph projection and deterministic layout

- **Status:** Accepted
- **Date:** 2026-12-03
- **Related docs:** `GRAPH_LAYOUT_AND_UI.md`, `DETERMINISM_AND_SNAPSHOTS.md`

## Context

The canvas should look like an interactive architecture diagram, with component cards, group boundaries and directional connectors, while remaining capable of displaying large source-derived graphs. The renderer must not own architecture semantics.

## Decision

Use graph projections and a deterministic hierarchical/layered layout to produce renderer-neutral layout DTOs. Archify Architecture Diagram is the primary visual reference; Atlas is a secondary reference for dependency analysis. React Flow is the initial renderer candidate subject to a large-graph spike. The renderer can be replaced without changing the canonical graph.

## Consequences

- The MVP layout is reproducible for a fixed graph/config/layout version.
- Large graphs use aggregation, expansion and viewport-aware rendering rather than rendering every node at once.
- Renderer-specific node/edge state remains in the frontend adapter.
- Canvas editing is deferred beyond MVP.
