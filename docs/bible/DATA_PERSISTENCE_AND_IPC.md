# Data, Persistence & IPC

> **Historical document for what it says about transport and the session API; §2, §8, §9.1, §9.2
> and §9.5 still describe the tree.** It was written as Phase 1 closed (`e797fb4`, 2026-12-04),
> when the backend was a single crate and business traffic ran over Tauri IPC. What is no longer
> true: §6.2 and §7 make a per-session Tauri `Channel` the progress mechanism, and §9.4 attributes
> it to `SessionManager`, deleted in F1 (`grep -rn SessionManager --include=*.rs` returns nothing);
> §9.3 presents the IPC commands as the business API, which is now the gRPC contract of
> `proto/README.md`; the whole command layer is deleted as of 2026-12-11 (`9445c73`, `94b27a8`,
> PR #105) rather than deprecated — `grep -rn "#[tauri::command]" apps/` prints nothing — while
> progress travels the session bus to the `WatchIndexingSession` stream
> (`proto/architecture/v1/indexing.proto:56`).
>
> What still holds: §2 and §9.1 — RON in the platform config directory and in
> `<workspace>/.architecture-ide/config.ron`, neither carrying `schema_version`, plus
> `.archide.ignore` created once with `create_new` — is what
> `crates/architecture-infrastructure/src/config.rs` and `ignore.rs` do; §9.2 — no SQLite yet,
> snapshots in memory only, the workspace's only two writes — because `persistence.rs` returns
> `"not implemented - Phase 7"`; §8, one shared Rayon pool; §9.5, with its four tests in
> `crates/architecture-infrastructure/src/indexing_coordinator_tests.rs`. §1, §4 and §5 stay
> unmarked on purpose: they state unimplemented goals (SQLite, incremental cache), which are neither
> a description of the tree nor stale.
>
> Superseded by `docs/HOW-IT-WORKS.md` (how indexing runs today and how progress reaches a client),
> `docs/rfc/RFC-001-refactor-grpc.md` (the transport change) and `proto/README.md` (the contract).
> The body is kept as written.

## 1. Data categories and storage locations

| Data | Format/store | Location | Purpose |
|---|---|---|---|
| Global user preferences | RON + Serde | Platform user config directory | Application-wide preferences. |
| Project/workspace config | RON + Serde | `<workspace>/.architecture-ide/config.ron` | Language/indexing/filter/view defaults for that workspace. |
| Ignore rules | `.archide.ignore` text | Workspace root | User-editable default/common exclusions. |
| Architecture graph snapshots | SQLite | Platform application data directory | Persisted graph/index facts and snapshot metadata. |
| Index/cache state | SQLite | Platform application data/cache directory | File hashes, cache metadata, prior analysis state and invalidation data. |
| Interchange/export | JSON | User-selected destination or IPC payload | External tools, diagnostics export and future interoperability. |

Only global user preferences and project index/cache databases are stored outside the project. Project-specific configuration belongs in the project under `.architecture-ide/`. The application must not write the full cache/database into the repository.

## 2. RON configuration

Serde is the shared typed serialization contract. RON is the preferred human-editable configuration format for global and workspace-specific settings.

Configuration envelope should include an explicit `schema_version`. Do not equate config schema version, application version and graph schema version.

Potential config sections:

- Workspace identity/display preferences.
- Language adapters/capability preferences.
- File size/resource limits.
- Include/exclude patterns.
- Manifest/resolver options.
- View defaults.
- Layout settings.

RON has format/Serde limitations for some tagged/flattened shapes. Use simple versioned configuration structs and explicit migrations; do not design around unsupported serialization attributes.

## 3. JSON, Schemars and JSON Schema

- `serde_json` handles JSON interchange and explicitly dynamic external documents.
- `schemars` generates JSON Schema from typed Rust contracts when schemas are needed.
- `jsonschema` validates external JSON against the declared draft/schema.
- Internal domain structures remain strongly typed; `serde_json::Value` is not the universal model.
- JSON Schema validation is not required for every internal RON load. RON deserialization into versioned Rust structures plus semantic validation is sufficient for internal typed config.

## 4. SQLite index/cache

SQLite stores persisted snapshots and cache metadata. Exact crate (`rusqlite` or another embedded SQLite binding), journal mode and schema layout are implementation choices to validate in Phase 0/7. Keep access behind a persistence interface so the engine/domain does not depend on the chosen crate.

Minimum logical records:

- Workspaces/projects/packages.
- Snapshot metadata and snapshot status.
- File inventory and BLAKE3 content hashes.
- Canonical nodes and edges.
- Warnings/coverage.
- Analyzer/adapter/grammar/configuration version identities.
- Cache entries and invalidation dependencies.

Requirements:

- Versioned database schema and explicit migrations.
- Atomic publication of a completed, verified snapshot (transaction boundary).
- Never replace the last valid snapshot with an invalid/cancelled/failed candidate.
- Bound write batches and avoid holding database locks during parsing/layout.
- A failed migration or corrupt cache must be recoverable by invalidating/rebuilding derived cache without deleting user config/source files.
- Multiple workspace sessions must not corrupt or cross-contaminate each other's records.

Cache databases are derived data and may be rebuilt. User settings and project config are not disposable cache.

## 5. Cache and incremental indexing

MVP sequence:

1. Complete deterministic indexing pass.
2. BLAKE3 hash every admitted source/config input.
3. Persist a verified full snapshot.
4. Establish golden/consistency tests.
5. Add persistent cache reuse.
6. Add incremental invalidation and recomputation.

Incremental indexing is not a license to weaken correctness. For any final snapshot, incremental output must equal a fresh full indexing result byte-for-byte after canonicalization (subject to identical analyzer versions/configuration).

Do not keep every full Tree-sitter AST indefinitely. Persist extracted facts and only retain parse artifacts where measured incremental value justifies the memory cost.

## 6. Tauri IPC contract

Frontend components do not import `invoke`, command strings or event/channel APIs directly. Only `src/lib/tauri/` owns Tauri API imports. Rust commands are thin adapters to application services.

### 6.1 Commands

Use Commands for bounded request/response operations:

- Select/open workspace (directory-picker integration).
- Load workspace summary/configuration.
- Start indexing and return `session_id` immediately.
- Cancel indexing session.
- Retry a cancelled session (new session ID; not resume).
- Query snapshot/graph projection/analysis results.
- Update allowed workspace configuration.

Do not hold one IPC invocation open for the full indexing duration.

### 6.2 Channels

Use a per-session Tauri Channel for ordered progress messages and bounded result notifications. Progress messages should carry:

- `session_id` and `workspace_id`.
- Stage/status.
- Completed/total counts where meaningful.
- Warning/error summary.
- Whether progress is estimated or exact.

Do not emit one IPC message per file if batching/aggregation is sufficient. Keep messages small and avoid streaming AST/source contents.

### 6.3 Events

Use Tauri Events only for simple application-wide notifications where broadcast semantics are appropriate. A per-session channel is preferred for a single consumer's progress stream.

### 6.4 DTOs and errors

- Rust internal domain types and IPC DTOs are separate when compatibility needs differ.
- Serde names use a documented casing convention (`camelCase` for JS-facing DTOs).
- Errors are structured, stable codes with safe public messages.
- Do not send internal paths/secrets/stack traces unnecessarily.
- Frontend validation is for UX; Rust re-validates all IPC inputs.

### 6.5 File dialog and filesystem access

Directory selection requires a narrow, explicit capability (for example Tauri dialog plugin/permission or a Rust-native dialog implementation). This does not grant the WebView arbitrary filesystem access. Actual indexing/read operations occur in Rust after validating the chosen root and configured policies.

## 7. Session API lifecycle (conceptual)

```text
start_indexing(workspace_id, options, progress_channel)
    -> session_id

cancel_indexing(session_id)
    -> accepted/cancel state

retry_indexing(cancelled_session_id)
    -> new_session_id

get_indexing_status(session_id)
    -> status + progress

get_latest_snapshot(workspace_id)
    -> snapshot metadata
```

Exact command names and DTO fields are implementation details, but session identity and workspace isolation are mandatory.

Session states:

`Idle`, `Discovering`, `Reading`, `Parsing`, `Extracting`, `Resolving`, `BuildingGraph`, `VerifyingSnapshot`, `Persisting`, `Completed`, `Cancelled`, `Failed`, `Invalidated`.

A retry after cancellation creates a new session from the same workspace/config input. It is not a continuation from an arbitrary internal worker checkpoint.

## 8. Global concurrency control

The application owns a bounded coordinator and one shared Rayon pool (or another measured bounded arrangement). Multiple projects can index simultaneously, but total worker/resource use must remain bounded. Fairness and maximum simultaneous sessions are configurable/internal policy decisions informed by benchmarks. A session cancellation token must not cancel another workspace's work.

## 9. Phase 1 implementation

### 9.1 RON configuration as built

| File | Path | Struct | Status |
|---|---|---|---|
| Global config | platform config dir of `ProjectDirs::from("com", "tech", "architecture-ide")` + `config.ron` | `GlobalConfig { max_file_size, default_worker_threads, enable_incremental_parsing, cache_directory }` | `load` returns defaults when the file is absent, `save` creates the directory and writes RON, `hash` returns BLAKE3 over the RON serialization |
| Project config | `<workspace>/.architecture-ide/config.ron` | `ProjectConfig { ignore: IgnoreConfig, language_overrides: BTreeMap<String, serde_json::Value> }` | `load` returns defaults when the file is absent and propagates read/parse errors otherwise; `save` is invoked by `config_service::save_project_config` (via the `save_project_config` IPC command), creates `.architecture-ide/`, and preserves existing `language_overrides` |
| Ignore rules | `<workspace>/.archide.ignore` | plain gitignore syntax | created once with `create_new`, never rewritten |

Neither struct carries a `schema_version` field yet, so config schema versioning (§2) is still a contract, not an implementation. `ProjectConfig::load` is called while opening a workspace, but that result is discarded and its ignore rules are not merged into the workspace indexing configuration; the config service reads and writes the same file through the `get_project_config`/`save_project_config` commands.

### 9.2 No SQLite yet

`infrastructure::persistence` (`GraphDatabase`, `CacheDatabase`) returns `AppError::Internal { "not implemented - Phase 7" }` for every operation. Phase 1 snapshots live in memory next to the session (`IndexingSession::snapshot_id` plus the `SourceSnapshot` built during the run) and are neither written nor reloadable. The only writes into a workspace are `.archide.ignore` (created once) and `.architecture-ide/config.ron` when `save_project_config` is invoked.

### 9.3 IPC commands defined in Phase 1

All commands are `#[tauri::command] async fn` adapters in `commands/mod.rs`. Every error path converts `AppError` into `AppErrorIpc` via `to_ipc()`.

| Command | Request | Response | Notes |
|---|---|---|---|
| `open_workspace` | `root_path: String` | `WorkspaceDTO` | delegates to `workspace_service::open_workspace` |
| `close_workspace` | `WorkspaceIdDTO` | `bool` | |
| `list_workspaces` | — | `Vec<WorkspaceDTO>` | |
| `start_indexing` | `WorkspaceIdDTO`, `IndexingConfigDTO`, `Channel<IndexingSessionDTO>` | `SessionIdDTO` | returns immediately, runs the pipeline in `async_runtime::spawn` |
| `get_indexing_session` | `SessionIdDTO` | `Option<IndexingSessionDTO>` | |
| `list_indexing_sessions` | — | `Vec<IndexingSessionDTO>` | |
| `cancel_indexing` | `SessionIdDTO` | `()` | flips the session's `CancellationToken` and marks the session `Cancelled`; a running pipeline observes it between batches and before publication |
| `retry_indexing` | `SessionIdDTO`, `Channel<IndexingSessionDTO>` | `SessionIdDTO` | new session, never a resume |
| `get_global_config` | — | `GlobalConfig` (RON struct, not a DTO) | reads the file |
| `save_global_config` | `GlobalConfig` | `()` | writes the file |
| `get_project_config` | `WorkspaceIdDTO` | `IgnoreConfig` | reads `<root>/.architecture-ide/config.ron`; a missing file yields defaults, a read/parse error is propagated |
| `save_project_config` | `WorkspaceIdDTO`, `IgnoreConfig` | `()` | writes the same file, creating `.architecture-ide/` and preserving `language_overrides` |
| `calculate_statistics` | `Vec<f64>` | `StatisticsSummaryDTO` | Phase 0 demo; **deleted 2026-12-11 (`9445c73`, `94b27a8`, PR #105)** — it was preserved until F9, and F9 is the note below |

DTOs (`models/mod.rs`) use `#[serde(rename_all = "camelCase")]`: `WorkspaceIdDTO`, `SessionIdDTO`, `WorkspaceDTO`, `ProjectRefDTO`, `IgnoreConfigDTO`, `IndexingConfigDTO`, `IndexingProgressDTO`, `IndexingStatusDTO`, `AnalysisWarningDTO`, `WarningCodeDTO`, `SeverityDTO`, `IndexingSessionDTO`, `ProjectKindDTO`, `FileClassificationDTO`, `StatisticsSummaryDTO`.

**Wiring status:** `lib.rs` calls `.manage(application::AppState::new())` and registers all 13 handlers (the 12 Phase 1 commands above plus `calculate_statistics`) in `generate_handler!`; `AppState` owns one `Arc<ManifestRegistry>` with the four default adapters and one `Arc<IndexingCoordinator>` built with `with_registry`. The commands are reachable from the WebView, but `src/lib/tauri/` still contains no typed wrappers for them (Phase 5 UI work).

**Corrected 2026-12-11 (`9445c73`, `94b27a8`, PR #105).** The command layer above is deleted, not deprecated, and the paragraph that attributes the wiring to `generate_handler!` and `AppState` is false of the tree. The host is `bootstrap.rs`, `composition.rs`, `lib.rs` and `main.rs`: `commands/mod.rs`, `core/mod.rs` and `legacy_statistics.rs` are gone, `grep -rn "#[tauri::command]" apps/` prints nothing, and `grep -rn "calculate_statistics" src/ apps/` prints nothing. The table and the wiring paragraph stay as written because they are the Phase 1 record of what the thirteen adapters were, and its opening sentence — “all commands are `#[tauri::command] async fn` adapters in `commands/mod.rs`” — is cited from `odd/tasks/refactor-grpc-and-layering.md` at `:202`, so rewriting the line would invalidate a citation held outside this document; the dated note is the correction instead. What is true now: the business API is the gRPC contract of `proto/README.md`, and the frontend reaches it through `src/lib/grpc/client.ts`.

### 9.4 Channel usage

- `start_indexing` and `retry_indexing` accept a `Channel<IndexingSessionDTO>` and send exactly one message: the session DTO after the background run finishes (success or failure). There is no per-batch or per-stage streaming yet.
- `SessionManager` holds one `Channel<IndexingProgress>` per session in a `RwLock<HashMap<SessionId, Channel<_>>>` and likewise sends only the terminal progress on completion.
- Events are not used; nothing broadcasts application-wide state.

### 9.5 Cancellation, retry and isolation as implemented

- Sessions are isolated: `IndexingCoordinator` keys them by `SessionId` and stores workspace + config per session; `retry_session` copies both into a new session. `start_session` rejects a second non-terminal session for the same workspace (`indexing session already active for workspace: …`), so two runs cannot publish conflicting snapshots.
- Worker bounds come from one process-global Rayon pool (`std::sync::LazyLock` + `std::thread::available_parallelism()`); no session can spawn its own pool.
- Cancellation is cooperative and effective mid-run: `cancel_session` flips the session's `CancellationToken` and marks the session `Cancelled`; `run_indexing` checks the token between batches and again immediately before `complete()`, and returns without a snapshot id when cancelled. `update_session_status`, `update_session_progress` and `update_session` refuse to overwrite a terminal status, so a late progress write cannot resurrect the run. Covered by `test_cancel_during_run_indexing_prevents_publication`, `test_update_session_status_never_overwrites_terminal_status`, `test_cancelled_session_keeps_diagnostics` and `test_retry_session_creates_new_session`.

