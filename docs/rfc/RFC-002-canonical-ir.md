# RFC-002 — Canonical IR

## 1. Metadata

| Field | Value |
| --- | --- |
| Id | RFC-002 |
| Title | Canonical IR — the semantic fact model |
| Status | **Accepted (2026-12-09) — of the design; it does not authorize delivery, and it authorizes the IR implementation that RFC-002 §11 lists.** Proposed 2026-12-06. Acceptance rests on the audit in §14.1.1, not on this row: the fifteen binding decisions of §14.1 were measured against the tree before the status changed, and only the items that audit dispositions as satisfied or already-recorded may proceed. |
| Date | 2026-12-06 |
| Reference commit | `2c3e1f2` (`main` = `origin/main` = `2c3e1f2def2df53be9e89e68619d5da4fa7f2957`) — **re-measured 2026-12-10.** This row said `33bb4eb` (`33bb4eb5b096559fbe32ae9da93c85b2479292ac`) from 2026-12-06 until 2026-12-10, and that value stays visible here instead of disappearing into a diff. It moved because the citations in this document name `crates/` and `proto/` paths that do not exist at `33bb4eb` — the six-crate split landed after it, so `git cat-file -e 33bb4eb:crates` fails and `git cat-file -e 2c3e1f2:crates` succeeds, and a reader resolving a citation at the old commit found a tree that never held the file. Every `path:line` citation in this document was audited against the new base in the same change: each one either names, at `2c3e1f2`, the item its sentence claims, or is named in the change that made this amendment as one that could not be made true without rewriting the sentence. |
| Ratification measured at | `e9f7408` (`main` = `origin/main` = `e9f740843ee1794230c5f418bf7a2258061c1678`), measured 2026-12-09. This is the commit the audit in §14.1.1 and the state-of-the-tree table in §11 were measured at. The `Reference commit` row above is deliberately **not** rewritten: it records the commit this RFC was *written* against (`33bb4eb`), and a ratification records a new measurement beside the old one instead of editing what was already true. **Amended 2026-12-10:** the `Reference commit` row above *has* now been re-measured beside this one — to `2c3e1f2`, with its old `33bb4eb` kept visible there — because that row's citations name `crates/` and `proto/` paths the old commit never had. The sentence immediately before this note therefore no longer describes the row above; the measurement *this* row records, and the commit it names, are unchanged. |
| Branch | `refactor/layered-grpc` (created from `33bb4eb`, in sync with `origin/main`) |
| Baseline evidence | `docs/rfc/rfc-002/BASELINE-TEST-RUN.md` — 119 Rust tests, 26 frontend tests, six exit codes `0` |
| Owner | RFC-002. Ownership boundaries: `docs/rfc/RFC-SERIES-MAP.md` §3 |
| Series position | first document of the analysis series; blocks RFC-003 and RFC-004, constrains RFC-005 |
| Relations to RFC-001 | consumes without re-deriving: D1, D2/D2b, D12, S1–S12 — except P1 and S4, which DR-002 superseded (amended in place 2026-12-06). Conflicts named and resolved in §14.2/§14.3. |
| Relations to ADR-030..034 | ADR-030 (graph value object + repository) constrains §8.9; ADR-031 (layered crates) constrains §7.2; ADR-032/033/034 (transport, WebView, server) are not touched and are cited only where the IR crosses the wire |
| F0.2 ids used | `C1`, `C5`, `C6`, `C7`, `H12`, `H19` — referenced, never renumbered |
| Decision requests | DR-001, DR-002 and DR-003 were resolved by the owner on 2026-12-06 (§14.3); their consequences are applied across RFC-001, ADR-030, ADR-031 and F0.2 and recorded in `odd/tasks/refactor-grpc-and-layering.md` log entry L7. `architecture-domain` ends with zero workspace dependencies. **Amended 2026-12-06 by log entry L8:** DR-004 resolved the third-party crate question in favour of the strict option — `serde` with `derive` is the only crate `architecture-domain` may use; `blake3` and `hex` change owner to `architecture-ir`. Domain still ends with zero **workspace** dependencies. **Amended 2026-12-06 by log entry L9:** DR-005 resolved the last open question — what replaces `serde_json` inside Domain — in favour of a domain-owned typed metadata model, `MetadataMap` over `BTreeMap<String, MetadataValue>` with a `METADATA_SCHEMA_VERSION` constant, so `architecture-domain` compiles with `serde` alone and JSON conversion moves to `architecture-models`. **Amended 2026-12-09 — `DR-LF-01` and `DR-LF-02`, the two requests RFC-003 §12 addressed to this document, answered by the owner.** `DR-LF-01` asked for an outcome per core relation kind now that RFC-003 has landed; the answer is its option (b): **six kinds keep the core with a named producer, seven leave the core for the extended tier, none is removed**, which discharges the review condition §8.3 wrote into the ratification (§8.3). `DR-LF-02` asked where a partial parse is recorded; the answer is its option (b): **an additive per-source parse section in the `FactSet`, keyed by path, outside fact and snapshot identity, with the schema staying `1`** (§8.1). Neither answer reopens a decision this RFC took, and the paragraphs they close keep their original wording beside a dated note. **Amended 2026-12-09 by PR #56 (`594d6b9`):** §11's IR-2 row is restated with the derivable half that landed — `FactId` derived from content, the identity scheme version deliberately not bumped, and the other six fact-level id classes left with the step that blocks each. |
| In scope | fact shape, entity/symbol/component, relations, provenance, derived relations, versioning, identity, IR↔Domain and IR↔architecture-model boundaries, fate of existing domain types |
| Out of scope | parsing libraries (RFC-003), rule engine and query backend (RFC-004), projection APIs and scalability (RFC-005), transport and refactor schedule (RFC-001, F0.2) |

## 2. Executive summary

The repository already has an architectural model — `ArchitectureNode`, `ArchitectureEdge`, `ArchitectureGraph` and a content-addressed identity scheme (`domain/architecture/identifiers.rs`) — but **no canonical IR**: no fact model underneath those types. Every needed fact is either missing, fused into a coarse enum, or asserted without a traceable derivation.

This RFC proposes exactly one canonical source: an IR of atomic, typed, immutable facts, each with a content-derived identity and at least one evidence record, plus a strictly separated section of rebuildable derived relations. Graph analysis, `ArchitectureGraph` and projections become derived consumers with no private copy of the facts.

The decisions: define a fact (§8.1), split entity/symbol/component (§8.2), close a 13-relation core with a namespaced extension path (§8.3), require producer and rule versions plus an extracted-versus-derived marker in provenance (§8.4), make derived relations records rather than facts (§8.5), version schema/identity/extractors/rules together (§8.6), extend the existing identity scheme (§8.7), fence Domain (§8.8), demote `ArchitectureGraph` to derived while keeping it a value object (§8.9), and migrate without a second writer (§13).

**Amended 2026-12-09 (`DR-LF-01` option (b); §8.3 for the outcome, RFC-003 §8.2 for the reason per kind) — the number in "close a 13-relation core" above counts the vocabulary, which is not the core.** What the ratification closed is a **core of six kinds** — `Contains`, `Declares`, `Implements`, `Imports`, `Calls`, `Creates` — and the other seven (`References`, `Composes`, `Extends`, `DelegatesTo`, `Emits`, `SubscribesTo`, `DependsOn`) are carried by the namespaced extension path the same sentence already names, one registered descriptor each, with no kind removed and no change to the record shape (§8.3, §14.1 D-IR-03).

Dependency answer: **no new external crate** (§9). Three conflicts were recorded (§14.2) and the owner resolved all three on 2026-12-06 (§14.3): **DR-001 → option O2, answered NO** — `architecture-domain` depends on no crate outside itself, there is no domain → IR edge, `architecture-ir` stays a leaf consumed by models, application and infrastructure, and the IR → `ArchitectureGraph` assembly lives in Application; **DR-002 → option (a)** — C6 is adopted and supersedes RFC-001 P1/S4 and ADR-031, so `ManifestAdapter`/`ManifestRegistry` leave Domain, the discovery and interpretation port lives in `architecture-application::ports` split into smaller capabilities, concrete implementations live in Infrastructure, and Domain keeps only the pure models of projects, packages and manifests; **DR-003 → option (a)** — the IR is the single canonical source of information and `ArchitectureGraph` is a canonical **encoding** derived from the IR for snapshot and transfer, never the source of truth.

**Amended 2026-12-06 by log entry L8 (DR-004).** The owner answered the third-party crate question in the strict direction: `architecture-domain` may not depend on any crate outside itself, and the single exception is `serde` with `derive`, justified because the domain value objects need a stable canonical encoding and removing it would force every consumer to reimplement that encoding. Consequently the identity derivation leaves Domain for `architecture-ir` (`NodeId::from_canonical_identity`, `EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content`), identifiers stay as opaque newtypes with a hand-written lowercase hex codec, and `chrono` disappears from Domain in favour of a `Timestamp(u64)` epoch-millisecond newtype supplied by the caller. Domain gains no external dependency and the workspace gains no crate: `blake3` and `hex` migrate from domain to IR (§7.2, §8.7, §14.1 D-IR-14, §14.3 DR-004).

**Amended 2026-12-06 by log entry L9 (DR-005).** The last open question — what replaces `serde_json` inside Domain — is answered with a domain-owned typed metadata model rather than with a second exception. The four Domain sites (`node.rs:241` `NodeAttributes.extra`, `session.rs:108` `language_config`, `warnings.rs:142` and `220` `AnalysisWarning`/`with_context`, all four `HashMap<String, serde_json::Value>`) become `MetadataMap`, a `BTreeMap<String, MetadataValue>` over a closed `MetadataValue` enum — `String`, `Int`, `Float`, `Bool`, `List`, `Nested` and an explicit `Null` — stamped with a `METADATA_SCHEMA_VERSION` constant. `BTreeMap` supplies the deterministic key ordering NFR-IR-001 requires and a `HashMap` cannot provide; floats are finite-only, so a canonical encoding can never contain `NaN` or an infinity; and conversion to and from `serde_json::Value` moves to `architecture-models`, which may use `serde_json` and already depends on Domain, so transport never sees domain metadata directly. This closes **both halves** of the problem at once: the external crate leaves Domain *and* the non-deterministic ordering leaves with it, which a wrapper over a `HashMap` would not have achieved. `architecture-domain` therefore compiles with `serde` and nothing else (§7.2, §8.11, §8.12, §14.1 D-IR-15, §14.3 DR-005).

## 3. Current state: verified versus documented

### 3.1 Verified in the repository at `33bb4eb`

**Note added 2026-12-10 — how to read the status tables, and the twenty-one rows that could not be repointed.** The status tables of this document were measured at `33bb4eb`, and every `path:line` citation in this document was re-audited against `2c3e1f2` in the change that moved the Reference commit row: sixty-one anchors were corrected to the line that now names the item their sentence claims. Twenty-one items could not be repointed, because the thing they name no longer exists at `2c3e1f2`, and they keep their `33bb4eb` numbers: **§3.1** L54 (`identifiers.rs:14`, `IDENTITY_SCHEME_VERSION`, and the `blake3` 114/168/265/302 and `hex` 134/152/187/204/321 uses), L55 (`node.rs:293` / `edge.rs:121` Debug-lowercase identity inputs, and `identifiers.rs:167` `from_parts`), L56 (`SnapshotId` 252 with `from_manifest` 257, `SessionId` 217 from process state, `from_content` 348), L63 (the Domain `ManifestAdapter` port at `domain/project/mod.rs:242`), L64 (the four adapters 411/549/661/747 and `register_default_adapters` 805 inside `infrastructure/mod.rs`), L66 (that file's 2 116-line shape, its glob lines and its test modules); **§6** L144 (`Utc::now()` inside `Workspace::new()`); **§7.2** L205 (`blake3`), L206 (`hex`), L207 (`chrono` 39/41/144), L211 (the derivation-function line pairs 114/118, 168/174, 265/291, and the deprecated path at `identifiers.rs:297`); **§8.6** L464 (`SnapshotId::from_manifest`, `identifiers.rs:257`) and L467 (its input list, `identifiers.rs:257-296`); **§8.7** L494 (`from_canonical_identity` / `from_parts`, `identifiers.rs:114, 167`), L512 (`WarningId::from_content`, `identifiers.rs:348`), L516 with **§10** L696 (the `format!("{:?}")` weakness at `node.rs:293` / `edge.rs:121`), L519 (`SessionId`, `identifiers.rs:217`); **§9** L669 and L670 (`blake3` and `hex` in `identifiers.rs`); **§10** L699, L700 and L702 (G-08's port and adapter lines, G-09's `(114, 134, 152)`, G-11's `identifiers.rs:114, 134, 152, 187, 204`); **§11** L740 (IR-2's "six blockers tabulated at `:47-54`", now three). They are kept rather than rewritten because each is a true statement about the tree the section narrates — `from_manifest` was in `identifiers.rs` at `33bb4eb`, and `blake3` was a Domain crate there — and rewriting them needs prose, a dated amendment per row, which this change was not authorised to write. Closing them is therefore a pending re-audit of those sections, named here so it is not mistaken for done: the note that closes a row must say what replaced the item and where it lives now, not merely move a number.

| Area | Verified fact | Evidence |
| --- | --- | --- |
| Scale and workspace | 8 842 Rust lines, 119 real tests, 1 089 TS/TSX lines, 26 frontend tests; no root `Cargo.toml`, `crates/`, `apps/`, `proto/`, `rust-toolchain.toml`, no CI; `src-tauri` is a standalone package | `docs/rfc/rfc-002/BASELINE-TEST-RUN.md`; `docs/rfc/f0.2/BASELINE-AUDIT.md` §3; log line `root Cargo.toml: absent` |
| Domain size | 2 855 lines in 11 files (`mod` 32, `project` 303, `workspace` 153, `graph` 265, `edge` 197, `session` 249, `snapshot` 468, `node` 333, `identifiers` 379, `warnings` 442, `architecture/mod` 34) | `domain/` |
| Vocabulary | `NodeKind` 8 variants (Workspace, Project, Package, Directory, File, Module, ExternalDependency, Symbol; helpers 46/59/71); `AbstractionLevel` 4; `Viewpoint` 2; `Projection` = pair; `EdgeKind` 6 (Contains, Imports, DependsOn, Calls, Implements, Extends); `ResolutionStatus` 5 | `node.rs:13-22`, `88-93`, `98-101`, `105-108`; `edge.rs:13-27`, `87-98` |
| Evidence | `EvidenceRef { kind, location, adapter_id, context }` with `adapter_id` at 208; `EvidenceKind` 4 (Syntax, Manifest, Configuration, Semantic); `SourceLocation` zero-based 5-field range | `node.rs:202-211`, `216-221`, `145` |
| Payloads | node: `id`, `kind`, `name`, `qualified_name`, `workspace_id`, `project_id`, `package_id`, `parent_id` (262), `source_location`, `provenance`, `attributes`; edge: `id` 113, `source`, `target`, `kind`, `resolution` 121, `evidence_kind` 123, `source_location`, `provenance` | `node.rs:246-269`; `edge.rs:111-128` |
| Language metadata | `NodeAttributes.language`/`.extension`/`.ecosystem` are `Option<String>`; `extra: HashMap<String, serde_json::Value>` is a flatten escape hatch | `node.rs:226-242` |
| Identity | `NodeId`/`EdgeId`/`SnapshotId` are 32-byte BLAKE3 digests; `IDENTITY_SCHEME_VERSION: u8 = 1`; `blake3` at 114/168/265/302; `hex` at 134/152/187/204/321 | `identifiers.rs:14` |
| Identity inputs | `NodeId` = kind + workspace + name + optional qualified name/project/package joined with `\|`, kind via `{:?}` (293); `EdgeId` = source + target + `format!("{:?}", kind).to_lowercase()` (121), `from_parts` 167 | `node.rs:293`; `edge.rs:121`; `identifiers.rs:167` |
| Identity lifetimes | `SnapshotId` (252) `from_manifest` (257) mixes workspace, sorted file entries with hashes/classification/admission, `config_hash`, `analyzer_version`, sorted `adapter_versions`, `schema_version`; `SessionId` (217) = process start time + atomic counter; `WarningId::from_content` (348) is the length-prefixed deterministic pattern | `identifiers.rs:252-296` |
| Graph-level versions | `schema_version: u32` (`CURRENT_SCHEMA_VERSION = 1`), `analyzer_version: String` | `graph.rs:17, 19, 33` |
| Graph storage | `nodes: BTreeMap` 21, `edges: BTreeMap` 23, serde-skipped `outgoing`/`incoming` 26/29 rebuilt by `rebuild_indices` 168; mutators `add_node` 54, `add_edge` 63; `verify` 188, `GraphVerification` 221 | `graph.rs:11-30` |
| Projection type | `GraphProjection { projection, nodes: Vec, edges: Vec }` materialised by cloning; selectors `nodes_for_projection` 108, `edges_for_projection` 116 | `graph.rs:241-265` |
| Session status | `IndexingStatus` 11 variants, 8 non-terminal: Pending, Discovering, Hashing, Parsing, Extracting, Resolving, BuildingGraph, Verifying, then Completed, Cancelled, Failed | `session.rs:15-38` |
| Session progress | `IndexingProgress` has `status`, `total_files`, `processed_files`, `current_file`, `message`, `eta`, `warning_count`, `error_count` — one file counter, no per-stage fields | `session.rs:57-74` |
| Statuses actually emitted | only `Discovering` (462, 472), `Hashing` (500), `Verifying` (558, 605) plus terminal values; `Parsing`, `Extracting`, `Resolving`, `BuildingGraph` are declared and DTO-mapped (`crates/architecture-models/src/models.rs:242-245@sha256:084ba446a2c18cd2`) but set by no production code | `crates/architecture-infrastructure/src/indexing_coordinator.rs` |
| Manifest port | `ManifestAdapter`, 5 methods: `id` 244, `manifest_patterns` 247, `detect_projects` 250, `extract_packages` 257, `extract_dependencies` 260; `ManifestRegistry` 267 | `domain/project/mod.rs:242` |
| Manifest implementations | 4 adapters: Cargo 411, Npm 549, Pnpm 661, TsConfig 747; registered by `register_default_adapters` 805 | `infrastructure/mod.rs` |
| Manifest models | `Project` 75, `Package` 151, `PackageDependency` 214, `DependencyKind` 231, `ProjectKind` 11 | `crates/architecture-domain/src/project/mod.rs` |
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
| Provenance depth | `adapter_id: Option<String>` (`node.rs:208`) | adapter version, rule id/version, extracted-vs-derived marker, source fact ids, content hash |
| Derived-relation traceability | `provenance: Vec<EvidenceRef>` on edges (`edge.rs:127`) | any link from a derived edge to the facts and rule behind it |
| Versioning | graph `schema_version: u32`, `IDENTITY_SCHEME_VERSION: u8`, adapter versions inside `SnapshotId` | extractor version on fact identity; rule version anywhere |
| Canonical source | `ArchitectureGraph` materialised and mutable (`graph.rs:54, 63`) | no authority rule stating it is derived |

## 4. Problem statement

The product must answer "why does the system believe this architecture?". Today it cannot, for four structural reasons.

1. **The vocabulary is too small and too coarse.** 6 of 13 relations exist and every declaration becomes `Symbol`, so a manifest that *declares* a dependency, a component that *composes* two files, and an emitter/subscriber pair are inexpressible; consumers hide data in `NodeAttributes.extra` or drop it.
2. **Nothing carries the reason.** `EvidenceRef` records which adapter asserted something, not which version, which rule, or whether it was extracted or derived, so every consumer that must explain a relation (warning, detection result, viewer tooltip) re-derives the explanation and disagrees.
3. **There is no fact layer, so there is no single source of truth.** `ArchitectureGraph` is storage, mutation target, snapshot and transfer type at once (`graph.rs:11-30, 54, 63, 241`). F0.2 raised this as C1 and deferred it; left open, RFC-004 cannot own a query structure and RFC-005 cannot own a projection without duplicating facts.
4. **Versioning is fragmented.** Schema version only at graph level (`graph.rs:17`), identity scheme version only in identifiers (`crates/architecture-ir/src/identity.rs:20@sha256:25c30f8870e486eb`), extractor versions only inside the snapshot identity (`crates/architecture-ir/src/identity.rs:235@sha256:7a30b40bdaff3cb1`) — so a re-extraction with a new extractor version produces the same `NodeId` for a changed fact, exactly the case where a cache, index or delta must be invalidated.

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
| FR-IR-016 | Resolution is recorded per relation and is not an identity input: changing resolution preserves the id, changing kind does not. | `EdgeId` is derived from source/target/kind while `resolution` is a mutable field (`edge.rs:113, 121`); the invariant must be stated, not accidental. | P1 | Two relations differing only in resolution have equal ids; differing only in kind have different ids. | FR-IR-003, FR-IR-009 |
| FR-IR-017 | Canonical ordering and serialization are total and stable: equal contents ⇒ identical bytes, whatever the construction order. | Equivalence proofs, fixtures and delta comparison depend on it. | P0 | Shuffled construction and shuffled map iteration produce identical bytes; a checked-in golden document is compared by test. | FR-IR-008 |
| FR-IR-018 | Each fact records whether it was extracted, declared, inferred or derived; a derived fact is never a legal input to the extracted-fact path. | A consumer or cache must never confuse the two. | P1 | Presence asserted on every fact class; a derived fact is rejected by the extracted-fact writer. | FR-IR-005, FR-IR-007 |

**Amendment 2026-12-06 (DR-004, log entry L8).** FR-IR-009 keeps its acceptance criteria unchanged, but the derivation it depends on is not a Domain concern any more: the id **types** stay in `architecture-domain` while the functions that compute them move to `architecture-ir` with the identity module that owns them, and they take their own canonical input structs instead of Domain types, built by the Application mapper. FR-IR-013's criterion `cargo tree -p architecture-domain --depth 1 -e normal` is tightened by D-IR-14: the output must list `serde` and no other third-party crate.

**Amendment 2026-12-06 (DR-005, log entry L9).** FR-IR-012's "language detail lives in namespaced attributes" and FR-IR-015's "unknown attribute namespaces survive canonical round-trip" are met by the typed metadata model of §8.12 rather than by a JSON map. The namespaced values are `MetadataValue` variants inside `MetadataMap`; the total ordering that makes FR-IR-015's byte-for-byte comparison meaningful is `BTreeMap`'s; and the version that keeps an unknown namespace readable across a shape change is `METADATA_SCHEMA_VERSION`. FR-IR-013's tightened criterion becomes literal rather than aspirational: `serde_json` is no longer a crate Domain forbids while still importing, it is a crate Domain no longer names at all.

**Amendment 2026-12-09 (RFC-003 acceptance; `DR-LF-01` option (b), §8.3 for the outcome, RFC-003 §8.2 for the reason per kind).** FR-IR-003's row keeps its wording and the obligation it states is restated, because the count there is the size of the vocabulary and not the size of the core. The relation core covers **six** kinds in one closed enum — `Contains`, `Declares`, `Implements`, `Imports`, `Calls`, `Creates` — of which four keep a name that exists today, so no consumer and no identity breaks on a rename; the other seven, `DependsOn` and `Extends` among them, are extended kinds whose names are preserved verbatim behind a namespace and a registered descriptor (FR-IR-004). The acceptance criteria follow the split: the six core kinds are constructible, round-trip canonically and each has a documented direction contract, pinned by a golden fixture that asserts the exact **six-name** core set; the seven extended kinds keep their spelling, round-trip as extended kinds, and are preserved rather than interpreted where no producer attributes them yet (FR-IR-015). §11's IR-5 gate is that fixture, and §8.3's "nothing may belong to both" is what keeps the two lists from overlapping.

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

**Amendment 2026-12-06 (DR-004, log entry L8).** NFR-IR-001 gains a determinism source this RFC did not claim before: `Workspace::new()` reads the wall clock inside Domain (`domain/workspace/mod.rs:144`, `created_at: chrono::Utc::now()`), so Domain construction is not a pure function of its inputs. With `chrono` removed from Domain and `created_at`/`last_indexed_at` (`workspace/mod.rs:40, 42`) replaced by a `Timestamp(u64)` epoch-millisecond newtype supplied by the caller, Domain becomes deterministic, which is what the IR determinism contract requires. NFR-IR-006 is enforced over third-party crates as well: Domain's dependency table contains exactly one entry, `serde`.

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
| `architecture-ir` **NEW** | *(no workspace crate; only `serde`, `blake3`, `hex`, `thiserror`)* — **amended 2026-12-06 by DR-004 (log entry L8):** `blake3` and `hex` arrive here by transfer from `architecture-domain`, together with the identity module and its four derivation functions; the crate's dependency budget is unchanged, so no crate is added to the workspace. It stays a leaf whose consumer **budget** is three crates — `architecture-models`, `architecture-application`, `architecture-infrastructure` — which is DR-001's permission and not a measurement; the measured state on 2026-12-09 is in the dated amendment under this table | `architecture-domain`, `-models`, `-application`, `-infrastructure`, `-transport-grpc`, `apps/desktop`, `tauri`, `petgraph`, `tonic`, `prost`, `rayon`, `ron`, `tree-sitter` (any grammar or wrapper), `oxc`, `syn`, any rule engine |
| `architecture-domain` **UNCHANGED** | *(no workspace crate — DR-001 option O2, 2026-12-06: no domain → IR edge)* — **amended 2026-12-06 by DR-004 (log entry L8):** `serde` with `derive` only. It is the single permitted third-party crate, and `blake3`, `hex` and `chrono` leave Domain (see the third-party crate rule below) | `architecture-ir`, models, application, infrastructure, transport, desktop, `tauri`, `petgraph`, `tonic`, `prost`, `rayon`, `ron`, any parser |
| `architecture-models` | `architecture-ir`, `architecture-domain` (**NEW edge to IR** if a DTO exposes an IR fact) — **amended 2026-12-06 by DR-005 (log entry L9):** third-party `serde_json` is permitted here for the `MetadataValue` ↔ `serde_json::Value` conversion, so this row is the conversion boundary and no `serde_json` type crosses into Domain | application, infrastructure |
| `architecture-application` **CHANGED** | `architecture-ir`, `architecture-domain`, `architecture-models` (and owns the IR → `ArchitectureGraph` assembler, DR-001 option O2) — **classified in the amendment of 2026-12-10 below: `architecture-models` is a permission that changed, `architecture-ir` a permission that stands with no measurement yet** | infrastructure, transport, `tauri`, `petgraph`, `tonic`, `prost`, `rayon`, any parser or rule engine |
| `architecture-infrastructure` | `architecture-ir`, `architecture-domain`, `architecture-application` | transport, `tauri` |
| `architecture-transport-grpc` | `architecture-application`, `architecture-domain` (**not** IR — the wire is a DTO concern; **not** `architecture-models`, removed 2026-12-09) | infrastructure, IR, `tauri` |
| `apps/desktop` (host) | all of the above | — (only crate allowed to depend on `tauri`) |

**Amendment 2026-12-09 — the `architecture-transport-grpc` row (F2), corrected before acceptance.** This RFC was still `Proposed`, so this is a stale proposal corrected in place and not an accepted decision retro-edited. The row above said `architecture-models` was permitted and `domain` was forbidden; both halves were wrong against the tree. `architecture-models` was **removed on 2026-12-09** (issue #40, `Q1`): no file under `crates/architecture-transport-grpc/src/` ever named it, so the declaration was a false statement in the crate graph — `crates/architecture-transport-grpc/Cargo.toml:15@sha256:911c0ff6476c40c8` records the removal, and `:20` declares the crate this row now lists. `architecture-domain` has been **permitted since F6a on 2026-12-07** (`crates/architecture-transport-grpc/Cargo.toml:7@sha256:f9f4159a70e0793e` declares `architecture-application`, `:20` declares `architecture-domain`): the conversion module cannot turn a proto request into a `PathBuf` or a `WorkspaceId` without naming the domain vocabulary that application's public surface returns. That amendment is recorded in RFC-001 §6.2 (F6a, log entry L32), in the `ADR-031` row of `docs/bible/DECISIONS.md`, in `docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md` and in `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3; RFC-002 had simply never carried it. The absolute prohibitions stand: no `architecture-infrastructure`, no IR, no `tauri`.

**Amendment 2026-12-09 — the `architecture-ir` consumer count (F3): budget and measurement, labelled separately.** "Exactly three workspace consumers (models, application, infrastructure)" was written as a **dependency budget** — the set DR-001 and DR-004 permit — and has been read since as a measurement. Both are now stated, each labelled. **Budget:** `architecture-models`, `architecture-application` and `architecture-infrastructure` may declare the IR; nothing else may. **Measured at `e9f7408` on 2026-12-09:** `architecture-infrastructure` declares the IR as a normal dependency; `architecture-models` declares it under `[dev-dependencies]` only, for one DTO test that derives a warning identity, so it is a test-time consumer and not part of the runtime graph; and `architecture-application` declares **no IR edge at all** — `cargo tree -p architecture-application --depth 1 -e normal` lists `architecture-domain` alone. The reason one of the three budgeted consumers is absent is stated plainly: the IR → `ArchitectureGraph` assembler this section assigns to Application does not exist yet, because no IR fact type exists yet (`crates/architecture-ir/src/` holds `lib.rs` and `identity.rs`). **Corrected 2026-12-09 — the conclusion stands and its reason does not.** The assembler still does not exist, so Application's absent IR edge is unchanged, but both halves of the stated reason were falsified by the two issues that landed after `e9f7408`: IR-1 shipped the canonical `FactSet` and `Fact` in issue #51 (`1eedc1d`) and IR-2's derivable half shipped `fact_id` in issue #56 (`594d6b9`), so `crates/architecture-ir/src/` holds five files — `attribute.rs`, `canonical.rs`, `fact.rs`, `identity.rs`, `lib.rs` — and a fact type does exist; what is missing is IR-9, so nothing yet consumes a document.

**Amendment 2026-12-10 — the `architecture-application` row (F4): two entries, and they are not the same kind of claim.** The column above is *may depend on*, so a row at this table is a **permission** and not a measurement of the tree; both entries are read that way, and each says which of the two it is. **`architecture-models` — a target that changed, not a false statement about the tree.** F4 removed the `application → models` edge on 2026-12-07 in `6763ee6` because nothing in the crate ever named a model type, so the permission this row recorded no longer stands and the manifest is the authority: `crates/architecture-application/Cargo.toml` declares `architecture-domain` alone. The row above keeps its wording, because the permission was real when it was granted. **`architecture-ir` — a permission that stands with an absent measurement.** DR-001 option O2's consumer budget still permits the IR here, and this RFC assigns the IR → `ArchitectureGraph` assembler to Application, but the manifest declares no IR edge at all: measured at `eb33175`, `crates/architecture-application/Cargo.toml` lists `architecture-domain` alone, and what is missing is IR-9 and not a permission (the dated amendment on the IR consumer count above records the same measurement at `e9f7408` and the same missing step). Neither entry is deleted from the row: a permission that was withdrawn and a permission whose consumer is not built are corrected by different notes, and erasing either would hide which one happened. The prohibitions are unchanged — no infrastructure, no transport, no `tauri`, no `petgraph`, no `tonic`, no `prost`, no `rayon`, no parser and no rule engine.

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

The IR is deliberately **not** a `architecture-domain` dependency. DR-001 was answered **NO** (option O2) on 2026-12-06: Domain depends on no crate outside itself, so no domain → IR edge exists, `architecture-ir` remains a leaf whose consumer **budget** is three crates (`architecture-models`, `architecture-application`, `architecture-infrastructure`) — a permission, not a measurement (2026-12-09 amendment under the crate table) — and the assembler that turns IR facts into the derived `ArchitectureGraph` lives in Application, which may depend on both (§14.2 CF-01, §14.3 DR-001). That assembler does not exist yet, which is why `architecture-application` declares no IR edge today. Domain's row is therefore the F0.2 row, unchanged in its workspace edges.

**Third-party crate rule, decided 2026-12-06 (DR-004, log entry L8).** Domain may depend on no crate outside itself except `serde` with `derive`, and that exception exists for exactly one reason: the domain value objects need a stable canonical encoding, and removing `serde` would force every consumer — models, application, infrastructure, transport and every test — to reimplement that encoding. The rule is stated with counts rather than adjectives, verified in the repository at `33bb4eb`:

| Crate | Uses in `architecture-domain` | Where | Fate |
| --- | --- | --- | --- |
| `blake3` | 4 | `domain/architecture/identifiers.rs` only: `use blake3::Hasher` at 114, 168, 265, 302 | **migrates to `architecture-ir`** with the derivation functions |
| `hex` | 22 occurrences, of which 12 are `hex::` call sites | `domain/architecture/identifiers.rs` only, at 134, 139, 150, 152, 154, 187, 191, 202, 204, 206, 321, 325 (`hex`, `short_hex`, `Display`, `FromStr`) | **migrates to `architecture-ir`**, partly replaced by the hand-written codec (§8.7) |
| `chrono` | 3 | `domain/workspace/mod.rs`: `created_at` 39, `last_indexed_at` 41, `Utc::now()` 144 | **removed**; replaced by `Timestamp(u64)` (§8.11) |
| `serde` | 36 | 9 files: `architecture/{edge,graph,identifiers,node,session,snapshot,warnings}.rs`, `project/mod.rs`, `workspace/mod.rs` | **stays** — the recorded exception |
| `serde_json` | 4 | `node.rs:241` (`NodeAttributes.extra`), `session.rs:108` (`language_config`), `warnings.rs:142` (`AnalysisWarning.context`) and `warnings.rs:220` (`AnalysisWarning::with_context`); all four are `HashMap<String, serde_json::Value>` | **retired 2026-12-06 (DR-005, log entry L9): 0 uses in Domain.** All four sites become the domain-owned `MetadataMap`/`MetadataValue` model of §8.12; conversion to and from `serde_json::Value` moves to `architecture-models` |

The four derivation functions this decision moves are `NodeId::from_canonical_identity` (114/118), `EdgeId::from_parts` (168/174), `SnapshotId::from_manifest` (265/291) and `WarningId::from_content` (348). `WarningId::from_content` derives its id from a length-prefixed canonical string rather than a digest, so it moves with the module but drags no hashing crate. The fourth `blake3` site (302/312) is the deprecated legacy `SnapshotId::from_parts`, whose doc-comment already announces its removal (`identifiers.rs:297`, `#[deprecated]`): under the strict rule that path cannot stay in Domain, so it is deleted with the deprecated path rather than migrated.

The derivation functions move with the identity module and take their own canonical input structs rather than Domain types; the Application mapper builds those inputs from Domain values. Consequence, stated explicitly because it is the reason the edge table still has one row fewer than the crate count: `architecture-ir` does not depend on `architecture-domain` and `architecture-domain` does not depend on `architecture-ir`, so this decision adds **zero** edges between them.

Domain's gate is therefore narrower than the F0.2 wording: `cargo tree -p architecture-domain --depth 1 -e normal` must list exactly one entry, `serde`, and no workspace crate. The `serde_json` escape hatches this RFC retires are counted where they live: `node.rs:241` (`extra`), `session.rs:108` (`language_config`) and `warnings.rs:142, 220` (`context`). They are a consequence of the strict rule, not a second exception — §8.11 already assigns `extra` to the IR's typed plus namespaced attribute path and G-12 owns the same move — so the `serde`-only row is reached by removing those four sites, and their replacement shape is an F1/F2 detail with no crate impact.

**Superseded in part on 2026-12-06 by DR-005** (log entry L9): the replacement shape is no longer an open F1/F2 detail. All four sites become the domain-owned `MetadataMap`/`MetadataValue` model of §8.12 — a `BTreeMap<String, MetadataValue>` with a closed value enum, a finite-float rule, an explicit `Null` and a `METADATA_SCHEMA_VERSION` constant — and the `serde_json` conversion moves to `architecture-models`, which may use the crate and already depends on Domain. `serde_json` is therefore **0** inside Domain not because the imports are forbidden while still present but because the four uses are gone; the sentence above stands as the record of the original intent and of the fact that no crate is added to the workspace by either decision.

### 7.3 Composition-root implication

- **Nothing constructs its own producer.** The IR store, extractor registry, rule set and analysis backend are constructed once in `apps/desktop` and injected; Application receives IR-facing ports and never names a concrete extractor, adapter or engine, which is why it gains an IR edge but no parser edge.
- **The IR → `ArchitectureGraph` assembly is Application's.** Because Domain has no IR edge (DR-001 option O2), the one component that consumes IR facts and produces the derived graph value object is an Application concern: it depends on both the IR and the existing Domain models, and Domain never learns that an IR exists.
- **Manifest interpretation becomes a port, not a domain trait.** Per C6 (adopted, DR-002 option a) `ManifestAdapter` and `ManifestRegistry` leave Domain: the discovery and interpretation port is defined in `architecture-application::ports`, split into smaller capabilities (manifest pattern and capability declaration, project detection, package reading, dependency reading), and the four concrete implementations stay in Infrastructure (`crates/architecture-infrastructure/src/manifest.rs:10, 157, 274, 358@sha256:52ad0e43eb51c14c`); Domain keeps only the pure models of projects, packages and manifests (`crates/architecture-domain/src/project/mod.rs:11, 75, 151, 214, 231@sha256:ee7e994002b6f158`).

**Amendment 2026-12-09 — the port granularity that changed during execution (F4).** This section, and the DR-002 resolution recorded in §14.3, describe the port as "split into smaller capabilities" — four of them. What landed on **2026-12-08 (issue #37, log entry L37)** is **one trait with five required methods**: `ManifestAdapter`, declaring `id`, `manifest_patterns`, `detect_projects`, `extract_packages` and `extract_dependencies` (`crates/architecture-application/src/ports.rs:228@sha256:b72b157833b05f75`, methods at `:230-242`) — the four capabilities plus the identifier that names the adapter, which is what `producer.id` will carry (§8.4). The reason is recorded where the trait is declared (`ports.rs:210-217`): the unit of selection is the manifest format, so one consumer holds one adapter object and no consumer owns an object that needs a single capability; the per-capability split "stays available for the day a consumer needs it". D-IR-12 is unaffected, because it binds *an Application port* and not a port count, and `FR-IR-013` is satisfied either way. This note qualifies the §14.3 text beside it and does not edit it: an accepted resolution is closed with a dated note in this repository, never rewritten.

**Amended 2026-12-09 — the `architecture-ir` consumer budget, measured.** §7.2 is corrected above; the short form for this bullet: the IR edge Application holds **did not** arrive with the assembler, which still does not exist — it arrived on 2026-12-11 with RFC-003 §7.2's `LanguageFrontend` port, whose return type is IR fact vocabulary.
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

Explicitly **not** facts: derived relations and derived components (§8.5), projections, warnings, session state. A warning is a diagnostic about facts — which keeps the existing `WarningCollection` (`crates/architecture-domain/src/architecture/warnings.rs:231@sha256:d05063dd1a02e9cd`) out of the IR.

**Added 2026-12-09 — the document carries a parse section, and it is not a fact (RFC-003 §12 `DR-LF-02`, answered with its option (b)).** The document this RFC defines — `FactSet`, the versioned envelope in `crates/architecture-ir/src/fact.rs:494@sha256:01b8e785020bedac` — gains, beside its facts and additively, a per-source parse section keyed by canonical workspace-relative path: `parses: BTreeMap<String, ParseRecord>`, with `ParseRecord { status, frontend: { id, version } }` and `ParseStatus` = `Complete` | `Partial { ranges }` | `Failed { ranges }`. RFC-003 §8.7 specifies the shape, the three states and why three rather than two; this section records only what this RFC owns — that the document has the section, that the section is additive, and that it touches no identity and no version.

**Why it is additive rather than a new fact class.** A parse status is a statement **about a source**, not a fact about the architecture: it says a file was read completely, partially or not at all, and says nothing about what the code is. Four consequences put the fact classes out of reach. First, a fact is immutable but **supersedable** — a correction is a new fact plus a supersession record (§8.1 property 5) — and a parse status must not be supersedable by another producer, because two frontends do not *agree* about whether a file parsed: one of them parsed it. Second, a fact is attributed: it carries evidence, a producer **version** and a mode (§8.4), whereas a parse record carries the identity of the frontend that attempted the parse and nothing else. Third, a fact has an identity derived from its assertion (§8.7), while this record is keyed by the path it describes and must never become an identity input. Fourth, this section already lists what is explicitly not a fact, and a diagnostic about an extraction is the closest relative of a warning: RFC-003 §12 `DR-LF-02` rejected the new-fact-class option for exactly this — it would make a diagnostic supersedable as if it were evidence and give it an identity it does not have.

**It changes no identity and no schema version.** The record is keyed by path and is no term of `FactId`; parse state is already excluded from a snapshot's file entries by the type's own documentation (`crates/architecture-ir/src/identity.rs:188-193@sha256:4a9eefbd2fe9f6b8`); so changing a parse record changes neither a fact id nor a `SnapshotId`, and RFC-003 §8.7 requires a test asserting both directions. The document schema stays `1`: §8.6's rule is additive ⇒ minor, and only a removal, a rename or a change of meaning bumps the major. It does change the canonical **bytes** of every document, so a decoder that walks the document in order is updated once — today that is the golden-vector tests and nothing else (§11), and no stored document exists to migrate before Phase 7.

**Corrected 2026-12-09 — that sentence measured a document that did not yet carry
mandatory evidence (issue #63, IR-4).** "The document schema stays `1`" is true of the
parse section and false as a claim about the document once §8.4's evidence became
mandatory: that change alters the shape of every fact and raised `IR_SCHEMA_VERSION` to
`2`. Read the two together and both stay true — the parse section bumps neither the
schema nor any identity, and §8.6 holds the version the document itself carries. The
`1 → 2` was produced by the evidence obligation, not by this section.

### 8.2 Entities, symbols and components (Q2)

| Notion | What it is | Identity inputs | Extensional or derived | Relation to today |
| --- | --- | --- | --- | --- |
| **Entity** | a thing existing independently of any declaration: workspace, project, package, directory, file, module | workspace scope + entity kind + canonical relative path or package coordinate | extensional | splits `NodeKind` (`Workspace`…`Module`, `ExternalDependency`), `node.rs:13-22` |
| **Symbol** | a declaration **inside** a container: function, type, trait, class, interface, const, field, binding | container id + symbol kind + declared name + ordinal **only on repeated names** | extensional | today all of these are `NodeKind::Symbol` |
| **Component** | an architectural grouping naming a set of entities and/or symbols; what a level/viewpoint displays | component namespace + component key (+ derivation id when derived) | derived **or** declared; never syntax-derived | absent |

Consequences:

- **Containment is a relation, not a parent field.** `ArchitectureNode.parent_id` (`node.rs:262`) duplicates a `Contains` relation; in the IR a `parent` accessor is a derived index that may never be written independently (no-fork rule).
- **A component owns no facts** — removing every component must lose no fact, which is the test that a component is genuinely derived.
- **A symbol has exactly one container:** a declaration visible in two scopes is two symbols, and resolution is what unifies them, not identity. **`ExternalDependency` is an entity, not a relation**, so `DependsOn`/`Declares` serve internal and external targets with the same kind.

### 8.3 Relations and extensibility (Q3)

**Core set — closed at six kinds, with the other seven in the extended tier.** The left column preserves today's spelling exactly; `Change` states what moves besides presence, and the added `Tier` column states which tier a kind lives in now. **Amended 2026-12-09 — this heading said "Core set — closed, 13 kinds", and the outcome of the review below is what supersedes it:** thirteen was the size of the vocabulary, and it is not the size of the core; the core is closed at the six kinds the review kept, and the seven it deferred are extended-tier entries, because the tier is where a kind lives and not a second copy of it (`DR-LF-01` option (b), outcome below).

| # | Kind | Direction contract | Extensional | Change | Tier | In today's model | Producer today |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `Contains` | container → contained | yes | unchanged (`edge.rs:15`) | core | yes | **no** |
| 2 | `Imports` | importer → imported | yes | unchanged (`edge.rs:17`) | core | yes | **no** |
| 3 | `DependsOn` | consumer → provider | yes | unchanged (`edge.rs:19`) | extended | yes | **no** |
| 4 | `Declares` | declaring scope → declared thing | yes | **new** | core | no | **no** |
| 5 | `Composes` | whole → part, where the part outlives the whole | yes | **new** | extended | no | **no** |
| 6 | `References` | referencing site → referenced thing, weaker than `Imports` | yes | **new** | extended | no | **no** |
| 7 | `Calls` | caller → callee | yes | unchanged (`edge.rs:21`) | core | yes, marked "future" in its own doc comment | **no** |
| 8 | `Implements` | implementing → implemented | yes | unchanged (`edge.rs:23`) | core | yes, marked "future" | **no** |
| 9 | `Extends` | derived → base | yes | unchanged (`edge.rs:25`) | extended | yes, marked "future" | **no** |
| 10 | `Creates` | creator → created entity or symbol | yes | **new** | core | no | **no** |
| 11 | `DelegatesTo` | delegator → delegate, forwarding work | yes | **new** | extended | no | **no** |
| 12 | `Emits` | emitter → emitted event or channel | yes | **new** | extended | no | **no** |
| 13 | `SubscribesTo` | subscriber → subscribed event or channel | yes | **new** | extended | no | **no** |

**What the last two columns mean, and why "no" is the information.** *In today's model* is vocabulary: whether `EdgeKind` can name the kind at all (`edge.rs:13-27`) — 6 yes, 7 no, which is the gap §3.3 and G-01 already record. *Producer today* is emission: whether any production code constructs an `ArchitectureEdge` of that kind. **Measured 2026-12-09 at `e9f7408`: none of the thirteen has a producer**, because no production code constructs an `ArchitectureEdge` anywhere. `grep -rn 'ArchitectureEdge {' --include=*.rs crates/ apps/` returns the type definition (`edge.rs:111`) plus two test helpers (`crates/architecture-infrastructure/src/graph/contract_suite.rs:65@sha256:110bdbe9bb3ed740`, `crates/architecture-infrastructure/tests/petgraph_equivalence.rs:73@sha256:110bdbe9bb3ed740`); `grep -rn 'insert_edge\|insert_node' --include=*.rs crates/architecture-application/src apps/desktop/src-tauri/src` is empty; and the application's graph read path is a stub that returns `ApplicationError::InvalidState { message: "not implemented yet" }` (`crates/architecture-application/src/application.rs:216@sha256:5f05528487ed326a`). The thirteen "no" values are not a defect of this RFC: they say that the relation vocabulary is designed ahead of every producer, which is exactly why the review condition below is part of the ratification.

**Review condition — accepted scope in exchange for a dated review, 2026-12-09.** Ratifying all thirteen kinds is accepted scope (§14.4, and ROADMAP Phase 3 lists three of them for the MVP). In exchange: **when RFC-003 is accepted, this core set is reviewed against what producers actually emit**, and each kind takes exactly one of three outcomes — **keep** with a named producer and a plan for it, **defer** out of the core until a producer exists, or **remove**. The review is triggered by RFC-003's acceptance and not by a date, it is recorded as an amendment to this section, and no kind may stay in the core with no producer and no plan after it. The extended tier of §8.3 is not a substitute for that review: a kind kept in the core is a permanent identity input (`RelationId`, §8.7), while an extended kind is namespaced and can be withdrawn. **Closed 2026-12-09 — the review this condition promised has run, and its outcome is the paragraph below (RFC-003 §8.2 for the reason per kind, §12 `DR-LF-01` for the decision).** The condition above stands beside this note with a single word corrected: it named its own trigger twice — "when RFC-003 lands" and "triggered by RFC-003's acceptance" — as if those were two moments, and they are one moment, so both now say acceptance. **Amended 2026-12-09 — the scope claim in the first sentence is superseded by the outcome below, and only that claim changes:** "Ratifying all thirteen kinds" stated the size of the vocabulary this section ratified, which never was the size of the core it ratified, so what the ratification accepted is six core kinds with a named producer and seven extended kinds (§14.4 for the accepted scope, the outcome below for the split). Every other sentence stands as written, the parenthetical included, and the parenthetical is still true: the vocabulary holds all of them and ROADMAP Phase 3 names three of its kinds for the MVP, of which `DependsOn` is now extended.

**Outcome of the review, 2026-12-09 — 6 keep the core, 7 leave for the extended tier, 0 removed (`DR-LF-01` option (b), each reason taken from RFC-003 §8.2, where it was measured against the grammar rather than remembered).** Every kind took one of the three outcomes the condition allows. **Six keep the core with a named producer**, the Rust frontend RFC-003 defines: `Contains` (pure tree — `mod_item` nesting, `mod` with a body), `Declares` (`function_item.name`, `struct_item.name`, `trait_item.name`, `const_item`, `field_declaration.name` — pure tree), `Implements` (`impl_item` together with its `trait` field, syntactic), `Imports` (`use_declaration.argument`, syntactic, with the target from RFC-004 or from a package entity the manifest side already names), `Calls` (`call_expression.function`, syntactic, gated on RFC-004 naming the callee) and `Creates` (`struct_expression.name`, syntactic, gated on RFC-004 naming the constructed type) — for those last two a producer is named and the plan is the gate, which `DR-LF-03` put to RFC-004, so the gate is not a missing producer. **Seven leave the core for the extended tier, which is where they live now** — namespaced, registered per the descriptor table below, and preserved but not interpreted where no frontend attributes them yet (FR-IR-015), which is exactly what `defer` means here: `References` (every identifier is a potential reference, so without resolution it is noise), `Composes` (the syntax exists and the semantics do not — a Rust field is destroyed with its owner unless it is `Arc`/`Rc`, and this kind requires the part to outlive the whole), `Extends` (Rust has no inheritance; supertraits are the nearest thing and are not this, and the grammar has no inheritance node at all), `DelegatesTo` (not statically detectable without understanding what a method forwards), `Emits` (needs framework knowledge a syntax tree does not carry), `SubscribesTo` (a subscription is a registration at runtime, not a shape in the text) and `DependsOn`, the one deferral with an identified producer candidate. **`DependsOn` leaves the parser's core and not the vocabulary:** a dependency declared for a package is a manifest fact and not a parser fact at all, the manifest adapters are its producer candidate (`crates/architecture-infrastructure/src/manifest.rs`, already Application ports per RFC-003 §12, issue #37), and ROADMAP Phase 3 therefore still needs `Contains`, `Imports` **and** `DependsOn` for the MVP. **None of the thirteen is removed:** the vocabulary still holds all thirteen, the seven changed tier instead of being deleted, and the core is six.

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

1. **`kind` is the only identity-bearing classifier.** Relations differing only in resolution or attributes share an id; differing in `source`, `target` or `kind` do not (FR-IR-016) — which preserves today's `EdgeId` behaviour (`crates/architecture-ir/src/identity.rs:175@sha256:1889c16d231274ad`).
2. **`resolution` is a reference to a fact.** Today it is inline (`edge.rs:121`); as a `ResolutionFact` one resolution can serve several relations and carries its own evidence saying why it is `Unresolved`, which is what RFC-004 needs to stop fabricating edges.
3. **Extensional kinds may not encode interpretation:** "this module belongs to the persistence layer" is a derived relation or a component, never an extensional kind.

**Extensibility — two tiers, nothing may belong to both.**

- **Tier 1, core (closed).** The six rows the table above marks `core` — `Contains`, `Declares`, `Implements`, `Imports`, `Calls`, `Creates`; exhaustive matching is stable; a new core kind requires a schema version bump. **Amended 2026-12-09 — this line said "The 13 kinds above", and the outcome of the review above is what supersedes it:** the core is closed at the six named here, which are the ones the review kept with a named producer, and the other seven are not core.
- **Tier 2, extended (open).** `Extended { namespace, kind }` with a mandatory namespace of the form `owner:kind` (`rust:trait_method`, `ts:jsx_child`, `analysis:layer_violation`), and every extended kind needs a registered descriptor. **This tier is where the seven kinds the review deferred live now — a namespaced key plus a registry row each, not a second mechanism and not a copy of the core:** `References`, `Composes`, `Extends`, `DelegatesTo`, `Emits`, `SubscribesTo` and `DependsOn`, the last of which is the one deferral whose producer candidate is already named, the manifest adapters, so a package dependency is emitted as an extended kind rather than as a parser core one. Until a row for one of them lands it is preserved but not interpreted (FR-IR-015), exactly as for any other extended kind:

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

An **evidence record** is one assertion attributed to one producer, at one place in analysed content,
carrying what a consumer needs to invalidate it. A fact has at least one record; records are added and
never replaced. The record is written out in full here, on 2026-12-09, because the ratification of this
section is what RFC-006 §10.6 was waiting for.

| Field | Required | Today | What it is | Why it is required |
| --- | --- | --- | --- | --- |
| `kind` | **required** | `EvidenceKind`, 4 variants (`node.rs:204`; enum at `node.rs:216`) | the partition consumers switch on | a record with no kind cannot be routed or filtered |
| `location` | **required** | `SourceLocation`, zero-based, 5 fields (`node.rs:206`) | where in the analysed content | an assertion with no place cannot be checked or displayed |
| `producer.id` | **required, non-empty** | `adapter_id: Option<String>` (`node.rs:208`) | who asserted it | an anonymous assertion is unattributable, and §8.6's invalidation has nothing to compare |
| `producer.version` | **required** | **absent** | which version of that producer | §8.6's cache and delta invalidation is **unsound** without it, not merely less efficient: a cache keyed on a fact whose evidence does not name the producer version cannot tell `re-extracted by 1.2` from `re-run by 1.1`, so it either discards valid facts or serves a stale one under a fresh document identity |
| `rule.id`, `rule.version` | **required for derived facts; must be absent for extracted facts** | **absent** | which rule justified it | a derived fact without a rule cannot be explained or rebuilt, and `DerivedRelationId` takes both as identity inputs (§8.5 rule 3, §8.7) |
| `mode` | **required** | **absent** | `Extracted`, `Declared`, `Inferred` or `Derived` | FR-IR-018: a consumer and a cache must never confuse an inference with an extraction, and a derived fact is never a legal input to the extracted-fact writer |
| `content_hash` | **required** | **absent** | BLAKE3 hash of the exact content analysed | FR-IR-006: editing a file without changing its path must invalidate its evidence |
| `snapshot_id` | on the document, inherited by every fact | graph only (`graph.rs:15`) | the scope of the assertion | a fact outside a snapshot is a fact nobody can invalidate (§8.1 property 4) |
| `inputs` | **non-empty for derived facts, empty otherwise** | **absent** | the fact ids it came from | FR-IR-007: the chain a detection result walks |
| `context` | **optional, display-only** | `context: Option<String>` (`node.rs:210`) | free text for a human | kept because removing it would break a published shape; see the additivity rule below |

The record, conceptually (not code):

```text
EvidenceRef {                                     // extended from today's Domain record, not replaced
  kind: EvidenceKind,                             // required, the same 4 variants
  location: SourceLocation,                       // required, unchanged
  producer: { id: String, version: String },      // required; id non-empty
  rule: Option<{ id: String, version: String }>,  // required for derived facts, absent for extracted
  mode: Extracted | Declared | Inferred | Derived,// required
  content_hash: [u8; 32],                         // required, BLAKE3 over the analysed bytes
  inputs: Vec<FactId>,                            // non-empty for derived facts, empty otherwise
  context: Option<String>,                        // optional, display-only
}
// snapshot_id is not repeated per record: it is on the IR document (§8.6), and facts inherit it.
```

Rules: **at least one record per fact** (FR-IR-005); **evidence is additive, never replaced** — two
frontends asserting the same relation produce one relation with two evidence records, so agreement and
disagreement become visible instead of last-writer-wins; **a derived fact's chain is its input ids**, so a
detection result navigates derived fact → rule + inputs → each input's evidence → file, range, content
hash; and **`context` is for display and is never a provenance channel** — anything a consumer reasons
about becomes a typed field or a namespaced attribute, which is why it is the one field here that no rule
reads.

**Additive with respect to the record RFC-006 §10.6 published on 2026-12-07, and that is why `context`
stays.** RFC-006 §10.6 decided that the wire carries the record shape that exists today and is extended
when this section lands, and it promised in writing that the extension would be additive under the
field-numbering policy of `proto/README.md` ("a field number is never reused and never renumbered").
That published record is `EvidenceRef` with `kind`, `location`, optional `adapter_id` and optional
`context`. The record above **keeps all four**: nothing is renamed, removed or renumbered. Six fields are
added — `producer.version`, `rule.id`, `rule.version`, `mode`, `content_hash` and `inputs` — `adapter_id`
becomes the required `producer.id`, and the two remaining moves are structural rather than additive:
`snapshot_id` moves to the document and is inherited, and `context` stays where it is as a display-only
field.
`context` is therefore retained rather than dropped: dropping it would be a **removal**, i.e. a breaking
change to a shape another document accepted in writing, and a display field costs no correctness.
The only tightening is `adapter_id: Option<String>` → `producer.id` **required**: it narrows the
**writers**, not the **shape**, because every record that conforms to the rule above is still a valid
record under the published shape — a field that is always populated where the published shape allowed
it to be absent decodes identically for every existing consumer. No consumer that reads the 2026-12-07
record has to change, and no wire field number moves.

**What producer id a fact carries.** Four producers exist in the tree and each already declares an id:
`cargo`, `npm`, `pnpm` and `typescript` — the four manifest adapters, `fn id(&self) -> &str` at
`crates/architecture-infrastructure/src/manifest.rs:29@sha256:7fdfc71fb19dc3b6`, `:172`, `:289` and `:373` (types at `:10`,
`:157`, `:274`, `:358`). They are the only producers that exist, so they are the only values
`producer.id` can carry today: a fact read from a manifest carries the id of the adapter that read it,
and `producer.version` is that adapter's own version constant. A **language frontend** will carry its
own id once RFC-003 defines one; this RFC does not name that string, because naming it here would be
this RFC deciding what a frontend is — the same boundary §8.8 draws for parser dependencies and §8.10
draws for language detail. Until RFC-003 lands, an id that no producer declares does not appear in any
record.

**Corrected 2026-12-09 after the independent verification of the ratification:** the four `fn id` lines were
re-measured at `:29`, `:172`, `:289` and `:373`; the previously cited `:30`, `:173`, `:290` and `:374` are
the id strings each method returns.

**Defined now and produced by nothing, stated so it is not mistaken for a running pipeline.**
`EvidenceRef` has **zero construction sites** in the workspace: `grep -rn 'EvidenceRef {' --include=*.rs
crates/ apps/` returns the type definition (`crates/architecture-domain/src/architecture/node.rs:202@sha256:17f45489ac1f2aed`)
and nothing else, and the application's graph read path returns
`ApplicationError::InvalidState { message: "not implemented yet" }`
(`crates/architecture-application/src/application.rs:216@sha256:5f05528487ed326a`). The record above is therefore what a
producer must supply when one exists; it is not a description of evidence that is being collected.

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
| **Identity scheme version** | how ids are computed | `IDENTITY_SCHEME_VERSION: u8 = 1` (`crates/architecture-ir/src/identity.rs:20@sha256:25c30f8870e486eb`) | any change to inputs or encoding bumps it and invalidates stored ids |
| **Extractor set** | which frontends produced facts, and their versions | only inside `SnapshotId::from_manifest` (`identifiers.rs:257`) | a change produces a new document identity while unchanged facts keep their ids |
| **Rule set** | which rules produced derived relations | **absent** | a change produces new derived ids (§8.5 rule 3) |

- **`SnapshotId` is extended, not replaced.** `from_manifest` already mixes sorted file entries, `config_hash`, `analyzer_version`, sorted adapter versions and a schema version (`identifiers.rs:257-296`); the IR adds the IR schema version and the rule-set version and keeps the existing inputs byte-for-byte.
- **Two documents can differ in exactly one axis,** which is what makes a delta meaningful: same extractor version plus different rule version means only derived relations may change, and a test can assert no fact changed.

`ArchitectureGraph.analyzer_version` (`graph.rs:19`) is the ancestor of this tuple and is replaced by it (§8.9), not kept beside it.

**Schema version named, 2026-12-09.** A reader must be able to find the value, so it is stated: the **IR document schema version is `1`** at ratification, beside `CURRENT_SCHEMA_VERSION: u32 = 1` (`graph.rs:33`) and `IDENTITY_SCHEME_VERSION: u8 = 1` (`crates/architecture-ir/src/identity.rs:20@sha256:25c30f8870e486eb`). It is bumped by the owner of the IR schema — the same authority that amends this document — and **only** on an incompatible change to the fact shape: a removal, a rename, or a change of meaning, which is a design change carrying its own amendment and never a refactor. An additive change does not bump it; it is the minor change the axis rule above already defines. This is the script `proto/README.md` §"Field numbering and reservation" applies to the wire — a field number is never reused and never renumbered, so an addition is a new field — and the two are bumped for the same reason: so that a version number can never be used to hide a refactor.

**Raised to `2`, 2026-12-09 (issue #63, IR-4).** The IR document schema version is now
`2` (`IR_SCHEMA_VERSION`, `crates/architecture-ir/src/fact.rs`). The change is the one
this section's own rule classifies: §8.4's evidence became **mandatory** for a fact, so
a `Fact` without an evidence record no longer exists and the document encoding gained
the evidence section. That is a change of shape, not an addition — a reader of a `1`
document must be told the difference rather than infer it from a shorter byte stream —
so it takes a version, and the byte-level golden was regenerated from the implementation
instead of hand-edited. Hiding it behind "additive" would have been exactly the defect
the paragraph above forbids.

No migration is owed and none is implied: at the time of the change no production code
persists or reads an IR document — the assembler is IR-9 and does not exist, and the
enforcement point is `crates/architecture-ir` alone. The decision, its date and its
reason therefore live here, in the document that owns the axis, and not only in a pull
request body that no reader of this RFC will ever see.

**Recorded 2026-12-09 — the snapshot identity is workspace-scoped (RFC-006 §10.2 `Q-2`, decided 2026-12-07).** RFC-006 §10.2 routed this question to RFC-002's owner, and the owner decided it on 2026-12-07: **a snapshot identity is workspace-scoped**, and cross-workspace comparison is done on the **content digest**, which is global, not on the snapshot identity. It is no longer an open question of this RFC; this paragraph is the record, and §8.7's `SnapshotId` row is read subject to it. The reasons are the ones RFC-006 §10.2 gives and they are structural: the snapshot digest covers the full manifest (`SnapshotIdentity.workspace` at `crates/architecture-ir/src/identity.rs:227@sha256:c811bb146b7358fd`, hashed first in `snapshot_id` at `:247`), two workspaces resolve the same text against different manifests and therefore produce different facts, and a workspace-independent snapshot identity would let two different fact sets share one identity. Two identities answer two questions and both are needed: the content digest answers *is this the same text?*, and the snapshot identity answers *is this the same fact?*. Consequence for any consumer: a revision stays correct **within** a workspace, and reuse **across** workspaces is delivered by the content digest.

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
| `ResolutionStatus` (`edge.rs:87-98`) | 5 variants, inline field | **kept as vocabulary**, moved into a `ResolutionFact` referenced by relations | §8.3 invariant 2 |
| `Viewpoint` (`node.rs:98-101`) | Physical / Logical | **stays in Domain, outside the IR** | presentation vocabulary; RFC-005 owns projections |
| `AbstractionLevel` (`node.rs:88-93`) | 4 levels | **stays in Domain, outside the IR** | same |
| `Projection` (`node.rs:105-108`) | viewpoint + level | **stays in Domain, outside the IR**, not frozen in F2 | same |
| `EvidenceRef` (`node.rs:202-211`) | kind + location + adapter_id + context | **extended** with producer version, rule id/version, mode, content hash, input ids; `adapter_id` becomes required `producer.id` | §8.4 |
| `EvidenceKind` (`node.rs:216-221`) | 4 variants | **kept verbatim** | already the right partition |
| `ArchitectureNode` (`node.rs:246-269`) | one struct for every kind, with `parent_id` and `attributes` | **replaced by per-class facts**; `parent_id` → `Contains`; `attributes` → typed + namespaced extension | §8.1, §8.2 |
| `ArchitectureEdge` (`edge.rs:111-128`) | one struct, resolution inline | **replaced by `RelationFact` + `ResolutionFact`** | §8.3 |
| `ArchitectureGraph` (`graph.rs:11-30`) | mutable container, treated today as the canonical model | **kept as a derived value object**, authority removed and the wording corrected by DR-003 | §8.9 |
| `GraphProjection` (`graph.rs:241-265`) | cloned node/edge vectors | **untouched in F2**, RFC-005 decides | user constraint |
| `SnapshotId` (`identifiers.rs:298-303`) | 32-byte BLAKE3 over a documented manifest | **extended**, existing inputs preserved | §8.6 |
| `WarningCollection` (`warnings.rs:231`) | ordered, content-derived `WarningId` | **kept out of the IR**, unchanged | diagnostics are not facts |
| `SourceLocation` (`node.rs:145`) | zero-based 5-field range | **kept** as the evidence location type | already correct |
| `NodeAttributes.extra` (`node.rs:241`) — added to this table 2026-12-06 | `HashMap<String, serde_json::Value>` behind `#[serde(flatten)]` | **replaced** by `MetadataMap` (§8.12) | a JSON blob cannot be validated, ordered or versioned; the flatten map was an escape hatch, not a model |
| `IndexingConfig.language_config` (`session.rs:108`) — added to this table 2026-12-06 | `HashMap<String, serde_json::Value>` | **replaced** by `MetadataMap` (§8.12) | same, and it is the site a second language would otherwise fork |
| `AnalysisWarning.context` (`warnings.rs:142`) and `AnalysisWarning::with_context` (`warnings.rs:220`) — added to this table 2026-12-06 | `HashMap<String, serde_json::Value>` | **replaced** by `MetadataMap` (§8.12) | warnings stay out of the IR, but their context still needs a typed, deterministically ordered container |

**Amendment 2026-12-06 (DR-004, log entry L8).** Two rows of the fate table above gain an entry. The identifier types (`NodeId`, `EdgeId`, `SnapshotId`, `WarningId`, `WorkspaceId`, `ProjectId`, `PackageId`, `SessionId`) are **kept in Domain as opaque types**; their derivation functions are **moved to `architecture-ir`** (§8.7), so `SnapshotId`'s row above now reads "extended, existing inputs preserved" for the type and "owned by the IR" for `from_manifest`. `Workspace.created_at` (`workspace/mod.rs:40`) and `Workspace.last_indexed_at` (42) are **replaced** by `Timestamp(u64)` in epoch milliseconds, and `Utc::now()` at 144 is **removed** from Domain construction so the instant is supplied by the caller; this is the determinism gain NFR-IR-001 records, and it deletes the last `chrono` use in Domain.

**Amendment 2026-12-06 (DR-005, log entry L9).** Three rows were added to the fate table above, because the strict rule of D-IR-14 retires the four `serde_json` types it used to leave as an F1 detail. `NodeAttributes.extra` (`node.rs:241`), `IndexingConfig.language_config` (`session.rs:108`) and `AnalysisWarning.context`/`with_context` (`warnings.rs:142, 220`) are all `HashMap<String, serde_json::Value>` and all three are **replaced** by `MetadataMap`, the typed container specified in §8.12: a `BTreeMap<String, MetadataValue>` over a closed `MetadataValue` enum (`String`, `Int`, `Float`, `Bool`, `List`, `Nested`, explicit `Null`) with a `METADATA_SCHEMA_VERSION` constant. The container is Domain's, so it carries `serde` derives under the single recorded exception and no other crate; `serde_json` conversion is `architecture-models`' concern, and transport never sees domain metadata directly. Nothing else in this table changes: warnings remain outside the IR, and the IR's own namespaced attribute path (§8.3, G-12) stays IR-owned.

**Amendment 2026-12-09 (§8.3's review outcome, `DR-LF-01` option (b), RFC-003 §8.2 for the reason per kind).** One row of the fate table above is restated: `EdgeKind`'s fate is **"extended to 13", existing 6 names verbatim** — that count is the vocabulary's, so what the row's fate now names is a closed **six-kind core** (`Contains`, `Declares`, `Implements`, `Imports`, `Calls`, `Creates`) plus the **extended tier that carries the seven**, and every one of today's six names survives verbatim: four of them (`Contains`, `Imports`, `Calls`, `Implements`) stay core names and two (`DependsOn`, `Extends`) become namespaced extended kinds instead of losing their spelling. Nothing else in the table changes: no domain type is deleted, the seven are not added as variants of a second kind enum, and `RelationFact`'s shape (§8.3) is the same for a core kind and an extended one.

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
4. **`METADATA_SCHEMA_VERSION` versions the encoding itself.** It is a domain constant, bumped by any removal, rename or meaning change in the enum or in the float rule; it is carried beside `CURRENT_SCHEMA_VERSION` (`graph.rs:33`) and recorded inside metadata. The IR document tuple (§8.6) keeps its **four** axes: a metadata shape change is a schema-version event inside the IR schema axis, not a fifth axis. **Measured at ratification, 2026-12-09: the value is `1`** — `METADATA_SCHEMA_VERSION: u32 = 1` (`crates/architecture-domain/src/metadata.rs:29@sha256:3c7e849158178299`), re-exported as `MetadataMap::SCHEMA_VERSION` (`:191`) and pinned by a test (`:388`). It is bumped by the owner of the Domain metadata model, on the same condition as the IR schema version in §8.6: a removal, rename or meaning change in `MetadataValue` or in the finite-float rule, which is an incompatible change to the fact shape — a design change, never a refactor — while an additive change does not bump it. The two constants are not the same number by coincidence; they move together when metadata changes shape, and neither may be bumped to cover a refactor.
5. **No crate dependency.** `BTreeMap`, `Vec` and the primitives are `std`; both types derive `serde` under the one recorded exception (D-IR-14), which is what keeps Domain's dependency table at `serde`. No `serde_json` type appears in a Domain signature, a Domain field or a `DomainError` variant.
6. **JSON conversion lives at the models boundary.** `architecture-models` — which may use `serde_json` and already depends on Domain — owns the `serde_json::Value` ↔ `MetadataValue` conversion, applying the same finite-float rejection and reporting it as a models error; transport therefore never sees domain metadata directly and a wire DTO carries the models' own representation. Domain's canonical encoding is `serde`'s, not a JSON document.

Sites replaced, all four recorded with line numbers in §7.2 and §8.11: `node.rs:241` (`NodeAttributes.extra`), `session.rs:108` (`language_config`), `warnings.rs:142` (`AnalysisWarning.context`) and `warnings.rs:220` (`with_context`). Existing callers that store arbitrary JSON either conform to the closed enum or are preserved as `String` values without loss of the original text; the F1/F2 test for the container is one round trip per variant, one `Null`-versus-absent case, one non-finite-float rejection that leaves the map unchanged, and one shuffled-insertion equality case.

Two boundaries this decision deliberately does **not** cross: the IR keeps its own namespaced attribute path (§8.3, G-12), because `architecture-ir` does not depend on Domain (DR-001) and a shared container crate would create the edge DR-001 refused — the Application mapper converts at that boundary; and warnings, including `AnalysisWarning`, stay outside the IR (§8.1), so `MetadataMap` is a Domain container, not an IR fact shape.

## 9. Dependency evaluation (RFC-002 only)

**Question:** does RFC-002 need **any** new external crate?

**Answer: no. RFC-002 adds zero external dependencies.**

| Need | Already available | Evidence | Status |
| --- | --- | --- | --- |
| Serialization and derives for the records | `serde` 1 with `derive` | `apps/desktop/src-tauri/Cargo.toml:30@sha256:9a927593a684e85e` | VERIFIED |
| Typed attributes and an escape hatch | `serde_json` + `serde(flatten)` | `node.rs:226-242` | VERIFIED at the baseline; **retired 2026-12-06 (DR-005, log entry L9):** `serde_json` is 0 in Domain, and the need is met by `MetadataMap`/`MetadataValue` (§8.12), `std` only, with JSON conversion at the models boundary |
| Content-derived identity | `blake3` 1 | `identifiers.rs:114, 167, 348` | VERIFIED |
| Hex display and parse | `hex` 0.4 | `identifiers.rs:134, 152, 187, 204` | VERIFIED |
| Per-layer error type | `thiserror` 2 | `Cargo.toml:18`; RFC-001 D12 | VERIFIED |
| Canonical ordering | `std` `BTreeMap`/`BTreeSet` | `graph.rs:7, 21, 23` | VERIFIED |
| Schema version | a `u32` plus a documented bump policy | `graph.rs:33` | VERIFIED |
| Identity scheme version | a `u8` plus a documented bump policy | `crates/architecture-ir/src/identity.rs:20@sha256:25c30f8870e486eb` | VERIFIED |
| Version tuple, extension registry, derivation DAG | plain structs, a static descriptor table, `Vec`/`BTreeMap` + a cycle test | §8.3, §8.6, §8.7 | VERIFIED (design; no code yet) |

Deliberate non-evaluations, each owned elsewhere: any parser or grammar crate → RFC-003; any graph container or query crate (`petgraph` or otherwise) → RFC-004, where `PETGRAPH-EVALUATION.md` already answered the container question; any rule engine → RFC-004; any incremental-computation framework (salsa-style) → RFC-004 (what to recompute) plus RFC-005 (what to persist); any protobuf/transport crate → RFC-001 F5; any persistence crate → RFC-005.

Reasoning for the "no": the only new things this RFC introduces are record shapes, a version tuple, a static descriptor table and identity inputs — data and policy. A library would be justified only if it removed a risk the repository cannot handle with `std`, and the identity risk is already handled by the existing BLAKE3 scheme, which this RFC extends rather than replaces. A crate here would also charge every layer above the IR (NFR-IR-006).

**Amendment 2026-12-06 (DR-004, log entry L8).** The "no new external crate" answer stands and D-IR-11 is reworded to say so precisely: the workspace adds no crate, while `blake3` and `hex` change owner from `architecture-domain` to `architecture-ir`. Two rows of the table above are therefore read as claims about the crate's availability, not about which crate declares it: "Content-derived identity — `blake3` 1" and "Hex display and parse — `hex` 0.4" are still VERIFIED, but the crate that declares them is the IR, not Domain. The `serde` row stays Domain's one permitted crate; `serde_json` is not part of that exception and its four Domain sites (`node.rs:241`, `session.rs:108`, `warnings.rs:142, 220`) are retired by the strict rule.

**Second amendment 2026-12-06 (DR-005, log entry L9).** The retirement is now specified rather than scheduled: the table row "Typed attributes and an escape hatch — `serde_json` + `serde(flatten)`" is history, and the need it met is served by `MetadataMap` over a `BTreeMap` with the closed `MetadataValue` enum of §8.12. That row's crate count inside Domain is **0**; the only place `serde_json` remains in the target workspace is `architecture-models`, where the conversion belongs, and the conversion rejects non-finite floats exactly as the domain constructor does.

## 10. Gap analysis

Priority: **P0** = the IR is not canonical without it; **P1** = needed before RFC-004
approval; **P2** = hardening.

| Gap ID | Area | Current state (evidence) | Desired state | Impact | Alternatives | Proposed decision | Justification | Consequences | Validation | Priority |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G-01 | Relation coverage | 6 of 13 kinds (`edge.rs:13-27`) | 13-kind closed core (§8.3) | Consumers of the missing 7 must invent out-of-band encodings; detection and projection cannot see those facts | (a) keep 6 + `attributes.extra`; (b) add kinds per consumer need; (c) close 13 now | **Close 13 now**, names preserved | A per-consumer vocabulary forks the relation model, which is what the IR exists to prevent | Consumers gain 7 kinds; matching becomes exhaustive; `is_mvp` must be restated as "rendered levels", not "existing kinds" | Golden fixture asserts the exact 13-name set and one constructible instance each | P0 |
| G-02 | Node vocabulary | `NodeKind` 8 variants, one `Symbol` for every declaration (`node.rs:13-22`); no component | Entity/Symbol/Component split with distinct identity (§8.2) | Symbols collide by name across modules; no component can be referenced, projected or analysed | (a) add a `Component` variant; (b) separate fact classes; (c) leave grouping to projections | **Separate fact classes** (b) | A new variant keeps one identity rule for things whose identity inputs differ; `Symbol` stays a catch-all | `NodeKind` retired as a single enum; `is_mvp_rendered`/`primary_level`/`viewpoints` (46, 59, 71) move to the projection side | Fixture yields one entity, one symbol, one derived component with distinct ids and class queries | P0 |
| G-03 | Provenance depth | `EvidenceRef.adapter_id: Option<String>`, `context: Option<String>`; no version, rule, mode or hash (`node.rs:202-211`) | Mandatory-field evidence record (§8.4) | Caches cannot invalidate on extractor change; a detection result cannot name its rule; evidence cannot be tied to exact content | (a) add fields to `EvidenceRef`; (b) separate record with mandatory fields; (c) keep versions in the snapshot only | **Mandatory record** (b) | Optional provenance is why the current field is unused for reasoning; optionality reproduces the gap | Every writer must supply versions; adapters need version constants; existing constructors change | Test rejects zero-evidence and version-less evidence; snapshot diff shows a version-only change | P0 |
| G-04 | Derived traceability | `ArchitectureEdge.provenance` (`edge.rs:127`) has no rule link and no input facts | `DerivedRelation` with rule id+version and input ids, separate and rebuildable (§8.5) | A derivation cannot be explained, invalidated or selectively recomputed; stale looks fresh | (a) textual explanation in `EvidenceRef`; (b) structured derivation record; (c) forbid derivations in the IR | **Derivation record** (b) | Text cannot be recomputed against; forbidding derivations pushes analysis into an unversioned side channel | Derived data becomes disposable; RFC-004 must express rules as facts-in → record-out; rebuild test mandatory | Delete-then-rebuild equality plus cycle detection | P0 |
| G-05 | Identity vs IR-wide identity | `NodeId`/`EdgeId` hash `format!("{:?}", kind)` (`node.rs:293`, `edge.rs:121`); `EdgeId` = source+target+kind; no `FactId`/`SymbolId`/`ComponentId`/`DerivedRelationId`/`IrDocumentId`; `IDENTITY_SCHEME_VERSION = 1` | Explicit canonical tokens; per-class ids; inputs listed per id (§8.7) | A `Debug` rename silently changes every id; derivations are unidentifiable; the document has no identity | (a) keep `Debug` tokens; (b) explicit tokens + new id classes; (c) keep ids and version later | **Explicit tokens plus new classes on the same BLAKE3 scheme** (b) | The scheme is already correct; only its inputs are implicit. Extending it avoids a second identity story, which Q7 forbids | Identity scheme bump; every stored id invalid once; golden-token test pins the mapping | Two-order determinism, whitespace-edit stability, golden id fixture | P0 |
| G-06 | Canonical source (C1) | Graph is storage, mutation target, snapshot and transfer: public `BTreeMap`s (22, 24), mutators (54, 63), whole-object reads | IR is the only source; graph is a derived read-only assembly (§8.9) | Without a decision RFC-004 and RFC-005 each need a copy, and two copies of a fact will disagree | (a) graph canonical, IR a parse intermediate; (b) IR canonical, graph derived; (c) two canonical models with a sync | **IR canonical, graph derived** (b), keeping D2's value-object shape | (a) cannot explain provenance or derived relations and cannot be queried without materialising everything (H12); (c) is the duplication the user forbids | Mutators become assembler-internal; two graph version fields retire | Single-writer test (no public path adds a fact outside the IR writer); rebuild equality test | P0 |
| G-07 | Progress granularity (C5) | `IndexingProgress` file-granular, one counter pair (`session.rs:57-74`); `IndexingStatus` declares 8 non-terminal stages (15-38) but only `Discovering` (462, 472), `Hashing` (500), `Verifying` (558, 605) are ever set — `Parsing`/`Extracting`/`Resolving`/`BuildingGraph` are unreachable | Progress expressible per pipeline stage, without changing session-model ownership | A multi-stage pipeline reported by one file counter either stalls at "100% of files" or forces the UI to fake stages; four declared statuses are dead vocabulary | (a) add stage fields now; (b) replace progress with a stage-addressed record; (c) leave the model and let the transport project stages | **Defer the shape to the stage owner (Application)** and record the requirement: progress must be stage-addressed and must not claim a stage the pipeline does not run | The IR defines the pipeline's data, not its progress reporting; freezing a progress shape in F2 would duplicate a constraint RFC-001 S6 streaming already sets | Declared-but-unreachable statuses implemented or removed before a stage-addressed progress ships; monotonicity preserved | Test that every declared status is emitted by production code or absent; monotonicity test preserved | P1 |
| G-08 | `ManifestAdapter` placement (C6) | One 5-method trait (`domain/project/mod.rs:242, 244, 247, 250, 257, 260`), 4 implementations (411, 549, 661, 747), registered at 805; RFC-001 P1/S4 and ADR-031 placed it in Domain — all three superseded by DR-002 on 2026-12-06 | Domain keeps manifest *models*; discovery/interpretation is an Application port with Infrastructure implementations, split into smaller capabilities | One fused interface makes Domain depend on parsing capability and adapter extensibility, violating C6 as decided | (a) keep in Domain; (b) move unchanged to Application; (c) split into capability ports in Application | **Split into capability ports** (c), confirmed by DR-002 option (a): manifest pattern and capability declaration, project detection, package reading, dependency reading | The five methods already have four distinct consumers; the two "deferred to phase 2" adapter tests prove every adapter is forced to implement methods it cannot honour | Four ports, one registration, models unchanged; RFC-001 P1, S4 and ADR-031 amended in place (CF-02) | Per-capability tests reproducing today's adapter output byte-for-byte; `cargo tree` shows Domain with no parser edge | P1 |
| G-09 | Crate boundary (C7) | No `architecture-ir`; identity, facts and architecture model all in `architecture-domain` (2 855 lines); domain uses `blake3`/`hex` directly (114, 134, 152) | Independent IR leaf crate: semantic only, no parser/graph/rule dependency, relation to Domain/Application/Models/Infrastructure stated (§7.2) | The fact model cannot be compiled or tested without the architecture model; RFC-003's parser choice would leak into every layer | (a) IR inside `architecture-domain`; (b) separate crate, no domain → IR edge; (c) separate crate derived from Domain types | **Separate crate** (b), **no** domain → IR edge (DR-001 option O2, 2026-12-06) | (a) couples vocabulary to the architecture model; (c) inverts authority and makes the IR inherit `Viewpoint`/`Projection`, which Q8 and FR-IR-014 forbid | New crate with a 4-dependency budget; Domain's budget gains nothing — zero workspace dependencies — and the assembler lives in Application; IR must build alone | The eight §7.2 gates | P0 |
| G-10 | Versioning fragmentation | `schema_version` graph-only (17, 33); `IDENTITY_SCHEME_VERSION` (`crates/architecture-ir/src/identity.rs:20@sha256:25c30f8870e486eb`); extractor versions only inside `SnapshotId` (`crates/architecture-ir/src/identity.rs:235@sha256:7a30b40bdaff3cb1`); no rule version | One version tuple in the document header (§8.6) | No cache, index or delta can state what invalidates it; a new extractor version is indistinguishable from a re-run | (a) one combined integer; (b) four axes recorded together; (c) version per fact | **Four axes, one header** (b) | A combined integer cannot express "only derived relations changed"; a per-fact version multiplies storage for no gain | Document identity includes four axes; `SnapshotId` gains inputs; graph version fields retire | Changing only the rule version changes document identity and leaves fact ids unchanged | P0 |
| G-11 | Identity dependency isolation | `architecture-domain` uses `blake3` and `hex` directly (`identifiers.rs:114, 134, 152, 187, 204`) | The IR owns hash-and-hex; Domain consumes ids as opaque values | Every consumer re-imports the hashing crate; changing the hash becomes a cross-crate edit | (a) leave as is; (b) IR owns identity; (c) a separate identity crate | **(b)**; (c) rejected — one crate for 90 lines and one algorithm with no second consumer | C7 already places identity with the IR; a third crate adds an edge and removes none | Domain loses `blake3`/`hex` when identity moves; the IR gains neither | `cargo tree -p architecture-domain --depth 1` no longer lists `blake3`/`hex` | P2 |
| G-12 | Language metadata | `NodeAttributes.language`/`.extension`/`.ecosystem` are `Option<String>`; `extra` is a flattened JSON map (`node.rs:226-242`) | Language identity is an enumerated descriptor reference; free-form `extra` survives only as a namespaced channel | Free strings cannot be matched exhaustively or validated; a typo is indistinguishable from a new language; a JSON blob defeats typing | (a) keep strings; (b) enumerate languages in the IR; (c) enumerate in RFC-003 descriptors, referenced from the IR | **(c) with (b) as a reference field**: the IR stores a `LanguageId` reference and namespace; descriptor contents belong to RFC-003 | RFC-002 must not decide what a frontend can do, but must stop a spellable field from being the language model | `language` becomes a typed reference; unknown languages preserved; `extra` becomes namespaced | Unknown language id round-trips; descriptor version change alters document identity | P1 |

**G-01 addendum — amended 2026-12-09 (§8.3's review outcome, `DR-LF-01` option (b), RFC-003 §8.2 for the reason per kind).** The row above keeps its wording and its decision ("close 13 now", names preserved); what changed is what "closed" means. The relation core is closed at **six** kinds, and the seven the row lists as missing become **extended kinds** with a namespaced key and a registered descriptor each, so the desired state is the six-kind closed core **plus** the extended tier that carries those seven. The rest of the row follows that split and does not soften it: the per-consumer-vocabulary risk the row names is still answered in full, because the seven are carried by the IR itself and never by `attributes.extra`; consumers gain a namespaced extended tier for the seven rather than seven enum variants; matching stays exhaustive over the six core kinds, which is the only place a new kind costs a major schema version; and the validation criterion is §11's amended IR-5 gate — a golden fixture asserting the exact six-name core set with one constructible instance each, plus an unregistered extended kind surviving a round-trip (FR-IR-015). The gap stays P0 and stays open: none of the six core kinds is built today, and `edge.rs:13-27` holds six vocabulary names, two of which, `DependsOn` and `Extends`, are extended kinds under this division.

**G-07 addendum — verified 2026-12-06.** The G-07 row keeps its decision (defer the progress shape to the Application stage owner) and its priority P1. Three facts make the gap sharper than the row states:

1. **The four variants are dead vocabulary, not code paths.** `grep` shows no production code and no test ever constructs `IndexingStatus::Parsing`, `Extracting`, `Resolving` or `BuildingGraph`; they are declared, matched where an exhaustive `match` forces it, and never built.
2. **The dead values already leak to the frontend.** `crates/architecture-models/src/models.rs:242-245@sha256:084ba446a2c18cd2` maps each of the four into an `IndexingStatusDTO` variant, so a client can render a stage the pipeline never runs — the leak is on the wire today, not a future risk.
3. **This is therefore an F5 gate, not a tidy-up.** The protobuf `IndexingStatus` enum must not carry unreachable values: the rule *either implemented or absent* has to be enforced at the moment the enum becomes a wire contract (RFC-001 F5), not later, because a published enum value cannot be withdrawn without a compatibility break.

**G-11 addendum — CLOSED 2026-12-06 (DR-004, log entry L8).** The identity dependency isolation gap is closed with the strict interpretation, not the permissive one. Verified at `33bb4eb`, in `architecture-domain`: `blake3` 4 uses (all in `identifiers.rs`, `use blake3::Hasher` at 114, 168, 265, 302), `hex` 22 token occurrences of which 12 are `hex::` call sites (`identifiers.rs` 134, 139, 150, 152, 154, 187, 191, 202, 204, 206, 321, 325), `chrono` 3 uses (`workspace/mod.rs:39, 41, 144`), `serde` 36 uses across 9 files. The closure: `blake3` and `hex` move to `architecture-ir` with the four derivation functions and the identity module, so Domain's `cargo tree -p architecture-domain --depth 1 -e normal` lists `serde` alone; `chrono` is replaced by `Timestamp(u64)`; `serde` stays as the single recorded, justified exception. `hex` is partly not moved but deleted: the two `FromStr` implementations and the three `Display` impls that rendered a digest use a hand-written lowercase codec instead (§8.7), which also removes `hex::FromHexError` from Domain's public API. Consequence for G-09's row: the clause "domain uses `blake3`/`hex` directly (114, 134, 152)" becomes history once IR-2 lands, and "the IR gains neither" is reworded by D-IR-11 — the IR gains both, as owner, with no crate added to the workspace.

**G-12 addendum — CLOSED 2026-12-06 (DR-005, log entry L9).** The row above keeps its decision — language identity is a descriptor reference owned by RFC-003, with the IR carrying a reference and a namespace — and its priority P1; what was still missing was the container the "namespaced channel" was supposed to be, and DR-005 names it. `MetadataMap` over `BTreeMap<String, MetadataValue>` (§8.12) replaces the flattened `HashMap<String, serde_json::Value>` at all four sites (`node.rs:241`, `session.rs:108`, `warnings.rs:142, 220`), so the language escape hatch becomes a typed, deterministically ordered, version-stamped container with a finite-float rule, and `serde_json` conversion is `architecture-models`' work. Both halves of the gap close together, which is why this is a closure and not a rename: the crate leaves Domain **and** the ordering non-determinism leaves with it. The row's "unknown languages preserved" validation criterion now rests on `Null`-versus-absent and unknown-namespace round-trip cases in the §8.12 test list.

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
| **IR-5** | Relation core of 13, extension registry, unknown-kind round-trip — **amended 2026-12-09: the step builds the six-kind core plus the extended tier that carries the seven.** The scope changed on 2026-12-09, when RFC-003 was accepted and the review §8.3 promised itself ran: six kinds keep the core with a named producer — `Contains`, `Declares`, `Implements`, `Imports`, `Calls`, `Creates` — and seven leave it for the extended tier, none removed from the vocabulary (`DR-LF-01` option (b), RFC-003 §8.2 for the reason per kind, §8.3 above for the outcome). IR-5 therefore produces the **closed six-kind core**, the `Extended { namespace, kind }` tier with its registered descriptor table, and the preservation rule for an unregistered extended kind; the relation record shape §8.3 defines does not change with the tier move, because the seven live in the tier rather than being deleted | Phase 3 | 13-name golden fixture; unregistered-kind preservation — **amended 2026-12-09: the gate is six core names pinned plus an unregistered extended kind surviving a round-trip, and the 13-name golden fixture becomes the fixture the new scope needs.** A golden fixture asserting the exact **six-name** core set (`Contains`, `Declares`, `Implements`, `Imports`, `Calls`, `Creates`) with one constructible instance each, **plus** a round-trip test for an extended kind that has no registry row and still reads back unchanged (FR-IR-015). One fixture per core kind stays §12's risk-row requirement; no deferred kind may be asserted as core, and no core kind may be asserted in the extended tier, which is §8.3's "nothing may belong to both" |
| **IR-6** | `ResolutionFact` and the resolution/identity invariant | Phase 3 (consumes Phase 2 resolution vocabulary) | FR-IR-016 id tests |
| **IR-7** | `DerivedRelation` section, input DAG, rebuild determinism | Phase 3, and the input side of Phase 4 — Deterministic layout and graph projection | delete-rebuild equality; cycle detection |
| **IR-8** | Cross-language equivalence fixtures (Rust + TypeScript producing identical kinds) | Phase 2 produces the facts, Phase 3 consumes them | the §8.10 table, one fixture per row |
| **IR-9** | Migration bridge: IR → `ArchitectureGraph` assembler with equivalence proof | Phase 3 → Phase 7 — Persistence and incremental indexing | the graph built from IR equals the graph built from today's types on existing fixtures |

**State of the tree at ratification, measured 2026-12-09 at `e9f7408`.** A ratification that overstates what exists is the defect this repository spent two days removing, so this is the measured half of §11 and not a summary of it. A step is "landed" only when the tree contains it; the evidence column is re-runnable.

| Step | State at `e9f7408` | Evidence |
| --- | --- | --- |
| **IR-1** | **Not implemented at `e9f7408`; landed 2026-12-09 in issue #51 (`1eedc1d`).** The crate skeleton, the dependency budget, the fact-class types and the canonical serialization this step names all exist in the tree. **What exists:** `FactSet`, the versioned document envelope — schema version, inherited scope, and the facts as a `BTreeMap<FactId, Fact>` so the canonical bytes do not depend on insertion order (`fact.rs:494`, `:503`); `Fact`, the IR-1 skeleton of a fact (`fact.rs:383`), with the two classifiers §8.1 requires, `FactClass` (`:219`) and `FactMode` (`:266`), their canonical tokens pinned by test; §8.12's typed attributes (`attribute.rs`: `FiniteFloat` `:108`, `AttributeValue` `:156`, `AttributeMap` `:263`); and the canonical byte encoding the determinism contract compares, written inside the crate because §7.2 budgets no format crate — `CanonicalEncoder` (`canonical.rs:52`), `CanonicalEncode` (`:140`), `canonical_hash` (`:159`, BLAKE3 over the encoded bytes) — pinned twice: a golden hash (`crates/architecture-ir/tests/fact_set.rs:391@sha256:97e525d494a6f2c9`) and the checked-in golden document `crates/architecture-ir/tests/fixtures/fact-set.golden.hex` (`:404`). From IR-2, `FactId` is derived from the fact's own content (`fact.rs:336`). **What still does not exist, each with the step that adds it** (`fact.rs:16-27`): the evidence records (§8.4) — IR-4; the thirteen relation kinds and the extended tier (§8.3) — IR-5; `ResolutionFact` — IR-6; derived relations (§8.5) — IR-7; the four-axis version tuple and `IrDocumentId` (§8.6, §8.7) — IR-3; the IR → `ArchitectureGraph` assembler — IR-9 | The command this row carried, re-run on 2026-12-09 verbatim: `grep -rn 'FactId\|RelationKind\|IrDocumentId' --include=*.rs crates/ apps/` → **50 lines, not empty** — 46 name `FactId` (the definition `crates/architecture-ir/src/fact.rs:162@sha256:f0fee5058e414716`, the derivation `:316`, `Fact::id` `:449`, the document key `:503`, and both test files, `crates/architecture-ir/tests/fact_identity.rs` and `.../tests/fact_set.rs`), 4 name `IrDocumentId` only to say it does not exist (`fact.rs:26`, `canonical.rs:39`, `canonical.rs:158`, `lib.rs:28`), and 0 name `RelationKind`; `crates/architecture-ir/src/` holds `attribute.rs`, `canonical.rs`, `fact.rs`, `identity.rs` and `lib.rs`, not two files; `crates/architecture-ir/Cargo.toml` declares `serde`, `blake3`, `hex` and `thiserror` and no workspace crate. **Corrected 2026-12-09 — the list in this row's first cell names the size of the vocabulary and not the size of what IR-5 owes:** IR-5 builds the closed **six-kind** core plus the extension registry that carries the seven (§11's IR-5 row, amended the same day; §8.3 for the outcome), so what this row records as absent is six core kinds and a tier, not a closed enum of the vocabulary's size |
| **IR-2** | **partly landed 2026-12-06** (commit `0a9bd1b`, the six-crate split): the relocation half — the identity module with the four derivation functions, `blake3` and `hex` as its crates, and the explicit canonical kind tokens. **Landed 2026-12-09 in issue #56 (`594d6b9`):** the derivable half — `FactId` is derived from the fact's own content by `fact_id` over a `FactIdentity` holding §8.7's inputs in the spec's order (identity scheme version, workspace, fact class token, canonical scope key, canonical subject key) and framed by the crate's own length-prefixed encoder, so a fact id is derived rather than supplied by the caller. **Not landed:** the six other fact-level id classes, each with the step that blocks it — `RelationId` by IR-5, `ResolutionFactId` by IR-6, `DerivedRelationId` by IR-7, `SymbolId` by the RFC-003 language frontends, `EntityId` by §8.2's entity kind vocabulary, and `ComponentId` by a component model that no step in §11 defines. **No identity scheme version was bumped, and none is needed:** `IDENTITY_SCHEME_VERSION` stays `1` because `FactId` had zero derivation sites before #56, so there is no stored id to revoke; `identity.rs` is byte-identical and all fourteen of its goldens still produce their original digests; and §8.7 has one constant for all ids, so a bump would move every node, edge, snapshot and warning id the product has ever produced to buy nothing for a class that did not exist | `crates/architecture-ir/src/identity.rs:122@sha256:169390e45f31fc80` (`node_id`), `:175` (`edge_id`), `:247` (`snapshot_id`), `:303` (`warning_id`); `IDENTITY_SCHEME_VERSION` at `:20`, unchanged; `crates/architecture-ir/src/fact.rs:336@sha256:a7f25c8e4e605161` (`fact_id`), `:307` (`FactIdentity`), `:449` (`Fact::id`), and the six blockers tabulated at `:47-54`; `crates/architecture-ir/tests/fact_identity.rs` (6 tests); `NodeKind::canonical_token` (`node.rs:32`) and `EdgeKind::canonical_token` (`edge.rs:37`), golden-pinned at `node.rs:331` and `edge.rs:239`; `cargo tree -p architecture-domain --depth 1 -e normal` → `serde` alone |
| **IR-3** | **not implemented** | no version tuple and no `IrDocumentId`; the four axes exist only as two graph fields (`graph.rs:17`, `:19`), the identity scheme constant and the adapter versions inside `SnapshotIdentity` |
| **IR-4** | **not implemented** | `EvidenceRef` is still the four-field record with no producer version, rule, mode, content hash or inputs (`node.rs:202-211`), and it has zero construction sites (§8.4) |
| **IR-5** | **not implemented** | `EdgeKind` has 6 variants and no extension tier (`edge.rs:13-27`); `grep -rn 'Declares\|Composes\|SubscribesTo' --include=*.rs crates/ apps/` → empty |
| **IR-6** | **not implemented** | no `ResolutionFact`; resolution is still an inline field on the edge |
| **IR-7** | **not implemented** | `grep -rn 'DerivedRelation' --include=*.rs crates/ apps/` → empty |
| **IR-8** | **not implemented** | no cross-language fixture; the §8.10 table is design |
| **IR-9** | **not implemented** | no assembler; `get_full_graph` returns `ApplicationError::InvalidState { message: "not implemented yet" }` (`crates/architecture-application/src/application.rs:216-223@sha256:da5043cbb59fe739`) |
| **`FR-IR-013`** (a requirement, not an IR step — executed) | **landed 2026-12-08, issue #37** | `grep -rn 'ManifestAdapter\|ManifestRegistry' crates/architecture-domain/src/` → nothing; the port is `crates/architecture-application/src/ports.rs:228@sha256:b72b157833b05f75`; the four adapters are `crates/architecture-infrastructure/src/manifest.rs:10, 157, 274, 358@sha256:52ad0e43eb51c14c` and the registry `:436` |

So `crates/architecture-ir/` today is its identity kernel and nothing else: one file of derivation, no fact model, no relation record, no evidence record, no version tuple. **Corrected 2026-12-09 — the sentence above measures `e9f7408` and stopped describing the tree in issue #51 (`1eedc1d`, the canonical `FactSet`).** The crate is now two things, not one: the identity kernel, and the canonical document. `crates/architecture-ir/src/` holds five files — `identity.rs` (the kernel, byte-identical since the split), `fact.rs` (the `FactSet` envelope and the IR-1 skeleton of a fact, and from issue #56 the derivation `fact_id`), `attribute.rs` (§8.12's typed attributes), `canonical.rs` (the byte layout and the BLAKE3 content hash) and `lib.rs` — so there **is** a fact model, a document type and canonical serialization. What is still absent is what the rows below still mark absent: no relation record, no evidence record, no version tuple, no derived relations, and no assembler consumes a document. The second sentence above therefore narrows rather than stands: IR-1 has landed and IR-2's derivable half has landed, seven of the nine steps still read `not implemented`, and the tenth row, `FR-IR-013`, is a requirement that landed on 2026-12-08 — which is what the acceptance in §1 authorizes and what it does not claim.

Excluded, with owner: parser work (RFC-003), query and analysis (RFC-004), projections and
layout (RFC-005), persistence (RFC-005), transport and crate extraction (RFC-001 F1..F12).

## 12. Risks and trade-offs

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The IR becomes a third model and is never authoritative because the graph path keeps being written to | Medium | High | §7.1 single-writer rule, G-06, and IR-9's equivalence test as a merge gate |
| The identity scheme bump invalidates every stored id and fixture | **Retired 2026-12-09** | — | One deliberate bump at IR-2, golden fixtures checked in, `IDENTITY_SCHEME_VERSION` bumped exactly once — **closed 2026-12-09 by the decision not to bump at all (issue #56, `594d6b9`).** The risk was real when this row was written, while the bump was expected to arrive beside id classes that already had derivation sites; the decision is the news, because there is nothing to bump for. `FactId` had zero derivation sites before #56, so no stored id exists to revoke, and §8.7 keeps one `IDENTITY_SCHEME_VERSION` for every id, so a bump would move every node, edge, snapshot and warning id the product has ever produced to buy nothing for a class that did not exist. `IDENTITY_SCHEME_VERSION` therefore stays `1`, `identity.rs` is byte-identical and its fourteen goldens still produce their original digests. The mitigation's second half is what now carries the row: the goldens are checked in — `crates/architecture-ir/tests/fact_identity.rs`, `.../tests/fact_set.rs` and `.../tests/fixtures/fact-set.golden.hex` — so a future change to an existing id's inputs is caught by a test rather than by a version number. The risk returns only if a later class changes the inputs of an id that already exists, which is §8.6's case; §11's IR-2 row records the same reasoning |
| 13 relation kinds are insufficient again within six months | Medium | Medium | the extended tier exists for exactly this; promotion is a major schema version, not an enum edit |
| 13 kinds are too many and consumers cannot distinguish `References`/`Imports`/`DependsOn` | Medium | Medium | direction contracts plus one fixture per kind; RFC-003 capability descriptors decide what a frontend may claim — **amended 2026-12-09 (§8.3's review outcome, `DR-LF-01` option (b)): the risk changed shape and is not retired.** An over-large core was the concern, and the core is now six kinds a consumer can tell apart; what remains is the same confusion one tier down, and it is sharper there, not smaller. `References` and `DependsOn` are extended kinds now, so the difference between them and `Imports` is no longer made by an enum a consumer matches exhaustively but by a namespaced key plus a descriptor row the consumer has to read, and an unregistered or unattributed extended kind is preserved but not interpreted (FR-IR-015) — a consumer that reads only the core sees its own six distinctions and none of the seven. Likelihood and impact are unchanged; the mitigation is adjusted rather than reused: direction contracts and one fixture per kind still hold for the **six core kinds**, and the extended tier's mitigation is its descriptor table's direction contract plus the promotion rule (a core kind needs a major schema version, §8.3), because "one fixture per kind" cannot scale over an open tier. RFC-003 capability descriptors still decide what a frontend may claim |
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
| **M6** | Retire the duplicated parts §8.11 names: `NodeKind` → per-class facts, `parent_id` → `Contains`, `EdgeKind` 6 → 13, `EvidenceRef` → evidence record — **amended 2026-12-09 (§8.3's review outcome, `DR-LF-01` option (b)): the `EdgeKind` step reads six → the six-kind core plus the extended tier.** `Contains`, `Imports`, `Calls` and `Implements` keep a core name, `Declares` and `Creates` join them, and `DependsOn` and `Extends` retire into the extended tier with their spelling preserved; the exit criterion is unchanged, and §11's amended IR-5 gate is the test that proves it | every removal preceded by a green equivalence test |
| **M7** | Corrections become supersession records instead of mutations; old mutation paths deleted | a test proves a correction adds a record and leaves the original intact |
| **M8** | Identity scheme bump and version-tuple switch; `SnapshotId` gains IR schema and rule-set inputs | golden ids regenerated once and documented as the single deliberate break |

Ordering constraints: M1 before any M; M3 before M5; M2/M3 and M4 may run in parallel; M6
strictly after M5; M7 and M8 last. No step deletes a domain type before the test proving its
replacement equivalent is green.

**Ratified as design and not executed, 2026-12-09.** This section is accepted as the migration plan and
**none of M1..M8 has run**: there is no fixture freeze (M1), no IR-1..IR-4 type (M2), no dual-production
assembler (M3), no authority flip (M5), and no step of §11 beyond the identity relocation has landed
(§11's state-of-the-tree table). The exception that makes this a plan and not a wish is `FR-IR-013`, the
one item in this document that the tree contains: its half of M4 — the manifest port — was executed on
2026-12-08 in issue #37.

**The condition that executes it, written down so the debt has a trigger.** §13 executes when something
**consumes facts**: when the graph is projected from the IR, and when RFC-004 (query and analysis) and
RFC-005 (projection) need facts the domain model cannot give them. That is a trigger, not a date, and it
is the same condition RFC-006's contract work and RFC-004's rule engine already depend on. Until it is
met, no step of this section may be run for its own sake, and M5 in particular — the authority flip — may
not run before M3's equivalence test is green, because a flip without equivalence is a second writer.

**The consequence, stated honestly rather than deferred.** Until that condition holds, the repository
carries **two architecture models**: the domain one, alive and consumed by every other library crate and
by the host — `cargo tree -i architecture-domain -e normal --depth 1` lists
`architecture-application`, `architecture-infrastructure`, `architecture-models`,
`architecture-transport-grpc` and `architecture-ide` — and the IR one, defined in this document and
**without a consumer**: `cargo tree -i architecture-ir -e normal --depth 1` lists
`architecture-infrastructure` (the identity functions) plus a test-only edge from
`architecture-models`, and no crate consumes an IR fact because no IR fact type exists. Two models with
one of them unbuilt is the honest state; it is visible debt with a written trigger, not a hidden
big-bang migration, and the risk of the unbuilt model becoming permanent is the first row of §12.

## 14. Final decision summary

### 14.1 Decisions this RFC makes

| Id | Decision | Section |
| --- | --- | --- |
| D-IR-01 | A fact is atomic, typed, identified, attributed, scoped, immutable and mode-classified | §8.1 |
| D-IR-02 | Entities, symbols and components are distinct; containment is a relation, not a parent field | §8.2 |
| D-IR-03 | The relation core is closed at the 13 product relations, existing 6 names preserved — **amended 2026-12-09 (§8.3's review outcome, `DR-LF-01` option (b), RFC-003 §8.2 for the reason per kind): the core is closed at six kinds and the extended tier carries the other seven.** That count is the size of the vocabulary and not of the core; all six existing names are preserved verbatim, four as core kinds (`Contains`, `Imports`, `Calls`, `Implements`) and two as extended kinds (`DependsOn`, `Extends`), and none is removed (§14.1.1 row 03 for the measurement this leaves untouched) | §8.3 |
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

### 14.1.1 The ratification audit of D-IR-01 … D-IR-15 (measured 2026-12-09 at `e9f7408`)

The acceptance recorded in §1 is the **consequence** of this table, never its cause: the fifteen binding
decisions of §14.1 were measured against the tree before the status changed. Each row names the item, what
it binds, the measured verdict and the evidence that settles it, so a reader can re-run the check instead
of trusting the verdict. Three labels, applied as defined and never softened:

- **satisfied** — the thing it binds exists in the tree and complies. The row names the file:line or the command output.
- **not applicable yet** — the thing it binds does not exist in the tree **at all**. The row says what is missing and why the item cannot bite yet.
- **violated** — the thing it binds exists and does not comply, or the tree asserts the opposite. The row names the evidence and, below the table, the dated record that dispositions it.

| # | Item (as decided in §14.1) | What it binds | Verdict | Evidence |
| --- | --- | --- | --- | --- |
| 01 | A fact is atomic, typed, identified, attributed, scoped, immutable and mode-classified | an IR fact type carrying those six properties | **not applicable yet** | `find crates/architecture-ir -type f` → `Cargo.toml`, `src/identity.rs`, `src/lib.rs`; `grep -rn 'FactId\|RelationKind' --include=*.rs crates/ apps/` → empty. No fact type exists, so no fact can be atomic or mode-classified. It bites at IR-1. |
| 02 | Entities, symbols and components are distinct; containment is a relation, not a parent field | three distinct fact classes, and no parent field | **violated** | `node.rs:13` `pub enum NodeKind` — 8 variants, one of them `Symbol`, no `Component`; `node.rs:262` `pub parent_id: Option<NodeId>`, written by the constructor at `:301`; `edge.rs:15` `Contains` exists beside it. The subject this decision names exists and does not comply. Recorded: §3.3 ("Distinct architectural component"), G-02 (P0, decision and validation), §8.11's `NodeKind`/`ArchitectureNode` fate rows, §13 M6. |
| 03 | The relation core is closed at the 13 product relations, existing 6 names preserved | one closed thirteen-kind enum | **violated** | `edge.rs:13-27` — exactly 6 variants (`Contains`, `Imports`, `DependsOn`, `Calls`, `Implements`, `Extends`); `grep -rn 'Declares\|Composes\|References\|Creates\|DelegatesTo\|Emits\|SubscribesTo' --include=*.rs crates/ apps/` → empty. Recorded: §3.3 ("13 product relations \| 6"), G-01 (P0), §8.11's `EdgeKind` row, IR-5, §13 M6. **Closed 2026-12-09 — the binding text above is superseded, and the measurement is not.** `D-IR-03` bound the relation core at the 13 product relations; the review outcome in §8.3 (2026-12-09, `DR-LF-01` option (b), RFC-003 §8.2 for the reason per kind) supersedes that binding text — six kinds keep the core (`Contains`, `Declares`, `Implements`, `Imports`, `Calls`, `Creates`) and seven move to the extended tier — so "one closed thirteen-kind enum" is no longer the obligation this decision names, and the verdict stops describing a live obligation. **The tree measurement stands exactly as recorded:** at `e9f7408` `edge.rs:13-27` held 6 variants and the grep for the seven names returned empty, which is what `violated` reported; the verdict is left as measured and not reclassified, because it was violated when it was measured. What changed on 2026-12-09 is the obligation and not the tree: the six-kind core §8.3 now binds is still unbuilt, and IR-5 — its content and gate amended the same day — is the step that tracks it. |
| 04 | Extensibility is a namespaced extended tier with registered descriptors; unknown kinds round-trip | a tier-2 descriptor registry and an unknown-kind round-trip | **not applicable yet** | No relation-kind type exists at all (row 03), so there is no tier to extend and no unknown kind to round-trip; `grep -rn 'Extended\|namespace' --include=*.rs crates/architecture-ir/src/` → empty. It bites at IR-5. |
| 05 | Evidence is mandatory and carries producer id+version, rule id+version for derived facts, mode, content hash and input ids | the evidence record | **violated** | `node.rs:202-211` `EvidenceRef { kind, location, adapter_id: Option<String>, context: Option<String> }` — no producer version, no rule id or version, no mode, no content hash, no input ids; and `grep -rn 'EvidenceRef {' --include=*.rs crates/ apps/` → the definition only, so no evidence is produced at all. Recorded: §3.3 ("Provenance depth"), G-03 (P0), §8.11's `EvidenceRef` row, IR-4, §13 M6, and §8.4 now defines the target record. |
| 06 | Derived relations are records with explicit inputs — never facts, always rebuildable and deterministic | a `DerivedRelation` record with a rule and input ids | **not applicable yet** | `grep -rn 'DerivedRelation' --include=*.rs crates/ apps/` → empty. Edges carry `provenance: Vec<EvidenceRef>`, which is evidence and not a derivation record, so there is no subject to check. It bites at IR-7; the gap is G-04. |
| 07 | Four version axes recorded together in the document header | an IR document header carrying all four axes | **not applicable yet** | No IR document type (`IrDocumentId` absent). Two axes exist at graph level (`graph.rs:17` `schema_version`, `:19` `analyzer_version`), the identity axis at `identity.rs:20`, and the extractor axis only inside `SnapshotIdentity.adapters` (`crates/architecture-ir/src/identity.rs:235@sha256:7a30b40bdaff3cb1`); `grep -rn 'rule_version\|rule_set'` → empty, so the rule-set axis exists nowhere. It bites at IR-3; the gap is G-10. |
| 08 | Identity extends the existing BLAKE3 scheme with explicit canonical tokens and new id classes | (a) explicit canonical tokens; (b) seven new id classes | **not applicable yet** — but **both halves are recorded separately, because one of them is satisfied** | **(a) satisfied:** `IDENTITY_SCHEME_VERSION` at `crates/architecture-ir/src/identity.rs:20@sha256:25c30f8870e486eb`; the derivation functions take an explicit token (`NodeIdentity.kind` at `:104`, `node_id` at `:122`; `EdgeIdentity.kind` at `:168`, `edge_id` at `:175`); `NodeKind::canonical_token` (`node.rs:32`) and `EdgeKind::canonical_token` (`edge.rs:37`) are the explicit tokens, golden-pinned by `test_node_kind_canonical_tokens` (`node.rs:331`) and `test_edge_kind_canonical_tokens` (`edge.rs:239`), and they replaced the `format!("{:?}")` call sites (`grep -rn 'to_lowercase' crates/` → doc comments only). **(b) not applicable yet:** the seven fact-level id classes — `FactId`, `SymbolId`, `ComponentId`, `RelationId`, `ResolutionFactId`, `DerivedRelationId`, `IrDocumentId` — do not exist; `grep -rn` for them → empty. They identify facts, and no fact class exists (row 01). `SnapshotId` is the one of §8.7's nine ids that exists, derived at `identity.rs:247`. It bites as fact classes land (IR-1, IR-2). **Corrected 2026-12-09 after the independent verification of the ratification:** `NodeIdentity.kind` was re-measured at `:104` (`:102` is the struct declaration) and `EdgeIdentity.kind` at `:168` (`:157` is the struct declaration). |
| 09 | The IR contains no viewpoint, level, projection or layout concept and no parser/graph/rule dependency | a negative constraint on the IR crate | **satisfied** | `grep -rnE 'Viewpoint\|AbstractionLevel\|Projection\|Layout\|graph\|petgraph\|tree_sitter\|oxc\|syn::\|rule' crates/architecture-ir/src/` → **empty**; `cargo tree -p architecture-ir --depth 1 -e normal` → `blake3`, `hex`, `serde`, `thiserror` — exactly the four §7.2 names, and no parser, graph or rule crate. |
| 10 | `ArchitectureGraph` stays a value object and becomes derived; the IR is the only canonical source | the graph loses write authority and is derived from IR facts | **violated** | `graph.rs:21, 23` public `BTreeMap` fields; `:54` `pub fn add_node`, `:63` `pub fn add_edge`, `:168` `pub fn rebuild_indices` — the graph is still a writable source of record, and there is no IR fact layer for it to be derived from (row 01). Recorded: §3.3 ("Canonical source"), G-06 (P0), §8.9's fate table (`add_node`/`add_edge` "withdrawn to one assembler"), §13 M5 with its exit criterion, §12 risk row 1. |
| 11 | RFC-002 adds no external crate to the workspace: `blake3` and `hex` change owner, two migrate and none is added | crate ownership, not crate count | **satisfied** | `cargo tree -p architecture-ir --depth 1 -e normal` → `blake3`, `hex`, `serde`, `thiserror`; `cargo tree -p architecture-domain --depth 1 -e normal` → `serde` alone; `grep -rn 'blake3\|hex::' crates/architecture-domain/src/` → 0; `crates/architecture-domain/Cargo.toml` names neither. Two crates migrated, none added. |
| 12 | Domain keeps project/package/manifest models; manifest discovery and interpretation move to an Application port | port placement plus the models Domain keeps | **satisfied** | `grep -rn 'ManifestAdapter\|ManifestRegistry' crates/architecture-domain/src/` → **0**; the port is `crates/architecture-application/src/ports.rs:228@sha256:b72b157833b05f75` (methods `:230-242`); the four adapters are `crates/architecture-infrastructure/src/manifest.rs:10, 157, 274, 358@sha256:52ad0e43eb51c14c` and the registry `:436`; Domain keeps `project/mod.rs:11` `ProjectKind`, `:75` `Project`, `:151` `Package`, `:214` `PackageDependency`, `:231` `DependencyKind`. Executed 2026-12-08 (#37). The granularity note is §7.3's 2026-12-09 amendment: one trait, five methods, and D-IR-12 binds the placement and not the count. |
| 13 | Projection APIs, `GraphProjection`, `GraphService` and detection contracts are **not** frozen in F2 | a prohibition; compliance is absence | **satisfied** | `grep -rn 'Projection' crates/architecture-ir/src/` → empty; `GraphProjection` is untouched in the domain (`graph.rs:243-244`) and unnamed by the IR; `grep -rn 'GraphService' --include=*.rs crates/ apps/` → `crates/architecture-transport-grpc/build.rs:34@sha256:b872e6bd97ae0ed5` only: "`graph.proto` is deliberately absent: `GraphService` is deferred beyond F6". |
| 14 | Domain depends on no crate outside itself except `serde`; identity derivation lives in the IR; identifiers stay opaque with a hand-written hex codec; `chrono` replaced by `Timestamp(u64)` | the Domain dependency table, the codec and identity ownership | **satisfied** | `cargo tree -p architecture-domain --depth 1 -e normal` → `serde` alone; `grep -rn 'chrono' crates/architecture-domain/src/` → 0; `time.rs:14` `pub struct Timestamp(u64)`; derivation in `crates/architecture-ir/src/identity.rs:122, 175, 247, 303@sha256:cd970488645e5d07` with `blake3` and `hex` declared there; `identifiers.rs:70` `encode_lower_hex`, `:82` `decode_digest_hex`, `from_bytes` at `:205, 244, 306`; `blake3` and `hex::` in the domain → 0. |
| 15 | Domain metadata is a typed, closed, ordered model: `MetadataMap` over `BTreeMap`, finite floats, explicit `Null`, `METADATA_SCHEMA_VERSION` | the domain metadata model | **satisfied** | `metadata.rs:29` `METADATA_SCHEMA_VERSION: u32 = 1`; `:187` `pub struct MetadataMap(BTreeMap<String, MetadataValue>)`; `:112` the closed enum (`Null`, `Bool`, `Int`, `Float(FiniteFloat)`, `Str`, `List`, `Nested`); `:65` rejects non-finite floats at construction; `crates/architecture-domain/Cargo.toml` keeps `serde_json` under `[dev-dependencies]` only, and all 19 `serde_json` occurrences in `domain/src` are doc comments or tests (`#[cfg(test)]` at `metadata.rs:274`, `session.rs:275`, `snapshot.rs:315`, `time.rs:33`), so the runtime table has none. |

**What the four `violated` rows mean for this acceptance.** They are not waived, and they are not
reclassified: rows 02, 03, 05 and 10 contradict the tree today, and the tree keeps contradicting them
until the steps that fix them land. Acceptance is legitimate because each of the four is **already
recorded, dated and owned** inside this document before the ratification — the §3.3 verified-gap table,
G-01/G-02/G-03/G-06 with decision, validation and priority, §8.11's per-type fate rows, §11's steps and
§13's migration steps with their exit criteria — and because §14.4's sentence "Nothing in this RFC is
implemented by this RFC" is kept and only closed with a dated note. That is the `DR-002` precedent: a
decision written down on 2026-12-06 and executed on 2026-12-08, with the gap between the two recorded
rather than assumed. A `violated` row with no such record would have stopped this ratification instead of
being dispositioned by it.

### 14.2 Conflicts with documents already written

All three conflicts below were resolved by the owner on **2026-12-06** (DR-001, DR-002, DR-003 — §14.3). The documents named in each row were then amended **in place by their owner**, each marked as superseded with that date and a pointer to log entry L7 — never silently rewritten. The original wording this RFC recorded is preserved verbatim in the table so the history stays auditable.

| Id | Conflict | Existing text | This RFC's position | Resolution |
| --- | --- | --- | --- | --- |
| **CF-01** | `architecture-domain` gaining a workspace dependency | RFC-001 §6.2 and `DEPENDENCY-GRAPH.md` §3: domain "may depend on — (no workspace crate)" | no domain → `architecture-ir` edge; the IR is a leaf consumed by models, application and infrastructure, and the IR → `ArchitectureGraph` assembly is Application's | **RESOLVED 2026-12-06 — DR-001, option O2, answered NO.** Domain depends on no crate outside itself; RFC-001 and `DEPENDENCY-GRAPH.md` keep their domain row unchanged; DR-001's two fallbacks are withdrawn as unnecessary |
| **CF-02** | `ManifestAdapter` in Domain | RFC-001 §5 P1 and S4, ADR-031: `ManifestAdapter`/`ManifestRegistry` are Domain business contracts | C6 (binding): the port is Application's, implementations in Infrastructure, Domain keeps the models | **RESOLVED 2026-12-06 — DR-002, option (a).** C6 adopted and supersedes RFC-001 P1, S4 and ADR-031: the port is `architecture-application::ports`, split into manifest pattern and capability declaration, project detection, package reading and dependency reading; implementations stay in Infrastructure; Domain keeps only the pure project/package/manifest models |
| **CF-03** | "canonical" applied to `ArchitectureGraph` | RFC-001 D2b and ADR-030 decision 1: "the canonical snapshot/transfer type" | canonical **encoding** derived from the canonical IR, never the source of truth | **RESOLVED 2026-12-06 — DR-003, option (a).** The IR is the single canonical source of information; `ArchitectureGraph` is a canonical encoding derived from the IR, used for snapshot and transfer. RFC-001 D2b, ADR-030 decision 1 and `GRAPH-REPOSITORY-DESIGN.md` were reworded to that sentence |
| **CF-04** | Not a conflict — traceability only | ROADMAP Phase 3 lists `Contains`, `Imports`, `DependsOn` for the MVP with stable IDs | the 13-kind core is a superset; the MVP still delivers those three first | none; MVP scope unchanged — **amended 2026-12-09: the position cell above no longer describes the core.** With the core closed at six kinds it is not a superset of Phase 3's three: it holds `Contains` and `Imports`, and `DependsOn` is an extended kind whose producer candidate is the manifest adapters rather than a parser (§8.3). Phase 3 still delivers all three first — two through the core, `DependsOn` through the extended tier — the row stays traceability-only and not a conflict, and the MVP scope itself is unchanged |

### 14.3 Decision requests

| Id | Question | Options (closed set) | Resolution (2026-12-06) and consequence |
| --- | --- | --- | --- |
| **DR-001** | Is `architecture-ir` a leaf crate that `architecture-domain` may depend on? | **O1 (recommended)** `domain → ir`, IR is a leaf, one new row in the crate table and domain's row becomes "exactly one workspace dependency, itself dependency-free" · **O2** no edge: the assembler lives in Application and Domain's `ArchitectureGraph` is retired to a projection type, so RFC-005's projection work grows · **O3** (rejected) `ir → domain`: the IR would inherit `Viewpoint`/`Projection` and violate Q8 and FR-IR-014 | **RESOLVED — option O2, answered NO.** `architecture-domain` must not depend on `architecture-ir` or on any other crate outside itself; there is no domain → IR edge. RFC-002's crate table keeps `architecture-ir` a leaf consumed by `architecture-models`, `architecture-application` and `architecture-infrastructure`, and Domain is not an IR consumer. The IR → `ArchitectureGraph` assembly lives in Application, which may depend on both, never in Domain. G-09 and IR-1 proceed without the edge; the larger RFC-005 projection that O2 implies is accepted. |
| **DR-002** | Is C6 adopted over RFC-001 P1/S4 and ADR-031? | **(a)** amend RFC-001 P1/S4 and ADR-031 to move the port to Application and record the supersession · **(b)** keep Domain placement and record C6 as not adopted | **RESOLVED — option (a).** C6 is adopted and supersedes RFC-001 P1, S4 and ADR-031. `ManifestAdapter` and `ManifestRegistry` leave Domain; Domain keeps only the pure models of projects, packages and manifests. The discovery and interpretation port is defined in `architecture-application::ports` and split into smaller capabilities — manifest pattern and capability declaration, project detection, package reading, dependency reading — and the concrete implementations live in `architecture-infrastructure`. RFC-001 P1, S4 and ADR-031 were amended in place, marked superseded with the date and pointed at log entry L7. G-08, FR-IR-013 and M4 are unblocked. |
| **DR-003** | Is the wording of "canonical" in RFC-001 D2b and ADR-030 decision 1 amended? | **(a)** reword to "canonical encoding for snapshot and transfer, derived from the IR" · **(b)** keep the wording and record that two documents disagree about authority | **RESOLVED — option (a).** The IR is the single canonical source of information; `ArchitectureGraph` is a canonical **encoding** derived from the IR, used for snapshot and transfer, never the source of truth. RFC-001 D2b, ADR-030 decision 1, `GRAPH-REPOSITORY-DESIGN.md` and every canonical claim about the graph inside this RFC were reworded consistently. G-06 and D-IR-10 are unblocked. |
| **DR-004** | Which third-party crates may `architecture-domain` use? (the question L7 left open: `serde`, `thiserror`, `blake3`, `hex`, `chrono`; measured in Domain at `33bb4eb`, the real footprint is `serde` 36 uses, `serde_json` 4, `blake3` 4, `hex` 22, `chrono` 3, and `thiserror` 0) | **(a) STRICT** — Domain depends on no crate outside itself; `serde` with `derive` is the only permitted crate, as a recorded exception; identity derivation moves to `architecture-ir` and `chrono` is replaced by `Timestamp(u64)` · **(b)** PERMISSIVE — keep the crates Domain uses today (`serde`, `serde_json`, `blake3`, `hex`, `chrono`) and record them as allowed | **RESOLVED — option (a), the strict answer.** Verified counts at `33bb4eb`: `blake3` 4 uses, `hex` 22 occurrences (12 `hex::` call sites), `chrono` 3 uses, `serde` 36 uses across 9 files. Consequences applied: `architecture-domain`'s row becomes `serde` only and `architecture-ir` carries `blake3` plus `hex`; the four derivation functions (`NodeId::from_canonical_identity`, `EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content`) move with the identity module and take their own canonical input structs, so **no edge** is created between IR and Domain; identifiers stay as opaque newtypes with a hand-written lowercase hex codec; `created_at`/`last_indexed_at` become `Timestamp(u64)` and `Utc::now()` leaves `Workspace::new()`, making Domain a pure function of its inputs; `serde_json`'s four Domain sites are retired by the rule rather than exempted. The workspace adds no crate and the `D-IR-11` wording was reworded, not deleted. Applied in `docs/rfc/RFC-002-canonical-ir.md` §2, §5, §6, §7.2, §8.7, §8.11, §9, §10 G-11, §11 IR-2, §12, §14.1 and this table; `docs/rfc/RFC-001-refactor-grpc.md` §6.1, §6.2, §11; `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3; ADR-030 and ADR-031 amendment lines; log entry L8 |
| **DR-005** | What replaces `serde_json` inside `architecture-domain`, now that DR-004's strict rule grants it no exception? (four sites, all `HashMap<String, serde_json::Value>`: `node.rs:241` `NodeAttributes.extra`, `session.rs:108` `language_config`, `warnings.rs:142` `AnalysisWarning.context`, `warnings.rs:220` `with_context`) | **(a) TYPED METADATA** — a domain-owned `MetadataMap` over `BTreeMap<String, MetadataValue>`: closed value enum (`String`, `Int`, `Float`, `Bool`, `List`, `Nested`, explicit `Null`), finite floats only, `METADATA_SCHEMA_VERSION`, and `serde_json` conversion at the models boundary · **(b)** a domain-owned newtype that still wraps a JSON map, so the crate leaves but the non-deterministic ordering stays · **(c)** per-site flattening into named typed fields, four bespoke shapes with no shared container and no namespace channel for unknown languages | **RESOLVED — option (a), typed metadata.** `architecture-domain` must not use `serde_json`; all four sites become `MetadataMap`, a `BTreeMap<String, MetadataValue>` with a closed enum (`String`, `Int`, `Float`, `Bool`, `List`, `Nested`) plus an explicit `Null`, and a `METADATA_SCHEMA_VERSION` constant. `BTreeMap` is chosen because iteration order must be deterministic — a determinism contract requirement a `HashMap` does not provide, which is why (b) was rejected as a rename rather than a fix. Floats are finite-only and rejected otherwise, so a canonical encoding can never contain `NaN` or an infinity. Conversion to and from `serde_json::Value` moves to `architecture-models`, which may use `serde_json` and already depends on Domain; transport never sees domain metadata directly. The decision closes **both** halves of the problem — the external crate and the non-deterministic ordering — and leaves `architecture-domain` compiling with `serde` alone. Applied in `docs/rfc/RFC-002-canonical-ir.md` §1, §2, §5, §6, §7.2, §8.11, §8.12, §9, §10 G-12, §14.1, §14.4 and this table; `docs/rfc/RFC-001-refactor-grpc.md` §6.1, §6.2, §11; `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3; ADR-030 and ADR-031 amendment lines; log entry L9 |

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
| ROADMAP Phase 3 acceptance wording, if the 13-kind core is accepted as Phase 3 scope | ROADMAP owner | nothing today; recorded so Phase 3 acceptance is not read as narrower than it is — **amended 2026-12-09 (§8.3's review outcome, `DR-LF-01` option (b)): the scope this row conditions on is the six-kind core, not a core the size of the vocabulary.** The wording to record is "the six-kind core plus the seven extended kinds"; the row's purpose is kept and still guards the same reading, because Phase 3 names `Contains`, `Imports` and `DependsOn` for the MVP and only two of the three are core kinds — Phase 3 acceptance must not be read as delivering `DependsOn` through the core |

Nothing in this RFC is implemented by this RFC. Approval is of the *design*; every
implementation step is gated by the test list in §11.

**Closed in place on 2026-12-09, not deleted, because acceptance does not make that sentence true.**
**What is now true:** `FR-IR-013` — the manifest port is an Application port, executed on 2026-12-08 in
issue #37, and `grep -rn 'ManifestAdapter\|ManifestRegistry' crates/architecture-domain/src/` returns
nothing; and the identity kernel of IR-2, executed on 2026-12-06 in `0a9bd1b`, which is what
`crates/architecture-ir/src/identity.rs` is. **What is still false:** everything else this RFC schedules —
no fact class, no relation core beyond today's six vocabulary names, no evidence record as §8.4 now
defines it, no derived-relation record, no four-axis version tuple, no assembler — because
`crates/architecture-ir/src/` holds `lib.rs` and `identity.rs` and nothing else. The measured statement of
the two halves is §11's state-of-the-tree table, and the measured statement of the fifteen decisions is
§14.1.1. Ratification therefore authorizes the implementation of §11 and claims none of it. **Corrected 2026-12-09 — the sentence above measures `e9f7408`, one clause of the list it supports has since become false, and the conclusion narrows with it.** Two issues landed after that measurement: IR-1 shipped the canonical document in issue #51 (`1eedc1d`), and IR-2's derivable half shipped `fact_id` in issue #56 (`594d6b9`). `crates/architecture-ir/src/` therefore holds five files — `attribute.rs`, `canonical.rs`, `fact.rs`, `identity.rs`, `lib.rs` — and a fact class **does** exist: `Fact` (`crates/architecture-ir/src/fact.rs:383@sha256:1a7ac41c63de9be6`) inside the versioned `FactSet` envelope (`:391`). So "no fact class" is no longer true, and the closing claim narrows to what is still absent: what ratification still claims none of is IR-3 through IR-9 and the six fact-level id classes IR-2 leaves, not IR-1 and not IR-2's derivable half. **The other five absences in that list still hold, and this note does not soften them:** no relation core beyond today's six vocabulary names (`grep -rn 'RelationKind' --include=*.rs crates/architecture-ir/src/` → empty, IR-5 not landed), no evidence record as §8.4 defines it (IR-4), no derived-relation record (IR-7), no four-axis version tuple (IR-3), no assembler (IR-9) — §11 still marks each `not implemented`. The conclusion this paragraph carries is the **scope** of what approval authorizes, which is why it is not §7.2 F3's conclusion: F3's was Application's absent IR edge, and the clause that falls here is the fact class, while the assembler that still does not exist keeps F3's conclusion whole.

## 15. Where each acceptance question is answered

| Question | Answered in |
| --- | --- |
| Q1 What constitutes a canonical IR fact | §8.1 (definition and fact-class table); FR-IR-001 |
| Q2 How entities, symbols and components relate | §8.2; FR-IR-002 |
| Q3 How relations are represented and stay extensible | §8.3 (13-kind core, record shape, descriptor table); FR-IR-003, FR-IR-004 — **amended 2026-12-09:** §8.3 answers with a **six-kind closed core** plus the extended tier that carries the seven, over the same record shape and the same descriptor table |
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
