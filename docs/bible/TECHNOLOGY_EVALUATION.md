# Technology Evaluation Matrix — Phase 0

This document records the evaluation of key technology decisions for architecture-ide, following the methodology specified in the Phase 0 requirements.

## Evaluation Method

For each technology:
1. **Responsibility** — What problem does it solve?
2. **Justification** — Why this choice?
3. **Compatibility** — Works with Rust/Tauri baseline?
4. **Cross-platform** — Linux/macOS/Windows support?
5. **Maintenance cost** — Dependencies, updates, complexity?
6. **Alternatives** — What else was considered?
7. **Decision** — Accepted / Deferred / Rejected
8. **Phase** — When will it be incorporated?

---

## 1. File Discovery & Filtering: `ignore` crate

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Filesystem traversal respecting `.gitignore`, `.ignore`, `.archide.ignore` |
| **Justification** | Industry standard in Rust (used by ripgrep, fd, cargo). Handles all ignore formats, fast, well-maintained. |
| **Compatibility** | ✅ Pure Rust, no external deps, works with Tauri |
| **Cross-platform** | ✅ Linux/macOS/Windows |
| **Maintenance** | Low — single crate, stable API, part of BurntSushi ecosystem |
| **Alternatives** | `walkdir` (no ignore support), `glob` (limited), custom implementation (high cost) |
| **Decision** | **Accepted** — use `ignore v0.4` |
| **Phase** | **Phase 1** — workspace discovery |

---

## 2. CPU Parallelism: Rayon

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Bounded parallel processing for parsing, extraction, graph building |
| **Justification** | Work-stealing scheduler, zero-config, integrates with Rust's ownership model. No runtime required. |
| **Compatibility** | ✅ Pure Rust, no Tokio conflict, works in Tauri `spawn_blocking` |
| **Cross-platform** | ✅ Linux/macOS/Windows |
| **Maintenance** | Low — mature, stable, widely used |
| **Alternatives** | Tokio tasks (requires runtime, async not needed for CPU-bound), custom thread pool (high cost), crossbeam (lower level) |
| **Decision** | **Accepted** — use Rayon with shared bounded pool |
| **Phase** | **Phase 1** — indexing coordinator |

---

## 3. Syntax Parsing: Tree-sitter

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Parse Rust, TypeScript, TSX, JavaScript, JSX into syntax trees |
| **Justification** | Incremental parsing, error recovery, multi-language, C API with Rust bindings (`tree-sitter` crate). Industry standard. |
| **Compatibility** | ✅ Rust bindings (`tree-sitter` crate), grammars as separate crates |
| **Cross-platform** | ✅ Prebuilt grammars or compile from source |
| **Maintenance** | Medium — grammar version compatibility, need to pin versions |
| **Alternatives** | `syn` (Rust only, no TS/JS), `swc` (heavy, JS-focused), hand-written parsers (prohibitive cost) |
| **Decision** | **Accepted** — use `tree-sitter` with grammar crates |
| **Phase** | **Phase 2** — language parsing |

### Grammar Selection

| Language | Crate | Status |
|----------|-------|--------|
| Rust | `tree-sitter-rust` | ✅ Stable |
| TypeScript | `tree-sitter-typescript` (includes TSX) | ✅ Stable |
| JavaScript | `tree-sitter-javascript` (includes JSX) | ✅ Stable |

---

## 4. Content Hashing: BLAKE3

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Content-addressable file identity, snapshot manifests |
| **Justification** | Fast (faster than SHA-256), parallelizable, secure, Rust implementation (`blake3` crate). |
| **Compatibility** | ✅ Pure Rust, no_std support |
| **Cross-platform** | ✅ |
| **Maintenance** | Low — single crate, stable |
| **Alternatives** | SHA-256 (slower), xxHash (non-cryptographic), MD5 (broken) |
| **Decision** | **Accepted** — use `blake3` crate |
| **Phase** | **Phase 0** — domain identifiers (already added) |

---

## 5. Serialization: Serde + serde_json

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Domain model serialization, IPC DTOs, JSON interchange |
| **Justification** | Rust standard, derive macros, zero-copy deserialization, flexible data model. |
| **Compatibility** | ✅ Already in baseline |
| **Cross-platform** | ✅ |
| **Maintenance** | Low — stable, mature |
| **Alternatives** | `bincode` (not human-readable), `rmp-serde` (MessagePack), `simd-json` (faster parsing only) |
| **Decision** | **Accepted** — keep `serde` + `serde_json` |
| **Phase** | **Phase 0** — already in use |

---

## 6. Configuration: RON

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Human-editable global/project configuration |
| **Justification** | Rust-native syntax, supports tuples/enums/structs, readable, `ron` crate. |
| **Compatibility** | ✅ Pure Rust, `ron` crate |
| **Cross-platform** | ✅ |
| **Maintenance** | Low — simple format |
| **Alternatives** | TOML (less Rust-native), JSON (verbose, no comments), YAML (complex) |
| **Decision** | **Accepted** — use `ron` for config files |
| **Phase** | **Phase 1** — project config (already added to Cargo.toml) |

---

## 7. Persistence: SQLite

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Graph snapshots, file index cache, incremental indexing |
| **Justification** | Embedded, ACID, single-file, cross-platform, mature ecosystem |
| **Compatibility** | ✅ Multiple Rust bindings |
| **Cross-platform** | ✅ Linux/macOS/Windows |
| **Maintenance** | Medium — need to choose binding, handle migrations |
| **Binding Options** | |
| | `rusqlite` | Most mature, synchronous, requires system SQLite or bundled | **Recommended for spike** |
| | `sqlx` | Async, compile-time checked queries, heavier | Consider if async needed |
| | `libsql` | SQLite fork with replication, newer | Evaluate later |
| | `sqlite` (rsqlite fork) | Modern API | Consider |
| **Decision** | **Provisional** — spike `rusqlite` first (Phase 0), finalize in Phase 7 |
| **Phase** | **Phase 7** — persistence (spike in Phase 0) |

---

## 8. Graph Algorithms: petgraph (candidate)

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Graph traversal, cycle detection, topological sort, layout algorithms |
| **Justification** | Pure Rust, comprehensive algorithms, stable, used in production |
| **Compatibility** | ✅ Pure Rust, no_std optional |
| **Cross-platform** | ✅ |
| **Maintenance** | Low — stable API |
| **Risk** | Domain types must not leak `petgraph` types into IPC DTOs |
| **Alternatives** | Custom graph types (already implemented in domain), `graphrs` (less mature), `alga` (algebraic) |
| **Decision** | **Provisional** — keep domain-owned types, evaluate `petgraph` for internal algorithms in Phase 3 |
| **Phase** | **Phase 3** — graph algorithms |

---

## 9. Graph Renderer: @xyflow/react (candidate)

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Interactive graph visualization in React (Architecture Canvas) |
| **Justification** | React-native, viewport culling, grouping, edge routing, active maintenance |
| **Compatibility** | ✅ React 19, TypeScript |
| **Cross-platform** | ✅ WebView-based |
| **Performance Risk** | Large graphs (>5000 nodes) need aggregation/viewport culling |
| **Alternatives** | `react-flow` (v11 = @xyflow/react), `cytoscape.js` (non-React), `d3-force` + Canvas (custom), `sigma.js` (WebGL) |
| **Decision** | **Provisional** — spike in Phase 0, commit in Phase 4 |
| **Phase** | **Phase 4/5** — canvas rendering |

---

## 10. Layout Algorithm: Deterministic Hierarchical

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Node positions, edge routing for MVP projections |
| **Justification** | Reproducible, hierarchical matches architecture mental model, layer-based |
| **Options** | |
| | `petgraph::dot` + GraphViz | External dep, not deterministic enough |
| | Custom Sugiyama-style | Full control, deterministic, implement in Rust |
| | `dagre` (JS) | Runs in renderer, not deterministic across platforms |
| **Decision** | **Provisional** — implement custom deterministic layered layout in Rust (domain), output renderer-neutral DTO |
| **Phase** | **Phase 4** — layout |

---

## 11. State Machine: Explicit Enum (no Statig)

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Indexing session lifecycle, cancellation, retry |
| **Justification** | Simple enum + match is sufficient for MVP, no external dep, explicit |
| **Current** | `IndexingStatus` enum in domain (implemented) |
| **Decision** | **Accepted** — explicit enum, defer Statig |
| **Phase** | **Phase 0** — already implemented |

---

## 12. Async Runtime: No Direct Tokio in Core

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Long-running operations off UI thread, IPC coordination |
| **Justification** | Tauri provides async facilities at boundary; core stays synchronous/blocking with Rayon |
| **Current** | Tauri `async_runtime` at commands boundary; Rayon for CPU work |
| **Decision** | **Accepted** — no direct Tokio in domain/core; use Tauri boundary facilities |
| **Phase** | **Phase 0** — architectural constraint |

---

## 12. Directory Picker: Narrow Tauri Dialog Permission

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | User selects workspace root |
| **Options** | |
| | `tauri-plugin-dialog` | Standard, needs `dialog:allow-open` permission |
| | Native `gtk`/`cocoa`/`win32` | Too low-level |
| **Decision** | **Provisional** — use `tauri-plugin-dialog` with narrow permission |
| **Phase** | **Phase 5** — desktop UI |

---

## 13. Global Config Path: `directories` crate

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Platform-appropriate config/cache/data directories |
| **Justification** | Follows XDG (Linux), ~/Library (macOS), AppData (Windows) |
| **Compatibility** | ✅ Already added to Cargo.toml |
| **Decision** | **Accepted** |
| **Phase** | **Phase 1** — config service (already added) |

---

## 14. JSON Schema Generation: Schemars

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Generate JSON Schema from Rust types for IPC contract validation |
| **Justification** | Derive macros from Serde types, keeps schema in sync with code |
| **Compatibility** | ✅ Pure Rust |
| **Decision** | **Provisional** — add when IPC contracts stabilize (Phase 1+) |
| **Phase** | **Phase 1+** |

---

## 15. JSON Validation: `jsonschema`

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Validate external JSON against schema (config, export) |
| **Decision** | **Provisional** — add when needed for interoperability |
| **Phase** | **Phase 1+** |

---

## 16. Phase 1 dependency decisions

These are the dependency changes actually made in Phase 1 (`src-tauri/Cargo.toml`), with the decision each one locks in.

### 16.1 `toml` 0.8 — Cargo manifests

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Parse `Cargo.toml` for project/package detection |
| **Justification** | De-facto standard TOML parser in Rust, untyped `toml::Value` is enough because Phase 1 only reads `[workspace].members` and `[package].name`/`version` |
| **Alternatives** | `cargo_toml` (typed wrapper, pulls more surface and lags manifest features), `cargo metadata` (explicitly forbidden: executes the project's toolchain) |
| **Decision** | **Accepted** — `toml::Value` only, no dependency resolution |
| **Phase** | **Phase 1** — implemented |

### 16.2 `serde_yaml` 0.9 — pnpm workspace file

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Parse `pnpm-workspace.yaml` `packages:` patterns |
| **Status** | **Used**: `PnpmManifestAdapter` parses `packages` into `Project.manifest_inputs.workspace_patterns` verbatim (includes and `!` negations), with no glob expansion or member resolution |
| **Maintenance risk** | The crate is in maintenance-only state upstream; a replacement should be evaluated before heavier YAML use |
| **Alternatives** | `yaml-rust2`, `serde_yml` |
| **Decision** | **Accepted for Phase 1** — single small parse of a declaration list; re-evaluate if YAML parsing grows in Phase 2 |
| **Phase** | **Phase 1** — implemented |

### 16.3 `rayon` 1.10 — CPU parallelism

Already accepted in §2. Phase 1 locked the arrangement: exactly one process-global `rayon::ThreadPool` created with `ThreadPoolBuilder` inside `std::sync::LazyLock`, sized by `std::thread::available_parallelism()`, shared by every coordinator instance through a `&'static ThreadPool`. Batching (100 files) happens on the caller side; `thread_pool.install` is used where a pool context is required (see ADR-027).

### 16.4 `num_cpus` — removed

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Determine the worker count |
| **Change in Phase 1** | `num_cpus` was added during T8 and removed in T11; pool sizing now uses `std::thread::available_parallelism()` with a fallback of 1 |
| **Decision** | **Removed** — the standard-library call covers the requirement without a dependency |
| **Phase** | **Phase 1** — implemented; worker count may be re-benchmarked in Phase 8 |

### 16.5 `once_cell` — removed

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | One-time initialisation of the shared thread pool |
| **Change in Phase 1** | replaced by `std::sync::LazyLock` in `infrastructure::indexing_coordinator` |
| **Decision** | **Removed** — no behavioural difference, one fewer dependency |
| **Phase** | **Phase 1** — implemented |

### 16.6 `walkdir` — removed

`ignore::WalkBuilder` is the only traversal API the engine uses. `walkdir` was added as a direct dependency during T8, never used, and removed in T11; it remains available transitively through `ignore`.

### 16.7 `tempfile` 3.8 — test-only

Dev-dependency used by every infrastructure test module. Each test allocates a `TempDir`, which the crate removes on drop, so test scratch never lands inside the repository. Fixtures under `tests/fixtures/` remain the documentation artefacts; the tests build their own minimal workspaces.

### 16.8 No direct Tokio — now enforced

| Aspect | Evaluation |
|--------|------------|
| **Responsibility** | Off-thread execution and IPC coordination |
| **Change in Phase 1** | `tokio` was removed from `src-tauri/Cargo.toml` entirely (it had been added in Phase 0 and used for `tokio::sync::RwLock` in `AppState`) |
| **Replacement** | `std::sync::RwLock` for shared state; `tauri::async_runtime::spawn`/`spawn_blocking` at the command boundary; `rayon` for CPU work |
| **Why** | The engine has no async I/O requirement; a second scheduler and a runtime-agnostic locking story add failure modes without benefit, and holding a `tokio::sync::RwLock` guard across blocking Rayon work is easy to get wrong |
| **Caveat** | `tokio` remains in `Cargo.lock` as a transitive dependency of Tauri, so the rule is "no direct Tokio dependency in this crate", not "no Tokio in the process" |
| **Decision** | **Accepted** — enforced by `Cargo.toml` (ADR-028) |
| **Phase** | **Phase 1** — implemented |

---

## Summary Table

| Technology | Decision | Phase |
|------------|----------|-------|
| `ignore` | ✅ Accepted | Phase 1 |
| Rayon (one shared global pool) | ✅ Accepted | Phase 1 (implemented) |
| Tree-sitter + grammars | ✅ Accepted | Phase 2 |
| BLAKE3 | ✅ Accepted | Phase 0 (done) |
| Serde + serde_json | ✅ Accepted | Phase 0 (done) |
| RON | ✅ Accepted | Phase 1 (implemented) |
| `toml` | ✅ Accepted | Phase 1 (implemented) |
| `serde_yaml` | ✅ Accepted — used by the pnpm adapter | Phase 1 (implemented) |
| `num_cpus` | ➖ Removed — `std::thread::available_parallelism` | — |
| `once_cell` | ➖ Removed — `std::sync::LazyLock` | — |
| `walkdir` | ➖ Removed — unused direct dependency | — |
| `tempfile` (dev) | ✅ Accepted | Phase 1 (implemented) |
| SQLite (`rusqlite` spike) | 🔄 Provisional | Phase 7 (spike Phase 0) |
| petgraph | 🔄 Provisional | Phase 3 |
| @xyflow/react | 🔄 Provisional | Phase 4/5 |
| Custom layout | 🔄 Provisional | Phase 4 |
| Explicit state enum | ✅ Accepted | Phase 0 (done) |
| No direct Tokio | ✅ Accepted | Phase 0 (architectural); Phase 1 removed the dependency |
| `tauri-plugin-dialog` | 🔄 Provisional | Phase 5 |
| `directories` | ✅ Accepted | Phase 1 |
| Schemars | 🔄 Provisional | Phase 1+ |
| `jsonschema` | 🔄 Provisional | Phase 1+ |

---

## ADRs Created/Updated

The following ADRs in `docs/bible/decisions/` reflect these decisions:

- **ADR-001** Product boundary — ✅ Accepted
- **ADR-002** Stack (React/TS/Tauri/Rust) — ✅ Accepted
- **ADR-003** Canonical Architecture Graph — ✅ Accepted
- **ADR-004** Physical/Logical projections — ✅ Accepted
- **ADR-005** MVP levels (Project/Module) — ✅ Accepted
- **ADR-006** Primary languages — ✅ Accepted
- **ADR-007** Capability-based language support — ✅ Accepted
- **ADR-008** Resolution scope — ✅ Accepted
- **ADR-009** Multiple/nested manifests — ✅ Accepted
- **ADR-010** `ignore` + Rayon — ✅ Accepted
- **ADR-011** Full deterministic pass first — ✅ Accepted
- **ADR-012** Snapshot verification — ✅ Accepted
- **ADR-013** RON + SQLite — ✅ Accepted
- **ADR-014** BLAKE3 — ✅ Accepted
- **ADR-015** Deterministic graph/layout — ✅ Accepted
- **ADR-016** Unresolved imports as warnings — ✅ Accepted
- **ADR-017** `.archide.ignore` generation — ✅ Accepted
- **ADR-018** Static analysis only — ✅ Accepted
- **ADR-019** Concurrent workspaces — ✅ Accepted
- **ADR-020** Progress/cancellation/retry — ✅ Accepted
- **ADR-021** Archify/Atlas visual direction — ✅ Accepted
- **ADR-022** Architecture Analysis separate — ✅ Accepted
- **ADR-023** Internal interfaces, no plugin system — ✅ Accepted
- **ADR-024** No AI in indexing — ✅ Accepted
- **ADR-025** Cross-platform — ✅ Accepted
- **ADR-026** No editor/refactoring — ✅ Accepted

No new ADRs required for Phase 0 — all technology choices align with existing approved decisions.

## ADRs created in Phase 1

Phase 1 locked three implementation decisions that were previously open. They are
recorded as rows in the [Decision Register](DECISIONS.md) (ADR-027, ADR-028,
ADR-029); no separate ADR files exist for them yet.

- **ADR-027** — one shared process-global Rayon pool for all indexing sessions.
- **ADR-028** — no direct Tokio dependency in this crate.
- **ADR-029** — snapshot identity covers the full manifest (paths, classification, admission, config hash, adapter versions, schema version).