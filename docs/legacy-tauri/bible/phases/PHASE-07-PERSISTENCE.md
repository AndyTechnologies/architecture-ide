# Phase 07 — Persistence & Incremental Indexing

**Goal:** persist verified snapshots and optimize subsequent indexing while preserving equivalence with full analysis.

## Scope

- SQLite schema for workspaces, snapshots, file hashes, graph facts, warnings, coverage and analyzer metadata.
- Platform-specific application data/cache directory handling.
- Versioned migrations and cache recovery.
- Atomic promotion of a verified candidate snapshot.
- Full-snapshot reload after app restart.
- Cache reuse and dependency-aware invalidation.
- Incremental file discovery/parsing/extraction/resolution.
- Optional Tree-sitter incremental parsing only if measured and correctness-preserving.

## Acceptance criteria

- Valid snapshots reload with stable graph digest.
- Failed/cancelled/invalidated sessions do not replace the last valid snapshot.
- Migrations are tested from every supported schema version.
- Corrupt/rebuildable cache recovery does not remove user configuration or source files.
- For every mutation fixture, incremental result equals a clean full reindex after canonicalization.
- Cache invalidation includes relevant manifest/config/parser/grammar/resolver version changes.
