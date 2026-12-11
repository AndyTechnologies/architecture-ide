# Implementation Agent Guide

## Authority

Read this guide and the Technical Bible before changing implementation. `README.md` in the repository remains the entry point for setup; `docs/bible/README.md` is the entry point for product/architecture decisions.

## Required reading

1. `BASELINE.md`
2. `PROJECT_BIBLE.md`
3. `DOMAIN_MODEL.md`
4. The subsystem documents relevant to the assigned phase
5. The corresponding phase contract under `phases/`
6. `DECISIONS.md` and related ADRs

## Required workflow

1. Inspect the actual working tree and current git diff. Never assume that remote default branch equals local worktree state.
2. Identify the active phase and read its exit criteria.
3. Produce a short implementation plan naming modules/files, public contracts, dependencies, risks and tests.
4. Identify any conflict between the current code and the Bible before editing.
5. Implement the smallest coherent vertical slice that meets the phase contract.
6. Keep Rust domain/core independent of Tauri, Tree-sitter, SQLite and renderer-specific types where practical.
7. Keep IPC commands thin and frontend Tauri imports centralized in `src/lib/tauri/`.
8. Add tests with fixtures for supported behavior, unsupported cases and failure modes.
9. Run all relevant checks; record exact commands and actual outcomes.
10. Update the Bible/ADR only when evidence requires a decision change. Do not rewrite accepted decisions silently.
11. Stop at the phase exit gate. Do not start unrelated later phases in the same task.

## Prohibited shortcuts

- Do not invent dependency edges for unresolved imports.
- Do not use AI to generate or repair source-derived graph facts.
- Do not execute project scripts, builds, tests, package managers or hooks during indexing.
- Do not expose Tree-sitter nodes, SQLite rows or React Flow objects as canonical domain/IPC contracts.
- Do not use random IDs or unstable map iteration for canonical output.
- Do not publish snapshots that fail consistency verification.
- Do not replace the last valid graph with a cancelled, failed or invalidated candidate.
- Do not claim full language support without capability-specific tests.
- Do not add Statig, Tokio, plugin runtimes or large infrastructure dependencies without a documented need and ADR.
- Do not remove the existing StatisticsDemo until another real IPC vertical slice has passed and the removal is explicitly planned. **Closed 2026-12-11 (`9445c73`, `94b27a8`, PR #105):** both halves of the condition were satisfied in order — the streaming vertical slice of #101 was accepted (`a06eda1`), the removal was planned as F9 (`odd/tasks/retire-business-ipc.md`) and executed — so the demo is gone and there is nothing left to preserve. The rule stays as written because it governs *how* such a removal is authorised, and that is what happened: a slice passed first, the removal was planned second, the deletion third.

## Completion report

Every implementation task ends with:

- Summary of behavior implemented.
- Files/modules changed.
- Accepted decisions followed or ADRs proposed.
- Tests added and checks executed with real results.
- Known limitations and warnings.
- Evidence that phase acceptance criteria are satisfied or a precise list of blockers.
