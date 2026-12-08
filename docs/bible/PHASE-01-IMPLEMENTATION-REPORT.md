# Phase 01 — Implementation Report

**Phase:** Workspace Discovery & Indexing Foundation
**Status:** Implemented; backend verification green (119 Rust tests) except desktop runtime (not verifiable in this environment)
**Repository:** `AndyTechnologies/architecture-ide`
**Branch:** `main`
**Base commit:** `131bb81` (`docs: add README_BIBLE_LINK.md`)
**Phase 1 commit:** none — all Phase 1 work is uncommitted in the working tree at the time of writing
**Feature document:** [`odd/tasks/phase-01-workspace-discovery.md`](../../odd/tasks/phase-01-workspace-discovery.md)

---

> **Historical phase report — it records Phase 1 as delivered, not the tree as it is.**
> It was written with the Phase 1 work uncommitted on `main` at base commit `131bb81`
> (the header above), describing a single-crate backend as `src-tauri/src/...` and its
> 119-test gate. Phase 1 was merged afterwards (`0490972`, `ce2dee7`, `b733367`,
> `7a0203f`, `33bb4eb`) and the backend was then split into a six-crate Cargo workspace
> with a gRPC transport over F1–F7, so every path, module name and test count in the body
> is pre-refactor.
>
> Superseded for the current implementation by `docs/rfc/RFC-001-refactor-grpc.md`
> (Accepted 2026-12-07 for F1–F7), and for the refactor's own evidence by
> `odd/tasks/refactor-grpc-and-layering.md`. The body is kept unedited: a historical
> record of a phase is still evidence of how the project got here.

## 1. Real initial state

Verified with `git show HEAD:src-tauri/src/lib.rs`, `git show HEAD:src-tauri/src/infrastructure/mod.rs`, `git show HEAD:src-tauri/src/application/mod.rs` and `git show HEAD:src-tauri/src/domain/architecture/identifiers.rs`.

- `lib.rs` declared only `commands`, `core`, `domain`, `error`, `models`. The `application/` and `infrastructure/` trees existed on disk and were committed (`7bfdcd6`, `39fe0ad`) but were **not compiled**: nothing above the domain layer was type-checked, linted or tested.
- `src-tauri/src/infrastructure/mod.rs` was not compilable on its own: it declared `pub mod filesystem;`, `pub mod ignore;`, `pub mod hashing;`, `pub mod config;`, `pub mod persistence;` at the top **and** defined inline modules with the same names, while no sibling module files existed in `git ls-tree HEAD src-tauri/src/infrastructure/` (only `mod.rs`). The layers were never built, which is why the duplicate declarations and duplicate module files went unnoticed.
- `Application` state used `tokio::sync::RwLock` and `Cargo.toml` carried a direct `tokio` dependency (`sync`, `rt-multi-thread`, `macros`).
- `commands/mod.rs` contained only `calculate_statistics`; `models/mod.rs` contained only `StatisticsSummaryDTO`.
- Identity was unscoped: `ProjectId::from_manifest_path(rel_path)`, `PackageId::new(ecosystem, name, version)`, and `Project::new` derived the project ID from the manifest path alone.
- `ManifestRegistry` stored adapters in a `HashMap`.
- There was no `FileClassification` type. `SourceSnapshot`/`SnapshotFileEntry` had no classification, no admission flag, no adapter versions and no `skip_reason`.
- `SnapshotId::from_parts(workspace, sorted_hashes, analyzer_version)` covered only workspace + content hashes + analyzer version. `SourceSnapshot::verify()` compared hashes and sizes and detected removals, but not additions and not admission changes.
- `SessionId::new()` formatted a nanosecond timestamp and called `.unwrap()` on `duration_since(UNIX_EPOCH)`.
- `Project` had no absolute workspace root, so an adapter could not re-read its own manifest after `detect_projects`.
- `WorkspaceIgnore` matched custom patterns with `path.to_string_lossy().contains(pattern)` (substring matching) and created `.archide.ignore` with `std::fs::write`.
- Recorded Phase 0 verification claimed 17 Rust tests and 26 frontend tests; 11 fixtures existed in `tests/fixtures/` and no Rust test read them.

## 2. Phase 0 problems found

| # | Problem | Evidence |
|---|---|---|
| 1 | Application and infrastructure layers were dead code, so Phase 0's "all checks pass" could not have covered them | `git show HEAD:src-tauri/src/lib.rs` lists no `mod application;` / `mod infrastructure;` |
| 2 | The infrastructure module file was not compilable (duplicate `pub mod` declarations, no sibling files) | `git show HEAD:src-tauri/src/infrastructure/mod.rs` lines 6–10 and 26+ |
| 3 | Direct `tokio` dependency contradicted the "no direct Tokio in the engine" decision | `git show HEAD:src-tauri/Cargo.toml` |
| 4 | Project/package identities could collide across workspaces and projects | `git show HEAD:…/identifiers.rs` (`from_manifest_path(workspace_relative)` single argument) |
| 5 | Adapter iteration order was not deterministic | `ManifestRegistry` on `HashMap` at HEAD |
| 6 | Snapshot identity omitted paths, classification, admission, config hash and adapter versions | `SnapshotId::from_parts` at HEAD |
| 7 | Snapshot verification could not see added files or admission changes, and skipped files were unrepresentable | `SnapshotVerification`/`SnapshotIssue` at HEAD |
| 8 | No file classification existed, so binary/oversized/manifest files were indistinguishable in the inventory | no `FileClassification` at HEAD |
| 9 | Custom ignore patterns were substring matches, which the spec forbids | `contains(pattern)` in `WorkspaceIgnore::is_ignored` at HEAD |
| 10 | `.archide.ignore` creation used truncating `std::fs::write` instead of create-once semantics | `load_or_create_archide_ignore` at HEAD |
| 11 | Directory ignore patterns did not exclude nested files (`/build` did not exclude `build/x.bin`) | `is_ignored` only matched the exact path at HEAD |
| 12 | `SessionId` could collide within one nanosecond and could panic | `unwrap()` on `duration_since` at HEAD |
| 13 | `discover_files` delegated size filtering to `ignore`'s `max_file_size`, so oversized files vanished instead of being recorded | `WalkBuilder::max_file_size(...)` at HEAD |
| 14 | Application services were placeholders: `graph_service` and `config_service::save_project_config` returned `"not implemented yet"`, `workspace_service` did not validate or discover | `git show HEAD:src-tauri/src/application/mod.rs` |

## 3. Corrections applied

| Problem | Correction | Where | Evidence |
|---|---|---|---|
| 1, 2 | Both layers declared in `lib.rs`; infrastructure consolidated into one `mod.rs` with inline modules and sibling `*_tests.rs` test files | `src-tauri/src/lib.rs`, `src-tauri/src/infrastructure/mod.rs` | `cargo check` exit 0; `cargo test` 119 passing |
| 3 | `tokio` removed; `AppState`, coordinator and session managers use `std::sync::RwLock`; Tauri `async_runtime` only at the command boundary | `Cargo.toml`, `application/mod.rs`, `infrastructure/mod.rs` | `cargo check`, `cargo clippy -D warnings` exit 0 |
| 4 | `ProjectId` scoped by workspace + relative manifest path (NUL-separated, optional package identity); `PackageId` scoped by project | `domain/architecture/identifiers.rs` | `Project::new`/`discover_projects` call sites |
| 5 | `ManifestRegistry` on `BTreeMap` | `domain/project/mod.rs` | `test_manifest_registry_deterministic_order` |
| 6, 7 | `SnapshotId::from_manifest` hashes workspace, sorted file entries (path, hash, classification, admission), config hash, analyzer version, adapter versions, schema version; `verify()` reports content, size, removal, addition and admission changes | `domain/architecture/identifiers.rs`, `domain/architecture/snapshot.rs` | `run_indexing` builds and verifies the snapshot |
| 8 | `FileClassification` with nine variants and `repr(u8)` discriminants used directly in the snapshot digest | `domain/workspace/mod.rs`, `walker::classify_file` | `test_classification_*` (4 tests), `test_oversized_file_classification` |
| 9 | Custom patterns compiled with a root-anchored `GitignoreBuilder` and matched with the same semantics as `.gitignore` | `infrastructure::ignore::add_custom_pattern` | `test_custom_ignore_patterns` |
| 10 | `.archide.ignore` opened with `create_new(true)`; an existing file is never touched | `infrastructure::ignore::load_or_create_archide_ignore` | `test_archide_ignore_created_once_without_overwrite` |
| 11 | `is_ignored` also tests every parent directory as a directory | `infrastructure::ignore::is_ignored` | `test_gitignore_respected` |
| 12 | `SessionId` uses an `AtomicU64` counter plus start nanos, no `unwrap` | `domain/architecture/identifiers.rs` | `test_deterministic_session_ids` |
| 13 | Walker records oversized files as `FileClassification::Oversized` instead of dropping them | `infrastructure::walker::discover_and_classify` | `test_oversized_file_classification` |

Two behavioural defects were fixed during T8 test work: the custom-pattern matcher (problem 9) and the directory-ignore parent check (problem 11). The inferred-project probe was also aligned with the size policy: `has_source_files` walks without `max_file_size`, so a workspace whose only source file exceeds the limit is still discovered as an `Inferred` project instead of disappearing.

### 3.1 Follow-up corrections (T10, T11)

A first documentation pass (T9) described the tree after T8. T10 and T11 then closed the wiring and pipeline gaps that pass had recorded as limitations. The rows below are the corrections, all verified in the current tree.

| Problem | Correction | Where | Evidence |
|---|---|---|---|
| Nothing above the domain layer was reachable over IPC | `.manage(application::AppState::new())` plus 13 handlers in `generate_handler!` (the 12 Phase 1 commands and `calculate_statistics`) | `src-tauri/src/lib.rs` | `lib.rs` handler list; commands compile and are unit-tested |
| `open_workspace` bypassed discovery | `workspace_service::open_workspace` delegates to `WorkspaceDiscoveryService` (exists, directory, canonicalize), fills `Workspace.projects` with `ProjectRef`s, returns the existing workspace for a re-open of the same canonical root, and `list_workspaces` sorts by canonical root path | `application/mod.rs` | `test_open_workspace_rejects_missing_path`, `test_open_workspace_rejects_file_path`, `test_open_workspace_discovers_cargo_project`, `test_open_workspace_reopen_returns_same_workspace`, `test_list_workspaces_is_deterministically_ordered` |
| `config_service` returned `"not implemented yet"` | `get_project_config`/`save_project_config` read and write `<root>/.architecture-ide/config.ron` through `ProjectConfig::{load,save}`; read/parse errors propagate, a missing file yields defaults, and saving preserves existing `language_overrides` | `application/mod.rs`, `infrastructure::config` | `test_project_config_round_trip`, `test_project_config_missing_file_returns_defaults`, `test_project_config_corrupt_ron_is_error`, `test_project_config_unknown_workspace_is_error` |
| Cancellation was not honoured mid-run | The coordinator keeps a per-session `CancellationToken`; `cancel_session` flips it and marks the session; `run_indexing` checks it between batches and immediately before publication; a cancelled run returns without `complete()` and without `snapshot_id`; `update_session_status`/`update_session_progress`/`update_session` never overwrite a terminal status | `infrastructure::indexing_coordinator` | `test_cancel_during_run_indexing_prevents_publication`, `test_update_session_status_never_overwrites_terminal_status`, `test_remove_session_drops_session_and_token` |
| Two runs could start for one workspace and each build its own coordinator | One coordinator owned by `AppState`; `start_session` rejects a second non-terminal session for the same workspace with a stable message | `application/mod.rs`, `infrastructure::indexing_coordinator` | `test_second_session_for_same_workspace_is_rejected`, `test_start_indexing_twice_for_same_workspace_is_rejected` |
| Nothing described why files were skipped | Structured `AnalysisWarning`s are stored on the session right after discovery and on failed reads: oversized → `FileTooLarge`, binary → `BinaryFileSkipped`, unreadable → `FileUnreadable`, ignored → `ExcludedByIgnoreRule`, symlink → `SymlinkNotFollowed`, walk error → `InternalError`; `progress.warning_count`/`error_count` follow the collection | `infrastructure::indexing_coordinator`, `domain/architecture/session.rs` | `test_run_indexing_records_warnings_for_unanalyzable_files`, `test_run_indexing_records_warnings_for_ignored_files`, `test_walk_errors_become_internal_error_warnings`, `test_classification_warning_code_mapping`, `test_cancelled_session_keeps_diagnostics` |
| Unreadable entries were dropped | `FileClassification::Unreadable` is assigned on metadata and read failures; the entry stays in the inventory with a reason and is never admitted or given a verified hash | `infrastructure::walker`, `infrastructure::indexing_coordinator` | `test_unreadable_file_is_classified_and_kept`, `test_metadata_failure_produces_unreadable_classification`, `test_unreadable_file_never_gets_a_verified_hash` |
| Warning identity embedded a wall-clock timestamp | `WarningId::from_content` is the only construction path: a versioned, length-prefixed canonical encoding of code, path, location, subject and message, with no timestamp or counter; `WarningId::new` was deleted | `domain/architecture/identifiers.rs`, `domain/architecture/warnings.rs` | `test_warning_identity_is_deterministic_from_content`, `test_warning_identity_is_the_canonical_content_encoding`, `test_warning_identity_covers_code_path_location_and_message`, `test_warning_identity_is_versioned`, `test_session_warnings_carry_deterministic_ids` |
| pnpm/tsconfig declarations were unread | `pnpm-workspace.yaml` `packages` patterns (includes and `!` negations) and `tsconfig.json` `extends`, `references[].path`, `compilerOptions.baseUrl`, `compilerOptions.paths` keys are recorded in `Project.manifest_inputs: ManifestInputs` and mirrored by `ManifestInputsDTO` — declaration only, no glob expansion and no resolution | `infrastructure::manifest`, `domain/project/mod.rs`, `models/mod.rs` | `test_pnpm_workspace_patterns_recorded_as_declared_facts`, `test_pnpm_workspace_without_packages_records_no_patterns`, `test_tsconfig_declared_inputs_recorded`, `test_tsconfig_extends_array_recorded`, `test_manifest_inputs_dto_serializes_declared_facts` |

## 4. Workspace Discovery

`infrastructure::workspace_discovery` provides:

- `WorkspaceDiscoveryService::open_workspace(root)` — rejects a missing path, a non-directory, and a path that cannot be canonicalized (`AppError::Internal` with a descriptive message); builds the `Workspace` from the canonical path so `WorkspaceId` is the canonical root; loads `<root>/.architecture-ide/config.ron` via `ProjectConfig::load` (the result is currently discarded — its ignore rules are not merged yet).
- `validate_workspace(path)` — the same three validations without constructing a workspace.
- `discover_projects(workspace, registry)` — walks the workspace for `Cargo.toml`, `package.json`, `pnpm-workspace.yaml`, `tsconfig.json` (`hidden(false)`, all git filters off, symlinks not followed), de-duplicates by canonical manifest path, sorts the manifest list, and asks the registry for the adapter that recognizes each file. A manifest with no adapter is skipped rather than aborting the walk; a failing adapter returns no projects instead of an error. Each returned project is rewritten with the workspace ID, a workspace-scoped `ProjectId` from its relative manifest path, and `workspace_root_path`, then enriched with `extract_packages`.
- Inferred project: when the manifest walk yields nothing and the workspace contains a file with a recognized source extension, one `ProjectKind::Inferred` project is created with `manifest_path = "inferred"`, `root_path = "."`, name `<dir> (inferred)`.
- `WorkspaceManager` — `BTreeMap<WorkspaceId, Workspace>` with an active workspace, `open_workspace`, `close_workspace`, `get_workspace`, `list_workspaces`, `get_active_workspace`, `set_active_workspace`.

Tests: `test_open_workspace_valid`, `test_open_workspace_nonexistent`, `test_open_workspace_not_directory`, `test_validate_workspace`, `test_discover_projects_cargo_single`, `test_discover_projects_cargo_workspace`, `test_discover_projects_inferred`, `test_workspace_manager_multi_workspace`, `test_workspace_id_uniqueness`.

## 5. Manifest Registry and adapters

`domain::project::ManifestAdapter` is a four-method capability contract: `id`, `manifest_patterns`, `detect_projects`, `extract_packages`, `extract_dependencies`. `ManifestRegistry` is a `BTreeMap<String, Box<dyn ManifestAdapter>>` with `register`, `get`, `find_for_file` and `all`.

| Adapter | Recognizes | Detects | Packages | Dependencies |
|---|---|---|---|---|
| `CargoManifestAdapter` (`cargo`) | `Cargo.toml` | `kind = CargoWorkspace` when a `[workspace]` table exists, downgraded to `CargoPackage` when a root `[package]` is present; `CargoPackage` for a plain package manifest. Glob members only add the `rust` language hint | one package from `[package].name`/`version` | none (`Vec::new()`) |
| `NpmManifestAdapter` (`npm`) | `package.json` | workspace project when a `workspaces` key exists, otherwise a named package project; adds `javascript` + `typescript` | one package from `name`/`version` | none |
| `PnpmManifestAdapter` (`pnpm`) | `pnpm-workspace.yaml` | always one `PnpmWorkspace` project; `packages` patterns are parsed into `Project.manifest_inputs.workspace_patterns` verbatim, including `!` negations (no glob expansion) | none | none |
| `TsConfigManifestAdapter` (`typescript`) | `tsconfig.json` | one `TypeScriptProject` when the JSON parses; `extends`, `references[].path`, `compilerOptions.baseUrl` and sorted `compilerOptions.paths` keys are recorded in `Project.manifest_inputs` (no resolution, no compiler) | none | none |

`register_default_adapters` registers all four. `ManifestInputs` (`domain/project/mod.rs`) is the typed carrier for the declarations those two adapters now read; `ManifestInputsDTO` mirrors it over IPC. `workspace_includes`/`workspace_excludes` split include patterns from `!` negations for the Phase 2 resolver and are not used in Phase 1. Adapters never return `Result`, so a malformed manifest yields an empty vector and never aborts the other adapters — this is the "failing adapter must not abort the others" requirement, enforced structurally rather than by a dedicated test.

## 6. Exclusion rules

`infrastructure::ignore::WorkspaceIgnore` holds four independent matchers: `.gitignore`, `.ignore`, `.archide.ignore` (each loaded with `Gitignore::new`, i.e. rooted at the workspace root) and a single custom matcher built with `GitignoreBuilder::new(workspace_root)` from the configured `custom_ignore_patterns`.

- A path is excluded when **any** matcher reports `is_ignore()` for it or for any ancestor directory checked as a directory. This is what makes a directory pattern such as `/build` exclude `build/artifact.bin`.
- Negation (`!pattern`) is handled inside one file by the `ignore` crate's gitignore semantics; because the four matchers are OR-ed, a negation in `.gitignore` cannot re-include a path excluded by `.archide.ignore`. There is no layered "last file wins" precedence and no test covers negation.
- `.archide.ignore` creation: `OpenOptions::create_new(true)`. If the file is absent it is written once with `domain::DEFAULT_ARCHIDE_IGNORE`; if it exists its bytes are left untouched; `AlreadyExists` is treated as success; any other error becomes `AppError::Internal` (no in-memory fallback). The file is itself classified `IgnoreConfiguration` and admitted to the inventory.
- Generated defaults (workspace-root anchored): `/target`, `/build`, `/dist`, `/out`, `*.o`, `*.so`, `*.dylib`, `*.dll`, `/node_modules`, `/.pnpm-store`, `/.yarn/cache`, `/Cargo.lock`, `/.idea`, `/.vscode`, `/*.swp`, `*.swo`, `*~`, `.DS_Store`, `Thumbs.db`, `*.log`, `/logs`, `/coverage`, `/.nyc_output`, `*.generated.rs`.
- Walker configuration: `follow_links(config.follow_symlinks)` (default `false`), `hidden(false)`, `git_ignore(true)`, `git_global(false)`, `git_exclude(true)`.

## 7. File classification

`FileClassification` (`repr(u8)`, discriminants 1–9) is assigned by `walker::classify_file` in this order:

1. `Manifest` — `Cargo.toml`, `package.json`, `pnpm-workspace.yaml`, `tsconfig.json`, `Cargo.lock`, `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`.
2. `IgnoreConfiguration` — `.gitignore`, `.ignore`, `.archide.ignore`.
3. `ProjectConfiguration` — any other `.toml`, `.json`, `.yaml`, `.yml`.
4. `SourceCode` — a fixed extension list: `rs`, `ts`, `tsx`, `js`, `jsx`, `mjs`, `cjs`, `py`, `go`, `java`, `kt`, `scala`, `cpp`, `cc`, `cxx`, `c`, `h`, `hpp`, `cs`, `fs`, `vb`, `rb`, `php`, `swift`, `zig`.
5. `Binary` — the file content is not valid UTF-8 (read in full, which is safe because oversized files were classified before this check).
6. `OtherText` — everything else (for example `README.md`).

`Oversized` is assigned by the walker **before** classification when `size > config.max_file_size`. `Unreadable` is assigned in three places: `walker::probe_entry` when metadata cannot be read, `walker::classify_file` when the content probe read fails, and `indexing_coordinator::snapshot_entry` when an admitted file's read/hash step fails. In every case the entry stays in the inventory with its reason and is never admitted or hashed. Tests: `test_unreadable_file_is_classified_and_kept`, `test_metadata_failure_produces_unreadable_classification`, `test_unreadable_file_never_gets_a_verified_hash`.

Admission is decided by the coordinator, not the classification function: `SourceCode`, `Manifest`, `ProjectConfiguration`, `IgnoreConfiguration` and `OtherText` are admitted; `Oversized`, `Binary`, `Unsupported` and `Unreadable` are not.

## 8. Reading and hashing

- `filesystem::read_file_bounded(path, max_size)` pre-checks the metadata length, then reads through `BufReader::new(file.take(max_size as u64))` and re-checks the resulting length, so a file that grows between the metadata check and the read still cannot exceed the bound.
- Every read and hash runs on the shared Rayon pool through `walker::read_and_hash_parallel`, which returns `(ClassifiedFile, Result<hash, AppError>)` per file. Files that are not admitted are not read; they return an error used as the skip reason.
- `hashing::hash_content` is BLAKE3 over exactly the bytes returned by `read_file_bounded`; nothing is decoded or normalized first.
- `hashing::hash_file(path, max_size)` is the same bound plus hash, used by the verification pass.
- A file that cannot be read or exceeds the bound gets `content_hash = [0u8; 32]`, `admitted = false`, a `skip_reason` and (through `snapshot_entry`) `classification = Unreadable`. The zero hash is a placeholder, never presented as a verified hash, and `SnapshotFileEntry::skipped` exists for the same purpose.

## 9. Source Snapshot

`SourceSnapshot::new` computes counters (`total_files`, `parsed_files`, `skipped_files`, `admitted_files`) from the inventory and derives `id` with `SnapshotId::from_manifest(workspace_id, entries, config_hash, analyzer_version, adapter_versions, CURRENT_VERSION)`.

Identity inputs, in hashing order: `IDENTITY_SCHEME_VERSION` (little-endian), workspace identity, config hash, analyzer version, schema version, then file entries sorted by path as `path ‖ hash ‖ classification(u8) ‖ admitted(u8)`, then adapter versions sorted by adapter id as `adapter_id ‖ version`. Excluded from identity: `created_at`, `size`, `modified`, `language`, `parsed`, `skip_reason`. The coordinator supplies `env!("CARGO_PKG_VERSION")` as analyzer version, `GlobalConfig::default().hash()` as config hash and four static adapter versions (`cargo`, `npm`, `pnpm`, `typescript` at `0.1.0`).

Verification: `run_indexing` re-discovers the workspace after hashing, re-hashes every entry accepted by `ClassifiedFile::is_admitted` (so `Oversized`, `Binary`, `Unsupported` and `Unreadable` are not re-read), and calls `SourceSnapshot::verify`. `SnapshotIssue` covers `ContentChanged`, `SizeChanged`, `FileRemoved`, `FileAdded` and `AdmissionChanged`; `has_critical_changes` treats every variant except `SizeChanged` as critical. Only entries that were admitted in the snapshot are compared for changes, and only currently admitted unknown paths count as additions. On any inconsistency the session is marked `Failed` with `Snapshot verification failed: workspace changed during indexing` and the run returns `Err`; no snapshot ID is published. The issue set is unit-tested by the seven tests in `domain/architecture/snapshot.rs`; there is no end-to-end test that mutates a workspace during `run_indexing` (see §15).

## 10. Session Coordinator

`infrastructure::indexing_coordinator::IndexingCoordinator`:

- One process-global pool: `static GLOBAL_THREAD_POOL: LazyLock<rayon::ThreadPool>` sized by `std::thread::available_parallelism()` (falling back to 1); every coordinator instance stores `&'static ThreadPool`, so `test_thread_pool_shared` can assert pointer equality across two instances.
- Sessions live in `Arc<RwLock<HashMap<SessionId, IndexingSession>>>` and per-session `CancellationToken`s in a parallel `Arc<RwLock<HashMap<SessionId, CancellationToken>>>`; `start_session`, `get_session`, `cancel_session`, `list_sessions`, `list_active_sessions`, `retry_session`, `remove_session`. `start_session` rejects a second non-terminal session for the same workspace (`indexing session already active for workspace: <canonical root>`), and `retry_session` reads workspace + config from the cancelled session and starts a **new** session (`test_retry_session_creates_new_session` asserts a different ID and that the original stays `Cancelled`).
- `run_indexing(session_id)` fetches the session's own token, then executes the pipeline in stages, updating status `Discovering` → `Hashing` → `Verifying` → `Completed` (or `Failed`): create `WorkspaceIgnore`, discover/classify, convert classifications and walker diagnostics into warnings and store the session, read+hash in batches of 100 inside `thread_pool.install`, build `SourceSnapshot`, re-discover and verify, then write the completed session (status, `snapshot_id`, `completed_at`) in one `update_session` call so an observer never sees `Completed` without a snapshot ID.
- Progress: `total_files` set after discovery, `processed_files` incremented per file with `current_file`, `warning_count` derived from the warning collection and `error_count` from its `Error`-severity entries.
- Cancellation: `cancel_session` flips the token and marks the session `Cancelled` unless it already reached a terminal state. `run_indexing` checks the token between batches and again immediately before publication; the cancelled run calls `cancel_session` and returns `Ok(())` without calling `complete()`, so no snapshot ID is published. `update_session_status`, `update_session_progress` and `update_session` all return early for a terminal status, so a late progress write cannot resurrect a cancelled or failed run (`test_cancel_during_run_indexing_prevents_publication`, `test_update_session_status_never_overwrites_terminal_status`).
- `SessionManager` wraps `Arc<IndexingCoordinator>`, keeps `Channel<IndexingProgress>` per session, spawns a `std::thread` for the run and sends the final progress on completion.

## 11. IPC communication

Commands defined in `commands/mod.rs` (`#[tauri::command]`, all thin adapters):

| Command | Input | Output | Delegates to |
|---|---|---|---|
| `open_workspace` | `root_path: String` | `WorkspaceDTO` | `workspace_service::open_workspace` |
| `close_workspace` | `WorkspaceIdDTO` | `bool` | `workspace_service::close_workspace` |
| `list_workspaces` | — | `Vec<WorkspaceDTO>` | `workspace_service::list_workspaces` |
| `start_indexing` | `WorkspaceIdDTO`, `IndexingConfigDTO`, `Channel<IndexingSessionDTO>` | `SessionIdDTO` | `indexing_service::start_indexing`, then `async_runtime::spawn(run_indexing_background)` |
| `get_indexing_session` | `SessionIdDTO` | `Option<IndexingSessionDTO>` | `indexing_service::get_session_status` |
| `list_indexing_sessions` | — | `Vec<IndexingSessionDTO>` | `indexing_service::list_sessions` |
| `cancel_indexing` | `SessionIdDTO` | `()` | `indexing_service::cancel_session` |
| `retry_indexing` | `SessionIdDTO`, `Channel<IndexingSessionDTO>` | `SessionIdDTO` | `indexing_service::retry_session` + background run |
| `get_global_config` | — | `GlobalConfig` | `GlobalConfig::load` |
| `save_global_config` | `GlobalConfig` | `()` | `GlobalConfig::save` |
| `get_project_config` | `WorkspaceIdDTO` | `IgnoreConfig` | `config_service::get_project_config` |
| `save_project_config` | `WorkspaceIdDTO`, `IgnoreConfig` | `()` | `config_service::save_project_config` |
| `calculate_statistics` | `Vec<f64>` | `StatisticsSummaryDTO` | `core::summarize` (Phase 0 demo) |

DTOs (`models/mod.rs`, all `#[serde(rename_all = "camelCase")]`): `StatisticsSummaryDTO`, `WorkspaceIdDTO`, `SessionIdDTO`, `WorkspaceDTO`, `ProjectRefDTO`, `IgnoreConfigDTO`, `IndexingConfigDTO`, `IndexingProgressDTO`, `IndexingStatusDTO`, `AnalysisWarningDTO`, `WarningCodeDTO`, `SeverityDTO`, `IndexingSessionDTO`, `ProjectKindDTO`, `FileClassificationDTO`. Errors use `AppErrorIpc` (`{ "code": …, "message": … }`) produced by `AppError::to_ipc()`; `Io`, `Ron`, `RonSpanned` and `Walk` were added as variants.

Channel usage: progress is delivered as whole `IndexingSessionDTO` values, one send per background run completion (`run_indexing_background` → `progress_channel.send(...)`) — there is no per-batch streaming yet. `SessionManager` holds a `Channel<IndexingProgress>` per session and also sends only on completion.

Wiring: `lib.rs` installs the shared state with `.manage(application::AppState::new())` and registers all 13 handlers in `generate_handler!` — `calculate_statistics` plus the 12 Phase 1 commands above. `AppState::new` registers the four default manifest adapters in a single `Arc<ManifestRegistry>` and builds one `Arc<IndexingCoordinator>` with `with_registry`, so the session a command returns is the session `get_indexing_session` observes and the same registry instance serves discovery and indexing (`test_app_state_registers_default_manifest_adapters`).

Remaining IPC gaps: `src/lib/tauri/` still has no wrappers for the Phase 1 commands (Phase 5 UI work), and the progress channel sends exactly one message per run — the final session DTO — instead of per-batch updates.

## 12. Fixtures and tests

The 11 Phase 1 fixtures in `tests/fixtures/` (`basic-project`, `rust-workspace`, `typescript-monorepo`, `javascript-project`, `mixed-language-project`, `multiple-manifests`, `nested-projects`, `no-manifest-project`, `ignored-files`, `malformed-source`, `symlinks`) are unchanged and are **not** read by any Rust test. Every Rust test builds its own workspace in a `tempfile::TempDir` and relies on `TempDir` teardown, so no scratch state is created inside the repository.

| Test module | Tests | Coverage |
|---|---|---|
| `infrastructure/walker_tests.rs` | 15 | discovery basics, four classification cases, `.gitignore` directory patterns, `.archide.ignore` create-once, oversized, unreadable by metadata failure and by read failure, symlink not followed (unix), custom patterns, deterministic ordering, exclusion and symlink diagnostics |
| `infrastructure/workspace_discovery_tests.rs` | 9 | valid/invalid open, validation, Cargo single package, Cargo workspace members, inferred project, multi-workspace manager, workspace ID uniqueness |
| `infrastructure/manifest_adapters_tests.rs` | 24 | adapter ids/patterns, Cargo/npm/pnpm/tsconfig detection and package extraction, pnpm `packages` patterns including `!` negations, tsconfig `extends`/references/baseUrl/paths, empty dependency extraction (Phase 2 boundary), registry contents and deterministic order |
| `infrastructure/indexing_coordinator_tests.rs` | 26 | coordinator creation, session start/list/cancel/retry, one session per workspace, terminal-status protection, token cleanup, shared pool identity, shared registry, session manager, two end-to-end runs, two concurrent workspaces, monotonic progress, cancellation during a run, structured warnings (classification, ignore, walk error, deterministic ids, kept after cancellation), unreadable hash, session ID format |
| `domain/architecture/snapshot.rs` | 7 | each `SnapshotIssue` variant, a consistent inventory, and `created_at` outside identity |
| `domain/architecture/warnings.rs` | 5 | deterministic content identity, pinned canonical encoding, code/path/location/subject/message coverage, versioning, collection ordering |
| `application/mod.rs` | 11 | `AppState` default adapters and shared registry, open validation/discovery/re-open/stable listing, project-config round trip and error paths, one session per workspace |
| `core`, `models`, `commands`, `lib` | 22 | Phase 0 statistics pipeline; `models` adds warning-count and `ManifestInputsDTO` serialization tests |

97 tests in the new Phase 1 suites + 22 in `core`/`models`/`commands`/`lib` = **119 passing**.

## 13. Dependencies added or removed

`src-tauri/Cargo.toml` direct dependencies at the end of Phase 1:

| Crate | Version | Used by |
|---|---|---|
| `tauri` | 2 | shell and IPC |
| `serde` | 1 (`derive`) | domain/DTO serialization |
| `serde_json` | 1 | JSON manifests and IPC DTOs |
| `thiserror` | 2 | `AppError` |
| `blake3` | 1 | content hashes, `SnapshotId`, config hash, `WarningId`-independent digests |
| `hex` | 0.4 | identifier display |
| `chrono` | 0.4 (`serde`) | domain timestamps |
| `ignore` | 0.4 | traversal and ignore rules |
| `directories` | 5 | global config directory |
| `ron` | 0.8 | global/project configuration |
| `rayon` | 1.10 | `walker::read_and_hash_parallel`, shared thread pool |
| `toml` | 0.8 | `CargoManifestAdapter` |
| `serde_yaml` | 0.9 | `PnpmManifestAdapter` (`packages` patterns) |
| `tempfile` (dev) | 3.8 | temporary workspaces in every infrastructure/application test |

Changes across Phase 1: `rayon`, `toml`, `serde_yaml` and the `tempfile` dev-dependency were added; `tokio` was removed in T1 and replaced by `std::sync::RwLock` plus Tauri `async_runtime` at the command boundary. `walkdir`, `num_cpus` and `once_cell` were declared during T8 and removed in T11: traversal uses `ignore::WalkBuilder`, pool sizing uses `std::thread::available_parallelism`, and the global pool uses `std::sync::LazyLock`. `Cargo.lock` was updated accordingly.

## 14. Verifications executed

Commands run from the repository root for this documentation pass (T12):

| Command | Observed result |
|---|---|
| `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | exit 0 |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings` | exit 0, no warnings |
| `cargo test --manifest-path src-tauri/Cargo.toml` | **119 passed; 0 failed**; 0 ignored |
| `cargo check --manifest-path src-tauri/Cargo.toml` | exit 0 |
| `bun run lint` | not re-run in this pass; last recorded: clean |
| `bun run typecheck` | not re-run in this pass; last recorded: clean |
| `bun run test` | not re-run in this pass; last recorded: 3 files, 26 tests passed |
| `bun run build` | not re-run in this pass; last recorded: success |
| `bun tauri dev` | **not verified** — there is no display in this environment |

Working tree (from `git status --short` at the time of this pass):

```text
 M README.md
 M docs/ARCHITECTURE.md
 M docs/bible/BASELINE.md
 M docs/bible/DATA_PERSISTENCE_AND_IPC.md
 M docs/bible/DECISIONS.md
 M docs/bible/DETERMINISM_AND_SNAPSHOTS.md
 M docs/bible/DOMAIN_MODEL.md
 M docs/bible/INDEXING_AND_LANGUAGE_ADAPTERS.md
 M docs/bible/ROADMAP.md
 M docs/bible/TECHNOLOGY_EVALUATION.md
 M docs/bible/phases/PHASE-01-DISCOVERY.md
 M src-tauri/Cargo.lock
 M src-tauri/Cargo.toml
 M src-tauri/src/application/mod.rs
 M src-tauri/src/commands/mod.rs
 M src-tauri/src/domain/architecture/identifiers.rs
 M src-tauri/src/domain/architecture/snapshot.rs
 M src-tauri/src/domain/architecture/warnings.rs
 M src-tauri/src/domain/mod.rs
 M src-tauri/src/domain/project/mod.rs
 M src-tauri/src/domain/workspace/mod.rs
 M src-tauri/src/error.rs
 M src-tauri/src/infrastructure/mod.rs
 M src-tauri/src/lib.rs
 M src-tauri/src/models/mod.rs
?? .codegraph/
?? docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md
?? odd/tasks/phase-01-workspace-discovery.md
?? src-tauri/src/infrastructure/indexing_coordinator_tests.rs
?? src-tauri/src/infrastructure/manifest_adapters_tests.rs
?? src-tauri/src/infrastructure/walker_tests.rs
?? src-tauri/src/infrastructure/workspace_discovery_tests.rs
```

Deleted duplicate module files: `src-tauri/src/infrastructure/manifest_adapters.rs`, `src-tauri/src/infrastructure/workspace_discovery.rs`, `src-tauri/src/infrastructure/indexing_coordinator.rs`. They were never committed (`git log --all -- <paths>` is empty and `git ls-tree HEAD src-tauri/src/infrastructure/` lists only `mod.rs`), so their removal does not appear in `git status --short`; all three modules are inlined in `src-tauri/src/infrastructure/mod.rs`. `.codegraph/` is a pre-existing local tool directory, not part of this work.

## 15. Remaining limitations

Every entry is either **closed** (the current tree contains the fix and the file that proves it) or **open** (it still applies, with the reason and the phase that owns it). Items 1–17 keep their original numbers; item 18 is new, the original items 18–19 became 19–20, and items 21–24 are new.

1. **Cancellation is not honoured mid-run — closed.** `IndexingCoordinator::cancel_session` flips the per-session `CancellationToken`; `run_indexing` checks it between batches and immediately before `complete()`; a cancelled run returns without a snapshot id; and the three session writers refuse to overwrite a terminal status. Proof: `src-tauri/src/infrastructure/mod.rs` (`indexing_coordinator::cancel_session`, `run_indexing`, `update_session_status`, `update_session_progress`, `update_session`), `test_cancel_during_run_indexing_prevents_publication`, `test_update_session_status_never_overwrites_terminal_status`.
2. **Config hash is not part of verification — open.** `SourceSnapshot::verify` still carries the placeholder `// This would require passing current config hash - simplified here` and receives no current config hash, so a configuration change during a run is not detected although `config_hash` participates in `SnapshotId`. File: `src-tauri/src/domain/architecture/snapshot.rs`. Owned by Phase 7, where configuration participates in cache/snapshot invalidation.
3. **No structured `AnalysisWarning` is produced — closed.** `classification_warnings` and `diagnostic_warnings` build `FileTooLarge`, `BinaryFileSkipped`, `FileUnreadable`, `ExcludedByIgnoreRule`, `SymlinkNotFollowed` and `InternalError` warnings; `run_indexing` stores them on the session right after discovery (and on a failed read), so cancelled or failed runs keep their diagnostics; `progress.warning_count`/`error_count` follow the collection and reach `IndexingSessionDTO`. Proof: `src-tauri/src/infrastructure/mod.rs`, `domain/architecture/session.rs` (`add_warning`), `models/mod.rs`; `test_run_indexing_records_warnings_for_unanalyzable_files`, `test_cancelled_session_keeps_diagnostics`, `test_indexing_session_dto_carries_sorted_warnings`.
4. **`FileClassification::Unreadable` is never assigned — closed.** It is assigned on metadata failure (`walker::probe_entry`), on content-probe failure (`walker::classify_file`) and on a failed read/hash of an admitted file (`indexing_coordinator::snapshot_entry`); the entry stays in the inventory with a reason and is never admitted. Proof: `src-tauri/src/infrastructure/mod.rs`; `test_unreadable_file_is_classified_and_kept`, `test_metadata_failure_produces_unreadable_classification`, `test_unreadable_file_never_gets_a_verified_hash`.
5. **`.archide.ignore` creation failure is an error, not a warning — open.** `WorkspaceIgnore::load_or_create_archide_ignore` still returns `AppError::Internal` when creation fails instead of continuing with in-memory defaults as the Bible's §4.1 asks. File: `src-tauri/src/infrastructure/mod.rs` (`ignore`). A Phase 1 hardening follow-up; no later phase claims it.
6. **Cross-file ignore negation is not layered — open.** The four matchers are OR-ed, so a `!` rule in `.gitignore` cannot re-include a path excluded by `.archide.ignore`; no test covers cross-file negation. File: `src-tauri/src/infrastructure/mod.rs` (`ignore::check_path_ignored`). A Phase 1 hardening follow-up; no later phase claims it.
7. **Hidden directories are walked and `.git/` is not in the generated defaults — open.** `WalkBuilder::hidden(false)` is still set and `DEFAULT_ARCHIDE_IGNORE` (`domain/workspace/mod.rs`) has no `.git` entry; no test asserts VCS-metadata classification. Same owner as 6.
8. **Manifest workspace member globs are not expanded — open.** Every adapter still emits `root_path = "."`; pnpm `packages` and Cargo glob members are recorded only as declarations, and members are discovered as independent manifests. Files: `infrastructure/manifest` (adapters), `domain/project/mod.rs` (`ManifestInputs`). Owned by Phase 2 (member resolution and ownership).
9. **`extract_dependencies` returns empty for every adapter — open.** Phase 2 boundary; `test_cargo_dependency_extraction_is_deferred_to_phase_2` and `test_npm_dependency_extraction_is_deferred_to_phase_2` pin the current behaviour.
10. **TypeScript `extends`, `paths`/`baseUrl` and project references are not read — closed.** `TsConfigManifestAdapter` records `extends` (string or array), `references[].path`, `compilerOptions.baseUrl` and sorted `compilerOptions.paths` keys in `Project.manifest_inputs`; `ManifestInputsDTO` mirrors them. Declaration only: no resolution and no compiler. Proof: `src-tauri/src/infrastructure/mod.rs` (`tsconfig_inputs`); `test_tsconfig_declared_inputs_recorded`, `test_tsconfig_extends_array_recorded`.
11. **The pnpm adapter reads but does not parse `pnpm-workspace.yaml` — closed.** `PnpmManifestAdapter` parses `packages` with `serde_yaml` into `workspace_patterns` verbatim, including `!` negations; `serde_yaml` is now a used dependency. Proof: `src-tauri/src/infrastructure/mod.rs`, `src-tauri/Cargo.toml`; `test_pnpm_workspace_patterns_recorded_as_declared_facts`, `test_pnpm_workspace_without_packages_records_no_patterns`.
12. **The command path bypasses the discovery service — closed.** `workspace_service::open_workspace` validates, canonicalizes and discovers projects through `WorkspaceDiscoveryService`, de-duplicates a re-open of the same canonical root, and `config_service::{get,save}_project_config` read/write `<root>/.architecture-ide/config.ron`. Proof: `src-tauri/src/application/mod.rs`; `test_open_workspace_discovers_cargo_project`, `test_open_workspace_reopen_returns_same_workspace`, `test_project_config_round_trip`, `test_project_config_corrupt_ron_is_error`.
13. **Phase 1 commands are not registered — closed.** `lib.rs` calls `.manage(application::AppState::new())` and lists all 13 handlers in `generate_handler!`. Proof: `src-tauri/src/lib.rs`. (The missing frontend wrappers are tracked separately as item 21.)
14. **`run_indexing_background` builds a fresh coordinator per run — closed.** It clones `state.coordinator`, so the background run advances the session the command returned and `get_indexing_session` observes. Proof: `src-tauri/src/commands/mod.rs` (`run_indexing_background`), `application/mod.rs` (`indexing_service`), `test_start_indexing_twice_for_same_workspace_is_rejected`. (Channel granularity is tracked as item 22.)
15. **No persistence — open.** `infrastructure::persistence` still returns `"not implemented - Phase 7"`; snapshots live in memory with the session and do not survive a restart. Owned by Phase 7.
16. **The 11 fixtures are unused by Rust tests — open.** Every test builds its own workspace in a `tempfile::TempDir`; the fixtures under `tests/fixtures/` remain documentation artefacts. `test_symlink_not_followed_by_default` only asserts link behaviour on unix. Fixture-driven conformance is Phase 2 work.
17. **No test covers the `SnapshotIssue` variants — closed.** `src-tauri/src/domain/architecture/snapshot.rs` has seven tests covering `FileAdded`, `FileRemoved`, `ContentChanged`, `SizeChanged`, `AdmissionChanged`, a consistent inventory and `created_at` not affecting `SnapshotId`.
18. **No end-to-end test of a workspace mutation during indexing — open.** The `Failed` path in `run_indexing` (snapshot inconsistency → `Err` and no published id) still has no test that mutates a workspace mid-run; only the issue set is unit-tested. File: `src-tauri/src/infrastructure/mod.rs` (`run_indexing` step 5). Phase 2 test hardening (workspace-mutation fixture).
19. **`WarningId` embeds a wall-clock timestamp — closed.** `WarningId::from_content` is the only constructor and hashes/encodes no timestamp or counter; `WarningId::new` was deleted. Proof: `src-tauri/src/domain/architecture/identifiers.rs`; `test_warning_identity_is_deterministic_from_content`, `test_warning_identity_is_the_canonical_content_encoding`, `test_session_warnings_carry_deterministic_ids`.
20. **Desktop runtime not verified — open.** `bun tauri dev` could not run without a display, so UI/IPC integration remains untested end to end. Owned by Phase 5.
21. **No frontend wrappers for the Phase 1 commands — open.** `src/lib/tauri/` still exposes only the statistics demo, so the registered commands have no typed frontend entry point. Owned by Phase 5.
22. **Progress is sent only as the terminal DTO — open.** `start_indexing`/`retry_indexing` accept a `Channel<IndexingSessionDTO>` and send exactly one message when the run ends; `SessionManager` likewise sends only the final `IndexingProgress`. Per-stage/per-batch progress is Phase 5 UI work on top of the same coordinator.
23. **Adapter versions are a constant list — open.** `run_indexing` supplies `cargo`/`npm`/`pnpm`/`typescript` at `0.1.0` instead of reading versions from the adapters, so an adapter change cannot invalidate a snapshot through that field yet. File: `src-tauri/src/infrastructure/mod.rs`. Owned by Phase 2 (adapter versioning).
24. **Project `config.ron` ignore rules are not merged into indexing — open.** `WorkspaceDiscoveryService::open_workspace` loads `ProjectConfig` and discards it (`let _project_config`), so the workspace configuration controls discovery but its ignore rules never reach `WorkspaceIgnore`/`IndexingConfig`. Files: `src-tauri/src/infrastructure/mod.rs` (`workspace_discovery::open_workspace`), `application/mod.rs`. Owned by Phase 2/7 configuration wiring.
