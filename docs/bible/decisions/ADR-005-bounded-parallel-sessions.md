# ADR-005 — Bounded parallel indexing sessions

- **Status:** Accepted
- **Date:** 2026-12-03
- **Related docs:** `PROJECT_BIBLE.md`, `DATA_PERSISTENCE_AND_IPC.md`

## Context

Users may keep multiple workspaces open and index different projects simultaneously. Unbounded workers or a separate worker pool per project risks resource exhaustion.

## Decision

Use `ignore` for discovery and one bounded application-wide Rayon pool for CPU-bound processing. A session coordinator owns session IDs, progress, cancellation and retry. Multiple sessions share the pool but have isolated state. No direct Tokio dependency is introduced into the initial engine.

## Consequences

- Cancellation is cooperative and session-scoped.
- Retry after cancellation creates a new session; it is not arbitrary continuation/resume.
- Tauri Commands return quickly with a session ID; per-session Channels report progress.
- Tauri runtime facilities may be used at the boundary without making Tokio a domain-engine dependency.
