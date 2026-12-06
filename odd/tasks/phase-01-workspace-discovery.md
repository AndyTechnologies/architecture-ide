# Phase 1 — Workspace Discovery & Indexing Foundation

Feature branch: `main` (no fork yet). Scope: Phase 1 only (see
`docs/bible/phases/PHASE-01-DISCOVERY.md`).

## Specs

- S1. Backend compiles with Application and Infrastructure layers actually
  included in the crate; no direct Tokio dependency remains in `Cargo.toml`;
  `AppState` uses `std::sync::RwLock`.
- S2. Workspace discovery validates a root (exists, is a directory, canonical),
  produces a `WorkspaceId` from the canonical path, supports multiple open
  workspaces with isolated state, and infers a project when source files exist
  without a recognised manifest.
- S3. Manifest registry iterates deterministically (`BTreeMap`) and ships
  adapters for `Cargo.toml`, `package.json`, `pnpm-workspace.yaml` and
  `tsconfig.json`; a failing adapter never aborts the others.
- S4. File discovery honours `.gitignore`, `.ignore`, `.archide.ignore` and
  custom patterns via the `ignore` crate (no substring matching), creates
  `.archide.ignore` once without overwriting, never follows symlinks by default,
  and classifies every admitted entry with `FileClassification`.
- S5. Reading is bounded (`read_file_bounded`), BLAKE3 is computed over the exact
  bytes read, oversized/binary/unreadable files are recorded with a reason and
  never receive a fake zero hash presented as verified.
- S6. `SourceSnapshot` identity (`SnapshotId::from_manifest`) covers workspace,
  normalised paths, classification, admission, content hashes, config hash,
  adapter versions and schema version; `verify()` detects add/remove/change and
  admission changes; an inconsistent candidate is not published.
- S7. `IndexingCoordinator` owns one shared Rayon pool, isolated sessions,
  cooperative cancellation, monotonic progress, and retry that creates a new
  session.
- S8. Tauri IPC commands delegate to application services, return DTOs, and
  stream progress through `tauri::ipc::Channel`.
- S9. Tests exist and pass for domain identifiers, walker/ignore, manifest
  adapters, workspace discovery and the coordinator (unit + concurrency +
  determinism).

## Tasks

- T1 (S1): Repair foundation — integrate `application`/`infrastructure` in
  `lib.rs`, drop Tokio, std locks, scoped identities. Commit: see Log.
- T2 (S2): Workspace discovery service + manager.
- T3 (S3): Manifest registry + four adapters.
- T4 (S4,S5): Walker, ignore precedence, classification, bounded read, hashing.
- T5 (S6): Snapshot identity + verification.
- T6 (S7): Indexing coordinator and sessions.
- T7 (S8): IPC commands, DTOs, channels.
- T8 (S9): Test suites, determinism, concurrency; register test modules in
  `infrastructure/mod.rs`; remove debug `eprintln!` instrumentation; make
  `cargo test`/`clippy -D warnings`/`fmt --check` green. **Done.**
- T9: Documentation updates and `docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md`.
  **Done.**
- T10 (S1,S2,S7,S8): Wire IPC (register all handlers, manage `AppState`),
  register default adapters in `AppState`, route `open_workspace` through
  `WorkspaceDiscoveryService`, implement RON project config, real per-session
  cancellation, and one `AppState`-owned coordinator. **Done.**
- T11 (S4,S5,S9): Assign `FileClassification::Unreadable`, emit structured
  warnings for every skipped entry, parse pnpm/tsconfig declarations into
  `ManifestInputs`, make `WarningId` deterministic, prune unused dependencies,
  and test snapshot verification and cancellation. **Done.**
- T12: Documentation refresh after T10/T11 — correct the three stale `WarningId`
  statements, classify the implementation report's limitations as closed/open,
  and update baseline, IPC, technology, roadmap, phase, architecture and README
  claims plus this log. **Done.**

## Log

- L1 (user request, verbatim excerpt): "Tu misión es implementar completamente
  **Phase 1 — Workspace Discovery & Indexing Foundation**, siguiendo la Biblia
  Técnica v1.0." … "El resultado esperado es un Workspace Discovery & Indexing
  Engine real, no una colección de estructuras Rust preparadas para ser
  implementadas en otra fase." Full constraints: no automatic commits/pushes, no
  Tokio, one shared Rayon pool, `.archide.ignore` created once, bounded reads,
  BLAKE3 over exact bytes, SnapshotId over full manifest, cooperative
  cancellation, new session on retry, fixed verification command list.
- L2 (continuation): "continua." — continue completing T8/T9 without asking.
- L3 (T9 documentation pass; records the T8 outcome): T8 finished with
  `cargo test` at **75 passed / 0 failed**, `cargo clippy … -D warnings` and
  `cargo fmt -- --check` at exit 0. Defects fixed during T8: (a) custom ignore
  patterns were substring matches — they are now compiled with a root-anchored
  `GitignoreBuilder` (`test_custom_ignore_patterns`); (b) a directory pattern
  such as `/build` did not exclude nested files — `is_ignored` now also tests
  every parent directory as a directory (`test_gitignore_respected`); (c) the
  inferred-project probe no longer applies the `max_file_size` guard, so a
  workspace whose only source file is oversized is still discovered as an
  `Inferred` project. Duplicate module files
  `src-tauri/src/infrastructure/{manifest_adapters,workspace_discovery,indexing_coordinator}.rs`
  were deleted; they were never committed (`git ls-tree HEAD
  src-tauri/src/infrastructure/` lists only `mod.rs`), and all three modules are
  now inline in `infrastructure/mod.rs` with tests in sibling `*_tests.rs`
  files. T9 documents the result without touching Rust or TypeScript source:
  `docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md` (15 sections),
  `BASELINE.md`, `DOMAIN_MODEL.md`, `INDEXING_AND_LANGUAGE_ADAPTERS.md`,
  `DETERMINISM_AND_SNAPSHOTS.md`, `DATA_PERSISTENCE_AND_IPC.md`,
  `TECHNOLOGY_EVALUATION.md`, `DECISIONS.md` (ADR-027–029), `ROADMAP.md`,
  `phases/PHASE-01-DISCOVERY.md`, `docs/ARCHITECTURE.md`, `README.md`.
  `bun tauri dev` remains unverified (no display); nothing was committed or
  pushed.

- T10 (S1,S2,S7,S8 fixes): Register the 12 Phase 1 IPC commands in
  `generate_handler!` and `.manage(AppState)`; register default manifest
  adapters in `AppState::new`; route `workspace_service::open_workspace`
  through `WorkspaceDiscoveryService` (validate + canonicalize + discover
  projects) with deterministic listing; implement
  `config_service::{get,save}_project_config` on RON; give the coordinator a
  per-session `CancellationToken` wired to `cancel_session` and honoured
  between batches and before publication; one coordinator owned by `AppState`
  instead of one per background run.
- T11 (S4,S5,S9 fixes): assign `FileClassification::Unreadable`, emit
  structured `AnalysisWarning`s for oversized/binary/unreadable/excluded
  entries instead of silent skips; parse `tsconfig.json`
  `extends`/`references` and `pnpm-workspace.yaml` `packages` into discovery
  facts (no resolution); drop unused dependencies; tests for snapshot
  verification issues and cancellation.

- L4 (T10, T11, T12): T10 and T11 are done and the backend is green at **119
  Rust tests** (`cargo test`: 119 passed / 0 failed), with
  `cargo clippy --all-targets --all-features -- -D warnings` and
  `cargo fmt -- --check` at exit 0 and `cargo check` at exit 0. What changed
  after the T9 documentation pass: (a) IPC is wired — `lib.rs` installs
  `AppState` with `.manage()` and registers 13 handlers (`calculate_statistics`
  plus the 12 Phase 1 commands); (b) `AppState` owns one `Arc<ManifestRegistry>`
  with the four default adapters and one `Arc<IndexingCoordinator>` built with
  `with_registry`, and the old `AppState.sessions` field is gone; (c)
  `open_workspace` validates, canonicalizes and discovers projects through
  `WorkspaceDiscoveryService`, de-duplicates a re-open of the same canonical
  root, and `list_workspaces` sorts by canonical root path; (d) project config
  is real RON at `<root>/.architecture-ide/config.ron`, with explicit read/parse
  errors and defaults for a missing file; (e) cancellation is cooperative — a
  per-session `CancellationToken` is flipped by `cancel_session`, checked between
  batches and immediately before publication, a cancelled run publishes no
  snapshot id, and terminal statuses cannot be overwritten; (f) `start_session`
  rejects a second non-terminal session for one workspace; (g)
  `FileClassification::Unreadable` is assigned on metadata/read failures and a
  failed read keeps a zero hash with `admitted = false`; (h) structured
  warnings cover oversized, binary, unreadable, ignored, symlink and walk-error
  cases, are stored right after discovery so cancelled/failed runs keep them,
  and reach `IndexingSessionDTO`; (i) `WarningId::from_content` is the single
  deterministic, versioned, length-prefixed identity with no timestamp or
  counter, and `WarningId::new` was deleted; (j) pnpm `packages` patterns
  (includes and `!` negations) and tsconfig `extends`/`references`/`baseUrl`/
  `paths` keys are recorded in `Project::manifest_inputs` and `ManifestInputsDTO`
  as declarations only; (k) `walkdir`, `num_cpus` and `once_cell` were pruned in
  favour of `ignore` traversal, `std::thread::available_parallelism` and
  `std::sync::LazyLock`, leaving `tauri`, `serde`, `serde_json`, `thiserror`,
  `blake3`, `hex`, `chrono`, `ignore`, `directories`, `ron`, `rayon`, `toml`,
  `serde_yaml` and dev `tempfile`; (l) snapshot verification has seven domain
  tests covering every `SnapshotIssue` variant. T12 then refreshed the report
  (§3.1, §5, §7–§15) and the affected Bible/architecture/README claims. The
  config-hash re-evaluation gap in `SourceSnapshot::verify` is still open, and
  `bun tauri dev` remains unverified (no display). Nothing was committed or
  pushed.

## Delivery slices

Branch: `feat/phase-01-workspace-discovery`.

| Commit | Scope | Approx. authored lines |
| --- | --- | --- |
| `chore(repo)` | ignore local `.codegraph/` cache | 3 |
| `feat(domain)` | scoped identities, deterministic warning identity, full-manifest snapshot identity | 700 |
| `feat(infrastructure)` | discovery, ignore, manifests, hashing, snapshot cooperation, coordinator, tests | 4 260 |
| `feat(ipc)` | application services, commands, DTOs, handler registration, state management | 970 |
| `docs` | bible updates, implementation report, this document | — |

Slice sizing note: the layer boundaries are the review units, and two of them
exceed the 400-line guideline. The infrastructure slice is large because the
whole infrastructure layer currently lives in a single `mod.rs`; splitting it
into per-concern files is the obvious follow-up and was deliberately not mixed
into this feature.

Bisect note: the branch is a review sequence, not a bisect chain. Intermediate
commits do not each compile, because the tracked versions of the not-yet-committed
files still reference the pre-change identities.
