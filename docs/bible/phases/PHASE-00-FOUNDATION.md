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
- Existing StatisticsDemo remains functional until superseded by a verified vertical slice. **Closed 2026-12-11 (`a06eda1` for #101, `9445c73` for the deletion):** this was an acceptance criterion of a phase that has closed, and it was met while it could be — the demo stayed functional until the verified slice that superseded it landed, which is the indexing progress the WebView consumes from the engine as a stream (#101), and it was then deleted in F9 with its hook, its typed `invoke` wrapper and its 26 tests. It states what Phase 0 accepted: it is a record, not a task, because there is no demo left to keep functional and nothing that tries to satisfy it can succeed.
- Frontend and backend checks pass using Bun and Cargo scripts from the repository.
- Renderer/SQLite/graph spikes have written conclusions, limitations and selected defaults.
- No architecture-specific library leaks into canonical domain types.
