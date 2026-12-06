# Data, Persistence & IPC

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
