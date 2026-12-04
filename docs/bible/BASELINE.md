# Repository Baseline Audit

**Repository:** `AndyTechnologies/architecture-ide`  
**Branch:** `main`  
**Inspected commit:** `bd7ab7547961bfda86c84be5a360c0efa540ec32`  
**Phase 0 completion commit:** `d6fce051af8a26992d52d2ff20180c23cb82c8bf`  
**Inspection date:** 2026-12-03  
**Phase 0 completion date:** 2026-12-03  
**Purpose:** distinguish existing implementation from planned architecture.

## Existing foundation (after Phase 0)

The inspected repository is already a working-oriented Tauri v2 + React + TypeScript + Rust foundation. It should be evolved rather than regenerated from a template.

| Area | Observed state |
|---|---|
| Desktop shell | Tauri v2 (`src-tauri/tauri.conf.json`, Cargo dependency `tauri = 2`) |
| Frontend | React 19, TypeScript, Vite |
| Package manager | Bun; `bun.lock` is committed |
| Frontend architecture | `src/app`, `src/features`, `src/hooks`, `src/lib/tauri` |
| IPC | Typed `invoke` wrapper centralized under `src/lib/tauri/` |
| Rust architecture | `commands`, `core`, `models`, `error.rs`, `lib.rs`, `main.rs` + **NEW**: `domain`, `application`, `infrastructure` |
| Serialization/error baseline | Serde, serde_json, thiserror |
| Demo | `StatisticsDemo` demonstrates React → typed wrapper → Tauri command → Rust core → DTO → UI |
| Frontend tests | Vitest + Testing Library configuration and demo tests (26 tests passing) |
| Rust tests | Unit tests in core/models/commands + **NEW**: domain architecture (17 tests passing) |
| Capabilities | Existing `default` capability contains `core:default` |
| CSP | Production and development CSP are configured in `tauri.conf.json` |
| Existing docs | `docs/ARCHITECTURE.md` describes the foundation pattern |
| ODD artifact | `odd/tasks/tauri-react-rust-foundation.md` describes original foundation work |
| **NEW: Domain contracts** | `src-tauri/src/domain/architecture/` (identifiers, node, edge, graph, warnings, session, snapshot) |
| **NEW: Workspace/Project domain** | `src-tauri/src/domain/{workspace,project}/` |
| **NEW: Application layer** | `src-tauri/src/application/` (workspace_service, indexing_service, graph_service, config_service) |
| **NEW: Infrastructure layer** | `src-tauri/src/infrastructure/` (filesystem, ignore, hashing, config, persistence) |
| **NEW: Dependencies added** | blake3, hex, chrono, ignore, directories, ron, tokio |
| **NEW: Test fixtures** | 11 Phase 1 fixtures in `tests/fixtures/` with README.md each |

## Current repository is not yet the product engine

At the inspected commit, the repository does not yet contain the planned architecture indexer, Tree-sitter language registry, manifest/workspace discovery engine, Architecture Graph, deterministic layout engine, SQLite graph store or architecture visualization feature.

The Rust dependency list currently contains Tauri, Serde, serde_json, thiserror, blake3, hex, chrono, ignore, directories, ron, tokio, plus the Tauri build dependency. The frontend dependencies include React/Vite/TypeScript and the current testing/linting stack. The indexing and graph libraries in the Bible are future additions, not existing dependencies.

The current IPC demo uses `spawn_blocking` for its simple CPU-bound statistics example. The product engine will instead use the accepted shared Rayon strategy for CPU-bound parallel indexing (Rayon dependency ready, to be added in Phase 1), while keeping commands thin and using Tauri's runtime facilities only at the application boundary as needed.

**Phase 0 achievements:**
- Domain layer fully defined with identifiers, node/edge/graph types, warnings, session, snapshot
- Workspace and Project domain entities with manifest adapter registry
- Application services for workspace, indexing, graph, config
- Infrastructure modules for filesystem, ignore, hashing, config, persistence (stubs)
- 11 test fixtures covering Phase 1 scenarios
- All verification commands pass (lint, typecheck, test, build, fmt, clippy, cargo check)

## Baseline constraints for implementation agents

- Preserve Bun and `bun.lock`; do not switch package managers.
- Preserve Tauri v2 and the current React/TypeScript/Vite setup.
- Preserve the core-first, thin-IPC convention.
- Preserve the existing StatisticsDemo until a replacement vertical slice is tested and accepted.
- Do not claim the architecture engine is already implemented because the demo proves IPC only.
- Do not assume CI workflows exist. The inspected recursive tree did not contain a `.github/workflows/` directory; CI setup is a Phase 0/engineering task.
- Do not treat version strings in README/package manifests as proof of locally installed toolchain versions. Verify the developer environment and CI images at implementation time.
- Domain layer is now the single source of truth for architecture contracts — do not bypass it.

## Verification note

This audit is based on repository file contents and the recursive tree at the inspected commit. All verification commands have been executed and pass:

```
# Frontend
bun run lint        ✓
bun run typecheck   ✓
bun run test        ✓ (26 tests)
bun run build       ✓

# Backend
cargo fmt --check   ✓
cargo clippy        ✓ (0 warnings)
cargo test          ✓ (17 tests)
cargo check         ✓
```