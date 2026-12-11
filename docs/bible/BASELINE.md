# Repository Baseline Audit

**Repository:** `AndyTechnologies/architecture-ide`  
**Branch:** `main`  
**Inspected commit:** `bd7ab7547961bfda86c84be5a360c0efa540ec32`  
**Phase 0 completion commit:** `d6fce051af8a26992d52d2ff20180c23cb82c8bf`  
**Inspection date:** 2026-12-03  
**Phase 0 completion date:** 2026-12-03  
**Purpose:** distinguish existing implementation from planned architecture.

> **Phase 1 update:** the audit below records Phase 0 (`bd7ab75`) and is kept as
> history. The state after Phase 1 is recorded in
> [Phase 1 baseline](#phase-1-baseline) at the end of this document.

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
| Demo | `StatisticsDemo` demonstrates React → typed wrapper → Tauri command → Rust core → DTO → UI — **Corrected 2026-12-11 (`9445c73`):** this row is the Phase 0 measurement at `bd7ab75` and stays as written; the demo and the wrapper it used are deleted, so the tree no longer demonstrates that path |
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

The Rust dependency list at this commit contained Tauri, Serde, serde_json, thiserror, blake3, hex, chrono, ignore, directories, ron, tokio, plus the Tauri build dependency. The frontend dependencies include React/Vite/TypeScript and the current testing/linting stack. The indexing and graph libraries in the Bible are future additions, not existing dependencies. *(Phase 1 removed `tokio` and added `rayon`, `toml`, `serde_yaml` and the `tempfile` dev-dependency; `walkdir`, `num_cpus` and `once_cell` were added and then pruned — see [Phase 1 baseline](#phase-1-baseline).)*

At this commit the IPC demo used `spawn_blocking` for its simple CPU-bound statistics example. The Phase 1 indexing engine instead uses the accepted shared Rayon strategy for CPU-bound parallel work, while keeping commands thin and using Tauri's runtime facilities only at the application boundary.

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
- Preserve the existing StatisticsDemo until a replacement vertical slice is tested and accepted. **Closed 2026-12-11 (`9445c73`, `94b27a8`, PR #105):** the condition was met — the streaming slice of #101 was accepted (`a06eda1`) — and the demo was then removed. The instruction stays as the record of the condition it imposed; it is not a rule the tree can still follow, because there is no demo left to preserve.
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

That result is the Phase 0 record. Phase 1 results are in the next section.

## Phase 1 baseline

**Phase 1 state:** uncommitted changes on `main`; no Phase 1 commit exists yet.

**Purpose:** record what Phase 1 actually added to the compiled baseline, so later phases do not re-derive it.

| Area | Observed state |
|---|---|
| Layer compilation | `lib.rs` declares `application`, `commands`, `core`, `domain`, `error`, `infrastructure`, `models`; the application and infrastructure layers are now type-checked, linted and tested |
| Infrastructure layout | a single `src-tauri/src/infrastructure/mod.rs` with inline modules `filesystem`, `ignore`, `hashing`, `config`, `persistence`, `manifest`, `walker`, `indexing_coordinator`, `workspace_discovery`; tests live in sibling `*_tests.rs` files registered under `#[cfg(test)]` at the end of the module |
| Async runtime | `tokio` removed from `Cargo.toml`; shared state uses `std::sync::RwLock`; `tauri::async_runtime` is used only at the command boundary |
| CPU parallelism | one process-global Rayon pool (`std::sync::LazyLock`) sized by `std::thread::available_parallelism()`, shared by every `IndexingCoordinator` |
| Hashing | BLAKE3 over the exact bytes returned by `filesystem::read_file_bounded` |
| Configuration | RON `GlobalConfig` in the platform config directory (`com.tech.architecture-ide`), RON `ProjectConfig` in `<workspace>/.architecture-ide/config.ron` |
| Persistence | still stubbed: `infrastructure::persistence` returns `"not implemented - Phase 7"`; snapshots are not stored |
| IPC commands defined | `open_workspace`, `close_workspace`, `list_workspaces`, `start_indexing`, `get_indexing_session`, `list_indexing_sessions`, `cancel_indexing`, `retry_indexing`, `get_global_config`, `save_global_config`, `get_project_config`, `save_project_config`, `calculate_statistics` |
| IPC wiring | all 13 handlers are registered in `generate_handler!` and `AppState` is installed with `.manage()`; the 12 Phase 1 commands and `calculate_statistics` are reachable from the WebView |
| Frontend | unchanged; `src/lib/tauri/` has no wrappers for the Phase 1 commands (Phase 5 UI work) |
| Test fixtures | the 11 fixtures in `tests/fixtures/` are unchanged and are not read by Rust tests; those tests create temporary workspaces with `tempfile` |
| Rust tests | 119 passing |
| Frontend tests | 26 passing in 3 files |

**Corrected 2026-12-11 (`9445c73`, `94b27a8`, PR #105):** the two `IPC` rows in that table are the Phase 1 measurement, and they no longer describe the tree. F9 retired the business IPC. `9445c73` deleted `StatisticsDemo`, `useStatistics` and `src/lib/tauri/commands.ts` — the frontend's only `invoke` — and its 26 tests; `94b27a8` deleted the host's `commands/mod.rs` with the thirteen adapters, `core/mod.rs` and `legacy_statistics.rs`. Measured on `8013ccf`: `grep -rn "#[tauri::command]" apps/` and `grep -rn "calculate_statistics" src/ apps/` both print nothing, so neither the register of thirteen commands nor the `generate_handler!` wiring has a referent. The build-failing gate that keeps them from returning is `scripts/check_ipc.py`, landed in #106 (`5f63a06`).

### Verification after Phase 1

```
# Frontend
bun run lint        ✓ exit 0
bun run typecheck   ✓ exit 0
bun run test        ✓ 3 files / 26 tests
bun run build       ✓ exit 0

# Backend
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check                                 ✓ exit 0
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings ✓ exit 0, no warnings
cargo test --manifest-path src-tauri/Cargo.toml                                            ✓ 119 passed; 0 failed
cargo check --manifest-path src-tauri/Cargo.toml                                           ✓ exit 0

# Desktop runtime
bun tauri dev        not verified (no display in the verification environment)
```

Known gaps at the end of Phase 1 are now split into closed and open items, each with file-level evidence, in [Phase 1 Implementation Report](PHASE-01-IMPLEMENTATION-REPORT.md#15-remaining-limitations). What remains open: configuration re-evaluation inside `SourceSnapshot::verify`, `.archide.ignore` creation falling back to an error rather than in-memory defaults, layered cross-file ignore negation, unexpanded workspace member globs, empty `extract_dependencies`, an end-to-end mutation-during-indexing test, fixture-driven tests, per-stage channel progress, constant adapter versions, unmerged project ignore rules, and SQLite persistence (Phase 7).