# Phase 00 — Architecture Foundation

**Goal:** turn the approved Bible into compilable domain boundaries and a reliable development/CI base, without prematurely implementing the full indexer.

## Scope

- Audit the current repository and preserve the existing Tauri/React/Rust foundation.
- Add Rust module boundaries for application, domain, indexing, parsing, graph, layout, analysis and persistence only where concrete code is introduced.
- Define workspace/project/package/node/edge/warning/session identifiers and core enums.
- Define versioned DTO contracts and canonical ordering rules.
- Add minimal session coordinator interfaces and cancellation token abstraction.
- Create fixture conventions and a first physical/logical graph fixture.
- Spike SQLite binding, graph algorithm candidate and canvas renderer candidate; record ADR outcomes.
- Confirm Tauri directory picker approach and minimal capabilities.
- Add or verify CI quality checks.

## Non-goals

- No full Tree-sitter registry.
- No full workspace/manifest discovery.
- No production database schema.
- No full graph renderer.
- No Statig or direct Tokio dependency.

## Acceptance criteria

- Rust domain crate/modules compile independently of Tauri imports where practical.
- Core IDs, enums and DTO serialization have unit tests.
- Canonical ordering has tests proving insertion/traversal order does not affect output.
- Existing StatisticsDemo remains functional until superseded by a verified vertical slice.
- Frontend and backend checks pass using Bun and Cargo scripts from the repository.
- Renderer/SQLite/graph spikes have written conclusions, limitations and selected defaults.
- No architecture-specific library leaks into canonical domain types.
