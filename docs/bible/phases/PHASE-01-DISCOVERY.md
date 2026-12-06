# Phase 01 — Workspace Discovery & Indexing Foundation

**Goal:** discover a workspace, projects, packages, manifests and admitted files safely and reproducibly; coordinate concurrent sessions.

## Dependencies

Phase 00 accepted domain IDs, canonical paths, warning model, session API and resource-limit policy.

## Scope

1. Workspace open identity and project root validation.
2. Manifest discovery registry supporting multiple/nested manifests.
3. Rust `Cargo.toml` workspace/package detection.
4. JavaScript/TypeScript `package.json` and workspace detection.
5. pnpm workspace file support and supported npm/Yarn `workspaces` syntax.
6. TypeScript config discovery (`tsconfig.json`, `extends`, project references) as discovery inputs.
7. Inferred projects where no supported manifest exists.
8. `.gitignore`, `.ignore`, `.archide.ignore` and custom filter handling.
9. Generate `.archide.ignore` only when absent; never overwrite.
10. File classification, max-size guard, symlink policy and bounded reads.
11. BLAKE3 hashes of exact bytes read.
12. Shared bounded Rayon pool and isolated workspace indexing sessions.
13. Progress, cooperative cancellation and retry after cancellation.
14. Final source inventory verification before candidate publication.

## Required fixtures

Single Rust package, Cargo workspace with multiple crates, nested manifests, JS package, pnpm workspace, npm/Yarn workspace patterns, mixed language/multiple manifests, no manifest, ignored files, negated rules, symlink, unreadable path, too-large file, workspace mutation and two concurrent workspaces.

## Acceptance criteria

Status after Phase 1. `[x]` = genuinely met and covered by a test or by code that is exercised by a test; `[ ]` = partial, with the gap stated. Evidence and the command output are in the [Phase 1 Implementation Report](../PHASE-01-IMPLEMENTATION-REPORT.md).

- [x] Multiple independent manifest adapters can contribute to one workspace model.
  `WorkspaceDiscoveryService::discover_projects` walks every manifest, asks the `BTreeMap`-backed registry for the matching adapter and merges the results; a manifest with no adapter or a malformed manifest contributes nothing without aborting the others.
- [ ] Nested manifests are associated with the correct project/package scope.
  Identity is scoped (workspace + relative manifest path per project, project + ecosystem/name/version per package), and `ManifestRegistry` iterates deterministically. But every adapter emits `root_path = "."`, so a project is not attributed to its own directory, and no test exercises nested or multiple manifests in one workspace.
- [x] A workspace without manifests remains indexable as inferred/unmanaged source.
  `create_inferred_project` emits one `ProjectKind::Inferred` project; `test_discover_projects_inferred`.
- [x] `.archide.ignore` defaults are deterministic and generated once; existing content remains byte-for-byte unchanged.
  `create_new(true)` creation with `DEFAULT_ARCHIDE_IGNORE`; `test_archide_ignore_created_once_without_overwrite` rewrites the file and asserts the bytes survive a reopen. A read-only workspace fails with a structured internal error instead of falling back to in-memory defaults.
- [ ] Ignore precedence is explicit and fixture-tested.
  Precedence is explicit in code (`.gitignore` → `.ignore` → `.archide.ignore` → custom patterns, any match excludes, ancestor directories checked as directories) and `.gitignore`/custom behaviour is tested, but there is no layered "later file wins" rule, cross-file negation is not tested, and the `tests/fixtures/ignored-files` fixture is not read by any Rust test.
- [x] Symlinks are not followed by default.
  `follow_links(config.follow_symlinks)` defaults to `false`; `test_symlink_not_followed_by_default` (unix-only assertion).
- [x] Hashes match the exact source bytes later parsed.
  BLAKE3 is computed over the bytes returned by `read_file_bounded`/`hash_file` with no decoding or normalisation. Nothing parses yet (Phase 2), so this currently holds for the bytes read and hashed.
- [x] Two workspaces can index concurrently without cross-session state leakage.
  Sessions are keyed by `SessionId`, each stores its own workspace/config/snapshot, and the worker pool is the only shared resource; `test_concurrent_indexing_two_workspaces`.
- [x] Oversized/unreadable files produce structured warnings and do not crash unrelated processing.
  Oversized files are classified `Oversized` → `FileTooLarge`; binary content → `BinaryFileSkipped`; metadata/read failures → `FileUnreadable` and `FileClassification::Unreadable`; ignored entries → `ExcludedByIgnoreRule`; unfollowed symlinks → `SymlinkNotFollowed`; walk errors → `InternalError`. Warnings are stored on the session right after discovery (so cancelled/failed runs keep them) and advance `progress.warning_count`/`error_count`; a single bad file never aborts the run. Tests: `test_run_indexing_records_warnings_for_unanalyzable_files`, `test_unreadable_file_is_classified_and_kept`, `test_metadata_failure_produces_unreadable_classification`, `test_unreadable_file_never_gets_a_verified_hash`.
- [x] Cancelled work is not published as a completed snapshot; retry creates a new session.
  `cancel_session` flips the session's `CancellationToken`; `run_indexing` checks it between batches and immediately before publication and returns without `complete()`/`snapshot_id`; `update_session_status`/`update_session_progress`/`update_session` never overwrite a terminal status; retry creates a new session and leaves the original `Cancelled`. Tests: `test_cancel_during_run_indexing_prevents_publication`, `test_update_session_status_never_overwrites_terminal_status`, `test_cancelled_session_keeps_diagnostics`, `test_retry_session_creates_new_session`.
- [x] Final inventory/hash verification detects modifications and prevents candidate publication.
  `SourceSnapshot::verify` reports content/size/removal/addition/admission changes and `run_indexing` marks the session `Failed` on any inconsistency; every `SnapshotIssue` variant has a unit test in `domain/architecture/snapshot.rs`. Remaining gaps: the effective configuration is not re-evaluated during verification (`verify` takes no current config hash), and no test mutates a workspace during `run_indexing` to exercise the failure path end to end.

## Delivered artefacts

- `docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md` — 15-section implementation report with evidence, file list, commands and remaining limitations.
- Updated contracts: `BASELINE.md`, `DOMAIN_MODEL.md`, `INDEXING_AND_LANGUAGE_ADAPTERS.md`, `DETERMINISM_AND_SNAPSHOTS.md`, `DATA_PERSISTENCE_AND_IPC.md`, `TECHNOLOGY_EVALUATION.md`, `DECISIONS.md` (ADR-027–029), `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`.
