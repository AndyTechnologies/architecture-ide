# RFC-002 — Canonical IR

## 1. Metadata

| Field | Value |
| --- | --- |
| Id | RFC-002 |
| Title | Canonical IR — the semantic fact model |
| Status | **Proposed.** Does not authorize implementation. Approval requested in §14.4. |
| Date | 2026-12-06 |
| Reference commit | `33bb4eb` (`main` = `origin/main` = `33bb4eb5b096559fbe32ae9da93c85b2479292ac`) |
| Branch | `refactor/layered-grpc` (created from `33bb4eb`, in sync with `origin/main`) |
| Baseline evidence | `docs/rfc/rfc-002/BASELINE-TEST-RUN.md` — 119 Rust tests, 26 frontend tests, six exit codes `0` |
| Owner | RFC-002. Ownership boundaries: `docs/rfc/RFC-SERIES-MAP.md` §3 |
| Series position | first document of the analysis series; blocks RFC-003 and RFC-004, constrains RFC-005 |
| Relations to RFC-001 | consumes without re-deriving: D1, D2/D2b, D12, S1–S12 — except P1 and S4, which DR-002 superseded (amended in place 2026-12-06). Conflicts named and resolved in §14.2/§14.3. |
| Relations to ADR-030..034 | ADR-030 (graph value object + repository) constrains §8.9; ADR-031 (layered crates) constrains §7.2; ADR-032/033/034 (transport, WebView, server) are not touched and are cited only where the IR crosses the wire |
| F0.2 ids used | `C1`, `C5`, `C6`, `C7`, `H12`, `H19` — referenced, never renumbered |
| Decision requests | DR-001, DR-002 and DR-003 were resolved by the owner on 2026-12-06 (§14.3); their consequences are applied across RFC-001, ADR-030, ADR-031 and F0.2 and recorded in `odd/tasks/refactor-grpc-and-layering.md` log entry L7. `architecture-domain` ends with zero workspace dependencies. **Amended 2026-12-06 by log entry L8:** DR-004 resolved the third-party crate question in favour of the strict option — `serde` with `derive` is the only crate `architecture-domain` may use; `blake3` and `hex` change owner to `architecture-ir`. Domain still ends with zero **workspace** dependencies. **Amended 2026-12-06 by log entry L9:** DR-005 resolved the last open question — what replaces `serde_json` inside Domain — in favour of a domain-owned typed metadata model, `MetadataMap` over `BTreeMap<String, MetadataValue>` with a `METADATA_SCHEMA_VERSION` constant, so `architecture-domain` compiles with `serde` alone and JSON conversion moves to `architecture-models`. |
| In scope | fact shape, entity/symbol/component, relations, provenance, derived relations, versioning, identity, IR↔Domain and IR↔architecture-model boundaries, fate of existing domain types |
| Out of scope | parsing libraries (RFC-003), rule engine and query backend (RFC-004), projection APIs and scalability (RFC-005), transport and refactor schedule (RFC-001, F0.2) |

## 2. Executive summary

The repository already has an architectural model — `ArchitectureNode`, `ArchitectureEdge`, `ArchitectureGraph` and a content-addressed identity scheme (`domain/architecture/identifiers.rs`) — but **no canonical IR**: no fact model underneath those types. Every needed fact is either missing, fused into a coarse enum, or asserted without a traceable derivation.

This RFC proposes exactly one canonical source: an IR of atomic, typed, immutable facts, each with a content-derived identity and at least one evidence record, plus a strictly separated section of rebuildable derived relations. Graph analysis, `ArchitectureGraph` and projections become derived consumers with no private copy of the facts.

The decisions: define a fact (§8.1), split entity/symbol/component (§8.2), close a 13-relation core with a namespaced extension path (§8.3), require producer and rule versions plus an extracted-versus-derived marker in provenance (§8.4), make derived relations records rather than facts (§8.5), version schema/identity/extractors/rules together (§8.6), extend the existing identity scheme (§8.7), fence Domain (§8.8), demote `ArchitectureGraph` to derived while keeping it a value object (§8.9), and migrate without a second writer (§13).

Dependency answer: **no new external crate** (§9). Three conflicts were recorded (§14.2) and the owner resolved all three on 2026-12-06 (§14.3): **DR-001 → option O2, answered NO** — `architecture-domain` depends on no crate outside itself, there is no domain → IR edge, `architecture-ir` stays a leaf consumed by models, application and infrastructure, and the IR → `ArchitectureGraph` assembly lives in Application; **DR-002 → option (a)** — C6 is adopted and supersedes RFC-001 P1/S4 and ADR-031, so `ManifestAdapter`/`ManifestRegistry` leave Domain, the discovery and interpretation port lives in `architecture-application::ports` split into smaller capabilities, concrete implementations live in Infrastructure, and Domain keeps only the pure models of projects, packages and manifests; **DR-003 → option (a)** — the IR is the single canonical source of information and `ArchitectureGraph` is a canonical **encoding** derived from the IR for snapshot and transfer, never the source of truth.

**Amended 2026-12-06 by log entry L8 (DR-004).** The owner answered the third-party crate question in the strict direction: `architecture-domain` may not depend on any crate outside itself, and the single exception is `serde` with `derive`, justified because the domain value objects need a stable canonical encoding and removing it would force every consumer to reimplement that encoding. Consequently the identity derivation leaves Domain for `architecture-ir` (`NodeId::from_canonical_identity`, `EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content`), identifiers stay as opaque newtypes with a hand-written lowercase hex codec, and `chrono` disappears from Domain in favour of a `Timestamp(u64)` epoch-millisecond newtype supplied by the caller. Domain gains no external dependency and the workspace gains no crate: `blake3` and `hex` migrate from domain to IR (§7.2, §8.7, §14.1 D-IR-14, §14.3 DR-004).

**Amended 2026-12-06 by log entry L9 (DR-005).** The last open question — what replaces `serde_json` inside Domain — is answered with a domain-owned typed metadata model rather than with a second exception. The four Domain sites (`node.rs:221` `NodeAttributes.extra`, `session.rs:104` `language_config`, `warnings.rs:142` and `237` `AnalysisWarning`/`with_context`, all four `HashMap<String, serde_json::Value>`) become `MetadataMap`, a `BTreeMap<String, MetadataValue>` over a closed `MetadataValue` enum — `String`, `Int`, `Float`, `Bool`, `List`, `Nested` and an explicit `Null` — stamped with a `METADATA_SCHEMA_VERSION` constant. `BTreeMap` supplies the deterministic key ordering NFR-IR-001 requires and a `HashMap` cannot provide; floats are finite-only, so a canonical encoding can never contain `NaN` or an infinity; and conversion to and from `serde_json::Value` moves to `architecture-models`, which may use `serde_json` and already depends on Domain, so transport never sees domain metadata directly. This closes **both halves** of the problem at once: the external crate leaves Domain *and* the non-deterministic ordering leaves with it, which a wrapper over a `HashMap` would not have achieved. `architecture-domain` therefore compiles with `serde` and nothing else (§7.2, §8.11, §8.12, §14.1 D-IR-15, §14.3 DR-005).

## 3. Current state: verified versus documented

### 3.1 Verified in the repository at `33bb4eb`

| Area | Verified fact | Evidence |
| --- | --- | --- |
| Scale and workspace | 8 842 Rust lines, 119 real tests, 1 089 TS/TSX lines, 26 frontend tests; no root `Cargo.toml`, `crates/`, `apps/`, `proto/`, `rust-toolchain.toml`, no CI; `src-tauri` is a standalone package | `docs/rfc/rfc-002/BASELINE-TEST-RUN.md`; `docs/rfc/f0.2/BASELINE-AUDIT.md` §3; log line `root Cargo.toml: absent` |
| Domain size | 2 855 lines in 11 files (`mod` 32, `project` 303, `workspace` 153, `graph` 265, `edge` 197, `session` 249, `snapshot` 468, `node` 333, `identifiers` 379, `warnings` 442, `architecture/mod` 34) | `domain/` |
| Vocabulary | `NodeKind` 8 variants (Workspace, Project, Package, Directory, File, Module, ExternalDependency, Symbol; helpers 26/39/51); `AbstractionLevel` 4; `Viewpoint` 2; `Projection` = pair; `EdgeKind` 6 (Contains, Imports, DependsOn, Calls, Implements, Extends); `ResolutionStatus` 5 | `node.rs:13-22`, `68-76`, `78-83`, `85-89`; `edge.rs:13-27`, `68-81` |
| Evidence | `EvidenceRef { kind, location, adapter_id, context }` with `adapter_id` at 188; `EvidenceKind` 4 (Syntax, Manifest, Configuration, Semantic); `SourceLocation` zero-based 5-field range | `node.rs:182-190`, `196-201`, `125` |
| Payloads | node: `id`, `kind`, `name`, `qualified_name`, `workspace_id`, `project_id`, `package_id`, `parent_id` (242), `source_location`, `provenance`, `attributes`; edge: `id` 94, `source`, `target`, `kind`, `resolution` 102, `evidence_kind` 104, `source_location`, `provenance` | `node.rs:226-250`; `edge.rs:92-107` |
| Language metadata | `NodeAttributes.language`/`.extension`/`.ecosystem` are `Option<String>`; `extra: HashMap<String, serde_json::Value>` is a flatten escape hatch | `node.rs:206-222` |
| Identity | `NodeId`/`EdgeId`/`SnapshotId` are 32-byte BLAKE3 digests; `IDENTITY_SCHEME_VERSION: u8 = 1`; `blake3` at 114/168/265/302; `hex` at 134/152/187/204/321 | `identifiers.rs:14` |
| Identity inputs | `NodeId` = kind + workspace + name + optional qualified name/project/package joined with `\|`, kind via `{:?}` (293); `EdgeId` = source + target + `format!("{:?}", kind).to_lowercase()` (121), `from_parts` 167 | `node.rs:293`; `edge.rs:121`; `identifiers.rs:167` |
| Identity lifetimes | `SnapshotId` (252) `from_manifest` (257) mixes workspace, sorted file entries with hashes/classification/admission, `config_hash`, `analyzer_version`, sorted `adapter_versions`, `schema_version`; `SessionId` (217) = process start time + atomic counter; `WarningId::from_content` (348) is the length-prefixed deterministic pattern | `identifiers.rs:252-296` |
| Graph-level versions | `schema_version: u32` (`CURRENT_SCHEMA_VERSION = 1`), `analyzer_version: String` | `graph.rs:17, 19, 33` |
| Graph storage | `nodes: BTreeMap` 22, `edges: BTreeMap` 24, serde-skipped `outgoing`/`incoming` 25/28 rebuilt by `rebuild_indices` 168; mutators `add_node` 54, `add_edge` 63; `verify` 188, `GraphVerification` 221 | `graph.rs:11-29` |
| Projection type | `GraphProjection { projection, nodes: Vec, edges: Vec }` materialised by cloning; selectors `nodes_for_projection` 108, `edges_for_projection` 116 | `graph.rs:241-265` |
| Session status | `IndexingStatus` 11 variants, 8 non-terminal: Pending, Discovering, Hashing, Parsing, Extracting, Resolving, BuildingGraph, Verifying, then Completed, Cancelled, Failed | `session.rs:13-35` |
| Session progress | `IndexingProgress` has `status`, `total_files`, `processed_files`, `current_file`, `message`, `eta`, `warning_count`, `error_count` — one file counter, no per-stage fields | `session.rs:56-73` |
| Statuses actually emitted | only `Discovering` (1504, 1514), `Hashing` (1543), `Verifying` (1601, 1624) plus terminal values; `Parsing`, `Extracting`, `Resolving`, `BuildingGraph` are declared and DTO-mapped (`models/mod.rs:242-252`) but set by no production code | `infrastructure/mod.rs` |
| Manifest port | `ManifestAdapter`, 5 methods: `id` 244, `manifest_patterns` 247, `detect_projects` 250, `extract_packages` 257, `extract_dependencies` 260; `ManifestRegistry` 267 | `domain/project/mod.rs:242` |
| Manifest implementations | 4 adapters: Cargo 411, Npm 549, Pnpm 661, TsConfig 747; registered by `register_default_adapters` 805 | `infrastructure/mod.rs` |
| Manifest models | `Project` 76, `Package` 152, `PackageDependency` 215, `DependencyKind` 232, `ProjectKind` 12 | `domain/project/mod.rs` |
| Infrastructure shape | one 2 116-line file, 8 inline submodules with `use super::*` globs (20, 60, 198, 217, 324, 408, 863, 1824), test modules 2109–2116 | RFC-001 H3 |

### 3.2 Documented but not verified by this RFC

| Claim | Status |
| --- | --- |
| "The product requires 13 relations", with the specific 7 beyond today's 6 | **User-supplied binding input** (F2 decision record). A product requirement, not a repository measurement; this RFC treats it as the target set and does not claim the repository proves it. |
| `tree-sitter`, `oxc`, `syn`, `petgraph`, `salsa`, rule engine as future dependencies | **NOT VERIFIED — deferred.** Parsers → RFC-003; graph/analysis backend and rule engine → RFC-004; incrementality split → RFC-004/RFC-005 per `RFC-SERIES-MAP.md` §7. |
| Accuracy of any per-language resolution claim | **DEFERRED to RFC-003** capability descriptors. |
| Scalability thresholds (fact counts, memory, latency) | **DEFERRED to RFC-005.** |
| That the 4 manifest adapters can be split with no behaviour change | **NOT VERIFIED.** See G-08 and §13 M4; requires a test pinning today's output first. |

### 3.3 Verified gaps against the target

| Target expectation | Present | Absent |
| --- | --- | --- |
| 13 product relations | 6 (`edge.rs:13-27`) | 7: `Declares`, `Composes`, `References`, `Creates`, `DelegatesTo`, `Emits`, `SubscribesTo` |
| Distinct architectural component | 8 node kinds incl. `Symbol` (`node.rs:13-22`) | no `Component` kind; every declaration collapses into `Symbol` |
| Provenance depth | `adapter_id: Option<String>` (`node.rs:188`) | adapter version, rule id/version, extracted-vs-derived marker, source fact ids, content hash |
| Derived-relation traceability | `provenance: Vec<EvidenceRef>` on edges (`edge.rs:107`) | any link from a derived edge to the facts and rule behind it |
| Versioning | graph `schema_version: u32`, `IDENTITY_SCHEME_VERSION: u8`, adapter versions inside `SnapshotId` | extractor version on fact identity; rule version anywhere |
| Canonical source | `ArchitectureGraph` materialised and mutable (`graph.rs:54, 63`) | no authority rule stating it is derived |

## 4. Problem statement

The product must answer "why does the system believe this architecture?". Today it cannot, for four structural reasons.

1. **The vocabulary is too small and too coarse.** 6 of 13 relations exist and every declaration becomes `Symbol`, so a manifest that *declares* a dependency, a component that *composes* two files, and an emitter/subscriber pair are inexpressible; consumers hide data in `NodeAttributes.extra` or drop it.
2. **Nothing carries the reason.** `EvidenceRef` records which adapter asserted something, not which version, which rule, or whether it was extracted or derived, so every consumer that must explain a relation (warning, detection result, viewer tooltip) re-derives the explanation and disagrees.
3. **There is no fact layer, so there is no single source of truth.** `ArchitectureGraph` is storage, mutation target, snapshot and transfer type at once (`graph.rs:11-29, 54, 63, 241`). F0.2 raised this as C1 and deferred it; left open, RFC-004 cannot own a query structure and RFC-005 cannot own a projection without duplicating facts.
4. **Versioning is fragmented.** Schema version only at graph level (`graph.rs:17`), identity scheme version only in identifiers (`identifiers.rs:14`), extractor versions only inside the snapshot identity (`identifiers.rs:257`) — so a re-extraction with a new extractor version produces the same `NodeId` for a changed fact, exactly the case where a cache, index or delta must be invalidated.

None of these is fixable downstream: RFC-003 can only emit what the vocabulary allows, RFC-004 can only derive what carries its inputs, RFC-005 can only project what is versioned consistently.

## 5. Functional requirements

Priority: **P0** = without it the IR is not canonical; **P1** = required for the series to
proceed; **P2** = hardening.

| Id | Description | Motivation | Priority | Acceptance criteria | Depends on |
| --- | --- | --- | --- | --- | --- |
| FR-IR-001 | A fact is an atomic, typed, immutable assertion scoped to one workspace and one snapshot; a correction is a new fact plus a supersession record. | Immutability is what makes derived data safe to discard and rebuild. | P0 | Recording the same fact twice yields one identical record; no API mutates a recorded fact. | — |
| FR-IR-002 | Entities, symbols and components are three distinct fact classes with distinct identity rules. | `NodeKind::Symbol` is a catch-all and no component exists (§3.3). | P0 | A fixture with a Rust module, a `fn` and a derived component yields one instance per class, and a class query returns exactly its members. | FR-IR-001 |
| FR-IR-003 | The relation core covers all 13 product relations in one closed enum, preserving the 6 existing names verbatim. | 7 relations are missing; renaming the others breaks every consumer and every identity. | P0 | All 13 kinds are constructible, round-trip canonically, and each has a documented direction contract; a golden fixture asserts the exact name set. | FR-IR-001 |
| FR-IR-004 | Extra relation kinds are namespaced extended kinds with a registered descriptor (direction, extensional or derived, owner document, version added). Core kinds can never be redefined as extended, or the reverse. | Extensibility is required, but unbounded strings destroy matching and analysis. | P0 | An extended kind without namespace or direction contract is rejected; a consumer that does not know a kind preserves it byte-identically. | FR-IR-003 |
| FR-IR-005 | Every fact carries at least one evidence record with evidence kind, location, producer id, producer version and mode (extracted, declared, inferred, derived). | `adapter_id` alone cannot invalidate a cache or explain a relation. | P0 | Zero-evidence facts and version-less evidence are rejected; changing only the producer version changes the document identity. | FR-IR-001 |
| FR-IR-006 | Evidence is bound to the exact analysed content by hash, not only to a path. | ROADMAP Phase 2 acceptance requires locations to map to the exact content hash analysed. | P0 | Editing a file without changing its path invalidates its evidence; stored evidence resolves to the hash it was recorded against. | FR-IR-005 |
| FR-IR-007 | Derived relations are recorded separately from facts, each naming rule id, rule version and the ids of the facts it came from. | Derived-relation traceability does not exist. | P0 | A derivation without input ids or without a rule version is rejected; deleting a derivation but not its facts is detected. | FR-IR-005 |
| FR-IR-008 | Derived relations are fully rebuildable and deterministic. | This is what prevents a second copy of the facts. | P0 | Build, discard, rebuild → byte-identical canonical serialization; identical result under shuffled insertion order. | FR-IR-007 |
| FR-IR-009 | Identity is content-derived, prefixed by the identity scheme version, and free of volatile inputs (line/column, clock, address, traversal or map order). | `NodeId`/`EdgeId`/`WarningId` already have these properties; the IR must not regress them. | P0 | Different orders produce identical ids; editing whitespace or inserting an unrelated line does not change a declaration's id. | FR-IR-001 |
| FR-IR-010 | The IR document carries a version tuple: schema version, identity scheme version, extractor set, rule set. | Version axes are fragmented across three files. | P0 | A document missing an axis is rejected; bumping one axis changes the document identity while fact ids stay stable. | FR-IR-005, FR-IR-009 |
| FR-IR-011 | The IR depends on no parser, grammar, graph-query or rule-engine library and on no workspace crate outside its identity foundation. | C7: the IR must not know how analysis is done. | P0 | Every forbidden-crate gate in §7.2 returns empty. | — |
| FR-IR-012 | The IR is language-neutral: no field names a grammar, syntax node type, query capture or language construct; language detail lives in namespaced attributes. | C7 requires independence from libraries and languages. | P0 | Grep of the IR source for grammar and library tokens returns no match; a language detail is expressible only via the attribute extension path. | FR-IR-004 |
| FR-IR-013 | Domain keeps project/package/manifest concepts and models; discovery and interpretation is an Application port implemented in Infrastructure. | C6 (binding user decision, adopted by DR-002). | P0 | Domain's manifest models are unchanged in meaning; the port lives in `architecture-application::ports`; `cargo tree -p architecture-domain --depth 1 -e normal` lists no workspace crate at all and Infrastructure implements the port. | §7.2 |
| FR-IR-014 | The IR contains no viewpoint, abstraction level, projection or layout input. | Keeping presentation out is what lets RFC-005 redesign projections. | P0 | Grep for `Viewpoint`, `AbstractionLevel`, `Projection`, layout tokens returns no match; the IR builds with those modules absent. | FR-IR-012 |
| FR-IR-015 | Unknown extended kinds and unknown attribute namespaces survive canonical round-trip unchanged. | Forward compatibility with RFC-003 and RFC-004 output. | P1 | A document with an unregistered kind and an unknown namespace parses, re-serializes and compares byte-for-byte. | FR-IR-004 |
| FR-IR-016 | Resolution is recorded per relation and is not an identity input: changing resolution preserves the id, changing kind does not. | `EdgeId` is derived from source/target/kind while `resolution` is a mutable field (`edge.rs:94, 102`); the invariant must be stated, not accidental. | P1 | Two relations differing only in resolution have equal ids; differing only in kind have different ids. | FR-IR-003, FR-IR-009 |
| FR-IR-017 | Canonical ordering and serialization are total and stable: equal contents ⇒ identical bytes, whatever the construction order. | Equivalence proofs, fixtures and delta comparison depend on it. | P0 | Shuffled construction and shuffled map iteration produce identical bytes; a checked-in golden document is compared by test. | FR-IR-008 |
| FR-IR-018 | Each fact records whether it was extracted, declared, inferred or derived; a derived fact is never a legal input to the extracted-fact path. | A consumer or cache must never confuse the two. | P1 | Presence asserted on every fact class; a derived fact is rejected by the extracted-fact writer. | FR-IR-005, FR-IR-007 |

**Amendment 2026-12-06 (DR-004, log entry L8).** FR-IR-009 keeps its acceptance criteria unchanged, but the derivation it depends on is not a Domain concern any more: the id **types** stay in `architecture-domain` while the functions that compute them move to `architecture-ir` with the identity module that owns them, and they take their own canonical input structs instead of Domain types, built by the Application mapper. FR-IR-013's criterion `cargo tree -p architecture-domain --depth 1 -e normal` is tightened by D-IR-14: the output must list `serde` and no other third-party crate.

**Amendment 2026-12-06 (DR-005, log entry L9).** FR-IR-012's "language detail lives in namespaced attributes" and FR-IR-015's "unknown attribute namespaces survive canonical round-trip" are met by the typed metadata model of §8.12 rather than by a JSON map. The namespaced values are `MetadataValue` variants inside `MetadataMap`; the total ordering that makes FR-IR-015's byte-for-byte comparison meaningful is `BTreeMap`'s; and the version that keeps an unknown namespace readable across a shape change is `METADATA_SCHEMA_VERSION`. FR-IR-013's tightened criterion becomes literal rather than aspirational: `serde_json` is no longer a crate Domain forbids while still importing, it is a crate Domain no longer names at all.

## 6. Non-functional requirements

| Id | Requirement | Acceptance criteria |
| --- | --- | --- |
| NFR-IR-001 | **Determinism** — same facts, same document and ids, across runs, machines, thread counts and insertion orders. | Shuffle-order and repeated-run equality tests (§8.6, §8.7). |
| NFR-IR-002 | **Reproducibility** — document plus version tuple identifies the exact analysis; equal bytes imply equal provenance. | Document identity includes four axes; a differing extractor version yields a differing identity. |
| NFR-IR-003 | **Versioning discipline** — every shape change is additive or major and recorded with the version that introduced it; identity algorithm changes bump the identity scheme version. | A schema test fails when a field is removed without a major bump; the registry records the version of each kind. |
| NFR-IR-004 | **Extensibility** — new kinds and attributes add without editing existing kinds and without breaking unknown-kind round-trip. | FR-IR-004 and FR-IR-015 tests. |
| NFR-IR-005 | **Language independence** — adding a language adds facts, never IR types. | FR-IR-012 gate; a second-language fixture produces the same classes and kinds as the first. |
| NFR-IR-006 | **Dependency isolation** — the crate's dependency table is enforced by a command, not by review. | The §7.2 gates pass for every forbidden crate. |
| NFR-IR-007 | **Testability** — every requirement is provable with a deterministic test and a checked-in golden document; no network, clock or machine dependency. | Suite runs from a temp directory, creates no repository state, passes twice unchanged. |

**Amendment 2026-12-06 (DR-004, log entry L8).** NFR-IR-001 gains a determinism source this RFC did not claim before: `Workspace::new()` reads the wall clock inside Domain (`domain/workspace/mod.rs:144`, `created_at: chrono::Utc::now()`), so Domain construction is not a pure function of its inputs. With `chrono` removed from Domain and `created_at`/`last_indexed_at` (`workspace/mod.rs:39, 41`) replaced by a `Timestamp(u64)` epoch-millisecond newtype supplied by the caller, Domain becomes deterministic, which is what the IR determinism contract requires. NFR-IR-006 is enforced over third-party crates as well: Domain's dependency table contains exactly one entry, `serde`.

**Amendment 2026-12-06 (DR-005, log entry L9).** Three non-functional requirements gain the mechanism that enforces them, specified in §8.12. NFR-IR-001's determinism contract names its ordering source: metadata keys iterate in `BTreeMap` order, so equal metadata ⇒ identical bytes, which `HashMap<String, serde_json::Value>` could not guarantee; its value domain is additionally closed against non-finite floats, so a canonical encoding can never contain `NaN` or an infinity. NFR-IR-004's extensibility runs through the same closed enum plus `METADATA_SCHEMA_VERSION`, so an unknown namespace is carried as a preserved `String`/`Nested` value instead of being re-parsed. NFR-IR-006's dependency command is now satisfiable with no residual mention of `serde_json` anywhere in Domain.

## 7. Target architecture

### 7.1 The four concepts, kept distinct

| Concept | Question | Authority | Owner |
| --- | --- | --- | --- |
| **Canonical IR** | What is true about this workspace, and why? | the **only** source of facts | RFC-002 |
| **Graph Analysis** | How do I query and traverse those facts efficiently? | derived structure, no facts of its own | RFC-004 |
| **ArchitectureGraph** | What does the rest of the system consume as "the architecture"? | derived, materialised, read-only assembly | RFC-002 defines the boundary; RFC-005 owns projections |
| **Projections** | How is it shown, at which level and viewpoint? | derived views, rebuildable at any time | RFC-005 |

Two rules make "exactly one canonical source" enforceable rather than aspirational. **Single-writer rule:** only the IR records facts; Graph Analysis, `ArchitectureGraph` and Projections are built from IR contents and hold no independently mutable fact, so deleting a cache loses no information. **No-fork rule:** no field in the IR may be re-declared as an independently written field downstream — a downstream field is either a copy produced by one derivation function or it does not exist.

### 7.2 Crate edge table with `architecture-ir`

The F0.2 table (RFC-001 §6.2, `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3) stands unchanged
except for the rows this RFC adds. Additions are marked **NEW**; the
`architecture-domain` row is marked **UNCHANGED** because DR-001 option O2 adds no
edge to it.

| Crate | May depend on | Must never depend on |
| --- | --- | --- |
| `architecture-ir` **NEW** | *(no workspace crate; only `serde`, `blake3`, `hex`, `thiserror`)* — **amended 2026-12-06 by DR-004 (log entry L8):** `blake3` and `hex` arrive here by transfer from `architecture-domain`, together with the identity module and its four derivation functions; the crate's dependency budget is unchanged, so no crate is added to the workspace. It stays a leaf with exactly three workspace consumers (models, application, infrastructure) | `architecture-domain`, `-models`, `-application`, `-infrastructure`, `-transport-grpc`, `apps/desktop`, `tauri`, `petgraph`, `tonic`, `prost`, `rayon`, `ron`, `tree-sitter` (any grammar or wrapper), `oxc`, `syn`, any rule engine |
| `architecture-domain` **UNCHANGED** | *(no workspace crate — DR-001 option O2, 2026-12-06: no domain → IR edge)* — **amended 2026-12-06 by DR-004 (log entry L8):** `serde` with `derive` only. It is the single permitted third-party crate, and `blake3`, `hex` and `chrono` leave Domain (see the third-party crate rule below) | `architecture-ir`, models, application, infrastructure, transport, desktop, `tauri`, `petgraph`, `tonic`, `prost`, `rayon`, `ron`, any parser |
| `architecture-models` | `architecture-ir`, `architecture-domain` (**NEW edge to IR** if a DTO exposes an IR fact) — **amended 2026-12-06 by DR-005 (log entry L9):** third-party `serde_json` is permitted here for the `MetadataValue` ↔ `serde_json::Value` conversion, so this row is the conversion boundary and no `serde_json` type crosses into Domain | application, infrastructure |
| `architecture-application` **CHANGED** | `architecture-ir`, `architecture-domain`, `architecture-models` (and owns the IR → `ArchitectureGraph` assembler, DR-001 option O2) | infrastructure, transport, `tauri`, `petgraph`, `tonic`, `prost`, `rayon`, any parser or rule engine |
| `architecture-infrastructure` | `architecture-ir`, `architecture-domain`, `architecture-application` | transport, `tauri` |
| `architecture-transport-grpc` | `architecture-application`, `architecture-models` (**not** IR — the wire is a DTO concern) | infrastructure, domain, IR, `tauri` |
| `apps/desktop` (host) | all of the above | — (only crate allowed to depend on `tauri`) |

Verification commands (exact; expected empty):

```text
cargo tree -p architecture-ir --depth 1 -e normal            # only serde, blake3, hex, thiserror
cargo tree -p architecture-ir -i tree-sitter                  # empty
cargo tree -p architecture-ir -i petgraph                     # empty
cargo tree -p architecture-ir -i tauri                        # empty
cargo tree -p architecture-domain --depth 1 -e normal        # no workspace crate at all (DR-001 option O2)
cargo tree -p architecture-application --depth 1 -e normal    # must not list architecture-infrastructure
grep -rn "Viewpoint\|AbstractionLevel\|Projection\|Layout" crates/architecture-ir/src   # empty (FR-IR-014)
grep -rln "tree_sitter\|oxc\|syn::\|petgraph" crates/architecture-ir/src                 # empty (FR-IR-011)
```

Why the IR is a leaf: it is the one crate every layer above may consume, so any dependency it gains is paid by all of them. A parser edge would make RFC-003's library choice irreversible, a graph edge would make RFC-004's backend irreversible, and a rule-engine edge would make RFC-004's engine irreversible for storage — the IR is the one place where the answer to "which library?" is always "none".

The IR is deliberately **not** a `architecture-domain` dependency. DR-001 was answered **NO** (option O2) on 2026-12-06: Domain depends on no crate outside itself, so no domain → IR edge exists, `architecture-ir` remains a leaf with exactly three workspace consumers (models, application, infrastructure), and the assembler that turns IR facts into the derived `ArchitectureGraph` lives in Application, which may depend on both (§14.2 CF-01, §14.3 DR-001). Domain's row is therefore the F0.2 row, unchanged in its workspace edges.

**Third-party crate rule, decided 2026-12-06 (DR-004, log entry L8).** Domain may depend on no crate outside itself except `serde` with `derive`, and that exception exists for exactly one reason: the domain value objects need a stable canonical encoding, and removing `serde` would force every consumer — models, application, infrastructure, transport and every test — to reimplement that encoding. The rule is stated with counts rather than adjectives, verified in the repository at `33bb4eb`:

| Crate | Uses in `architecture-domain` | Where | Fate |
| --- | --- | --- | --- |
| `blake3` | 4 | `domain/architecture/identifiers.rs` only: `use blake3::Hasher` at 114, 168, 265, 302 | **migrates to `architecture-ir`** with the derivation functions |
| `hex` | 22 occurrences, of which 12 are `hex::` call sites | `domain/architecture/identifiers.rs` only, at 134, 139, 150, 152, 154, 187, 191, 202, 204, 206, 321, 325 (`hex`, `short_hex`, `Display`, `FromStr`) | **migrates to `architecture-ir`**, partly replaced by the hand-written codec (§8.7) |
| `chrono` | 3 | `domain/workspace/mod.rs`: `created_at` 39, `last_indexed_at` 41, `Utc::now()` 144 | **removed**; replaced by `Timestamp(u64)` (§8.11) |
| `serde` | 36 | 9 files: `architecture/{edge,graph,identifiers,node,session,snapshot,warnings}.rs`, `project/mod.rs`, `workspace/mod.rs` | **stays** — the recorded exception |
| `serde_json` | 4 | `node.rs:221` (`NodeAttributes.extra`), `session.rs:104` (`language_config`), `warnings.rs:142` (`AnalysisWarning.context`) and `warnings.rs:237` (`AnalysisWarning::with_context`); all four are `HashMap<String, serde_json::Value>` | **retired 2026-12-06 (DR-005, log entry L9): 0 uses in Domain.** All four sites become the domain-owned `MetadataMap`/`MetadataValue` model of §8.12; conversion to and from `serde_json::Value` moves to `architecture-models` |

The four derivation functions this decision moves are `NodeId::from_canonical_identity` (114/118), `EdgeId::from_parts` (168/174), `SnapshotId::from_manifest` (265/291) and `WarningId::from_content` (348). `WarningId::from_content` derives its id from a length-prefixed canonical string rather than a digest, so it moves with the module but drags no hashing crate. The fourth `blake3` site (302/312) is the deprecated legacy `SnapshotId::from_parts`, whose doc-comment already announces its removal (`identifiers.rs:297`, `#[deprecated]`): under the strict rule that path cannot stay in Domain, so it is deleted with the deprecated path rather than migrated.

The derivation functions move with the identity module and take their own canonical input structs rather than Domain types; the Application mapper builds those inputs from Domain values. Consequence, stated explicitly because it is the reason the edge table still has one row fewer than the crate count: `architecture-ir` does not depend on `architecture-domain` and `architecture-domain` does not depend on `architecture-ir`, so this decision adds **zero** edges between them.

Domain's gate is therefore narrower than the F0.2 wording: `cargo tree -p architecture-domain --depth 1 -e normal` must list exactly one entry, `serde`, and no workspace crate. The `serde_json` escape hatches this RFC retires are counted where they live: `node.rs:221` (`extra`), `session.rs:104` (`language_config`) and `warnings.rs:142, 237` (`context`). They are a consequence of the strict rule, not a second exception — §8.11 already assigns `extra` to the IR's typed plus namespaced attribute path and G-12 owns the same move — so the `serde`-only row is reached by removing those four sites, and their replacement shape is an F1/F2 detail with no crate impact.

**Superseded in part on 2026-12-06 by DR-005** (log entry L9): the replacement shape is no longer an open F1/F2 detail. All four sites become the domain-owned `MetadataMap`/`MetadataValue` model of §8.12 — a `BTreeMap<String, MetadataValue>` with a closed value enum, a finite-float rule, an explicit `Null` and a `METADATA_SCHEMA_VERSION` constant — and the `serde_json` conversion moves to `architecture-models`, which may use the crate and already depends on Domain. `serde_json` is therefore **0** inside Domain not because the imports are forbidden while still present but because the four uses are gone; the sentence above stands as the record of the original intent and of the fact that no crate is added to the workspace by either decision.

### 7.3 Composition-root implication

- **Nothing constructs its own producer.** The IR store, extractor registry, rule set and analysis backend are constructed once in `apps/desktop` and injected; Application receives IR-facing ports and never names a concrete extractor, adapter or engine, which is why it gains an IR edge but no parser edge.
- **The IR → `ArchitectureGraph` assembly is Application's.** Because Domain has no IR edge (DR-001 option O2), the one component that consumes IR facts and produces the derived graph value object is an Application concern: it depends on both the IR and the existing Domain models, and Domain never learns that an IR exists.
- **Manifest interpretation becomes a port, not a domain trait.** Per C6 (adopted, DR-002 option a) `ManifestAdapter` and `ManifestRegistry` leave Domain: the discovery and interpretation port is defined in `architecture-application::ports`, split into smaller capabilities (manifest pattern and capability declaration, project detection, package reading, dependency reading), and the four concrete implementations stay in Infrastructure (`infrastructure/mod.rs:411, 549, 661, 747`); Domain keeps only the pure models of projects, packages and manifests (`domain/project/mod.rs:12, 76, 152, 215, 232`).
- **The host owns the only writer.** One component opens the canonical store for writing; every other layer receives read handles or injected writer ports (§13 forbids a second writer at any commit).
- **Transport sees DTOs.** Per RFC-001 S8, Application returns `architecture-models` types, so the IR never crosses the wire as itself; RFC-001 F5 owns the wire schema.

## 8. Canonical IR specification

### 8.1 What a fact is (Q1)

A **fact** is the smallest assertion the system stores, re-derives and attributes to evidence. Six properties are mandatory and together they are the definition:

1. **Typed** — exactly one fact class (§8.2), one relation kind or one attribute namespace.
2. **Identified** — an id derived from its own identity inputs (§8.7), never from position.
3. **Attributed** — at least one evidence record with producer id and version (§8.4).
4. **Scoped** — exactly one workspace and one snapshot.
5. **Immutable** — recorded once; a correction is a new fact plus a supersession record.
6. **Mode-classified** — extracted, declared, inferred or derived (FR-IR-018).

| Fact class | Asserts | Examples | Typical producer |
| --- | --- | --- | --- |
| `EntityFact` | a structural thing exists with a kind and a scope | workspace root, project, package, directory, file, module | discovery + manifest reading |
| `SymbolFact` | a declaration exists inside a container, with a name and a range | `fn`, `struct`, `trait`, `class`, `interface`, `const`, field | language frontend (RFC-003) |
| `DeclarationFact` | a manifest declares something | package name/version, workspace member pattern, dependency constraint, `extends` | manifest reader (Application port, C6) |
| `RelationFact` | a source-level relation holds between two identified things | `Contains`, `Imports`, `Declares`, `Calls`, `Extends` | frontend or manifest reader |
| `ResolutionFact` | a reference resolves (or not) to a target, with status | `Resolved`, `External`, `Unresolved`, `Ambiguous`, `Unsupported` | resolver (RFC-004 semantics) |
| `AttributeFact` | a typed attribute holds for an identified thing | `language = rust`, `ecosystem = cargo`, `version_constraint = ^1` | any producer |

Explicitly **not** facts: derived relations and derived components (§8.5), projections, warnings, session state. A warning is a diagnostic about facts — which keeps the existing `WarningCollection` (`domain/architecture/warnings.rs:245`) out of the IR.

### 8.2 Entities, symbols and components (Q2)

| Notion | What it is | Identity inputs | Extensional or derived | Relation to today |
| --- | --- | --- | --- | --- |
| **Entity** | a thing existing independently of any declaration: workspace, project, package, directory, file, module | workspace scope + entity kind + canonical relative path or package coordinate | extensional | splits `NodeKind` (`Workspace`…`Module`, `ExternalDependency`), `node.rs:13-22` |
| **Symbol** | a declaration **inside** a container: function, type, trait, class, interface, const, field, binding | container id + symbol kind + declared name + ordinal **only on repeated names** | extensional | today all of these are `NodeKind::Symbol` |
| **Component** | an architectural grouping naming a set of entities and/or symbols; what a level/viewpoint displays | component namespace + component key (+ derivation id when derived) | derived **or** declared; never syntax-derived | absent |

Consequences:

- **Containment is a relation, not a parent field.** `ArchitectureNode.parent_id` (`node.rs:242`) duplicates a `Contains` relation; in the IR a `parent` accessor is a derived index that may never be written independently (no-fork rule).
- **A component owns no facts** — removing every component must lose no fact, which is the test that a component is genuinely derived.
- **A symbol has exactly one container:** a declaration visible in two scopes is two symbols, and resolution is what unifies them, not identity. **`ExternalDependency` is an entity, not a relation**, so `DependsOn`/`Declares` serve internal and external targets with the same kind.

### 8.3 Relations and extensibility (Q3)

**Core set — closed, 13 kinds.** The left column preserves today's spelling exactly;
`Change` states what moves besides presence.

| # | Kind | Direction contract | Extensional | Change |
| --- | --- | --- | --- | --- |
| 1 | `Contains` | container → contained | yes | unchanged (`edge.rs:15`) |
| 2 | `Imports` | importer → imported | yes | unchanged (`edge.rs:17`) |
| 3 | `DependsOn` | consumer → provider | yes | unchanged (`edge.rs:19`) |
| 4 | `Declares` | declaring scope → declared thing | yes | **new** |
| 5 | `Composes` | whole → part, where the part outlives the whole | yes | **new** |
| 6 | `References` | referencing site → referenced thing, weaker than `Imports` | yes | **new** |
| 7 | `Calls` | caller → callee | yes | unchanged (`edge.rs:21`) |
| 8 | `Implements` | implementing → implemented | yes | unchanged (`edge.rs:23`) |
| 9 | `Extends` | derived → base | yes | unchanged (`edge.rs:25`) |
| 10 | `Creates` | creator → created entity or symbol | yes | **new** |
| 11 | `DelegatesTo` | delegator → delegate, forwarding work | yes | **new** |
| 12 | `Emits` | emitter → emitted event or channel | yes | **new** |
| 13 | `SubscribesTo` | subscriber → subscribed event or channel | yes | **new** |

Relation record shape (conceptual, not code):

```text
RelationFact {
  id: RelationId,                    // §8.7
  kind: RelationKind,                // core enum or extended descriptor
  source: FactId, target: FactId,
  resolution: ResolutionFactId,      // separate fact, NOT an identity input (FR-IR-016)
  mode: Extracted | Declared | Inferred | Derived,
  producer: { id, version },         // §8.4
  evidence: [EvidenceRef; >=1],
  attributes: namespaced attributes  // e.g. "rust:async" = true, "ts:type_only" = true
}
```

Three invariants make the record safe to consume:

1. **`kind` is the only identity-bearing classifier.** Relations differing only in resolution or attributes share an id; differing in `source`, `target` or `kind` do not (FR-IR-016) — which preserves today's `EdgeId` behaviour (`edge.rs:121`).
2. **`resolution` is a reference to a fact.** Today it is inline (`edge.rs:102`); as a `ResolutionFact` one resolution can serve several relations and carries its own evidence saying why it is `Unresolved`, which is what RFC-004 needs to stop fabricating edges.
3. **Extensional kinds may not encode interpretation:** "this module belongs to the persistence layer" is a derived relation or a component, never an extensional kind.

**Extensibility — two tiers, nothing may belong to both.**

- **Tier 1, core (closed).** The 13 kinds above; exhaustive matching is stable; a new core kind requires a schema version bump.
- **Tier 2, extended (open).** `Extended { namespace, kind }` with a mandatory namespace of the form `owner:kind` (`rust:trait_method`, `ts:jsx_child`, `analysis:layer_violation`), and every extended kind needs a registered descriptor:

| Descriptor field | Purpose |
| --- | --- |
| `namespace:kind` | unique key, stable forever |
| direction contract | which side is source and which is target, in prose |
| `extensional` or `derived` | decides which writer may produce it |
| owner document | RFC-003, RFC-004 or RFC-005 — never "RFC-002, TBD" |
| version added | the schema version that introduced it |
| consumers | which layer reads it; empty means it must not be added |

An unregistered extended kind is **preserved but not interpreted** (FR-IR-015) rather than rejected, so an RFC-003 frontend may emit a kind before its registry row lands. Promoting a kind to core requires a major schema version and keeps the old namespaced row readable.

### 8.4 Evidence and provenance (Q4)

| Field | Today | IR requirement | Why |
| --- | --- | --- | --- |
| `kind` | `EvidenceKind` 4 variants | unchanged, same 4 | already the right partition and consumers switch on it |
| `location` | `SourceLocation`, zero-based, 5 fields | unchanged, resolved against the recorded content hash | ROADMAP Phase 2 acceptance |
| `producer.id` | `adapter_id: Option<String>` | **required**, non-empty | an anonymous assertion is unattributable |
| `producer.version` | **absent** | **required** | cache and delta invalidation (§8.6) |
| `rule.id` / `rule.version` | **absent** | required for derived facts, absent for extracted | a derived fact without a rule is unexplainable |
| `mode` | **absent** | Extracted / Declared / Inferred / Derived | FR-IR-018 |
| `content_hash` | **absent** | hash of the analysed content | FR-IR-006 |
| `snapshot_id` | graph only (`graph.rs:15`) | on the document; facts inherit it | scope |
| `inputs` | **absent** | fact ids for derived facts, empty otherwise | FR-IR-007 |

Rules: **at least one record per fact**; **evidence is additive, never replaced** (two frontends asserting the same relation produce one relation with two evidence records, so agreement and disagreement become visible instead of last-writer-wins); **a derived fact's chain is its input ids**, so a detection result navigates derived fact → rule + inputs → each input's evidence → file, range, content hash; and **`context: Option<String>` is not a provenance channel** — free text is for display, and anything a consumer reasons about becomes a typed field or a namespaced attribute.

### 8.5 Derived relations (Q5)

A derived relation is **not a fact**. It is a record justified by other facts plus one rule:

```text
DerivedRelation {
  id: DerivedRelationId,             // rule id + rule version are identity inputs (§8.7)
  kind: RelationKind, source: FactId, target: FactId,
  derivation: {
    rule: { id, version },
    inputs: [FactId; >=1],           // the facts it was derived from
    algorithm: { id, version },      // the mechanism, e.g. "transitive-closure@1"
    mode: Deterministic | Heuristic,
    confidence: Option<u8>,          // required when Heuristic
  },
  evidence: aggregate of input evidence   // references, not copied locations
}
```

1. **Separate section, rebuildable.** Deleting the section and re-running the rules must reproduce it byte-identically (FR-IR-008); a derivation that cannot be rebuilt is a fact mislabelled.
2. **Explicit inputs forming a DAG.** A derivation may use other derivations as inputs, and those ids are listed too. A cycle is an error, not a fixpoint to iterate.
3. **Rule version is an identity input.** Re-deriving with a new rule version yields a new id and the old record disappears, so a stale derivation cannot silently persist.
4. **No promotion through the back door.** If a derivation becomes reliable enough to assert about source, it becomes an extensional relation with syntax evidence — a new fact and a new producer, not an edited derivation.
5. **Heuristic derivations stay visibly heuristic** in every consumer. RFC-004 owns which rules exist; RFC-002 owns only this recording shape.

This is how derived relations stay traceable without duplicating facts: they are never facts, they always name their inputs, and they are always disposable.

### 8.6 Versioning of the schema and the extractors (Q6)

| Axis | Owns | Today | Versioning rule |
| --- | --- | --- | --- |
| **Schema version** | the shape of the IR document | `CURRENT_SCHEMA_VERSION: u32 = 1`, graph only (`graph.rs:33`) | additive ⇒ minor; removal, rename or meaning change ⇒ major |
| **Identity scheme version** | how ids are computed | `IDENTITY_SCHEME_VERSION: u8 = 1` (`identifiers.rs:14`) | any change to inputs or encoding bumps it and invalidates stored ids |
| **Extractor set** | which frontends produced facts, and their versions | only inside `SnapshotId::from_manifest` (`identifiers.rs:257`) | a change produces a new document identity while unchanged facts keep their ids |
| **Rule set** | which rules produced derived relations | **absent** | a change produces new derived ids (§8.5 rule 3) |

- **`SnapshotId` is extended, not replaced.** `from_manifest` already mixes sorted file entries, `config_hash`, `analyzer_version`, sorted adapter versions and a schema version (`identifiers.rs:257-296`); the IR adds the IR schema version and the rule-set version and keeps the existing inputs byte-for-byte.
- **Two documents can differ in exactly one axis,** which is what makes a delta meaningful: same extractor version plus different rule version means only derived relations may change, and a test can assert no fact changed.

`ArchitectureGraph.analyzer_version` (`graph.rs:19`) is the ancestor of this tuple and is replaced by it (§8.9), not kept beside it.

### 8.7 Identity (Q7)

Identity is extended from the existing scheme, not replaced: all ids are 32-byte BLAKE3 digests whose first input is `IDENTITY_SCHEME_VERSION`, exactly as `NodeId::from_canonical_identity` and `EdgeId::from_parts` do today (`identifiers.rs:114, 167`).

**Amended 2026-12-06 (DR-004, log entry L8): Domain keeps the types, the IR owns the derivation.** Domain ships the identifier types as opaque newtypes — `WorkspaceId`, `ProjectId`, `PackageId`, `NodeId`, `EdgeId`, `SessionId`, `SnapshotId`, `WarningId` — with `from_bytes`, `as_bytes` and a **hand-written lowercase hex codec** for `Display` and `FromStr`, so the `hex` crate is not needed. (The three digest-backed ids already expose these: `from_bytes`/`as_bytes` at 123/128 and 178/182, and `from_bytes` at 316 for `SnapshotId`; the five string-valued newtypes — `WorkspaceId` 19, `ProjectId` 46, `PackageId` 79, `SessionId` 217, `WarningId` 337 — stay opaque and unchanged.) The codec is deliberately small: one `encode(bytes) -> String` walking the byte array with a 16-symbol table, one `decode(&str) -> Result<[u8; 32], IdentifierError>` rejecting odd length and non-hex digits, and a unit test for both directions including the round trip and the two rejection cases. It replaces 12 `hex::` call sites — three `hex()` and three `short_hex()` helpers plus the two `FromStr` implementations (`NodeId` 149-160, `EdgeId` 201-212), which the three `Display` impls (143, 195, 329) and the `snap:`/`node:`/`edge:` prefixes then consume — and it removes `hex::FromHexError` from the public `FromStr::Err` type of `NodeId` (150) and `EdgeId` (202), which is a domain error type rather than a crate re-export. The codec therefore applies to the digest-backed ids only; their identity inputs are unchanged by this decision.

The derivation side moves: `NodeId::from_canonical_identity`, `EdgeId::from_parts`, `SnapshotId::from_manifest` and `WarningId::from_content` leave `architecture-domain` for `architecture-ir`, together with the identity module that owns them (`IDENTITY_SCHEME_VERSION` travels with the functions that read it). They take their own canonical input structs instead of `NodeId`/`WorkspaceId`/`[u8; 32]` Domain arguments, and the Application mapper builds those structs from Domain values. `architecture-ir` therefore does not depend on `architecture-domain` and `architecture-domain` does not depend on `architecture-ir`: the edge table keeps zero edges between them, and Domain's only remaining dependency is `serde`. The id table below is unchanged — what changes is which crate holds the function that computes it.

| Id | Covers | Identity inputs (in order) | Survives |
| --- | --- | --- | --- |
| `FactId` | any fact | scheme version, workspace id, fact class, canonical scope key (relative path or package coordinate), canonical subject key | unrelated renames, line shifts, reordering |
| `EntityId` | an entity | scheme version, workspace id, entity kind token, canonical relative path or package coordinate | content edits |
| `SymbolId` | a symbol | scheme version, container entity id, symbol kind token, declared name, ordinal only on repeats | line/column movement, insertion above |
| `ComponentId` | a component | scheme version, namespace, key (+ derivation id when derived) | — |
| `RelationId` | a relation | scheme version, source fact id, target fact id, kind token (core or namespaced) | resolution and attribute changes (FR-IR-016) |
| `ResolutionFactId` | a resolution | scheme version, the reference fact id, resolved target id or `external` coordinate | — |
| `DerivedRelationId` | a derived relation | scheme version, rule id, rule version, source, target, kind token | — |
| `SnapshotId` | a snapshot | extended `from_manifest` inputs (§8.6) | — |
| `IrDocumentId` | the document | scheme version, schema version, workspace id, snapshot id, sorted extractor set, rule set | — |

Prohibited identity inputs, as a testable list: line and column numbers, wall clock, memory addresses, traversal order, `HashMap` iteration order, process or thread identity, absolute paths outside the workspace root, and `Debug` formatting of a type. `WarningId::from_content` (`identifiers.rs:348`) already documents and implements this discipline, including length-prefixing to prevent separator collisions.

Two verified weaknesses this removes rather than inherits:

- `NodeId`/`EdgeId` derive part of their identity from `format!("{:?}", …)` (`node.rs:293`, `edge.rs:121`), and a `Debug` representation is not a stable contract — renaming a variant or adding a field silently changes every id. The IR uses explicit canonical tokens, pinned by a golden test.
- `EdgeId` has no producer or rule input, so a relation from a new extractor version keeps its id. That is correct — identity is about the assertion — and is why the producer lives in evidence and the version tuple in the document (§8.6), never in `RelationId`.

`SessionId` (`identifiers.rs:217`) is deliberately **not** an IR identifier: it is built from process start time and an atomic counter, i.e. process state, so it stays a session concern.

### 8.8 What must stay outside Domain (Q8)

| Outside Domain and the IR | Why | Where it belongs |
| --- | --- | --- |
| Syntax trees, grammar names, query captures, parser node types | Domain must not know a parser exists (C7, FR-IR-012) | RFC-003 frontends in Infrastructure |
| Parser, grammar and language-library dependencies | would make RFC-003's choice irreversible | Infrastructure only |
| Query indices, adjacency caches, traversal structures | derived and rebuildable | RFC-004 |
| Rule definitions, rule engine, detection result shape | analysis, not fact | RFC-004 |
| Viewpoint, abstraction level, projection, layout input | presentation; F2 is forbidden to freeze them | RFC-005 |
| Manifest discovery and interpretation (**parsing**) | C6: port owned by Application, implementation by Infrastructure | Application port + Infrastructure impl |
| Filesystem detail, wire formats as domain types, `io` errors | already decided in RFC-001 D12 / S5 | Infrastructure / Application error types |
| Tauri, transport, server lifecycle, tokens | already decided in RFC-001 S1 / S7 | host + transport |
| Session and progress state | runtime, not knowledge | Application/session layer (§10 G-07) |
| Warnings and diagnostics | they describe facts; they are not facts | existing `warnings.rs` |

What Domain **keeps** (C6, binding): the concepts and models of projects, packages and manifests — `Project`, `Package`, `PackageDependency`, `DependencyKind`, `ProjectKind`, `Workspace`, `ProjectRef`, `FileClassification` (`domain/project/mod.rs`, `domain/workspace/mod.rs`) — even while the code that fills them moves out.

### 8.9 `ArchitectureGraph`: what is kept, what is derived (Q9)

`ArchitectureGraph` is **kept as an immutable value object** exactly as RFC-001 D2/D2b and
ADR-030 require. Its *authority* changes: it becomes a derived, read-only assembly of IR
facts instead of a mutable container of truth.

| Part of today's graph | Fate | Reason |
| --- | --- | --- |
| `nodes: BTreeMap<NodeId, ArchitectureNode>` (22) | **derived**, rebuilt from IR facts | a second mutable store is the duplication C1 forbids |
| `edges: BTreeMap<EdgeId, ArchitectureEdge>` (24) | **derived**, rebuilt from relation facts + derived relations | same |
| `outgoing` / `incoming` caches (25, 28; `rebuild_indices` 168) | **moves to Graph Analysis** (RFC-004) | a query structure, not architecture data |
| `add_node` (54) / `add_edge` (63) | **withdrawn to one assembler** | single-writer rule |
| `workspace_id` (13) | **kept** | IR scope |
| `snapshot_id` (15) | **kept**, from the extended `from_manifest` (§8.6) | reproducibility |
| `schema_version` (17, 33) | **replaced** by the IR version tuple | one version story, not two |
| `analyzer_version` (19) | **replaced** by extractor set + rule set | same |
| `verify()` (188) / `GraphVerification` (221) | **narrowed** to checks that survive a derived assembly (unique ids, no duplicate edges); the rest becomes an IR consistency check | an assembly has no orphan endpoints by construction |
| `nodes_for_projection` (108) / `edges_for_projection` (116) | **not frozen in F2**; RFC-005 owns them | explicit user constraint |
| `GraphProjection` (241-265) | **not frozen in F2**; RFC-005 owns it — cloning materialises both vectors, which is an RFC-005 scalability decision | explicit user constraint |

**C1 resolution.** The IR is the single canonical source of information; `ArchitectureGraph` is a representation. The word "canonical" is never applied to the graph as *authority*: the graph is a **canonical encoding derived from the canonical IR**, used for snapshot and transfer, never the source of truth. That wording is now the amended text of RFC-001 D2b and ADR-030 decision 1 (§14.2 CF-03, DR-003 option a, 2026-12-06).

### 8.10 How Rust and TypeScript produce equivalent relations

Conceptual: the fact classes and relation kinds are identical; only evidence kind, producer and namespaced attributes differ. No parser is named because RFC-003 owns that.

| Product relation | Rust construct | TypeScript construct | IR kind | Evidence | Namespaced attributes |
| --- | --- | --- | --- | --- | --- |
| module composition | `mod x;` / `pub mod x;` | `export * from './x'`, `index.ts` re-export | `Contains` | Syntax | `rust:visibility`, `ts:type_only` |
| import | `use crate::a::B;` | `import { B } from './a'` | `Imports` | Syntax | `rust:glob`, `ts:type_only` |
| normalised dependency | `use` + manifest resolution | `import` + `package.json`/`tsconfig` resolution | `DependsOn` | Semantic | — |
| manifest declaration | `[dependencies] serde = "1"` | `"serde": "^1"` | `Declares` | Manifest | `cargo:dev`/`build` vs `npm:dev`/`peer` |
| structural composition | `struct A { b: B }` | `interface A { b: B }` | `Composes` | Syntax | `rust:field`, `ts:optional` |
| reference | `let x: &B = …;` | `const x: B = …` | `References` | Syntax | — |
| call | `helper()`, `Type::method()` | `helper()`, `obj.method()` | `Calls` | Syntax | `rust:async`, `ts:optional_chain` |
| implementation | `impl Trait for T` | `class T implements I` | `Implements` | Syntax | — |
| inheritance | `trait B: A` | `interface B extends A` | `Extends` | Syntax | `ts:generic` |
| construction | `Vec::new()`, `Foo::default()` | `new Foo()` | `Creates` | Syntax | `rust:macro` |
| delegation | `fn f(&self) { self.inner.f() }` | `f() { return this.inner.f() }` | `DelegatesTo` | Syntax | `rust:explicit_receiver` |
| emission | `sender.send(evt)`, `Channel::send` | `emitter.emit('e', p)` | `Emits` | Syntax | `rust:channel_kind`, `ts:event_name` |
| subscription | `subscribe(cb)`, handler registration | `emitter.on('e', cb)` | `SubscribesTo` | Syntax | `ts:once` |

Worked equivalence: two frontends, two producers, one relation.

```text
RelationFact { kind: Imports,
  source: EntityId("workspace:///crates/a/src/lib.rs"),
  target: EntityId("workspace:///crates/b/src/lib.rs"), mode: Extracted,
  evidence: [ { kind: Syntax, location: src/lib.rs:3:1-3:24,
                producer: {id:"rust-frontend", version:"…"}, content_hash: <hash> },
              { kind: Syntax, location: src/a.ts:1:1-1:31,
                producer: {id:"ts-frontend", version:"…"},   content_hash: <hash> } ] }
```

A consumer asking "why does A depend on B?" walks evidence, not language — the observable form of FR-IR-012, and the reason RFC-003 can add a third language without touching RFC-002, RFC-004 or RFC-005.

### 8.11 The existing domain types that already model part of this (Q10)

| Type | Verified shape | Fate | Reason |
| --- | --- | --- | --- |
| `NodeKind` (`node.rs:13-22`) | 8 variants, mixes entity kinds with `Symbol` | **split**: entity kinds → IR entity kind; `Symbol` → symbol class with its own kinds; `ExternalDependency` → entity | one enum cannot carry two identity rules (§8.2) |
| `EdgeKind` (`edge.rs:13-27`) | 6 variants, `is_mvp`-marked | **extended to 13**, existing 6 names verbatim | §8.3 |
| `ResolutionStatus` (`edge.rs:68-81`) | 5 variants, inline field | **kept as vocabulary**, moved into a `ResolutionFact` referenced by relations | §8.3 invariant 2 |
| `Viewpoint` (`node.rs:78-83`) | Physical / Logical | **stays in Domain, outside the IR** | presentation vocabulary; RFC-005 owns projections |
| `AbstractionLevel` (`node.rs:68-76`) | 4 levels | **stays in Domain, outside the IR** | same |
| `Projection` (`node.rs:85-89`) | viewpoint + level | **stays in Domain, outside the IR**, not frozen in F2 | same |
| `EvidenceRef` (`node.rs:182-190`) | kind + location + adapter_id + context | **extended** with producer version, rule id/version, mode, content hash, input ids; `adapter_id` becomes required `producer.id` | §8.4 |
| `EvidenceKind` (`node.rs:196-201`) | 4 variants | **kept verbatim** | already the right partition |
| `ArchitectureNode` (`node.rs:226-250`) | one struct for every kind, with `parent_id` and `attributes` | **replaced by per-class facts**; `parent_id` → `Contains`; `attributes` → typed + namespaced extension | §8.1, §8.2 |
| `ArchitectureEdge` (`edge.rs:92-107`) | one struct, resolution inline | **replaced by `RelationFact` + `ResolutionFact`** | §8.3 |
| `ArchitectureGraph` (`graph.rs:11-29`) | mutable container, treated today as the canonical model | **kept as a derived value object**, authority removed and the wording corrected by DR-003 | §8.9 |
| `GraphProjection` (`graph.rs:241-265`) | cloned node/edge vectors | **untouched in F2**, RFC-005 decides | user constraint |
| `SnapshotId` (`identifiers.rs:252-296`) | 32-byte BLAKE3 over a documented manifest | **extended**, existing inputs preserved | §8.6 |
| `WarningCollection` (`warnings.rs:245`) | ordered, content-derived `WarningId` | **kept out of the IR**, unchanged | diagnostics are not facts |
| `SourceLocation` (`node.rs:125`) | zero-based 5-field range | **kept** as the evidence location type | already correct |
| `NodeAttributes.extra` (`node.rs:221`) — added to this table 2026-12-06 | `HashMap<String, serde_json::Value>` behind `#[serde(flatten)]` | **replaced** by `MetadataMap` (§8.12) | a JSON blob cannot be validated, ordered or versioned; the flatten map was an escape hatch, not a model |
| `IndexingConfig.language_config` (`session.rs:104`) — added to this table 2026-12-06 | `HashMap<String, serde_json::Value>` | **replaced** by `MetadataMap` (§8.12) | same, and it is the site a second language would otherwise fork |
| `AnalysisWarning.context` (`warnings.rs:142`) and `AnalysisWarning::with_context` (`warnings.rs:237`) — added to this table 2026-12-06 | `HashMap<String, serde_json::Value>` | **replaced** by `MetadataMap` (§8.12) | warnings stay out of the IR, but their context still needs a typed, deterministically ordered container |

**Amendment 2026-12-06 (DR-004, log entry L8).** Two rows of the fate table above gain an entry. The identifier types (`NodeId`, `EdgeId`, `SnapshotId`, `WarningId`, `WorkspaceId`, `ProjectId`, `PackageId`, `SessionId`) are **kept in Domain as opaque types**; their derivation functions are **moved to `architecture-ir`** (§8.7), so `SnapshotId`'s row above now reads "extended, existing inputs preserved" for the type and "owned by the IR" for `from_manifest`. `Workspace.created_at` (`workspace/mod.rs:39`) and `Workspace.last_indexed_at` (41) are **replaced** by `Timestamp(u64)` in epoch milliseconds, and `Utc::now()` at 144 is **removed** from Domain construction so the instant is supplied by the caller; this is the determinism gain NFR-IR-001 records, and it deletes the last `chrono` use in Domain.

**Amendment 2026-12-06 (DR-005, log entry L9).** Three rows were added to the fate table above, because the strict rule of D-IR-14 retires the four `serde_json` types it used to leave as an F1 detail. `NodeAttributes.extra` (`node.rs:221`), `IndexingConfig.language_config` (`session.rs:104`) and `AnalysisWarning.context`/`with_context` (`warnings.rs:142, 237`) are all `HashMap<String, serde_json::Value>` and all three are **replaced** by `MetadataMap`, the typed container specified in §8.12: a `BTreeMap<String, MetadataValue>` over a closed `MetadataValue` enum (`String`, `Int`, `Float`, `Bool`, `List`, `Nested`, explicit `Null`) with a `METADATA_SCHEMA_VERSION` constant. The container is Domain's, so it carries `serde` derives under the single recorded exception and no other crate; `serde_json` conversion is `architecture-models`' concern, and transport never sees domain metadata directly. Nothing else in this table changes: warnings remain outside the IR, and the IR's own namespaced attribute path (§8.3, G-12) stays IR-owned.

### 8.12 Typed domain metadata: `MetadataMap` and `MetadataValue` (Q10, DR-005)

Decided by the owner on 2026-12-06 (DR-005, log entry L9). The strict rule of D-IR-14 left Domain no exception for `serde_json` and four sites that used it; the resolution is a typed model rather than a fourth exception or a wrapper around the same JSON map.

```text
// Domain model. Conceptual, not code: no crate exists yet.
METADATA_SCHEMA_VERSION: u32 = 1          // domain constant, beside CURRENT_SCHEMA_VERSION

struct MetadataMap {                       // ordered, unique keys, deterministic iteration
    entries: BTreeMap<String, MetadataValue>,
}

enum MetadataValue {
    String(String),
    Int(i64),
    Float(f64),      // FINITE ONLY: NaN and +/-inf are rejected at construction
    Bool(bool),
    List(Vec<MetadataValue>),
    Nested(MetadataMap),
    Null,            // explicit absence, distinct from "key absent"
}
```

Six invariants are part of the decision, not implementation detail:

1. **`BTreeMap`, never `HashMap`.** Iteration is key order, so equal metadata produces identical bytes whatever the construction order (FR-IR-017, NFR-IR-001). This is the half of the problem that a domain-owned *wrapper* over the existing `HashMap` would have left open: the crate would be gone and the non-determinism would remain.
2. **Finite floats only.** `NaN`, `+inf` and `-inf` are rejected at construction (a fallible constructor, not a validation pass), so a canonical encoding can never contain a non-finite value and equality over metadata is total. A rejected float leaves the map unchanged.
3. **Closed value domain with explicit `Null`.** Seven variants and no catch-all: a new shape is a `METADATA_SCHEMA_VERSION` event. `Null` is a value, `Null` and an absent key are different facts, and an unknown namespace is preserved as a `String`/`Nested` value rather than re-parsed (FR-IR-015).
4. **`METADATA_SCHEMA_VERSION` versions the encoding itself.** It is a domain constant, bumped by any removal, rename or meaning change in the enum or in the float rule; it is carried beside `CURRENT_SCHEMA_VERSION` (`graph.rs:33`) and recorded inside metadata. The IR document tuple (§8.6) keeps its **four** axes: a metadata shape change is a schema-version event inside the IR schema axis, not a fifth axis.
5. **No crate dependency.** `BTreeMap`, `Vec` and the primitives are `std`; both types derive `serde` under the one recorded exception (D-IR-14), which is what keeps Domain's dependency table at `serde`. No `serde_json` type appears in a Domain signature, a Domain field or a `DomainError` variant.
6. **JSON conversion lives at the models boundary.** `architecture-models` — which may use `serde_json` and already depends on Domain — owns the `serde_json::Value` ↔ `MetadataValue` conversion, applying the same finite-float rejection and reporting it as a models error; transport therefore never sees domain metadata directly and a wire DTO carries the models' own representation. Domain's canonical encoding is `serde`'s, not a JSON document.

Sites replaced, all four recorded with line numbers in §7.2 and §8.11: `node.rs:221` (`NodeAttributes.extra`), `session.rs:104` (`language_config`), `warnings.rs:142` (`AnalysisWarning.context`) and `warnings.rs:237` (`with_context`). Existing callers that store arbitrary JSON either conform to the closed enum or are preserved as `String` values without loss of the original text; the F1/F2 test for the container is one round trip per variant, one `Null`-versus-absent case, one non-finite-float rejection that leaves the map unchanged, and one shuffled-insertion equality case.

Two boundaries this decision deliberately does **not** cross: the IR keeps its own namespaced attribute path (§8.3, G-12), because `architecture-ir` does not depend on Domain (DR-001) and a shared container crate would create the edge DR-001 refused — the Application mapper converts at that boundary; and warnings, including `AnalysisWarning`, stay outside the IR (§8.1), so `MetadataMap` is a Domain container, not an IR fact shape.

## 9. Dependency evaluation (RFC-002 only)

**Question:** does RFC-002 need **any** new external crate?

**Answer: no. RFC-002 adds zero external dependencies.**

| Need | Already available | Evidence | Status |
| --- | --- | --- | --- |
| Serialization and derives for the records | `serde` 1 with `derive` | `src-tauri/Cargo.toml` | VERIFIED |
| Typed attributes and an escape hatch | `serde_json` + `serde(flatten)` | `node.rs:206-222` | VERIFIED at the baseline; **retired 2026-12-06 (DR-005, log entry L9):** `serde_json` is 0 in Domain, and the need is met by `MetadataMap`/`MetadataValue` (§8.12), `std` only, with JSON conversion at the models boundary |
| Content-derived identity | `blake3` 1 | `identifiers.rs:114, 167, 348` | VERIFIED |
| Hex display and parse | `hex` 0.4 | `identifiers.rs:134, 152, 187, 204` | VERIFIED |
| Per-layer error type | `thiserror` 2 | `src-tauri/Cargo.toml`; RFC-001 D12 | VERIFIED |
| Canonical ordering | `std` `BTreeMap`/`BTreeSet` | `graph.rs:6, 22, 24` | VERIFIED |
| Schema version | a `u32` plus a documented bump policy | `graph.rs:33` | VERIFIED |
| Identity scheme version | a `u8` plus a documented bump policy | `identifiers.rs:14` | VERIFIED |
| Version tuple, extension registry, derivation DAG | plain structs, a static descriptor table, `Vec`/`BTreeMap` + a cycle test | §8.3, §8.6, §8.7 | VERIFIED (design; no code yet) |

Deliberate non-evaluations, each owned elsewhere: any parser or grammar crate → RFC-003; any graph container or query crate (`petgraph` or otherwise) → RFC-004, where `PETGRAPH-EVALUATION.md` already answered the container question; any rule engine → RFC-004; any incremental-computation framework (salsa-style) → RFC-004 (what to recompute) plus RFC-005 (what to persist); any protobuf/transport crate → RFC-001 F5; any persistence crate → RFC-005.

Reasoning for the "no": the only new things this RFC introduces are record shapes, a version tuple, a static descriptor table and identity inputs — data and policy. A library would be justified only if it removed a risk the repository cannot handle with `std`, and the identity risk is already handled by the existing BLAKE3 scheme, which this RFC extends rather than replaces. A crate here would also charge every layer above the IR (NFR-IR-006).

**Amendment 2026-12-06 (DR-004, log entry L8).** The "no new external crate" answer stands and D-IR-11 is reworded to say so precisely: the workspace adds no crate, while `blake3` and `hex` change owner from `architecture-domain` to `architecture-ir`. Two rows of the table above are therefore read as claims about the crate's availability, not about which crate declares it: "Content-derived identity — `blake3` 1" and "Hex display and parse — `hex` 0.4" are still VERIFIED, but the crate that declares them is the IR, not Domain. The `serde` row stays Domain's one permitted crate; `serde_json` is not part of that exception and its four Domain sites (`node.rs:221`, `session.rs:104`, `warnings.rs:142, 237`) are retired by the strict rule.

**Second amendment 2026-12-06 (DR-005, log entry L9).** The retirement is now specified rather than scheduled: the table row "Typed attributes and an escape hatch — `serde_json` + `serde(flatten)`" is history, and the need it met is served by `MetadataMap` over a `BTreeMap` with the closed `MetadataValue` enum of §8.12. That row's crate count inside Domain is **0**; the only place `serde_json` remains in the target workspace is `architecture-models`, where the conversion belongs, and the conversion rejects non-finite floats exactly as the domain constructor does.

## 10. Gap analysis

Priority: **P0** = the IR is not canonical without it; **P1** = needed before RFC-004
approval; **P2** = hardening.

| Gap ID | Area | Current state (evidence) | Desired state | Impact | Alternatives | Proposed decision | Justification | Consequences | Validation | Priority |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G-01 | Relation coverage | 6 of 13 kinds (`edge.rs:13-27`) | 13-kind closed core (§8.3) | Consumers of the missing 7 must invent out-of-band encodings; detection and projection cannot see those facts | (a) keep 6 + `attributes.extra`; (b) add kinds per consumer need; (c) close 13 now | **Close 13 now**, names preserved | A per-consumer vocabulary forks the relation model, which is what the IR exists to prevent | Consumers gain 7 kinds; matching becomes exhaustive; `is_mvp` must be restated as "rendered levels", not "existing kinds" | Golden fixture asserts the exact 13-name set and one constructible instance each | P0 |
| G-02 | Node vocabulary | `NodeKind` 8 variants, one `Symbol` for every declaration (`node.rs:13-22`); no component | Entity/Symbol/Component split with distinct identity (§8.2) | Symbols collide by name across modules; no component can be referenced, projected or analysed | (a) add a `Component` variant; (b) separate fact classes; (c) leave grouping to projections | **Separate fact classes** (b) | A new variant keeps one identity rule for things whose identity inputs differ; `Symbol` stays a catch-all | `NodeKind` retired as a single enum; `is_mvp_rendered`/`primary_level`/`viewpoints` (26, 39, 51) move to the projection side | Fixture yields one entity, one symbol, one derived component with distinct ids and class queries | P0 |
| G-03 | Provenance depth | `EvidenceRef.adapter_id: Option<String>`, `context: Option<String>`; no version, rule, mode or hash (`node.rs:182-190`) | Mandatory-field evidence record (§8.4) | Caches cannot invalidate on extractor change; a detection result cannot name its rule; evidence cannot be tied to exact content | (a) add fields to `EvidenceRef`; (b) separate record with mandatory fields; (c) keep versions in the snapshot only | **Mandatory record** (b) | Optional provenance is why the current field is unused for reasoning; optionality reproduces the gap | Every writer must supply versions; adapters need version constants; existing constructors change | Test rejects zero-evidence and version-less evidence; snapshot diff shows a version-only change | P0 |
| G-04 | Derived traceability | `ArchitectureEdge.provenance` (`edge.rs:107`) has no rule link and no input facts | `DerivedRelation` with rule id+version and input ids, separate and rebuildable (§8.5) | A derivation cannot be explained, invalidated or selectively recomputed; stale looks fresh | (a) textual explanation in `EvidenceRef`; (b) structured derivation record; (c) forbid derivations in the IR | **Derivation record** (b) | Text cannot be recomputed against; forbidding derivations pushes analysis into an unversioned side channel | Derived data becomes disposable; RFC-004 must express rules as facts-in → record-out; rebuild test mandatory | Delete-then-rebuild equality plus cycle detection | P0 |
| G-05 | Identity vs IR-wide identity | `NodeId`/`EdgeId` hash `format!("{:?}", kind)` (`node.rs:293`, `edge.rs:121`); `EdgeId` = source+target+kind; no `FactId`/`SymbolId`/`ComponentId`/`DerivedRelationId`/`IrDocumentId`; `IDENTITY_SCHEME_VERSION = 1` | Explicit canonical tokens; per-class ids; inputs listed per id (§8.7) | A `Debug` rename silently changes every id; derivations are unidentifiable; the document has no identity | (a) keep `Debug` tokens; (b) explicit tokens + new id classes; (c) keep ids and version later | **Explicit tokens plus new classes on the same BLAKE3 scheme** (b) | The scheme is already correct; only its inputs are implicit. Extending it avoids a second identity story, which Q7 forbids | Identity scheme bump; every stored id invalid once; golden-token test pins the mapping | Two-order determinism, whitespace-edit stability, golden id fixture | P0 |
| G-06 | Canonical source (C1) | Graph is storage, mutation target, snapshot and transfer: public `BTreeMap`s (22, 24), mutators (54, 63), whole-object reads | IR is the only source; graph is a derived read-only assembly (§8.9) | Without a decision RFC-004 and RFC-005 each need a copy, and two copies of a fact will disagree | (a) graph canonical, IR a parse intermediate; (b) IR canonical, graph derived; (c) two canonical models with a sync | **IR canonical, graph derived** (b), keeping D2's value-object shape | (a) cannot explain provenance or derived relations and cannot be queried without materialising everything (H12); (c) is the duplication the user forbids | Mutators become assembler-internal; two graph version fields retire | Single-writer test (no public path adds a fact outside the IR writer); rebuild equality test | P0 |
| G-07 | Progress granularity (C5) | `IndexingProgress` file-granular, one counter pair (`session.rs:56-73`); `IndexingStatus` declares 8 non-terminal stages (13-35) but only `Discovering` (1504, 1514), `Hashing` (1543), `Verifying` (1601, 1624) are ever set — `Parsing`/`Extracting`/`Resolving`/`BuildingGraph` are unreachable | Progress expressible per pipeline stage, without changing session-model ownership | A multi-stage pipeline reported by one file counter either stalls at "100% of files" or forces the UI to fake stages; four declared statuses are dead vocabulary | (a) add stage fields now; (b) replace progress with a stage-addressed record; (c) leave the model and let the transport project stages | **Defer the shape to the stage owner (Application)** and record the requirement: progress must be stage-addressed and must not claim a stage the pipeline does not run | The IR defines the pipeline's data, not its progress reporting; freezing a progress shape in F2 would duplicate a constraint RFC-001 S6 streaming already sets | Declared-but-unreachable statuses implemented or removed before a stage-addressed progress ships; monotonicity preserved | Test that every declared status is emitted by production code or absent; monotonicity test preserved | P1 |
| G-08 | `ManifestAdapter` placement (C6) | One 5-method trait (`domain/project/mod.rs:242, 244, 247, 250, 257, 260`), 4 implementations (411, 549, 661, 747), registered at 805; RFC-001 P1/S4 and ADR-031 placed it in Domain — all three superseded by DR-002 on 2026-12-06 | Domain keeps manifest *models*; discovery/interpretation is an Application port with Infrastructure implementations, split into smaller capabilities | One fused interface makes Domain depend on parsing capability and adapter extensibility, violating C6 as decided | (a) keep in Domain; (b) move unchanged to Application; (c) split into capability ports in Application | **Split into capability ports** (c), confirmed by DR-002 option (a): manifest pattern and capability declaration, project detection, package reading, dependency reading | The five methods already have four distinct consumers; the two "deferred to phase 2" adapter tests prove every adapter is forced to implement methods it cannot honour | Four ports, one registration, models unchanged; RFC-001 P1, S4 and ADR-031 amended in place (CF-02) | Per-capability tests reproducing today's adapter output byte-for-byte; `cargo tree` shows Domain with no parser edge | P1 |
| G-09 | Crate boundary (C7) | No `architecture-ir`; identity, facts and architecture model all in `architecture-domain` (2 855 lines); domain uses `blake3`/`hex` directly (114, 134, 152) | Independent IR leaf crate: semantic only, no parser/graph/rule dependency, relation to Domain/Application/Models/Infrastructure stated (§7.2) | The fact model cannot be compiled or tested without the architecture model; RFC-003's parser choice would leak into every layer | (a) IR inside `architecture-domain`; (b) separate crate, no domain → IR edge; (c) separate crate derived from Domain types | **Separate crate** (b), **no** domain → IR edge (DR-001 option O2, 2026-12-06) | (a) couples vocabulary to the architecture model; (c) inverts authority and makes the IR inherit `Viewpoint`/`Projection`, which Q8 and FR-IR-014 forbid | New crate with a 4-dependency budget; Domain's budget gains nothing — zero workspace dependencies — and the assembler lives in Application; IR must build alone | The eight §7.2 gates | P0 |
| G-10 | Versioning fragmentation | `schema_version` graph-only (17, 33); `IDENTITY_SCHEME_VERSION` (14); extractor versions only inside `SnapshotId` (257); no rule version | One version tuple in the document header (§8.6) | No cache, index or delta can state what invalidates it; a new extractor version is indistinguishable from a re-run | (a) one combined integer; (b) four axes recorded together; (c) version per fact | **Four axes, one header** (b) | A combined integer cannot express "only derived relations changed"; a per-fact version multiplies storage for no gain | Document identity includes four axes; `SnapshotId` gains inputs; graph version fields retire | Changing only the rule version changes document identity and leaves fact ids unchanged | P0 |
| G-11 | Identity dependency isolation | `architecture-domain` uses `blake3` and `hex` directly (`identifiers.rs:114, 134, 152, 187, 204`) | The IR owns hash-and-hex; Domain consumes ids as opaque values | Every consumer re-imports the hashing crate; changing the hash becomes a cross-crate edit | (a) leave as is; (b) IR owns identity; (c) a separate identity crate | **(b)**; (c) rejected — one crate for 90 lines and one algorithm with no second consumer | C7 already places identity with the IR; a third crate adds an edge and removes none | Domain loses `blake3`/`hex` when identity moves; the IR gains neither | `cargo tree -p architecture-domain --depth 1` no longer lists `blake3`/`hex` | P2 |
| G-12 | Language metadata | `NodeAttributes.language`/`.extension`/`.ecosystem` are `Option<String>`; `extra` is a flattened JSON map (`node.rs:206-222`) | Language identity is an enumerated descriptor reference; free-form `extra` survives only as a namespaced channel | Free strings cannot be matched exhaustively or validated; a typo is indistinguishable from a new language; a JSON blob defeats typing | (a) keep strings; (b) enumerate languages in the IR; (c) enumerate in RFC-003 descriptors, referenced from the IR | **(c) with (b) as a reference field**: the IR stores a `LanguageId` reference and namespace; descriptor contents belong to RFC-003 | RFC-002 must not decide what a frontend can do, but must stop a spellable field from being the language model | `language` becomes a typed reference; unknown languages preserved; `extra` becomes namespaced | Unknown language id round-trips; descriptor version change alters document identity | P1 |

**G-07 addendum — verified 2026-12-06.** The G-07 row keeps its decision (defer the progress shape to the Application stage owner) and its priority P1. Three facts make the gap sharper than the row states:

1. **The four variants are dead vocabulary, not code paths.** `grep` shows no production code and no test ever constructs `IndexingStatus::Parsing`, `Extracting`, `Resolving` or `BuildingGraph`; they are declared, matched where an exhaustive `match` forces it, and never built.
2. **The dead values already leak to the frontend.** `models/mod.rs:245-248` maps each of the four into an `IndexingStatusDTO` variant, so a client can render a stage the pipeline never runs — the leak is on the wire today, not a future risk.
3. **This is therefore an F5 gate, not a tidy-up.** The protobuf `IndexingStatus` enum must not carry unreachable values: the rule *either implemented or absent* has to be enforced at the moment the enum becomes a wire contract (RFC-001 F5), not later, because a published enum value cannot be withdrawn without a compatibility break.

**G-11 addendum — CLOSED 2026-12-06 (DR-004, log entry L8).** The identity dependency isolation gap is closed with the strict interpretation, not the permissive one. Verified at `33bb4eb`, in `architecture-domain`: `blake3` 4 uses (all in `identifiers.rs`, `use blake3::Hasher` at 114, 168, 265, 302), `hex` 22 token occurrences of which 12 are `hex::` call sites (`identifiers.rs` 134, 139, 150, 152, 154, 187, 191, 202, 204, 206, 321, 325), `chrono` 3 uses (`workspace/mod.rs:39, 41, 144`), `serde` 36 uses across 9 files. The closure: `blake3` and `hex` move to `architecture-ir` with the four derivation functions and the identity module, so Domain's `cargo tree -p architecture-domain --depth 1 -e normal` lists `serde` alone; `chrono` is replaced by `Timestamp(u64)`; `serde` stays as the single recorded, justified exception. `hex` is partly not moved but deleted: the two `FromStr` implementations and the three `Display` impls that rendered a digest use a hand-written lowercase codec instead (§8.7), which also removes `hex::FromHexError` from Domain's public API. Consequence for G-09's row: the clause "domain uses `blake3`/`hex` directly (114, 134, 152)" becomes history once IR-2 lands, and "the IR gains neither" is reworded by D-IR-11 — the IR gains both, as owner, with no crate added to the workspace.

**G-12 addendum — CLOSED 2026-12-06 (DR-005, log entry L9).** The row above keeps its decision — language identity is a descriptor reference owned by RFC-003, with the IR carrying a reference and a namespace — and its priority P1; what was still missing was the container the "namespaced channel" was supposed to be, and DR-005 names it. `MetadataMap` over `BTreeMap<String, MetadataValue>` (§8.12) replaces the flattened `HashMap<String, serde_json::Value>` at all four sites (`node.rs:221`, `session.rs:104`, `warnings.rs:142, 237`), so the language escape hatch becomes a typed, deterministically ordered, version-stamped container with a finite-float rule, and `serde_json` conversion is `architecture-models`' work. Both halves of the gap close together, which is why this is a closure and not a rename: the crate leaves Domain **and** the ordering non-determinism leaves with it. The row's "unknown languages preserved" validation criterion now rests on `Null`-versus-absent and unknown-namespace round-trip cases in the §8.12 test list.

## 11. Phased implementation plan (IR only)

These steps implement `architecture-ir` and nothing else. They are not the product roadmap
and not the F0.2 refactor schedule; each step names the ROADMAP phase whose acceptance
criteria it serves (`RFC-SERIES-MAP.md` §6).

| Step | Content | ROADMAP phase | Gate before the next step |
| --- | --- | --- | --- |
| **IR-1** | Crate skeleton, dependency budget, fact-class types, canonical serialization | Phase 3 — Canonical Architecture Graph | the eight §7.2 gates pass; `architecture-ir` builds alone |
| **IR-2** | Identity: explicit canonical kind tokens, new id classes, identity scheme bump, golden id fixture. **Amended 2026-12-06 (DR-004):** this step also receives the identity module moved out of `architecture-domain` — `NodeId::from_canonical_identity`, `EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content` — with `blake3` and `hex` as its crates and its own canonical input structs, so Domain keeps the types and the hand-written hex codec only | Phase 3 | two-order determinism, whitespace-edit stability, golden ids; `cargo tree -p architecture-domain --depth 1 -e normal` lists `serde` alone |
| **IR-3** | Version tuple and `IrDocumentId`; `SnapshotId` input extension | Phase 3 | axis-change tests (§8.6) |
| **IR-4** | Evidence records: producer/rule versions, mode, content hash | Phase 3 | rejection tests for zero evidence and missing version |
| **IR-5** | Relation core of 13, extension registry, unknown-kind round-trip | Phase 3 | 13-name golden fixture; unregistered-kind preservation |
| **IR-6** | `ResolutionFact` and the resolution/identity invariant | Phase 3 (consumes Phase 2 resolution vocabulary) | FR-IR-016 id tests |
| **IR-7** | `DerivedRelation` section, input DAG, rebuild determinism | Phase 3, and the input side of Phase 4 — Deterministic layout and graph projection | delete-rebuild equality; cycle detection |
| **IR-8** | Cross-language equivalence fixtures (Rust + TypeScript producing identical kinds) | Phase 2 produces the facts, Phase 3 consumes them | the §8.10 table, one fixture per row |
| **IR-9** | Migration bridge: IR → `ArchitectureGraph` assembler with equivalence proof | Phase 3 → Phase 7 — Persistence and incremental indexing | the graph built from IR equals the graph built from today's types on existing fixtures |

Excluded, with owner: parser work (RFC-003), query and analysis (RFC-004), projections and
layout (RFC-005), persistence (RFC-005), transport and crate extraction (RFC-001 F1..F12).

## 12. Risks and trade-offs

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The IR becomes a third model and is never authoritative because the graph path keeps being written to | Medium | High | §7.1 single-writer rule, G-06, and IR-9's equivalence test as a merge gate |
| The identity scheme bump invalidates every stored id and fixture | High | Medium | one deliberate bump at IR-2, golden fixtures checked in, `IDENTITY_SCHEME_VERSION` bumped exactly once |
| 13 relation kinds are insufficient again within six months | Medium | Medium | the extended tier exists for exactly this; promotion is a major schema version, not an enum edit |
| 13 kinds are too many and consumers cannot distinguish `References`/`Imports`/`DependsOn` | Medium | Medium | direction contracts plus one fixture per kind; RFC-003 capability descriptors decide what a frontend may claim |
| Mandatory provenance fields make every adapter change a fan-out edit | High | Low | version constants live beside each adapter; the field is required, never scattered |
| A downstream consumer uses derived relations as facts | Medium | High | separate section, different API surface, and rebuild determinism makes the difference observable |
| The migration runs two writers during a transition | Medium | High | §13 forbids dual writing: dual *production*, never dual *writing* |
| Removing the graph's public mutators breaks callers | High | Low | today's callers are internal; the assembler replaces them and `verify` keeps the checks that still mean something |
| The domain → IR edge is rejected, stranding the design | **Retired 2026-12-06** | — | DR-001 was answered NO (option O2): there is no domain → IR edge and the IR → `ArchitectureGraph` assembler lives in Application, so the series proceeds without one (§7.3) |
| The strict Domain rule is enforced by review instead of by a command, so `blake3`/`hex`/`chrono`/`serde_json` creep back | Medium | Medium | the rule is a `cargo tree -p architecture-domain --depth 1 -e normal` gate listing `serde` alone, run in F1 and reused as a level C gate; the four `serde_json` sites are named in §9 so the gate's first failure has an owner; the four sites themselves are retired by DR-005 (log entry L9), so the gate's job is to prevent their return rather than to look away from them |
| Deferring projection and progress shapes blocks consumers | Low | Medium | both deferred with a named owner and a recorded requirement (G-07, §8.9) |

## 13. Migration strategy from today's domain types

One invariant governs every step: **no step introduces a second writer of facts.** Dual
*production* (old and new computing the same thing) is required; dual *writing* is forbidden.

| Step | Action | Exit criterion |
| --- | --- | --- |
| **M1** | Freeze today's model as fixtures: serialize `ArchitectureGraph` instances built from the existing fixtures and the 11 trees under `tests/fixtures/` | a checked-in golden document per fixture, produced by current code |
| **M2** | Add `architecture-ir` and the IR-1..IR-4 types; the graph path is untouched | IR builds; the graph path's suite passes unchanged |
| **M3** | Dual production: one assembler builds `ArchitectureGraph` from IR facts while the legacy builder stays; a test compares both canonically | equality on every fixture; on inequality the legacy result is the reference and the IR is fixed |
| **M4** | Move `ManifestAdapter` into Application capability ports (C6, G-08); Domain keeps the models | per-capability tests reproduce today's adapter output byte-for-byte |
| **M5** | Flip authority: the IR is the only writer; the graph is assembled from it and its mutators are withdrawn to the assembler | single-writer test; M3 equivalence still green |
| **M6** | Retire the duplicated parts §8.11 names: `NodeKind` → per-class facts, `parent_id` → `Contains`, `EdgeKind` 6 → 13, `EvidenceRef` → evidence record | every removal preceded by a green equivalence test |
| **M7** | Corrections become supersession records instead of mutations; old mutation paths deleted | a test proves a correction adds a record and leaves the original intact |
| **M8** | Identity scheme bump and version-tuple switch; `SnapshotId` gains IR schema and rule-set inputs | golden ids regenerated once and documented as the single deliberate break |

Ordering constraints: M1 before any M; M3 before M5; M2/M3 and M4 may run in parallel; M6
strictly after M5; M7 and M8 last. No step deletes a domain type before the test proving its
replacement equivalent is green.

## 14. Final decision summary

### 14.1 Decisions this RFC makes

| Id | Decision | Section |
| --- | --- | --- |
| D-IR-01 | A fact is atomic, typed, identified, attributed, scoped, immutable and mode-classified | §8.1 |
| D-IR-02 | Entities, symbols and components are distinct; containment is a relation, not a parent field | §8.2 |
| D-IR-03 | The relation core is closed at the 13 product relations, existing 6 names preserved | §8.3 |
| D-IR-04 | Extensibility is a namespaced extended tier with registered descriptors; unknown kinds round-trip | §8.3, FR-IR-015 |
| D-IR-05 | Evidence is mandatory and carries producer id+version, rule id+version for derived facts, mode, content hash and input ids | §8.4 |
| D-IR-06 | Derived relations are records with explicit inputs — never facts, always rebuildable and deterministic | §8.5 |
| D-IR-07 | Four version axes recorded together in the document header | §8.6 |
| D-IR-08 | Identity extends the existing BLAKE3 scheme with explicit canonical tokens and new id classes | §8.7 |
| D-IR-09 | The IR contains no viewpoint, level, projection or layout concept and no parser/graph/rule dependency | §8.8, FR-IR-011, FR-IR-014 |
| D-IR-10 | `ArchitectureGraph` stays a value object and becomes derived; the IR is the only canonical source | §8.9 |
| D-IR-11 | RFC-002 adds no external crate | §9 |
| D-IR-11 (amended wording, 2026-12-06, DR-004) | RFC-002 adds no external crate **to the workspace**: `blake3` and `hex` change owner from `architecture-domain` to `architecture-ir`, so two crates migrate and none is added | §9, §7.2 |
| D-IR-12 | Domain keeps project/package/manifest models; manifest discovery and interpretation move to an Application port | §7.3, FR-IR-013 |
| D-IR-13 | Projection APIs, `GraphProjection`, `GraphService` and detection contracts are **not** frozen in F2 | §8.9 |
| D-IR-14 | **Decided 2026-12-06 by the owner (strict option a, log entry L8).** `architecture-domain` depends on no crate outside itself; the only permitted third-party crate is `serde` with `derive`, recorded as an explicit exception because the domain value objects need a stable canonical encoding and removing it would force every consumer to reimplement that encoding. Identity derivation lives in `architecture-ir`, identifiers stay in Domain as opaque newtypes with a hand-written hex codec, and `chrono` is replaced by `Timestamp(u64)` supplied by the caller | §7.2, §8.7, §8.11, §14.3 DR-004 |
| D-IR-15 | **Decided 2026-12-06 by the owner (DR-005, log entry L9).** Domain metadata is a typed, closed, ordered model rather than a JSON blob: `MetadataMap` over `BTreeMap<String, MetadataValue>`, with `MetadataValue` = `String`, `Int`, `Float` (finite only), `Bool`, `List`, `Nested` or explicit `Null`, plus `METADATA_SCHEMA_VERSION`. It replaces all four `serde_json` sites, so `architecture-domain` compiles with `serde` alone; `serde_json` ↔ `MetadataValue` conversion lives in `architecture-models` and transport never sees domain metadata directly | §8.12, §7.2 |

### 14.2 Conflicts with documents already written

All three conflicts below were resolved by the owner on **2026-12-06** (DR-001, DR-002, DR-003 — §14.3). The documents named in each row were then amended **in place by their owner**, each marked as superseded with that date and a pointer to log entry L7 — never silently rewritten. The original wording this RFC recorded is preserved verbatim in the table so the history stays auditable.

| Id | Conflict | Existing text | This RFC's position | Resolution |
| --- | --- | --- | --- | --- |
| **CF-01** | `architecture-domain` gaining a workspace dependency | RFC-001 §6.2 and `DEPENDENCY-GRAPH.md` §3: domain "may depend on — (no workspace crate)" | no domain → `architecture-ir` edge; the IR is a leaf consumed by models, application and infrastructure, and the IR → `ArchitectureGraph` assembly is Application's | **RESOLVED 2026-12-06 — DR-001, option O2, answered NO.** Domain depends on no crate outside itself; RFC-001 and `DEPENDENCY-GRAPH.md` keep their domain row unchanged; DR-001's two fallbacks are withdrawn as unnecessary |
| **CF-02** | `ManifestAdapter` in Domain | RFC-001 §5 P1 and S4, ADR-031: `ManifestAdapter`/`ManifestRegistry` are Domain business contracts | C6 (binding): the port is Application's, implementations in Infrastructure, Domain keeps the models | **RESOLVED 2026-12-06 — DR-002, option (a).** C6 adopted and supersedes RFC-001 P1, S4 and ADR-031: the port is `architecture-application::ports`, split into manifest pattern and capability declaration, project detection, package reading and dependency reading; implementations stay in Infrastructure; Domain keeps only the pure project/package/manifest models |
| **CF-03** | "canonical" applied to `ArchitectureGraph` | RFC-001 D2b and ADR-030 decision 1: "the canonical snapshot/transfer type" | canonical **encoding** derived from the canonical IR, never the source of truth | **RESOLVED 2026-12-06 — DR-003, option (a).** The IR is the single canonical source of information; `ArchitectureGraph` is a canonical encoding derived from the IR, used for snapshot and transfer. RFC-001 D2b, ADR-030 decision 1 and `GRAPH-REPOSITORY-DESIGN.md` were reworded to that sentence |
| **CF-04** | Not a conflict — traceability only | ROADMAP Phase 3 lists `Contains`, `Imports`, `DependsOn` for the MVP with stable IDs | the 13-kind core is a superset; the MVP still delivers those three first | none; MVP scope unchanged |

### 14.3 Decision requests

| Id | Question | Options (closed set) | Resolution (2026-12-06) and consequence |
| --- | --- | --- | --- |
| **DR-001** | Is `architecture-ir` a leaf crate that `architecture-domain` may depend on? | **O1 (recommended)** `domain → ir`, IR is a leaf, one new row in the crate table and domain's row becomes "exactly one workspace dependency, itself dependency-free" · **O2** no edge: the assembler lives in Application and Domain's `ArchitectureGraph` is retired to a projection type, so RFC-005's projection work grows · **O3** (rejected) `ir → domain`: the IR would inherit `Viewpoint`/`Projection` and violate Q8 and FR-IR-014 | **RESOLVED — option O2, answered NO.** `architecture-domain` must not depend on `architecture-ir` or on any other crate outside itself; there is no domain → IR edge. RFC-002's crate table keeps `architecture-ir` a leaf consumed by `architecture-models`, `architecture-application` and `architecture-infrastructure`, and Domain is not an IR consumer. The IR → `ArchitectureGraph` assembly lives in Application, which may depend on both, never in Domain. G-09 and IR-1 proceed without the edge; the larger RFC-005 projection that O2 implies is accepted. |
| **DR-002** | Is C6 adopted over RFC-001 P1/S4 and ADR-031? | **(a)** amend RFC-001 P1/S4 and ADR-031 to move the port to Application and record the supersession · **(b)** keep Domain placement and record C6 as not adopted | **RESOLVED — option (a).** C6 is adopted and supersedes RFC-001 P1, S4 and ADR-031. `ManifestAdapter` and `ManifestRegistry` leave Domain; Domain keeps only the pure models of projects, packages and manifests. The discovery and interpretation port is defined in `architecture-application::ports` and split into smaller capabilities — manifest pattern and capability declaration, project detection, package reading, dependency reading — and the concrete implementations live in `architecture-infrastructure`. RFC-001 P1, S4 and ADR-031 were amended in place, marked superseded with the date and pointed at log entry L7. G-08, FR-IR-013 and M4 are unblocked. |
| **DR-003** | Is the wording of "canonical" in RFC-001 D2b and ADR-030 decision 1 amended? | **(a)** reword to "canonical encoding for snapshot and transfer, derived from the IR" · **(b)** keep the wording and record that two documents disagree about authority | **RESOLVED — option (a).** The IR is the single canonical source of information; `ArchitectureGraph` is a canonical **encoding** derived from the IR, used for snapshot and transfer, never the source of truth. RFC-001 D2b, ADR-030 decision 1, `GRAPH-REPOSITORY-DESIGN.md` and every canonical claim about the graph inside this RFC were reworded consistently. G-06 and D-IR-10 are unblocked. |
| **DR-004** | Which third-party crates may `architecture-domain` use? (the question L7 left open: `serde`, `thiserror`, `blake3`, `hex`, `chrono`; measured in Domain at `33bb4eb`, the real footprint is `serde` 36 uses, `serde_json` 4, `blake3` 4, `hex` 22, `chrono` 3, and `thiserror` 0) | **(a) STRICT** — Domain depends on no crate outside itself; `serde` with `derive` is the only permitted crate, as a recorded exception; identity derivation moves to `architecture-ir` and `chrono` is replaced by `Timestamp(u64)` · **(b)** PERMISSIVE — keep the crates Domain uses today (`serde`, `serde_json`, `blake3`, `hex`, `chrono`) and record them as allowed | **RESOLVED — option (a), the strict answer.** Verified counts at `33bb4eb`: `blake3` 4 uses, `hex` 22 occurrences (12 `hex::` call sites), `chrono` 3 uses, `serde` 36 uses across 9 files. Consequences applied: `architecture-domain`'s row becomes `serde` only and `architecture-ir` carries `blake3` plus `hex`; the four derivation functions (`NodeId::from_canonical_identity`, `EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content`) move with the identity module and take their own canonical input structs, so **no edge** is created between IR and Domain; identifiers stay as opaque newtypes with a hand-written lowercase hex codec; `created_at`/`last_indexed_at` become `Timestamp(u64)` and `Utc::now()` leaves `Workspace::new()`, making Domain a pure function of its inputs; `serde_json`'s four Domain sites are retired by the rule rather than exempted. The workspace adds no crate and the `D-IR-11` wording was reworded, not deleted. Applied in `docs/rfc/RFC-002-canonical-ir.md` §2, §5, §6, §7.2, §8.7, §8.11, §9, §10 G-11, §11 IR-2, §12, §14.1 and this table; `docs/rfc/RFC-001-refactor-grpc.md` §6.1, §6.2, §11; `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3; ADR-030 and ADR-031 amendment lines; log entry L8 |
| **DR-005** | What replaces `serde_json` inside `architecture-domain`, now that DR-004's strict rule grants it no exception? (four sites, all `HashMap<String, serde_json::Value>`: `node.rs:221` `NodeAttributes.extra`, `session.rs:104` `language_config`, `warnings.rs:142` `AnalysisWarning.context`, `warnings.rs:237` `with_context`) | **(a) TYPED METADATA** — a domain-owned `MetadataMap` over `BTreeMap<String, MetadataValue>`: closed value enum (`String`, `Int`, `Float`, `Bool`, `List`, `Nested`, explicit `Null`), finite floats only, `METADATA_SCHEMA_VERSION`, and `serde_json` conversion at the models boundary · **(b)** a domain-owned newtype that still wraps a JSON map, so the crate leaves but the non-deterministic ordering stays · **(c)** per-site flattening into named typed fields, four bespoke shapes with no shared container and no namespace channel for unknown languages | **RESOLVED — option (a), typed metadata.** `architecture-domain` must not use `serde_json`; all four sites become `MetadataMap`, a `BTreeMap<String, MetadataValue>` with a closed enum (`String`, `Int`, `Float`, `Bool`, `List`, `Nested`) plus an explicit `Null`, and a `METADATA_SCHEMA_VERSION` constant. `BTreeMap` is chosen because iteration order must be deterministic — a determinism contract requirement a `HashMap` does not provide, which is why (b) was rejected as a rename rather than a fix. Floats are finite-only and rejected otherwise, so a canonical encoding can never contain `NaN` or an infinity. Conversion to and from `serde_json::Value` moves to `architecture-models`, which may use `serde_json` and already depends on Domain; transport never sees domain metadata directly. The decision closes **both** halves of the problem — the external crate and the non-deterministic ordering — and leaves `architecture-domain` compiling with `serde` alone. Applied in `docs/rfc/RFC-002-canonical-ir.md` §1, §2, §5, §6, §7.2, §8.11, §8.12, §9, §10 G-12, §14.1, §14.4 and this table; `docs/rfc/RFC-001-refactor-grpc.md` §6.1, §6.2, §11; `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3; ADR-030 and ADR-031 amendment lines; log entry L9 |

### 14.4 What requires approval

| Approval | Status | Effect |
| --- | --- | --- |
| D-IR-01 … D-IR-13 (this RFC) | RFC-002 reviewer | blocks RFC-003 and RFC-004 approval |
| D-IR-01 … D-IR-13 (this RFC), **extended to D-IR-14 on 2026-12-06** | RFC-002 reviewer | the range above is kept as written; D-IR-14 (the strict Domain dependency rule) belongs to the same approval block |
| DR-001 (`architecture-ir` edge) | **RESOLVED 2026-12-06** by the RFC-001 / F0.2 owner — option O2, answered NO | nothing; IR-1 and G-09 proceed without the edge |
| DR-002 (C6 amendment to RFC-001 P1/S4 and ADR-031) | **RESOLVED 2026-12-06** by the RFC-001 / ADR owner — option (a) | nothing; G-08, FR-IR-013 and M4 are unblocked |
| DR-003 (reword "canonical" vs `ArchitectureGraph`) | **RESOLVED 2026-12-06** by the RFC-001 / ADR owner — option (a) | nothing; G-06 and D-IR-10 are unblocked |
| DR-004 (third-party crates in Domain) | **RESOLVED 2026-12-06** by the owner — option (a), the strict answer | nothing; G-11 is closed, D-IR-14 is binding, `architecture-ir` is born in F1 and Domain's dependency table is `serde` only |
| DR-005 (typed metadata replacing `serde_json`) | **RESOLVED 2026-12-06** by the owner — option (a), typed metadata | nothing; G-12 is closed, D-IR-15 is binding, F1 replaces the four sites with `MetadataMap` (§8.12), Domain's dependency table has `serde_json` at 0 and `architecture-models` owns the JSON conversion |
| ROADMAP Phase 3 acceptance wording, if the 13-kind core is accepted as Phase 3 scope | ROADMAP owner | nothing today; recorded so Phase 3 acceptance is not read as narrower than it is |

Nothing in this RFC is implemented by this RFC. Approval is of the *design*; every
implementation step is gated by the test list in §11.

## 15. Where each acceptance question is answered

| Question | Answered in |
| --- | --- |
| Q1 What constitutes a canonical IR fact | §8.1 (definition and fact-class table); FR-IR-001 |
| Q2 How entities, symbols and components relate | §8.2; FR-IR-002 |
| Q3 How relations are represented and stay extensible | §8.3 (13-kind core, record shape, descriptor table); FR-IR-003, FR-IR-004 |
| Q4 How evidence and provenance are preserved | §8.4 (field-by-field against today's `EvidenceRef`, chain rules); FR-IR-005, FR-IR-006 |
| Q5 How derived relations are represented | §8.5; FR-IR-007, FR-IR-008 |
| Q6 How extractors and the schema are versioned | §8.6 (four axes, `SnapshotId` extension); FR-IR-010 |
| Q7 Which identifiers belong to the IR and how they are generated | §8.7 (id table, prohibited inputs); FR-IR-009, FR-IR-016 |
| Q8 Which information must stay outside Domain | §8.8 (outside/kept tables); FR-IR-011, FR-IR-012, FR-IR-014 |
| Q9 Which part of `ArchitectureGraph` is kept and which is derived from the IR | §8.9 (part-by-part table), C1 resolution |
| Q10 What happens to the existing domain types | §8.11 (type-by-type fate table), §8.12 (typed metadata replacing the four `serde_json` sites, DR-005) |

## 16. References

- `docs/rfc/RFC-SERIES-MAP.md` — ownership, dependencies, review and research allocation
- `docs/rfc/rfc-002/BASELINE-TEST-RUN.md` — executed baseline (119 Rust / 26 frontend tests)
- `docs/rfc/RFC-001-refactor-grpc.md` — D1, D2, D2b, P1, D12, S1–S12, F1..F12
- `docs/rfc/f0.2/BASELINE-AUDIT.md`, `DEPENDENCY-GRAPH.md`, `GRAPH-REPOSITORY-DESIGN.md`, `PETGRAPH-EVALUATION.md`
- `docs/bible/decisions/ADR-030`, `ADR-031`; `docs/bible/ROADMAP.md`
- `odd/tasks/refactor-grpc-and-layering.md` — F0.2 constraints and binding decision record
