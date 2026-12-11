# MVP Roadmap — architecture-ide

## 1. Roadmap principles

- Deliver end-to-end capabilities, not a pile of disconnected libraries.
- Each phase has an executable result, tests, explicit non-goals and exit criteria.
- Do not start incremental optimization before full-pass correctness is established.
- Keep all phase outputs independently testable without the desktop UI where possible.
- The UI becomes meaningful once the backend can produce a stable graph contract; build a small vertical slice early enough to validate IPC and rendering assumptions.

## 2. Current baseline

The inspected repository already contains:

- Tauri v2 desktop shell.
- React 19 + TypeScript strict + Vite.
- Bun lockfile/package scripts.
- Rust backend with `commands`, `core`, `models`, error handling and `lib.rs` registration.
- Typed frontend IPC wrappers under `src/lib/tauri/`.
- A `StatisticsDemo` vertical integration example and tests. **Delivered in Phase 0 and retired 2026-12-11 (`9445c73`, PR #105):** it was the first end-to-end slice; it was superseded by the streaming slice of #101 (`a06eda1`), and it, its hook and its 26 tests are deleted.
- Existing `docs/ARCHITECTURE.md` describing the foundation.

This is a foundation, not a partial implementation of the architecture engine. **Closed 2026-12-11 (`9445c73`, PR #105):** the new engine has its own verified vertical slices — indexing progress consumed over gRPC-Web streaming, #101 (`a06eda1`) — and the explicit decision was taken, so the demo was removed. The sentence stays as the record of the condition it set; it is no longer a live constraint, because the demo it protected is gone.

## 3. Phase 0 — Specification and architecture foundation

### Work

- Adopt this technical Bible and decision register.
- Inspect and preserve the existing Tauri/React/Rust conventions.
- Establish backend module boundaries for application/domain/indexing/parsing/graph/persistence.
- Define initial domain IDs, enums, DTOs and schema versioning.
- Define test fixtures and canonical output format.
- Decide/validate the SQLite binding and graph algorithm library through a small spike.
- Run a renderer spike before committing to React Flow for large graphs.
- Add CI checks required by the quality strategy.

### Acceptance

- Architecture and domain APIs compile and have unit tests.
- No parser-specific or renderer-specific types leak into domain contracts.
- A minimal typed IPC query can return a versioned domain/health response.
- CI runs frontend lint/typecheck/tests/build and Rust fmt/clippy/tests.
- ADRs record dependency spikes and selected defaults.

### Non-goals

- No complete indexing pipeline.
- No SQLite cache implementation beyond any schema spike.
- No finished visual design.

## 4. Phase 1 — Workspace discovery and full-pass indexing foundation

### Work

- Workspace open/close identity and project detection.
- Manifest adapter registry with Cargo/package.json/tsconfig/pnpm-workspace inputs.
- Nested/multiple manifests and no-manifest projects.
- `.archide.ignore` generation/default behavior.
- `.gitignore` / `.ignore` / custom exclusion semantics.
- File discovery, classification, size limits, symlink policy and bounded reading.
- BLAKE3 file hashing and Source Snapshot inventory.
- Session coordinator, status/progress, cancellation and retry after cancellation.
- Multiple workspace sessions on a shared bounded Rayon pool.

### Acceptance

- Fixtures detect multiple independent projects/packages in one workspace.
- Fixtures support a workspace with no recognized manifest.
- Ignore behavior is correct and deterministic.
- File size, symlink and inaccessible-file cases produce the expected outcome/warning.
- Two different workspace sessions can run concurrently without sharing state.
- Cancellation stops queued work cooperatively; retry creates a fresh session.
- Snapshot verification detects added/removed/changed relevant files and refuses to publish invalid output.

### Phase 1 delivery status

Implemented and verified in the working tree (uncommitted). Full evidence, per-item limitations and the exact command output: [Phase 1 Implementation Report](PHASE-01-IMPLEMENTATION-REPORT.md).

| Work item | Status | Evidence |
|---|---|---|
| Workspace open/close identity and project detection | Delivered | `WorkspaceDiscoveryService` / `WorkspaceManager`; 9 tests in `infrastructure/workspace_discovery_tests.rs` |
| Manifest adapter registry (Cargo, package.json, tsconfig, pnpm-workspace) | Delivered | `ManifestRegistry` on `BTreeMap` + four adapters; pnpm `packages` patterns (includes and `!` negations) and tsconfig `extends`/`references`/`baseUrl`/`paths` recorded in `ManifestInputs`; 24 tests in `infrastructure/manifest_adapters_tests.rs` |
| Nested/multiple manifests and no-manifest projects | Partial | every manifest produces its own scoped project and a manifest-free workspace yields an inferred project; member globs are not expanded and `Project.root_path` stays `"."` |
| `.archide.ignore` generation/default behavior | Delivered | created once with `create_new`; `test_archide_ignore_created_once_without_overwrite` |
| `.gitignore` / `.ignore` / custom exclusion semantics | Partial | four matchers OR-ed, ancestor-directory check and gitignore-pattern customs are tested; cross-file negation is not layered or tested |
| File discovery, classification, size limits, symlink policy, bounded reading | Delivered | `walker` + `filesystem::read_file_bounded`; `Unreadable` is assigned on metadata/read failure; structured warnings for oversized, binary, unreadable, ignored, symlink and walk-error cases; 15 tests in `infrastructure/walker_tests.rs` |
| BLAKE3 hashing and Source Snapshot inventory | Delivered | hash over the exact bytes read; `SnapshotId::from_manifest` includes classification/admission; 7 domain tests cover every `SnapshotIssue` variant |
| Session coordinator, status/progress, cancellation, retry | Delivered | per-session `CancellationToken` checked between batches and before publication; one non-terminal session per workspace; retry creates a new session; terminal status cannot be overwritten; 26 tests in `infrastructure/indexing_coordinator_tests.rs` |
| IPC commands registered and `AppState` managed | Delivered | `lib.rs` manages `AppState` and registers all 13 handlers; `AppState` owns one registry and one coordinator — **retired 2026-12-11 (`9445c73`, `94b27a8`, PR #105):** the thirteen adapters, `generate_handler!` and the Tauri `.manage()` wiring are deleted with `StatisticsDemo`; `AppState` itself survives in `crates/architecture-application/src/application.rs` and is wired by the host's `composition.rs`, and `scripts/check_ipc.py` (#106, `5f63a06`) is what keeps a business command from coming back |
| Multiple workspace sessions on a shared bounded Rayon pool | Delivered | `test_thread_pool_shared`, `test_concurrent_indexing_two_workspaces` |

**Phase 1 verification:** `cargo fmt --check` exit 0, `cargo clippy --all-targets --all-features -D warnings` exit 0, `cargo test` 119 passed / 0 failed, `cargo check` exit 0, `bun run lint`/`typecheck` clean, `bun run test` 26 passed, `bun run build` success. `bun tauri dev` was **not** verified (no display).

Not delivered in Phase 1 and still owned by later phases: parsing/extraction/resolution (Phase 2), graph assembly (Phase 3), layout (Phase 4), UI (Phase 5), SQLite persistence and incremental indexing (Phase 7).

## 5. Phase 2 — Language parsing, extraction and resolution

**Split into 2a and 2b on 2026-12-09.** RFC-003 decided the parser and the frontend port, and it chose **Rust first, end to end**, with TypeScript afterwards as the proof that the fact model is language-neutral (`docs/rfc/RFC-003-parsing-and-language-frontends.md` §8.9). Its DR-LF-04 asked what happens to a Phase 2 acceptance criterion that the Rust slice does not meet. the answer here: the criterion belongs in the slice that meets it, so the phase splits. Phase 2 is 2a plus 2b — no phase is renumbered, and no criterion is narrowed or deleted; the mixed-language criterion moved to 2b, and the per-language fixture criterion stays in 2a as written, worded for any language, so 2b's grammars are held to it too.

### Phase 2a — Rust frontend, end to end

#### Work

- Tree-sitter parser registry and its grammar modes for Rust.
- Language capability descriptors.
- Physical hierarchy extraction.
- Logical modules, package/workspace ownership and manifest dependency extraction.
- Rust module/import resolution within documented scope.
- Structured warnings, parser coverage and source evidence.

#### Acceptance

- Per-language fixtures pass exact expected extraction/resolution outputs.
- Unsupported/computed/ambiguous references remain warnings and do not create false confirmed edges.
- Malformed files do not abort indexing of unrelated files.
- Source locations map to the exact content hash analyzed.

### Phase 2b — TypeScript, TSX, JavaScript and JSX, and mixed-language workspaces

#### Work

- Grammar modes and registration for TypeScript, TSX, JavaScript and JSX.
- TypeScript/JavaScript path, alias, re-export and package resolution within documented scope.

#### Acceptance

- Mixed-language and mixed-manifest workspaces work.

## 6. Phase 3 — Canonical Architecture Graph

### Work

- Physical and logical graph assembly.
- Node/edge stable IDs.
- `Contains`, `Imports` and `DependsOn` for MVP.
- Provenance/evidence/status metadata.
- Canonical ordering and serialization.
- Graph digest and schema version.
- Basic graph analysis: incoming/outgoing degree, isolated nodes, external dependency counts, unresolved warnings and cycles.

### Acceptance

- Golden graph fixtures pass.
- Worker-count and discovery-order changes do not change canonical results.
- Every edge has valid endpoints and evidence/provenance.
- Unresolved imports are warnings, not fabricated edges.
- Physical/logical graphs are projections of the same canonical facts.
- Analysis metrics are deterministic and independently tested.

## 7. Phase 4 — Deterministic layout and graph projection

### Work

- Four projection combinations (Physical/Logical × Project/Module).
- Hierarchical/layered deterministic layout.
- Stable grouping, dimensions, ranks, edge routing and tie-breakers.
- Renderer-neutral layout DTO.
- Large graph aggregation and expansion rules.
- Renderer spike results and selected adapter.

### Acceptance

- Same graph/projection/config/layout version yields identical positions/routes.
- Collapsing/expanding preserves graph semantics and edge provenance.
- Aggregated edges reference their canonical source edge IDs.
- Large-graph projections are bounded and do not require full graph DOM rendering.

## 8. Phase 5 — Desktop visualization vertical slice

### Work

- Workspace tabs and per-workspace state.
- Open workspace through a narrowly scoped directory picker.
- Language indicators.
- Viewpoint/abstraction selectors.
- Contextual physical/logical Explorer.
- Architecture Canvas with Archify-inspired component cards/boundaries/connectors.
- Inspector and warnings navigation.
- Bottom status/progress/cancel/retry area.
- Tauri Commands and per-session Channels.

### Acceptance

- A user opens a local workspace and runs a real Rust indexing pipeline.
- Multiple workspace tabs remain independent.
- The correct graph is displayed for each selected tab/view.
- Selecting nodes/edges opens correct evidence/diagnostics in Inspector.
- Progress/cancel/retry functions through real IPC.
- No architecture analysis is performed in React.

## 9. Phase 6 — Architecture Analysis and polish

### Work

- Dedicated Architecture Analysis panel.
- Cycles, fan-in/fan-out, isolated nodes and unresolved imports.
- Filter, highlight incoming/outgoing edges, zoom/pan, center/focus and expand/collapse.
- Empty/loading/error/partial-analysis states.
- UI accessibility and keyboard navigation for core actions.

### Acceptance

- Analysis results match independently computed test expectations.
- Diagnostics link to valid graph elements/source evidence.
- No metric is presented as an unsupported quality judgment.

## 10. Phase 7 — Persistence and incremental indexing

### Work

- Versioned SQLite schema and migrations.
- Persist validated graph snapshots and per-file hashes.
- Application data/cache path handling for Linux/macOS/Windows.
- Cache invalidation and safe rebuild.
- Incremental file-change detection and affected graph recomputation.
- Optional Tree-sitter incremental parse reuse only after correctness validation.

### Acceptance

- Snapshot survives application restart and can be loaded for a workspace.
- Cancelled/failed/invalidated runs do not replace the last valid snapshot.
- Incremental output equals a clean full reindex for all controlled mutation fixtures.
- Database migration/recovery tests pass.

## 11. Phase 8 — Performance, platform hardening and release candidate

### Work

- Benchmark small/medium/large datasets and one or more real large repositories.
- Profile memory, parsing, extraction, layout, SQLite and rendering separately.
- Tune bounded concurrency and memory lifetimes.
- Cross-platform Linux/macOS/Windows smoke tests.
- Security review of path handling, ignore rules, manifest parsing and Tauri capabilities.
- Document language limitations and known issues.

### Acceptance

- Performance baselines recorded with hardware, OS, dataset and toolchain versions.
- No unbounded memory growth in the tested large-workspace scenario.
- App builds and runs on all declared desktop platforms.
- All release gates in `TESTING_PERFORMANCE_SECURITY.md` pass.
- Release documentation states exactly what is supported and unresolved.

## 12. MVP release definition

The MVP is a release candidate when a user can:

1. Open multiple local workspaces as tabs.
2. Detect projects/packages/manifests for supported Rust and JS/TS arrangements.
3. Safely discover and index files without executing project code.
4. Analyze Rust, TypeScript, TSX, JavaScript and JSX within the declared capability matrix.
5. View physical/logical Project and Module architecture.
6. Inspect confirmed dependencies and unresolved warnings.
7. Inspect a node/edge and its source evidence.
8. View basic Architecture Analysis metrics/diagnostics.
9. Observe, cancel and retry indexing sessions.
10. Obtain deterministic graph and MVP layout results for the same verified snapshot/configuration/toolchain.
11. Persist and reload valid snapshots; incremental indexing is included only after its equivalence tests pass.

## 13. Agent execution protocol

The coding agent must work one phase at a time. Before implementation it must:

- Read the relevant Bible documents and ADRs.
- Inspect the actual repository state rather than assume the planned structure exists.
- Produce a phase-specific plan with scope, affected files, risks and acceptance tests.
- Identify any contradiction between code and specification.
- Avoid changing unrelated parts of the foundation.

After implementation it must:

- Run the phase's exact checks.
- Report real test output/status.
- Update docs/ADRs if a justified decision changes.
- Record incomplete capabilities as warnings/known limitations.
- Not start the next phase until the current phase passes its exit criteria or the user explicitly changes scope.
