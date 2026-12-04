# Phase 04 — Graph Projection & Deterministic Layout

**Goal:** generate bounded renderer-neutral graph views and reproducible geometry.

## Scope

- Physical/Logical × Project/Module projections.
- Stable node/edge filtering and aggregation rules.
- Hierarchical/layered deterministic layout.
- Stable ranks, ordering, tie-breakers, dimensions and connector routing.
- Group boundaries and expand/collapse metadata.
- Aggregated-edge references to canonical edge IDs.
- Large graph projection limits and expand-on-demand behavior.

## Acceptance criteria

- Each of the four view combinations has golden projection fixtures.
- Same graph, projection configuration and layout version produce identical layout output.
- Aggregation preserves source edge provenance and multiplicity.
- Hidden or aggregated content is discoverable and never silently discarded.
- Layout model contains no renderer-library-specific objects.
- Representative large synthetic graphs remain within measured projection/layout budgets.
