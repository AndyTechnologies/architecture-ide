# ADR-006 — RON configuration and SQLite index persistence

- **Status:** Accepted
- **Date:** 2026-12-03
- **Related docs:** `DATA_PERSISTENCE_AND_IPC.md`

## Context

Human-editable configuration and large, queryable architecture snapshots have different persistence needs.

## Decision

Use Serde-backed RON for global application preferences and per-workspace configuration. Keep project settings in `<workspace>/.architecture-ide/config.ron`. Use SQLite for architecture graph snapshots, indexing state and cache. Store global preferences and index/cache databases outside source workspaces in platform-appropriate application directories.

## Consequences

- RON is not used as a graph database.
- JSON remains an interchange format; `serde_json`, Schemars and JSON Schema are used where dynamic/external contracts require them.
- SQLite crate selection and physical schema are validated during implementation spikes.
- Database migrations and atomic publication of verified snapshots are mandatory.
