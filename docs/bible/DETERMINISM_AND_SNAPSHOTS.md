# Determinism & Source Snapshots

> **Historical document for its file paths and symbol names only — §1 remains the
> normative determinism contract, and §1–§9 hold as written.** What changed is where the
> code lives and what the functions are called. §10 names `SnapshotId::from_manifest`
> (below) as the implementation; that symbol no longer exists. The same digest is now
> computed by `architecture_ir::identity::snapshot_id`
> (`crates/architecture-ir/src/identity.rs:247-278`) from an explicit `SnapshotIdentity`,
> and the caller stores the digest with `SnapshotId::from_bytes`
> (`crates/architecture-infrastructure/src/indexing_coordinator.rs:573-585`). §10's
> input list and hashing order are unchanged and still describe the implementation
> exactly. The paths `domain/architecture/snapshot.rs` and
> `domain/architecture/identifiers.rs` (§10.1 and the §10 closing paragraph) are now
> `crates/architecture-domain/src/architecture/snapshot.rs` and
> `.../identifiers.rs`; `infrastructure/indexing_coordinator_tests.rs` is
> `crates/architecture-infrastructure/src/indexing_coordinator_tests.rs`.
>
> One consequence of DR-003 is worth naming without touching the invariants: the graph of
> §1 item 3 is now a canonical **encoding derived from the canonical IR** rather than the
> source of truth (ADR-030 decision 1, as amended). Determinism is unaffected: the
> derivation takes only canonical inputs, and the manifest that identifies the snapshot is
> the one §10 lists.
>
> Superseded for those paths and symbols by ADR-030 (decision 1) and
> `docs/rfc/RFC-002-canonical-ir.md` §7.2. The body is kept unedited.

## 1. Normative determinism contract

Given an identical source snapshot, effective configuration, adapter/grammar versions, analyzer implementation versions and graph/layout algorithm versions, architecture-ide must produce:

1. The same admitted file inventory.
2. The same normalized extracted facts and warnings.
3. The same canonical Architecture Graph (node/edge IDs and ordered content).
4. The same canonical graph digest.
5. The same MVP layout result (positions, dimensions, routes and grouping metadata).

This is a reproducibility guarantee within the declared versioned toolchain/configuration boundary. It is not a promise that different analyzer/grammar versions produce identical output.

## 2. Deterministic discovery

Filesystem traversal and parallel processing are not assumed to return stable order. Before producing canonical output:

- Normalize workspace-relative paths.
- Normalize path separators for serialized identities (portable `/` representation).
- Apply a documented Unicode normalization policy; do not silently normalize paths in a way that changes filesystem identity.
- Sort file descriptors by a stable tuple (normalized relative path, file classification, any necessary tie-breaker).
- Sort project/package/manifest candidates by deterministic identity.
- Record excluded/unsupported scope in stable order when it is part of the output.

The original OS path must still be retained for filesystem access; normalized portable paths are for domain identity and serialization.

## 3. Stable identities

IDs are derived from versioned canonical identity inputs, not random UUIDs, memory addresses, traversal positions, current timestamps or line numbers.

Examples of identity material:

- File: workspace scope + normalized relative path.
- Directory: workspace scope + normalized relative path.
- Package: ecosystem + manifest path + normalized package identity.
- Module: language + owning package/project + language-qualified module path.
- External dependency: ecosystem/registry namespace + normalized package name + selected version/range identity.
- Edge: edge kind + source ID + target ID + stable discriminator for multiple declarations.

The canonical identity encoding must be unambiguous and versioned; do not concatenate arbitrary strings without escaping/length-prefixing. BLAKE3 is accepted for digesting canonical identity/content. Keep digest algorithm/version metadata in snapshots.

Line/column ranges are evidence metadata and must not normally determine a node's identity. A source file rename/move can change a path-derived ID in the MVP. Do not promise identity continuity across arbitrary renames.

## 4. Content hashes and snapshot identity

BLAKE3 is used to hash the exact bytes that were parsed. Hashes must not be computed from decoded/reformatted source text unless the specification explicitly defines that canonicalization; default is raw file bytes.

A snapshot manifest should include, in canonical order:

- Workspace-relative path.
- File classification/language mode.
- Content hash of exact bytes read.
- Relevant file/manifest/config inputs.
- Effective project/indexing configuration digest.
- Analyzer, adapter, grammar and resolver version identities.
- Snapshot schema/version.

The snapshot ID is a digest of the canonical serialized manifest. Modification timestamps may be retained as metadata but must not be used as source identity or as the sole invalidation signal.

## 5. Source Snapshot consistency protocol

The filesystem cannot be assumed to provide an atomic snapshot on all supported operating systems. The engine therefore performs a consistency check and refuses to publish an index whose captured inputs changed during the run.

Recommended MVP protocol:

1. Capture the workspace root identity and initial discovered inventory.
2. Read each admitted file; hash the exact bytes read; parse those same bytes.
3. Build candidate facts, graph and layout from these captured contents only.
4. Rediscover the workspace after analysis.
5. Re-read/re-hash admitted files and compare paths and content hashes with the captured manifest. Re-evaluate relevant manifests and configuration inputs.
6. If any indexed file was added, removed, changed, became unreadable, or relevant configuration changed, invalidate the candidate snapshot and report `snapshot_changed`.
7. Publish the candidate snapshot only after verification succeeds.

The verification pass costs additional I/O. It is part of the MVP correctness contract. A later optimization may use filesystem notifications or platform snapshots, but only if it preserves the same validation guarantee and is backed by tests.

The engine must state the limitation clearly: this is a before/after consistency check, not a kernel-level atomic filesystem snapshot. A file could theoretically change and revert between observations; no claim should be made that this protocol prevents every adversarial race.

## 6. Canonical graph representation

Before calculating graph hashes or comparing golden outputs:

- Sort nodes by stable node ID.
- Sort edges by stable edge ID or a fully specified tuple.
- Sort warnings by stable warning identity.
- Sort nested evidence and attribute collections where order is not semantically meaningful.
- Preserve explicit order only where the source language declares order semantically relevant and the domain contract records it.
- Exclude volatile values such as wall-clock timestamps, elapsed durations, process IDs and absolute user-specific paths from canonical graph content.

Canonical serialization must have a schema version. Hashing arbitrary `HashMap` iteration or serializer output with unspecified ordering is prohibited.

## 7. Deterministic layout

The MVP requires deterministic layout even though this is not a permanent product requirement. For the same normalized graph projection and layout configuration/version, positions, dimensions and routes must be identical.

Use a hierarchical/layered algorithm with:

- Stable node ordering.
- Explicit layer/rank assignment rules.
- Deterministic tie-breakers.
- Deterministic grouping and node measurement inputs.
- No random initial positions.
- Fixed/declared font metrics or layout measurements that do not depend on untracked runtime state.
- Versioned parameters and stable edge-routing rules.

Do not make force-directed or physics-based layout a dependency of MVP reproducibility. If an alternative layout is added later, its determinism and versioning contract must be explicit.

## 8. Determinism tests

Required tests:

1. Same fixture indexed repeatedly yields identical canonical graph bytes/digest.
2. One-worker and multi-worker execution yield identical graph results.
3. Randomized input/discovery ordering yields identical canonical output.
4. Same graph/config/layout version yields identical layout bytes/coordinates.
5. File content changes alter the file content hash and affected snapshot identity.
6. File additions/removals alter the snapshot manifest.
7. Non-source metadata such as modified timestamps does not alter graph identity when content and relevant configuration remain unchanged.
8. Snapshot mutation during analysis prevents candidate publication.
9. Ignored files do not affect the admitted graph unless ignore rules/config change.
10. Tool/grammar/config version changes are visible in snapshot provenance.

Tests must use deterministic fixtures and avoid wall-clock timing assertions.

## 9. What determinism does not mean

- It does not mean two different grammar versions produce identical parse trees.
- It does not mean IDs remain the same after arbitrary file moves/renames.
- It does not mean unresolved dynamic behavior can be inferred.
- It does not guarantee atomic filesystem snapshots on every OS.
- It does not require deterministic elapsed runtime or worker scheduling.
- It does not guarantee that a renderer running with different fonts/platform metrics will match unless those metrics are controlled or normalized by the layout engine.

## 10. Phase 1 snapshot identity and verification

`SnapshotId::from_manifest` is the Phase 1 implementation of §4. Its inputs are hashed with BLAKE3 in this exact order:

1. `IDENTITY_SCHEME_VERSION` (`u8`, little-endian bytes) — currently `1`.
2. Workspace identity (`WorkspaceId.0`, the canonical root path).
3. `config_hash` (`[u8; 32]`, the BLAKE3 of the effective configuration's RON serialization).
4. `analyzer_version` (the crate version from `env!("CARGO_PKG_VERSION")`).
5. `schema_version` (`u32`, little-endian; the snapshot schema version, currently `1`).
6. File entries **sorted by path**, each contributing `path ‖ content_hash ‖ classification(u8) ‖ admitted(u8)`.
7. Adapter versions **sorted by adapter id**, each contributing `adapter_id ‖ version`.

Admission is part of identity on purpose: a path that was admitted and one that was skipped are different inputs, and the manifest must be able to represent both. Two consequences follow and are intentional:

- No length prefixes are used between components. Paths cannot repeat inside one manifest and the workspace id/config hash/version fields have fixed positions, so the encoding is unambiguous for the inputs the engine can produce.
- `classification` and `admitted` are hashed as raw bytes, so adding a `FileClassification` variant changes the digest only when that variant is actually used.

Deliberately excluded from identity (metadata only): `created_at`, `size`, `modified`, `language`, `parsed`, `skip_reason`. A timestamp-only or size-only change therefore does not change the snapshot id unless the content hash changes as well — the §8 test 7 requirement.

Phase 1 gaps in the manifest itself: `schema_version` and `snapshot_version` are both fixed at `1` (they are separate fields so a future migration can diverge them), and the coordinator supplies a constant list of four adapter versions (`cargo`, `npm`, `pnpm`, `typescript`, each `0.1.0`) instead of reading them from the adapters.

### 10.1 Verification issue set

`SourceSnapshot::verify(current_entries)` compares the captured inventory against a re-discovered, re-hashed inventory and returns `SnapshotVerification { snapshot_id, is_consistent, issues }`.

| Issue | Raised when | Critical |
|---|---|---|
| `ContentChanged { path, expected_hash, actual_hash }` | an admitted entry still exists but its BLAKE3 differs | yes |
| `SizeChanged { path, expected_size, actual_size }` | the entry still exists but its byte length differs | no (`has_critical_changes` ignores it) |
| `FileRemoved { path }` | an admitted entry no longer exists | yes |
| `FileAdded { path, hash }` | a currently admitted path was not in the snapshot | yes |
| `AdmissionChanged { path, expected_admitted, actual_admitted }` | admission flipped for a path present in both | yes |

Scope of the comparison: only entries that were admitted when the snapshot was captured are checked for change/removal, and only currently admitted unknown paths count as additions. This keeps a file that was already classified `Oversized` or `Binary` out of the failure path.

`IndexingCoordinator::run_indexing` refuses the candidate on any inconsistency: the session becomes `Failed` with `Snapshot verification failed: workspace changed during indexing` and the run returns `Err`, so no snapshot id is published for a mutated workspace.

Issue coverage is now direct: `domain/architecture/snapshot.rs` has seven tests — `test_verify_reports_file_added`, `test_verify_reports_file_removed`, `test_verify_reports_content_changed`, `test_verify_reports_size_changed`, `test_verify_reports_admission_changed`, `test_verify_consistent_inventory_has_no_issues` and `test_snapshot_identity_ignores_created_at`. What is still not covered is the end-to-end failure path: no test mutates a workspace while `IndexingCoordinator::run_indexing` runs and asserts the `Failed` session and the absent `snapshot_id`.

Remaining known gap: the effective configuration is still not re-evaluated during verification. `SourceSnapshot::verify` carries the placeholder `// This would require passing current config hash - simplified here` and takes no current config hash, so a config change during a run is not detected even though `config_hash` participates in `SnapshotId`. Cache/snapshot invalidation on configuration change is owned by Phase 7 (see [ROADMAP](../ROADMAP.md#10-phase-7--persistence-and-incremental-indexing)).

Warning identity is no longer a gap. `WarningId::from_content` (`domain/architecture/identifiers.rs`) encodes only the warning code token, workspace-relative path, source location, subject and message as length-prefixed parts under `IDENTITY_SCHEME_VERSION`; there is no timestamp or counter, so the same diagnostic sorts to the same place on every run.

