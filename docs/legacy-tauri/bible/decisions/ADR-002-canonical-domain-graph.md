# ADR-002 — Canonical domain graph with physical and logical projections

- **Status:** Accepted
- **Date:** 2026-12-03
- **Related docs:** `DOMAIN_MODEL.md`, `GRAPH_LAYOUT_AND_UI.md`

## Context

A filesystem tree, a language module graph and a package dependency graph express different architectural facts. Combining them into one untyped hierarchy would make the UI misleading and make future views difficult.

## Decision

Maintain one canonical, typed Architecture Graph. Model physical and logical structure as separate projections over shared source-backed facts. The MVP exposes Physical/Logical × Project/Module views. The graph stores stable node/edge identities, typed relationships, evidence, resolution status and source locations.

## Consequences

- `Contains` is not interchangeable with `Imports` or `DependsOn`.
- A file may map to one or more logical modules; physical and logical nodes need not be one-to-one.
- Renderer-specific structures are derived DTOs only.
- Symbol/call/type-level entities remain reserved for future levels.
