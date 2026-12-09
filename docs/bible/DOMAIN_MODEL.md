# Domain Model — architecture-ide

> **Historical document for its file paths and symbol names; §1–§10 remain the target
> contract.** §11 places the implemented code in `src-tauri/src/domain/` and §11.2 names
> `WarningId::from_content` in `domain/architecture/identifiers.rs`. Neither path exists:
> the domain is the `architecture-domain` crate (`crates/architecture-domain/src/`), and
> identity derivation is owned by `architecture-ir` (DR-004) — the functions are
> `node_id`, `edge_id`, `snapshot_id` and `warning_id` in
> `crates/architecture-ir/src/identity.rs:122,175,247,303`, and the domain identifiers
> are opaque newtypes built through `from_bytes`
> (`crates/architecture-domain/src/architecture/identifiers.rs:201-215` for `NodeId`,
> `:303-310` for `SnapshotId`). `SnapshotId::from_manifest` no longer exists. §11 also
> describes `ManifestAdapter` as a domain trait; DR-002 moved it out of the domain on
> 2026-12-08. The port is `architecture_application::ports::ManifestAdapter`
> (`crates/architecture-application/src/ports.rs:221`), the four adapters that implement
> it and the `ManifestRegistry` that holds them
> (`crates/architecture-infrastructure/src/manifest.rs:436`) live in infrastructure, and
> the domain keeps only the project, package and manifest values they return.
>
> Superseded for those paths and symbols by ADR-031 (whose supporting decision 1 carries
> DR-004) and `docs/rfc/RFC-002-canonical-ir.md` §7.2; the model in §1–§10 is unchanged and
> still authoritative. The body is kept unedited.

## 1. Core rule

The canonical domain model is independent of Tree-sitter, Tauri, React Flow, SQLite and any particular renderer. It records structural facts about a workspace. Parsing libraries and manifest adapters produce evidence; extractors map that evidence into domain entities and relationships.

Do not expose Tree-sitter `Node`, `Tree`, `Language`, parser-specific query captures, React Flow nodes/edges or SQLite row types as public domain types or IPC DTOs.

## 2. Identity and containment

### 2.1 Workspace, project and package

- **Workspace:** selected filesystem root opened as one UI tab and one indexing scope.
- **Project:** independently recognized or inferred software project within a workspace.
- **Package:** language/package-manager distribution unit, such as a Cargo package or JS package.
- **Directory:** physical filesystem directory.
- **File:** physical filesystem file admitted by indexing rules.
- **Module:** logical unit recognized by a language adapter. It may map to one file, multiple files or a declared module boundary depending on the language.
- **ExternalDependency:** external package/dependency identified through a supported manifest or resolved import.
- **Symbol:** declaration-level entity reserved for Symbol Architecture (future view): class, struct, trait, interface, function, method, variable, etc.

A workspace may contain zero, one or many projects. A project may contain zero, one or many packages. A source workspace without a recognized manifest remains a valid workspace and can contain an inferred project.

### 2.2 Node kinds by abstraction level

| Node kind | Primary representation | MVP status |
|---|---|---|
| Workspace | Root/scope container | MVP orchestration and projection context; optional canvas root. |
| Project | Project Architecture | MVP |
| Package | Project Architecture / Logical | MVP for recognized manifests/workspaces |
| Directory | Physical Module Architecture | MVP |
| File | Physical Module Architecture | MVP |
| Module | Logical Module Architecture | MVP |
| ExternalDependency | Logical Project/Module Architecture where evidence supports it | MVP for recognized dependencies |
| Symbol | Symbol Architecture | Reserved; not rendered in MVP |

A manifest is evidence/configuration, not automatically a visual node. A package node is created only when a manifest adapter can identify a package or workspace unit.

## 3. Relationships

Relationships are directed and typed. Their direction must be documented per edge kind and remain consistent in all projections.

| Relationship | Direction | Meaning | MVP |
|---|---|---|---|
| `Contains` | container → contained element | Physical or logical hierarchy | Yes |
| `Imports` | importing module/file → imported module/file/package | A source-level import/re-export/reference recognized by an adapter | Yes |
| `DependsOn` | consumer project/package/module → provider package/module | Normalized dependency relation supported by source or manifest evidence | Yes, for resolvable cases |
| `Calls` | caller symbol → callee symbol | Call relationship | Future |
| `Implements` | implementing type → implemented interface/trait | Type-level implementation | Future |
| `Extends` | derived type → base type | Inheritance/extension relationship | Future |

`Imports` and `DependsOn` are not interchangeable. An import is source evidence; `DependsOn` is a normalized architectural dependency. A package manifest dependency can produce `DependsOn` even when there is no source import in the indexed files. A source import may be unresolved and therefore must not produce a confirmed resolved dependency edge.

The MVP may render both edge kinds as appropriate, but must make their provenance and semantics inspectable.

## 4. Canonical identifiers

IDs must be deterministic and independent of memory address, traversal order, random UUID generation and current line number.

Recommended readable identity inputs:

- Workspace: normalized canonical root identity (path identity stored separately from portable exports where necessary).
- Project/package: normalized workspace-relative manifest path plus package identity.
- Directory: normalized workspace-relative path.
- File: normalized workspace-relative path.
- Module: language identifier plus language-qualified module path and stable owning project/package context.
- External dependency: ecosystem/registry namespace plus normalized package name and version/range identity where appropriate.
- Symbol (future): file/module identity plus fully qualified declaration identity; source range is evidence, not the sole identity.

A deterministic digest (for example BLAKE3 over a versioned canonical identity string) can be used as the internal ID. Keep the identity scheme versioned. Readable path-based IDs are useful for diagnostics but must not be allowed to collide across workspaces or package boundaries.

**MVP rename behavior:** when a file/module path changes, its path-derived ID may change. Do not claim reliable persistent identity across arbitrary renames. A later rename/move correlation service may provide continuity as a separate, explicitly uncertain mapping.

## 5. Node model

Conceptual model (not final Rust syntax):

```rust
struct ArchitectureNode {
    id: NodeId,
    kind: NodeKind,
    name: String,
    qualified_name: Option<String>,
    workspace_id: WorkspaceId,
    project_id: Option<ProjectId>,
    package_id: Option<PackageId>,
    parent_id: Option<NodeId>,
    source_location: Option<SourceLocation>,
    provenance: Vec<EvidenceRef>,
    attributes: NodeAttributes,
}
```

Attributes must be typed or namespaced. Avoid an unbounded generic JSON object as the canonical representation. Language-specific metadata may be namespaced and optional; unknown metadata must not be required by renderers.

## 6. Edge model and evidence

Conceptual model:

```rust
struct ArchitectureEdge {
    id: EdgeId,
    source: NodeId,
    target: NodeId,
    kind: EdgeKind,
    resolution: ResolutionStatus,
    evidence_kind: EvidenceKind,
    source_location: Option<SourceLocation>,
    provenance: Vec<EvidenceRef>,
}
```

`SourceLocation` stores workspace-relative file path and start/end line/column. Coordinates use a documented zero- or one-based convention; choose one and test serialization consistently. User-facing display can convert to editor-style one-based positions if necessary.

Evidence kinds:

- `Syntax`: declaration/import parsed from source.
- `Manifest`: package/workspace dependency or declaration from a recognized manifest.
- `Configuration`: alias/path/resolution rule from supported project configuration.
- `Semantic`: future language-service/compiler-backed evidence.

Resolution statuses:

- `Resolved`: target is mapped to a known internal node.
- `External`: target is mapped to a known external package/dependency.
- `Unresolved`: source reference exists, but target cannot be determined.
- `Ambiguous`: multiple candidate targets remain.
- `Unsupported`: the syntax/resolution mechanism is known to be outside the adapter's capability.

Do not attach numeric confidence scores unless a future algorithm defines calibrated semantics for them. A categorical status and concrete evidence are more honest.

## 7. Warnings and unresolved references

Unresolved imports are not silently dropped and are not converted into invented edges. They create structured `AnalysisWarning` records:

```rust
struct AnalysisWarning {
    id: WarningId,
    code: WarningCode,
    severity: Severity,
    workspace_id: WorkspaceId,
    project_id: Option<ProjectId>,
    file_path: Option<RelativePath>,
    source_location: Option<SourceLocation>,
    subject: String,
    message: String,
    adapter_id: Option<LanguageId>,
    evidence: Vec<EvidenceRef>,
}
```

Warnings should support stable machine-readable codes, localized UI messages and evidence navigation. Do not use message text as a stable identifier.

At minimum, distinguish unresolved, ambiguous, unsupported, malformed source, excluded scope, manifest conflict, snapshot invalidation and resource-limit warnings.

## 8. Physical and logical models

Physical and logical are separate graph projections over the same workspace data:

- Physical model is based on filesystem containment: workspace → directories → files.
- Logical model is based on recognized projects, packages and language modules, plus their imports/dependencies.
- A file can provide evidence for one or more logical modules.
- A package/module can map to multiple physical files/directories.
- Do not force a one-to-one mapping between physical and logical nodes.

The graph projection layer maps canonical nodes/edges to the selected `viewpoint + abstraction` and may aggregate lower-level elements. Aggregation must preserve the meaning and provenance of represented relations.

## 9. Future domain extensions

Reserve/document, but do not implement in the MVP:

- Symbol nodes and declaration scopes.
- Calls, Implements and Extends edges.
- Type/reference resolution.
- Runtime/deployment components if a reliable evidence source is later defined.
- Architecture constraints/rules and violations.
- User-authored architecture intent and comparison against source-derived architecture.
- Plugin-provided node/edge kinds through a versioned extension contract.

## 10. Serialization and versioning

- Domain structs are strongly typed and derive Serde traits where needed.
- IPC DTOs are explicit compatibility types, not direct aliases of internal structs by default.
- Persisted graph snapshots include schema/model version and analyzer metadata.
- Schema migrations must be explicit and tested.
- Canonical graph serialization must define stable ordering for nodes, edges, warnings and nested collections before hashing or golden comparison.

## 11. Phase 1 implemented contracts

These are the parts of the model that exist in code after Phase 1 (`src-tauri/src/domain/`). Sections 1–10 remain the target contract; where the implementation is narrower, the gap is named here and listed in the [Phase 1 Implementation Report](PHASE-01-IMPLEMENTATION-REPORT.md#15-remaining-limitations).

### 11.1 `FileClassification`

`domain::workspace::FileClassification` is the classification attached to every discovered entry and folded into snapshot identity. It is `#[repr(u8)]` so the discriminant can be hashed directly.

| Variant | Discriminant | Assigned when |
|---|---|---|
| `SourceCode` | 1 | extension is in the recognized source-extension list (`rs`, `ts`, `tsx`, `js`, `jsx`, `mjs`, `cjs`, `py`, `go`, `java`, `kt`, `scala`, `cpp`, `cc`, `cxx`, `c`, `h`, `hpp`, `cs`, `fs`, `vb`, `rb`, `php`, `swift`, `zig`) |
| `Manifest` | 2 | name is `Cargo.toml`, `package.json`, `pnpm-workspace.yaml`, `tsconfig.json` or a known lockfile |
| `ProjectConfiguration` | 3 | other `.toml`, `.json`, `.yaml`, `.yml` |
| `IgnoreConfiguration` | 4 | `.gitignore`, `.ignore`, `.archide.ignore` |
| `OtherText` | 5 | any other file whose bytes are valid UTF-8 |
| `Binary` | 6 | content is not valid UTF-8 |
| `Unsupported` | 7 | declared; never assigned in Phase 1 |
| `Oversized` | 8 | size exceeds `IndexingConfig::max_file_size`, checked before the content probe |
| `Unreadable` | 9 | metadata cannot be read (`walker::probe_entry`), the content probe read fails (`walker::classify_file`), or an admitted file fails the read/hash step (`indexing_coordinator::snapshot_entry`); the entry stays in the inventory with a reason |

Classification is not the same thing as admission: `walker` classifies, while `IndexingCoordinator` decides `admitted` (`SourceCode`, `Manifest`, `ProjectConfiguration`, `IgnoreConfiguration`, `OtherText` are admitted; `Oversized`, `Binary`, `Unsupported`, `Unreadable` are not).

### 11.2 Scoped identifiers

Identity strings are NUL-separated so that concatenation stays unambiguous, and `IDENTITY_SCHEME_VERSION` is hashed first wherever a digest is produced.

| Identifier | Construction |
|---|---|
| `WorkspaceId` | canonical filesystem path of the workspace root (`WorkspaceId::from_path`) |
| `ProjectId` | `workspace \0 relative_manifest_path` (`from_manifest_path`); the general constructor appends `#package_identity` when a package identity is supplied |
| `PackageId` | `project \0 ecosystem://name[@version]` |
| `NodeId` / `EdgeId` | BLAKE3 over scheme version + canonical identity material |
| `SessionId` | `sess-{start_nanos:x}-{counter:x}`, where the counter is a process-wide `AtomicU64`; transient, not a structural identity |
| `SnapshotId` | BLAKE3 over the snapshot manifest — see [Determinism & Source Snapshots](DETERMINISM_AND_SNAPSHOTS.md#10-phase-1-snapshot-identity-and-verification) |

Project and package identity are scoped by their container, so the same relative manifest path or the same package name in two different workspaces or projects produces different IDs. This is what keeps concurrent workspace sessions from colliding in shared maps.

`WarningId` is the canonical content encoding, not a digest and not a clock value: `WarningId::from_content` in `domain/architecture/identifiers.rs` builds `v{IDENTITY_SCHEME_VERSION}` followed by five length-prefixed parts — the stable warning-code token, the workspace-relative file path (empty when absent), the source location as `line:column` (empty when absent), the subject and the message. It is the single construction path (`WarningId::new`, which embedded a wall-clock timestamp, was deleted with zero call sites). No timestamp, counter, traversal order or memory address is an input, so two runs that produce the same diagnostic produce the same identity, and `WarningCollection` sorts by that identity before canonical serialization, satisfying §10. `AnalysisWarning` recomputes the identity whenever its content changes (`with_file_path`, `with_source_location`), so `id` never names stale content. The encoding is pinned by `test_warning_identity_is_the_canonical_content_encoding`, determinism by `test_warning_identity_is_deterministic_from_content`, input coverage by `test_warning_identity_covers_code_path_location_and_message`, versioning by `test_warning_identity_is_versioned` (all in `domain/architecture/warnings.rs`), and end-to-end stability by `test_session_warnings_carry_deterministic_ids` in `infrastructure/indexing_coordinator_tests.rs`.

### 11.3 `Project.workspace_root_path`

`Project` carries workspace-relative `manifest_path` and `root_path`, plus `workspace_root_path`, the absolute workspace root as a string. `ManifestAdapter::extract_packages` and `extract_dependencies` receive only a `&Project`, so without the absolute root an adapter could not re-read its own manifest after `detect_projects`. The field is not part of project identity and adapters do not use it to derive paths that leave the workspace.

### 11.4 `SnapshotFileEntry`

| Field | Meaning | In snapshot identity |
|---|---|---|
| `path` | workspace-relative path | yes |
| `content_hash` | BLAKE3 of the exact bytes read | yes |
| `size` | byte length at read time | no |
| `modified` | last-modified timestamp | no |
| `language` | detected language, unused in Phase 1 | no |
| `parsed` | whether the file was admitted for later parsing | no |
| `classification` | `FileClassification` | yes (discriminant) |
| `admitted` | whether policy admitted the file | yes |
| `skip_reason` | structured reason when the file was skipped or could not be hashed | no |

A non-admitted or unreadable entry keeps `content_hash = [0u8; 32]` as an explicit placeholder; that value is never presented as a verified hash and is only meaningful together with `admitted = false` and `skip_reason`.

`SourceSnapshot` additionally carries `adapter_versions`, `analyzer_version`, `config_hash`, `schema_version`/`snapshot_version` and the `total_files`/`parsed_files`/`skipped_files`/`admitted_files` counters derived from the inventory.

