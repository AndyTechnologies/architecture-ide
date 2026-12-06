# ADR-004 — Deterministic graph and verified source snapshot

- **Status:** Accepted
- **Date:** 2026-12-03
- **Related docs:** `DETERMINISM_AND_SNAPSHOTS.md`

## Context

The central product value depends on repeatable architecture reconstruction. Parallel discovery and changing source files can otherwise produce unstable or mixed results.

## Decision

Hash the exact source bytes analyzed with BLAKE3. Normalize paths and sort canonical collections. Version analyzer/grammar/resolver/graph/layout inputs. Verify the captured file inventory and hashes after analysis. Publish only if the before/after consistency check succeeds. MVP layout must also be deterministic.

## Consequences

- Candidate snapshots are invalidated if indexed inputs change during the run.
- The last valid graph remains available when a new candidate is cancelled, failed or invalidated.
- Determinism is defined for identical snapshot/config/toolchain/algorithm versions, not across arbitrary version changes.
- The check is not a kernel-level atomic filesystem snapshot and must not be described as one.
