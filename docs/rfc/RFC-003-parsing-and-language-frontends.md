# RFC-003 — Parsing and language frontends

## 1. Metadata

| Field | Value |
| --- | --- |
| Id | RFC-003 |
| Title | Parsing and language frontends — from source bytes to IR facts |
| Status | **Accepted (2026-12-09)** — of the design. Proposed and accepted the same day, by the owner. This document decides a design: it authorizes no implementation of §10's steps and amends nothing upstream. Acceptance was possible once DR-LF-04 was answered by splitting ROADMAP Phase 2 into 2a and 2b (`docs/bible/ROADMAP.md` §5), which made the multi-language criteria belong to a slice that meets them (§12). |
| Date | 2026-12-09 |
| Reference commit | `dbd3d93` (`main` = `origin/main` = `dbd3d93`, "docs(rfc): correct three line citations the audit could not re-run (#52)") |
| Branch | `rfc/24-parsing-frontends`, created from `dbd3d93` |
| Owner | RFC-003. Ownership boundaries: `docs/rfc/RFC-SERIES-MAP.md` §3 |
| Series position | second document of the analysis series. Consumes RFC-002 and does not amend it; publishes the capability descriptors that RFC-004's resolution policy depends on; constrains nothing RFC-005 owns |
| Relations to RFC-002 | consumes without re-deriving: §8.1 (fact classes and properties), §8.2 (entity/symbol/component), §8.3 (relation core, extended tier, **the review condition this document discharges**), §8.4 (evidence record), §8.6 (version axes), §8.7 (identity), §8.11 (fates), §8.12 (typed attributes). Records its own outcome as amendments **requested** in §12, never applied here |
| Relations to RFC-001 / ADR-030..034 | cites and does not decide: the crate graph (§7.2 here = RFC-001 §6.2 + ADR-031), the port-inversion direction, and `docs/LAYERS.md` §2/§3 for which crate may name which |
| Relations to RFC-006 | cites §10.6 (`Q-6`: the wire carries today's evidence record until RFC-002 §8.4 lands) and §10.7 (`Q-7`: an all-empty answer must not impersonate success — the same principle §8.7 of this document applies to a failed parse). Decides neither |
| Measurement record | `docs/rfc/rfc-003/PARSER-EVIDENCE.md`. Every **measured** number this document quotes — counts, timings, sizes, dependency counts, corpus statistics — is carried there with the command that produced it, and not one is restated here as if this document had measured it. Numbers that are not measurements are line citations of this tree (`fact.rs:276`) or section references of other RFCs, and both are verifiable by reading the thing cited. |
| Decision requests | DR-LF-01 (RFC-002: seven kinds leave the core), DR-LF-02 (RFC-002: an additive per-source parse record in the document), DR-LF-03 (RFC-004: the resolution contract the two gated kinds need), DR-LF-04 (ROADMAP: Phase 2 splits into 2a and 2b — **resolved 2026-12-09**) — §12 |
| In scope | the parser choice and its evidence; the frontend port and its layer; which facts a frontend emits and which it must refuse; the fact shape per Rust construct; the attribute namespaces; how a frontend is versioned; what a file that does not compile produces; Rust-first sequencing |
| Out of scope | the fact model itself (RFC-002), name resolution and ambiguity semantics (RFC-004), projections and scalability (RFC-005), transport and the refactor schedule (RFC-001, F0.2), the manifest adapters (already Application ports, issue #37) |

## 2. Executive summary

RFC-002 defined what a fact is. This document defines **who is allowed to assert one, from
which bytes, and what it must do when the bytes do not parse**. It is the second half of
the same sentence: a fact model with no producer proves nothing, and a producer with no
refusal rules fills the model with guesses.

The seven decisions, all of them settled and none of them re-opened here:

1. **Rust first, end to end** — parser → facts → IR → graph → one projection. TypeScript
   comes afterwards, as the proof that the fact model is language-neutral. The consequence
   is written down: RFC-002 §11's IR-8 cross-language fixtures stay unwritten, and that is
   debt with a trigger (§8.9).
2. **An unresolved reference is an attribute, never a relation.** If the frontend cannot
   name both ends, it records the raw text as a namespaced attribute and emits no relation
   (§8.5). The reason is RFC-002's own: `RelationId` derives from both ends, so an
   unresolved end would key identity on how the import happens to be spelled — a content
   identity that breaks exactly where the product is staked.
3. **A file that does not compile still produces facts**, and the document records per file
   that the parse was partial, with its byte ranges (§8.7). A log is not enough: a consumer
   must be able to *ask* which files contributed incomplete facts. Error recovery is
   therefore a hard parser requirement, and it is what disqualifies the fastest candidate.
4. **The frontend version enters the snapshot identity**, exactly like a manifest adapter
   version (§8.6). Facts of other languages survive that, because fact identity is
   content-derived; the snapshot does not, and the cost is stated rather than hidden.
5. **Only the relation kinds a Rust parser can prove stay in the core.** Six of the thirteen
   survive this frontend and seven leave the core. That is not an opinion: RFC-002 §8.3
   ratified all thirteen *in exchange for* a review that RFC-003's landing triggers, and
   this document is its outcome (§8.2).
6. **Frontends emit IR facts directly.** No neutral intermediate model: `architecture-ir`
   is the vocabulary, `architecture-infrastructure` already depends on it, and a second
   model would be a second authority. The frontend never sets the scope, the snapshot or a
   fact id — the pipeline owns document identity (§7.2, §8.8).
7. **The RFC-002 amendment happens afterwards, in its own PR**, citing this document as its
   evidence. Nothing upstream is edited here; §12 states what is requested, of whom.

**The parser is decided by the evidence, not by preference: `tree-sitter` 0.27.2 with
`tree-sitter-rust` 0.24.2 (§8.1).** `syn` is disqualified by decision 3, not by speed: it
returns `Err` and zero items on source that does not parse. `ra_ap_syntax` is *faster* and is
rust-analyzer's own parser, with a typed AST and no loss; it is rejected on dependency weight
and on a `0.0.x` cadence, not on quality, and a migration behind the port stays possible.

What this costs is stated in §8.1 and §11 and not buried: a vendored C grammar that needs a
C compiler, no typed AST (mitigated by a typed wrapper this repository owns), and one
deliberate gap that a grammar bump can create.

## 3. Current state: verified versus documented

### 3.1 Verified in the repository at `dbd3d93`

| Area | Verified fact | Evidence |
| --- | --- | --- |
| IR crate shape | four modules under `src/` — `attribute`, `canonical`, `fact`, `identity` — with `lib.rs` as the crate root: the IR-1 envelope plus the identity kernel, and nothing else | `crates/architecture-ir/src/lib.rs:25-28@sha256:0ef7753913682e23` |
| IR crate dependencies | `serde`, `blake3`, `hex`, `thiserror` — no parser, no workspace crate | `crates/architecture-ir/Cargo.toml:6-9@sha256:515449f59abfb69f`; RFC-002 §7.2 |
| IR document exists (IR-1) | `FactSet { schema_version, scope, facts }`; `FactScope`; `FactId`; `Fact { class, scope_key, subject_key, mode, attributes }` | `fact.rs:276` (`FactSet`), `:82` (`FactScope`), `:97` (`FactId`), `:246` (`Fact`) |
| Fact vocabulary exists | `FactClass` with six variants and pinned canonical tokens; `FactMode` with four | `fact.rs:154`, `:201` |
| IR schema version | `IR_SCHEMA_VERSION: u32 = 1` | `fact.rs:67` |
| IR attributes | `AttributeMap` over `BTreeMap<String, AttributeValue>`, seven value variants, finite floats only, explicit `Null` | `attribute.rs:263`, `:156` |
| IR attribute keys | namespaced `owner:name`; the registry of namespaces "belongs to the producers (RFC-003/RFC-004)" and is unowned today | `attribute.rs:29-33` |
| **No relation kind yet** | `FactClass::Relation` names the class and nothing else; `grep -rn 'RelationKind' --include=*.rs crates/` returns nothing | `fact.rs:154`; RFC-002 §11 IR-5 (not implemented) |
| **No evidence record yet** | A fact carries no evidence; RFC-002 §8.4's record is IR-4 and has not landed | `fact.rs` module documentation (step table, row "evidence records (§8.4)") |
| Snapshot identity axes | `SnapshotIdentity { workspace, files, config_hash, analyzer_version, adapters: &[(String, String)], schema_version }`; adapters are sorted by id before hashing | `identity.rs:225`, `:235`, `:265`, `:247` |
| Parse state is already non-identity | the snapshot file entry's own doc comment: size, timestamps, language, **parse state** and skip reason "are metadata and are never identity inputs" | `identity.rs:189-195` |
| **No parser anywhere** | `grep -rn 'tree_sitter\|tree-sitter' --include=*.toml --include=*.rs crates/ apps/` → empty | repository root |
| Application ports | five traits: `SessionCoordinator`, `WorkspaceDiscovery`, `ManifestAdapter`, `ProjectConfigStore`, `GlobalConfigStore`. **None is a parser or a frontend** | `crates/architecture-application/src/ports.rs:79, 178, 221, 245, 267@sha256:7319705d80238c16` |
| Infrastructure already names the IR | `architecture-ir` is a declared dependency of `architecture-infrastructure` | `crates/architecture-infrastructure/Cargo.toml:15@sha256:e6e1c3bb4b63013b` |
| Infrastructure already names the application | the adapter → port edge, same layer, allowed | `crates/architecture-infrastructure/Cargo.toml:13@sha256:798ff5e71940d367`; `docs/LAYERS.md` §2.2 |
| Layers | layer 0 `architecture-domain`, `architecture-ir`; layer 1 `architecture-application`, `architecture-infrastructure`; layer 2 forms and surface; layer 3 host | `docs/LAYERS.md` §2 |

### 3.2 Measured outside the repository

Everything in this row is carried by `docs/rfc/rfc-003/PARSER-EVIDENCE.md` with its
command, and is used here by reference only.

| Question | Where in the record |
| --- | --- |
| Dependency weight of the three candidates | `PARSER-EVIDENCE.md` §5 |
| Parse time over the corpus, three runs | `PARSER-EVIDENCE.md` §6 |
| Behaviour on source that does not parse | `PARSER-EVIDENCE.md` §7 |
| Cold release build — measured, unstable, **excluded** | `PARSER-EVIDENCE.md` §8 |
| The grammar's actual inventory | `PARSER-EVIDENCE.md` §9 |

### 3.3 Verified gaps against the target

| Target expectation | Present | Absent |
| --- | --- | --- |
| A parser producing facts | nothing | every candidate; no parser crate in any manifest |
| A frontend port | five unrelated ports | a `LanguageFrontend` port and any implementation |
| Which facts a frontend may emit | RFC-002 §8.3's thirteen kinds as vocabulary | any rule about what a *frontend* may assert, and any producer for any kind |
| Where a partial parse is recorded | the snapshot entry's doc comment excludes parse state from identity | any channel that carries parse state at all |
| A frontend version as a producer version | `SnapshotIdentity.adapters` carries `(id, version)` pairs for four manifest adapters | a language producer with an id and a version |
| The attribute namespace registry | `rust:` and `cargo:` appear in RFC-002 §8.10 as examples | an owner-declared, closed list, which `attribute.rs:29-33` explicitly assigns to RFC-003 and RFC-004 |
| Cross-language equivalence fixtures | the design table RFC-002 §8.10 | RFC-002 §11 IR-8, unwritten |

## 4. Problem statement

The engine's product claim is "architecture derived from evidence, not guessed". Today the
two halves of that sentence are in different states: the fact model exists as a skeleton
(IR-1) and the evidence that would fill it has no producer at all. Four consequences
follow, and none of them is fixable downstream.

1. **Nothing produces a fact.** `crates/architecture-ir/src/` holds an envelope and an
   identity kernel. No code reads a source file and asserts anything, so every consumer
   designed against RFC-002 receives an empty document, correctly and indefinitely.
2. **The relation core is vocabulary without producers, and thirteen kinds is a promise
   nobody has kept.** RFC-002 §8.3 measured "no producer" for all thirteen and attached a
   review to its ratification. Until that review happens, the vocabulary overstates what
   the product can show, and every consumer is built against kinds that may not survive.
3. **There is no refusal rule, and without one there is no evidence.** The tempting design
   is "emit what you see": every identifier becomes a `References`, every field becomes a
   `Composes`. That design produces a fact set whose relations are keyed on how a name
   happens to be spelled, which is not a content identity at all — and it produces the
   false-confidence edges ROADMAP Phase 2 forbids in its own acceptance criteria.
4. **"It did not parse" is currently indistinguishable from "it is empty".** No channel
   records that a file contributed partial facts. A consumer that renders a module with
   fewer symbols than it has has no way to learn whether the module is small or the parser
   gave up, which is the same silent-empty-answer defect RFC-006 §10.7 refuses for a
   buffer.

## 5. Functional requirements

Priority: **P0** = without it no frontend may ship; **P1** = required before RFC-004
approval.

| Id | Description | Motivation | Priority | Acceptance criteria | Depends on |
| --- | --- | --- | --- | --- | --- |
| FR-LF-001 | One language runs end to end first: Rust → facts → IR → graph → one projection. The second language arrives only after that path is green. | A fact model proved by one language and then by a second is proved; two languages at once prove nothing and delay both. | P0 | A Rust fixture produces facts, the assembled graph contains them, and one projection renders them; no TypeScript frontend exists yet. | — |
| FR-LF-002 | A frontend is an **Application port** with an Infrastructure implementation, and no parser crate is declared outside Infrastructure. | RFC-002 §8.8 and §7.2: the IR must not know a parser exists; `docs/LAYERS.md` §3 keeps the third-party parser surface in layer 1. | P0 | The port is declared in `architecture-application::ports` with no parser or grammar type in its signature; `cargo tree -p architecture-ir -i tree-sitter` and `-p architecture-domain -i tree-sitter` are empty. | — |
| FR-LF-003 | A frontend declares an id, a version and the languages it accepts. The version is a constant in code, bumped deliberately. | RFC-002 §8.4 requires `producer.id` and `producer.version`; §8.6 puts extractor versions in the identity. | P0 | id and version are non-empty and stable across runs of the same build; a test pins both; no clock, no build timestamp and no VCS value reaches either. | — |
| FR-LF-004 | A frontend emits only relation kinds it can prove from the syntax **and** name at both ends. The list is closed (§8.2) and enforcement is structural. | RFC-002 §8.3's review outcome, and RFC-002 §8.7: a `RelationId` derived from a guessed end is a content identity that is not derived from content. | P0 | A golden fixture asserts the emitted kind set per construct; a construct outside the table emits no relation; the extended tier is not used to smuggle a kind back in. | FR-LF-012 |
| FR-LF-005 | An unresolved reference becomes an `AttributeFact` on the referring declaration with a namespaced attribute, and never a relation. | RFC-002 §8.3's extended-kind tier exists for namespaced facts; the raw text must survive for RFC-004 without entering identity. | P0 | A `use` whose target cannot be named produces no `Imports` and one attribute fact; the attribute value carries the raw text verbatim. | FR-LF-004 |
| FR-LF-006 | Source that does not compile still produces facts for every item that parsed. | ROADMAP Phase 2 acceptance: "Malformed files do not abort indexing of unrelated files". | P0 | The malformed fixture yields facts from its well-formed items; the run exits successfully; unaffected files are identical to a run without it. | FR-LF-007 |
| FR-LF-007 | The document records, per source, whether its extraction was complete, partial or failed, and the byte ranges that were not understood. | A consumer must be able to ask "which files contributed incomplete facts"; a log cannot be asked. | P0 | Three states are distinguishable; a partial record carries at least one byte range; a query over the document answers the question without reading a log. | — |
| FR-LF-008 | The parse record never participates in fact identity or snapshot identity. | RFC-002 §8.7's prohibited inputs, and `identity.rs:189-195` already excludes parse state. | P0 | Changing only a parse record leaves every `FactId` and the `SnapshotId` unchanged; a test asserts both. | FR-LF-007 |
| FR-LF-009 | The frontend version enters the snapshot identity through the existing adapters axis. | RFC-002 §8.6: a re-extraction must be distinguishable from a re-run. | P0 | A version-only change produces a new `SnapshotId` and unchanged fact ids. | FR-LF-003 |
| FR-LF-010 | A frontend never sets the workspace, the snapshot or a fact id. | RFC-002 §8.1 property 4 and §8.7; one writer of document identity. | P0 | The port's return type carries neither a scope nor a digest; the pipeline builds the scope and derives the ids. | FR-LF-002 |
| FR-LF-011 | Node-kind access goes through a typed wrapper owned by this repository; extractors do not compare node-kind strings. | `tree-sitter` has no typed AST. Scattered string matching is the one real weakness of the choice. | P0 | The wrapper is the only module naming grammar node kinds; a test pins its vocabulary against the grammar's own inventory. | FR-LF-004 |
| FR-LF-012 | Attribute keys are namespaced and the key set is closed and documented per frontend (§8.4). | Every attribute is a schema surface even when the IR does not version it. | P0 | The emitted key set equals the documented set; a key outside it fails a test; an unknown namespace arriving from elsewhere still round-trips (inherits FR-IR-015). | — |
| FR-LF-013 | A construct the wrapper does not model is visible, not silently dropped. | The alternative is a frontend that quietly reports less as the grammar evolves. | P1 | A file containing an unmodelled construct produces a parse-record note with its byte range rather than a silently missing fact. | FR-LF-007, FR-LF-011 |
| FR-LF-014 | Cross-language equivalence fixtures are written when the second language lands, not before. | RFC-002 §11 IR-8; a fixture written against one language is a test of that language. | P1 | IR-8's row is satisfied by fixtures in which both frontends emit the same kinds from the §8.10 table. | FR-LF-001 |

## 6. Non-functional requirements

| Id | Requirement | Acceptance criteria |
| --- | --- | --- |
| NFR-LF-001 | **Determinism.** The same bytes, configuration and frontend version produce the same facts, in the same order, on any machine and any thread count. | Two runs over the corpus produce byte-identical documents; the wrapper layer never iterates an unordered structure; no clock, address, thread id or `Debug` formatting reaches a key. |
| NFR-LF-002 | **Version discipline.** A frontend version changes only when what it emits can change, and only by an explicit edit. | A test asserts the constant; the build never injects a timestamp, a commit hash or a dirty-tree marker. |
| NFR-LF-003 | **Grammar-bump safety.** A grammar update cannot silently reduce what is extracted. | The wrapper's node-kind vocabulary is checked against the grammar crate's own type inventory by a test, so a rename fails the suite instead of dropping a fact. |
| NFR-LF-004 | **Dependency isolation, enforced by command.** | `cargo tree -p architecture-ir -i tree-sitter`, `-p architecture-domain -i tree-sitter` and `-p architecture-application -i tree-sitter` are empty; `tree-sitter` appears in exactly one manifest. |
| NFR-LF-005 | **Testability.** Every requirement above is provable by a deterministic test in the suite, with fixtures in the tree and no network. | The malformed fixture is part of the suite; scratch state lives outside the worktree; the suite passes twice unchanged. |
| NFR-LF-006 | **No silent capability claim.** A frontend's descriptor says what it resolves and what it does not, and the difference is observable in the document. | The capability descriptor and the emitted fact kinds agree; a kind the descriptor does not claim is never emitted. |

## 7. Target architecture

### 7.1 The four concepts, kept distinct

| Concept | Question | Authority | Owner |
| --- | --- | --- | --- |
| **Canonical IR** | What is true about this workspace, and why? | the only source of facts | RFC-002 |
| **Language frontend** | What does this file assert, and what could not be read? | the only producer of syntax-derived facts | **RFC-003 (this document)** |
| **Resolution and analysis** | What do those assertions name, and what follows from them? | derived structure over facts, never a second producer | RFC-004 |
| **Projections** | How is it shown? | derived views | RFC-005 |

Two rules make the split enforceable. A frontend asserts only what the file's own syntax and
the package keys it was handed can prove; it never resolves. And a frontend holds no state
between files: the same source plus the same keys produces the same facts, which is what lets
the pipeline be parallel and still deterministic.

### 7.2 The frontend port, and where it lives

The port is declared in **`architecture-application::ports`**, beside the five that exist,
and implemented in **`architecture-infrastructure`**. This is not a new decision about
layering; it is what the existing documents require:

- `docs/LAYERS.md` §2 puts `architecture-application` and `architecture-infrastructure` in
  layer 1, and §2.2/§3 permit the adapter → port edge the infrastructure crate already holds
  (`crates/architecture-infrastructure/Cargo.toml:13@sha256:798ff5e71940d367`).
- RFC-002 §7.2 and §8.8 forbid parser, grammar and language-library dependencies in the IR
  and in Domain, and forbid the IR from knowing that a parser exists. The IR's dependency
  table is `serde`, `blake3`, `hex`, `thiserror` (`crates/architecture-ir/Cargo.toml:6-9@sha256:515449f59abfb69f`).
- RFC-001 §6.2 and ADR-031 own the crate graph. This document cites them and adds no edge:
  the only new edges it needs are `infrastructure → tree-sitter` and
  `infrastructure → tree-sitter-rust`, both inside layer 1.

What the port's shape must satisfy, conceptually (not code):

```text
// architecture-application::ports — conceptual
trait LanguageFrontend: Send + Sync {
    fn id(&self) -> &str;                    // producer id, §8.4 of RFC-002
    fn version(&self) -> &str;               // producer version; enters SnapshotIdentity.adapters
    fn descriptors(&self) -> &[LanguageDescriptor];   // extensions, language reference, capability claims
    fn extract(&self, source: SourceInput<'_>, keys: &ScopeKeys) -> Extracted;
}

struct Extracted {
    facts: Vec<FactFragment>,   // class, scope_key, subject_key, mode, attributes — no id, no scope
    parse: ParseRecord,         // complete | partial{ ranges } | failed, §8.7
}
```

Three properties of that sketch are requirements, not style:

1. **No scope and no id** (FR-LF-010). `FactSet::new` takes a `FactScope` (`fact.rs:82`,
   `:276`), and the pipeline — not the frontend — builds it and derives each `FactId` through
   RFC-002 §8.7's derivation when IR-2 lands.
2. **No parser type crosses the boundary.** `SourceInput` is bytes plus a
   workspace-relative path; `Extracted` is IR vocabulary. A grammar handle, a node or a
   query capture in a signature here would make RFC-002 §8.8's exclusion false in the one
   place it is checkable.
3. **The frontend is stateless across files.** Everything a decision needs arrives in
   `keys`: the workspace-relative path, the package coordinates the manifest side already
   produced, and the frontend's descriptor. No frontend reads the filesystem.

### 7.3 Composition-root implication

- **Nothing constructs its own frontend.** The frontend registry is built once in
  `apps/desktop` (the composition root, `apps/desktop/src-tauri/src/composition.rs`) and
  injected; Application names the port and never a concrete grammar.
- **The pipeline owns the document, the frontend owns the file.** The indexing coordinator
  asks each registered frontend for its `Extracted`, merges the facts into one `FactSet`
  with one `FactScope`, and collects the `ParseRecord`s into the parse section of §8.7.
- **The frontend version is registered where adapters are registered.** The same table that
  supplies `(id, version)` for `cargo`/`npm`/`pnpm`/`typescript` supplies the frontend's
  pair, so §8.6's identity axis needs no new mechanism.

## 8. Specification

### 8.1 Which parser, and why (Q1 — issue #24)

**Decision: `tree-sitter` 0.27.2 with `tree-sitter-rust` 0.24.2.** The full measurement,
with commands and verbatim output, is `docs/rfc/rfc-003/PARSER-EVIDENCE.md`; this section
argues from it and restates none of its numbers as if measured here.

**Why not `syn`.** It is the smallest and the fastest of the three, and it is disqualified by
a requirement rather than by a measurement: on source that does not parse it returns `Err`
and **zero items** (`PARSER-EVIDENCE.md` §7). FR-LF-006 requires facts from what parsed and
FR-LF-007 requires the byte ranges that did not. `syn` can give neither, and on the corpus it
refuses one file outright where both CST parsers return a tree with holes
(`PARSER-EVIDENCE.md` §6). Speed does not buy back a requirement.

**Why not `ra_ap_syntax`.** It is the strongest candidate on quality and it is *faster* than
tree-sitter on this corpus (`PARSER-EVIDENCE.md` §6). Two things rejected it, and neither is
its quality:

- **Dependency weight**: it adds 31 packages where tree-sitter adds 9
  (`PARSER-EVIDENCE.md` §5), and that cost is paid by every build of layer 1 on every
  machine.
- **Release cadence**: `0.0.x` versions break across minors, and a grammar that changes its
  node-kind vocabulary under a patch-level bump is a fact-set migration nobody asked for.
  tree-sitter's grammar crates are versioned as grammar releases with a pinned type
  inventory, which NFR-LF-003 can test against.

**The rejected alternative this document had to correct.** It would be convenient to say
"`ra_ap_syntax` returns errors without ranges, so we chose the parser that gives ranges".
That is false, and the measurement says so: `ra_ap_syntax` returns five ranged errors on the
malformed snippet, one per token (`expected SEMICOLON`, `expected type`); tree-sitter returns
three error-or-missing nodes on the same input (`PARSER-EVIDENCE.md` §7). Both give ranges.
The difference is granularity: `ra_ap_syntax` reports per token, tree-sitter per production.
For an editor a caret per token is better; for a `FactSet` that has to answer "which byte
ranges are incomplete" both are sufficient, and the coarser one produces fewer records for
the same damage.

**Why tree-sitter, positively.** It answers the requirement with the smallest dependency
surface of the two CST options, it returns byte ranges for the damage, it keeps every
top-level item on input that does not parse (`PARSER-EVIDENCE.md` §7), and its grammar
inventory is a machine-readable file (`node-types.json`, 169 named types,
`PARSER-EVIDENCE.md` §9) that NFR-LF-003 can pin a test against.

**The known costs of this choice, written down and not hidden.**

1. **A vendored C grammar.** `tree-sitter-rust` compiles 206 309 lines of C through `cc`
   (`PARSER-EVIDENCE.md` §5), so a cold build needs a C compiler that a pure-Rust crate does
   not. It is paid once per machine. Cold-build wall time was measured four times and is
   **not** reported as a comparison: on a loaded machine it was not stable across rounds, so
   it is excluded as a decision input (`PARSER-EVIDENCE.md` §8).
2. **No typed AST.** Access is `child_by_field_name(...)` over 169 named node types. The
   mitigation is a requirement, not a hope: **this repository owns a thin typed wrapper**
   over exactly the node kinds the extractors use, and extractors name wrapper types — never
   node-kind strings (FR-LF-011). The wrapper's vocabulary is pinned against the grammar's
   own inventory by a test (NFR-LF-003), so a grammar bump fails the suite instead of
   silently extracting less.
3. **A migration is possible behind the port.** If the dependency weight or the cadence ever
   becomes unbearable, `ra_ap_syntax` can replace tree-sitter inside Infrastructure without
   touching the port, the facts or the IR — that is what one port with no parser type in it
   buys (§7.2), and it is the
   reason the port's signature forbids a parser type (§7.2).

### 8.2 What facts a frontend emits (Q2 — issue #24)

RFC-002 §8.3 closed a core of thirteen relation kinds and, in the same paragraph, ratified
them **in exchange for a review** whose trigger is this document. Quoted exactly:

> **when RFC-003 is accepted, this core set is reviewed against what producers actually emit**, and
> each kind takes exactly one of three outcomes — **keep** with a named producer and a plan
> for it, **defer** out of the core until a producer exists, or **remove**. The review is
> triggered by RFC-003's acceptance and not by a date, it is recorded as an amendment to this
> section, and no kind may stay in the core with no producer and no plan after it.

*(RFC-002 §8.3, "Review condition — accepted scope in exchange for a dated review,
2026-12-09". The source sentence was corrected on 2026-12-09 to name its trigger once —
"when RFC-003 is accepted" — and the quote above follows that wording.)* That condition has
two words in the same paragraph — "when RFC-003 lands" and
"triggered by RFC-003's acceptance". This document records the outcome now and requests the
amendment after its own acceptance, so either reading is satisfied in order (§12, DR-LF-01).

The outcome, measured against the grammar rather than remembered (`PARSER-EVIDENCE.md` §9),
is the table below. **Six kinds stay, seven leave.** Six plus seven is thirteen.

| Kind | Construct | Provable from the CST? | Verdict |
| --- | --- | --- | --- |
| `Contains` | `mod_item` nesting, `mod` with a body | yes, pure tree | **core** |
| `Declares` | `function_item.name`, `struct_item.name`, `trait_item.name`, `const_item`, `field_declaration.name` | yes, pure tree | **core** |
| `Implements` | `impl_item` together with its `trait` field | yes, syntactic | **core** |
| `Imports` | `use_declaration.argument` | yes; **the target needs resolution**, or a package entity | **core** — target from RFC-004, or a package entity the manifest side already names |
| `Calls` | `call_expression.function` | syntactic; the callee needs resolution | **core, gated on RFC-004** |
| `Creates` | `struct_expression.name` | syntactic; the type needs resolution | **core, gated on RFC-004** |
| `References` | `identifier`, `scoped_identifier`, `field_expression` | **not on its own**: every identifier is a potential reference, so without resolution it is noise | **out of the core** until RFC-004 can attribute it |
| `Composes` | `field_declaration` | the syntax exists, the semantics do not: a Rust field is destroyed with its owner unless it is `Arc`/`Rc`, and RFC-002 §8.3 defines `Composes` as a part that **outlives** the whole | **out of the core** |
| `Extends` | `trait_item.bounds` and `trait_bounds` exist; Rust has no inheritance | supertraits are the nearest thing and are not this — and the grammar has no inheritance node at all (`PARSER-EVIDENCE.md` §9) | **out of the core** |
| `DependsOn` | none; it comes from the manifest | package → package is not a parser concern; the manifest adapter is the producer candidate | **out of the parser's core** — its producer question belongs to the manifest side |
| `DelegatesTo` | none | not statically detectable without understanding what a method forwards | **out of the core** |
| `Emits` | none in the language | needs framework knowledge a syntax tree does not carry | **out of the core** |
| `SubscribesTo` | none in the language | the same, and worse: a subscription is a registration at runtime, not a shape in the text | **out of the core** |

Thirteen rows, thirteen kinds — the table is the whole core set and not a selection from it, which
is what makes the count below checkable by counting rows.

Read as the three outcomes the review allows:

- **keep — 6**, each with a named producer: the Rust frontend defined by this document.
- **defer — 7**, of which **1** (`DependsOn`) has an identified producer candidate already in
  the tree (the manifest adapters, `crates/architecture-infrastructure/src/manifest.rs`) and
  **6** have neither a producer nor a plan.
- **remove — 0.** Nothing is deleted from RFC-002's vocabulary; the seven leave the *core*,
  which is what `defer` means, and remain nameable and namespaced.

**Four kinds are emittable in the first slice, two wait.** `Contains`, `Declares`,
`Implements` and `Imports`-with-a-package-entity need no resolution. `Calls` and `Creates`
need RFC-004 to name the callee or the constructed type; until then their construct is
recorded as an unresolved attribute (§8.5), not as a relation.

**This creates no cycle in the series.** `RFC-SERIES-MAP.md` §4 has both
"RFC-003 language capability descriptors → RFC-004 resolution policy" and, implicitly, the
reverse need here. The arrows are about *approval*, and §4 says so explicitly ("an arrow never
means 'must be implemented first'"). RFC-003's design is approvable while RFC-004 decides
resolution, because the two gated kinds are gated for **implementation**; and RFC-004's policy
is approvable against the capability descriptors this document publishes.

### 8.3 The fact shape per construct

Every row below emits **facts**, using RFC-002's classes (§8.1) and canonical keys (§8.7).
`scope_key` is always the workspace-relative path of the file being read. `subject_key` is the
canonical key of the assertion's subject — a module path, a declared name, or a
container-qualified name.

| Rust construct (grammar fields read from `PARSER-EVIDENCE.md` §9) | Facts emitted | Kind | Endpoints / key | `mode` |
| --- | --- | --- | --- | --- |
| file → its module | `EntityFact` (module) | — | `subject_key` = module path | `Extracted` |
| `mod_item` (with or without `body`) | `RelationFact` | `Contains` | containing module entity → the module the item names | `Extracted` |
| `function_item`, `struct_item`, `enum_item`, `trait_item`, `const_item`, `static_item`, `type_item` | `SymbolFact` **and** `RelationFact` | `Declares` | containing module entity → the symbol | `Extracted` |
| `field_declaration` inside a struct or enum | `SymbolFact` **and** `RelationFact` | `Declares` | owner symbol → field symbol | `Extracted` |
| `impl_item` **with** `trait` | `RelationFact` | `Implements` | the type symbol in `type` → the trait symbol in `trait` | `Extracted` |
| `impl_item` without `trait` (inherent impl) | nothing relational | — | the methods it declares belong to the type; membership is a `Declares` from the type symbol | `Extracted` |
| `use_declaration` whose **first path segment names a declared dependency package** | `RelationFact` | `Imports` | importing module entity → that package's entity | `Extracted` |
| `use_declaration` whose target cannot be named | `AttributeFact` (§8.5) | — | referring module entity, attribute `rust:unresolved_reference` | `Extracted` |
| `call_expression` **when RFC-004 can name the callee** | `RelationFact` | `Calls` | caller symbol → callee symbol | `Extracted` |
| `call_expression` before RFC-004 | `AttributeFact` (§8.5) | — | referring symbol, attribute `rust:unresolved_reference` | `Extracted` |
| `struct_expression` **when RFC-004 can name the type** | `RelationFact` | `Creates` | creator symbol → struct symbol | `Extracted` |
| `struct_expression` before RFC-004 | `AttributeFact` (§8.5) | — | referring symbol, attribute `rust:unresolved_reference` | `Extracted` |
| `attribute_item` (`#[cfg]`, `#[test]`, …) | **nothing on its own** | — | a conditional-compilation fact is a candidate for RFC-004, not a syntax fact this frontend asserts | — |

Two readings of RFC-002 this table depends on, stated so they are reviewable and not
implicit:

1. **`Contains` and `Declares` are disjoint in practice.** RFC-002 §8.3 gives `Contains` as
   container → contained and `Declares` as declaring scope → declared thing. This document
   reads the first as entity → contained entity (a file to a module, a module to a submodule)
   and the second as scope → symbol. Both directions are RFC-002's; only the mapping from
   construct to direction is new here.
2. **An inherent `impl` emits no relation.** Rust's inherent impl does not name a trait, so
   there is nothing to implement; the methods it declares are `Declares` facts from the type.
   Emitting `Implements` with a synthesised target would be exactly the guessing FR-LF-004
   forbids.

**`References` is out, and that is the load-bearing verdict.** Every `identifier` in a file is
a candidate, so an emitter that treats them as references produces a fact per name occurrence,
all of them keyed on spelling and none of them attributable. The syntax that *would* carry a
reference is not one node type either: there is no `path_expression` in this grammar
(`PARSER-EVIDENCE.md` §9), and a path arrives as `identifier`, `scoped_identifier` or
`field_expression`. Recorded here because an extractor written from memory will look for a
node type that does not exist.

### 8.4 The attribute namespaces a Rust frontend uses

RFC-002 leaves the namespace registry to the producers, and says so at the container:
"the registry of namespaces belongs to the producers (RFC-003/RFC-004)"
(`crates/architecture-ir/src/attribute.rs:29-33@sha256:15fc97d47bd11288`). This is the RFC-003 half of that registry,
and it is deliberately **one namespace and six keys**, because every attribute key is a schema
surface even where the IR does not version it.

| Key | Value | Set on | Why it cannot be inferred later |
| --- | --- | --- | --- |
| `rust:visibility` | `Str`: one of `private`, `public`, `crate`, `super`, `self` | module, symbol, field | Rust's default visibility is private and the modifier is optional; a consumer that wants "is this part of the public surface" cannot recover it from a name |
| `rust:async` | `Bool` | function symbol | not expressible in a name; decides whether a `Calls` is awaited (RFC-004) |
| `rust:unsafe` | `Bool` | function symbol | a soundness-relevant property of the declaration |
| `rust:inline_module` | `Bool` | module entity | distinguishes `mod x { … }` from `mod x;`, which decides whether the facts came from this file or another |
| `rust:glob` | `Bool` | an `Imports` relation | `use a::*` and `use a::B` are the same kind and different assertions |
| `rust:unresolved_reference` | `List` of `Nested { spelling: Str, construct: Str }`, **sorted by `spelling` then `construct`** | the referring declaration | the raw text plus the construct it occurred in, so RFC-004 can resolve it later without re-parsing (§8.5) |

Four rules bind this list:

1. **One namespace, no nesting of owners.** A second owner's facts use their own namespace
   (`cargo:` for the manifest side; `ts:` when that frontend lands). This frontend emits keys
   with the `rust:` prefix and no others.
2. **The set is closed.** Adding a key is a deliberate edit that bumps the frontend version
   (§8.6), because a new key changes what a document says without changing the IR schema.
   That is precisely why the frontend version has to be an identity input, and it is the
   strongest argument for decision 4.
3. **Unknown namespaces are preserved, not rejected.** Inherited from FR-IR-015: a fact from
   another producer, or from a newer frontend, round-trips byte-identically through this one.
4. **Nothing reasoned about lives in free text.** A value that a consumer would have to parse
   becomes a typed field, a namespaced key or a `Nested` map with named fields — the same rule
   RFC-002 §8.4 applies to the evidence record's `context`.

### 8.5 An unresolved reference is an attribute, never a relation

**Rule.** If the frontend cannot name both ends of a relation, it emits **no relation**. It
records the raw reference as a namespaced attribute on the referring declaration, and RFC-004
reads it later.

**It is an `AttributeFact`, not an attribute on another fact.** RFC-002 §8.1's sixth class
exists exactly for this — "a typed attribute holds for an identified thing" — and it keeps
the assertion's identity separate from the symbol's: the fact's `subject_key` is the referring
declaration, so the attribute fact's id is derived from the *container* identity, never from
the reference's spelling.

**The value is the raw text, verbatim, with the construct it appeared in.** One attribute fact
per referring declaration, whose value is a **sorted** list of `{ spelling, construct }`
entries. Sorting is required, not cosmetic: `List` order is part of the canonical encoding, so
an unsorted list would make two semantically equal documents encode differently (FR-IR-017).

**Why a relation is forbidden here, in RFC-002's own terms.** §8.7 derives `RelationId` as
`(scheme version, source fact id, target fact id, kind token)`. An unresolved end gives that
identity a term that is not derived from content: it is derived from how the import happens to
be spelled. Two spellings of the same dependency would then be two relations, and a rename
with no semantic change would mint a new identity — which breaks content identity exactly
where the product is staked ("derived from evidence, not guessed"). An attribute fact has no
such term: its identity covers the referrer, not the reference.

**The cost, stated.** Because one attribute fact carries the whole sorted list for a
declaration, adding a single unresolved reference supersedes that attribute fact (facts are
immutable; a correction is a new fact plus a supersession record, RFC-002 §8.1). The rejected
alternative is one attribute fact per reference: it would need an ordinal that is either
positional — a prohibited identity input — or keyed on the spelling, which is the very defect
this section exists to avoid. Churn on supersession is visible, bounded to the declaration,
and revisitable once RFC-004 lands and the attribute stops being long-lived.

**What RFC-004 receives.** The raw text, the construct, and the referring identity. That is
enough to resolve, to report ambiguity, and to mint a `RelationFact` with a proper id when it
succeeds — and it is the same channel RFC-002 §8.3 keeps for extended kinds, used for a fact
instead of a kind.

### 8.6 How a frontend is versioned, and what that costs (Q3 — issue #24)

**Decision: the frontend registers `(id, version)` in the snapshot identity's existing
adapters axis — no new axis, no identity-scheme bump.**

Mechanism, verified in the tree:

- `SnapshotIdentity.adapters: &[(String, String)]` is the axis that already carries producer
  versions (`crates/architecture-ir/src/identity.rs:235@sha256:7a30b40bdaff3cb1`), and `snapshot_id` sorts those pairs
  by id before hashing (`:265`).
- Four producers already appear there: the manifest adapters `cargo`, `npm`, `pnpm` and
  `typescript` (RFC-002 §8.4). The Rust frontend joins them with its own id, so a frontend
  version bump changes the `SnapshotId` and a fact-id bump does not.
- `FactId`'s inputs are the scheme version, the workspace, the fact class, the canonical scope
  key and the canonical subject key (RFC-002 §8.7). **No producer and no version is among
  them**, which is why RFC-002 can say a relation from a new extractor version keeps its id.

**What survives a bump, and what does not.** Facts survive: their identity is content-derived,
so a Rust fact re-emitted under frontend version *n+1* has the same `FactId` as under *n*.
The **snapshot** does not: a new version is a new `SnapshotId`, therefore a new `IrDocumentId`
(RFC-002 §8.7, whose inputs include the snapshot), therefore a new document.

**The cost, stated plainly.** A TypeScript frontend bump invalidates the snapshot for a Rust
workspace, so the document is re-identified even though not one Rust fact changed. Re-emitting
only the Rust evidence cheaply — instead of re-running every frontend — is **RFC-005** work
(persistence and incremental indexing, ROADMAP Phase 7), and it is not free: it needs the
snapshot to be decomposed into per-frontend contributions, which today it is not. Until then
the honest statement is "facts are cheap to keep, the document is not cheap to re-identify".

**The version is a value with a policy.**

1. It is a constant in the frontend's own code, and a test pins it (NFR-LF-002). No build
   timestamp, no commit hash, no dirty-tree marker: any of those makes two runs of the same
   source two snapshots, which destroys the reproducibility RFC-002 §8.6 requires.
2. It changes when what the frontend *emits* can change: the grammar version, the wrapper
   vocabulary, the extractor logic, or the attribute key set of §8.4. A grammar bump without a
   frontend bump is a bug, and NFR-LF-003's test is what makes it one.
3. It is not the IR schema version and not the identity scheme version. Attribute keys added
   under `rust:` are data, not IR schema, so they bump the frontend version and leave
   `IR_SCHEMA_VERSION` alone (`fact.rs:67`).

### 8.7 What happens to a file that does not compile (Q4 — issue #24)

**Decision: facts for what parsed, and a per-file parse record in the document with byte
ranges. Error recovery is a hard parser requirement.**

**Facts for what parsed.** The chosen parser returns a tree with holes and keeps every
top-level item on the malformed snippet (`PARSER-EVIDENCE.md` §7). The extractor walks the tree
it got, skips the error subtrees, and emits facts for everything else. "Partial" is a normal
outcome, not an abort: ROADMAP Phase 2 already requires that malformed files do not stop
unrelated files from being indexed.

**Where the record lives.** `FactSet` gains a **parse section**, keyed by canonical
workspace-relative path, conceptually:

```text
// architecture-ir::fact — conceptual, not code
struct FactSet {
    schema_version: u32,
    scope: FactScope,
    facts: BTreeMap<FactId, Fact>,
    parses: BTreeMap<String, ParseRecord>,   // new, additive; key = canonical relative path
}

enum ParseStatus {
    Complete,                                  // every construct was read
    Partial { ranges: Vec<ByteRange> },        // facts emitted, these ranges were not understood
    Failed  { ranges: Vec<ByteRange> },        // the file yielded no fact at all
}

struct ParseRecord { status: ParseStatus, frontend: { id: String, version: String } }
```

Four properties are requirements:

1. **It is not a fact.** RFC-002 §8.1 lists what is explicitly not a fact — derived
   relations, projections, warnings, session state — and a parse record is the same kind of
   thing: a diagnostic *about* an extraction, not an assertion about the code. Making it a
   fact would give an assertion about a *parse attempt* the same standing as an assertion
   about the source, and would make a diagnostic supersedable as if it were evidence.
2. **Three states, not two.** `Complete`, `Partial` and `Failed` must be distinguishable,
   because "no facts because the file is empty" and "no facts because the parser refused" are
   different answers to the same question. This is RFC-006 §10.7's principle (`Q-7`: an
   all-empty answer must not impersonate success) applied where it first bites.
3. **The key is the path, and the record is queryable.** A consumer asks "which files
   contributed incomplete facts" by iterating the section for `Partial` and `Failed`. A log
   cannot be asked; a log is therefore not an implementation of this requirement (FR-LF-007).
4. **It never enters identity** (FR-LF-008). The record is keyed by path and lives beside the
   facts, so it is not a term of `FactId`; and parse state is already excluded from the
   snapshot's file entries by the type's own documentation
   (`crates/architecture-ir/src/identity.rs:189-195@sha256:33f9f5730fa22add`). Changing a parse record therefore
   changes neither a fact id nor the `SnapshotId`; a test asserts both directions.

**What it costs, and what it does not.** The parse section is an **additive** change to the
document: RFC-002 §8.6's rule is "additive ⇒ minor", and the schema version does not move.
It does change the canonical bytes of every document, so any decoder that walks the document
in order must be updated — today that is the golden-vector tests and nothing else, because
nothing consumes an IR fact yet (RFC-002 §11's state-of-the-tree table). No stored document
exists to migrate before Phase 7.

**Interaction with §8.6, resolved rather than left open.** A better recovery is a change to
the frontend, so it arrives with a frontend version bump and therefore a new `SnapshotId`.
The parse record does not need to be an identity input for that to be true, which is why the
snapshot axis stays as RFC-002 ratified it and this document adds none.

### 8.8 What the frontend must not do

A refusal list is part of the contract, and each entry names the document that owns the
refused thing.

| The frontend must not | Why | Owner of what it cannot do |
| --- | --- | --- |
| set the workspace or the snapshot | one writer of document identity; `FactSet::new` takes the scope from the pipeline (FR-LF-010) | RFC-002 §8.1, §8.7 |
| derive or choose a `FactId` | identity is derived by the IR's own derivation, not by a producer | RFC-002 §8.7 (IR-2) |
| emit a relation whose end it cannot name | §8.5; a guessed end breaks content identity | RFC-002 §8.7 |
| resolve names beyond what the file and the handed package keys state | resolution semantics, ambiguity and status are a separate document | RFC-004 |
| emit a `Component` | RFC-002 §8.2: a component is derived or declared, "never syntax-derived" | RFC-002, RFC-004 |
| emit a `Derived`-mode fact | derivations are records with rules and inputs, not facts | RFC-002 §8.5 |
| use the extended-kind tier to smuggle back a kind §8.2 defers | the review's outcome would be void, and a core kind is a permanent identity input | RFC-002 §8.3 |
| read the filesystem, spawn work, or keep state between files | determinism and parallelism; everything a decision needs arrives in the port's inputs | this document, NFR-LF-001 |
| carry a parser, node or query-capture type across the port | RFC-002 §8.8's exclusion must be checkable at the seam (§7.2) | RFC-002 §8.8, `docs/LAYERS.md` §3 |

One debt is recorded rather than glossed: **the frontend cannot attach evidence yet.** RFC-002
§8.4's record is IR-4 and has not landed; `crates/architecture-ir/src/fact.rs` says so in its
own step table. Until it lands, a fact carries no `producer.id`/`producer.version` and
§8.1 property 3 ("attributed") is not enforceable. The frontend is nonetheless designed for it:
its `id` and `version` are the values that will be stamped, the content hash is the file's
bytes, and its mode is always `Extracted`. When IR-4 lands, attaching evidence is additive to
the fact and bumps no schema version.

### 8.9 Rust first, then TypeScript as the proof (Q1's consequence)

**Rust runs end to end first**: parser → facts → IR → graph → one projection. TypeScript
follows, and its job is not "more coverage" but **proof**: a second frontend emitting the same
fact classes and the same relation kinds from a different grammar is the only evidence that
RFC-002's model is language-neutral (FR-IR-012, NFR-IR-005). Until that exists, the
language-neutrality claim rests on a design table (RFC-002 §8.10), not on a fixture.

**The consequence is written debt with a trigger.** RFC-002 §11's **IR-8** — "Cross-language
equivalence fixtures (Rust + TypeScript producing identical kinds)" — stays **unwritten**. It is
not skipped, deferred forever, or quietly dropped: it is a row in an accepted document, it is
unimplemented (`RFC-002 §11`, state-of-the-tree row IR-8), and it becomes implementable the day
the TypeScript frontend's first facts exist. A fixture written before then would test one
language against itself.

**Nothing here redefines Phase 2 by itself.** ROADMAP §5 lists Rust, TypeScript, TSX, JavaScript
and JSX in its work items and mixed-language workspaces in its acceptance criteria. This document
renumbers no phase, narrows no criterion, and does not claim Phase 2 is met by a Rust-only
frontend: the ordering of languages is an ordering **inside this RFC's own slices** (§10),
which `RFC-SERIES-MAP.md` §6 explicitly allows an RFC to have. That left a criterion the Rust
slice does not meet, which is what DR-LF-04 asked about; on 2026-12-09 its owner split Phase 2
into **2a** (the Rust frontend this document plans) and **2b** (the remaining grammars and
mixed-language workspaces). The criterion moved to 2b; it was not deleted.

## 9. Gap analysis

| Gap ID | Area | Current state (evidence) | Desired state | Proposed decision | Consequences | Validation | Priority |
| --- | --- | --- | --- | --- | --- | --- | --- |
| G-LF-01 | Facts have no producer | no parser crate in any manifest; `grep -rn 'tree_sitter' crates/ apps/` empty; `architecture-ir` is an envelope and an identity kernel | one Rust frontend producing the four ungated kinds | §8.1, §8.2 | the first real facts exist and the IR stops being unbuilt | a Rust fixture produces facts, and the document's fact map is non-empty | P0 |
| G-LF-02 | No frontend port | five Application ports, none for parsing (`ports.rs:79, 178, 221, 245, 267`) | a `LanguageFrontend` port in Application, implemented in Infrastructure | §7.2 | one new port; no new edge outside layer 1 | `cargo tree -p architecture-ir -i tree-sitter` and `-p architecture-domain -i tree-sitter` empty | P0 |
| G-LF-03 | No place to record a partial parse | `FactSet` has `schema_version`, `scope`, `facts` and nothing else (`fact.rs:276`) | an additive parse section with three states and byte ranges | §8.7 | additive document change; every document decoder updated once | three states distinguishable; ranges present on `Partial`; query answers "which files are incomplete" | P0 |
| G-LF-04 | No frontend version in identity | `SnapshotIdentity.adapters` carries four manifest adapters and no language producer (`identity.rs:235`) | the frontend's `(id, version)` in that axis | §8.6 | a version bump changes the `SnapshotId`, never a `FactId` | version-only change: new snapshot, unchanged fact ids | P0 |
| G-LF-05 | Thirteen kinds, no producers | RFC-002 §8.3 measured "no producer" for all thirteen | six kept with a named producer, seven deferred out of the core | §8.2 | the core shrinks to what a producer can prove; `References` and `Composes` stop being available for guessing | the emitted kind set of a fixture equals the four ungated kinds; no relation for an unnameable end | P0 |
| G-LF-06 | The attribute namespace registry is unowned | `attribute.rs:29-33` assigns it to RFC-003/RFC-004 and publishes nothing | one namespace, six keys, closed and documented | §8.4 | a new key is a frontend-version event, not an IR schema event | the emitted key set equals the documented set; an unknown namespace still round-trips | P1 |
| G-LF-07 | Cross-language fixtures unwritten | RFC-002 §11 row IR-8: "not implemented" | fixtures when the TypeScript frontend exists | §8.9 | language neutrality is claimed, not yet proved | IR-8's own criterion: one fixture per row of RFC-002 §8.10 | P1 |
| G-LF-08 | No typed access layer over the grammar | a `tree-sitter` tree is untyped: 169 named node types, access by field name (`PARSER-EVIDENCE.md` §9) | a thin typed wrapper owned by this repository, pinned to the grammar's inventory | §8.1 (cost 2), FR-LF-011 | one module owns the node-kind vocabulary | a test fails when the grammar's inventory and the wrapper disagree | P0 |

## 10. Phased plan (RFC-003 only)

These steps implement the Rust frontend and nothing else. They are not the product roadmap and
not the F0.2 refactor schedule; each names the ROADMAP phase whose acceptance criteria it
serves (`RFC-SERIES-MAP.md` §6).

| Step | Content | ROADMAP phase | Gate before the next step |
| --- | --- | --- | --- |
| **LF-1** | The `LanguageFrontend` port in Application: id, version, descriptors, `extract`, and the `Extracted` shape. No implementation. | Phase 2a — Rust frontend, end to end | the port declares no parser, grammar, node or capture type; `cargo tree -p architecture-application -i tree-sitter` empty |
| **LF-2** | `tree-sitter` + `tree-sitter-rust` in Infrastructure, and the typed wrapper over only the node kinds the extractors use | Phase 2a | NFR-LF-004's three `cargo tree` gates; the wrapper-vocabulary test (NFR-LF-003) |
| **LF-3** | Emission of the four ungated kinds: `Contains`, `Declares`, `Implements`, `Imports`-with-a-package-entity | Phase 2a → Phase 3 — Canonical Architecture Graph | a Rust fixture produces exactly that kind set; the malformed fixture produces facts for its well-formed items |
| **LF-4** | The parse section of §8.7: three states, byte ranges, keyed by path, outside identity | Phase 2a | a partial record carries ranges; changing only a parse record changes no `FactId` and no `SnapshotId` |
| **LF-5** | The frontend's `(id, version)` in `SnapshotIdentity.adapters` | Phase 2a → Phase 7 — Persistence and incremental indexing | version-only change: new `SnapshotId`, unchanged fact ids |
| **LF-6** | The two gated kinds, `Calls` and `Creates`, once RFC-004 can name their far end | Phase 3 | the unresolved attribute of §8.5 no longer appears for a resolved construct |
| **LF-7** | The TypeScript frontend, and with it RFC-002 §11 **IR-8** | Phase 2b (multi-language acceptance) | IR-8's own criterion, one fixture per row of RFC-002 §8.10 |

Ordering constraints: LF-1 before LF-2; LF-3 before LF-4 (there must be facts before there is
a record about how complete they are); LF-5 after LF-3; LF-6 and LF-7 last and independent of
each other. No step may be run to close an upstream documentation debt on its own.

## 11. Risks and trade-offs

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The untyped grammar access degrades into string matching scattered across extractors | **High** | Medium | FR-LF-011 and NFR-LF-003: one wrapper owns the vocabulary, and a test pins it against the grammar's inventory so a grammar bump fails the suite |
| A grammar minor bump renames node types and silently reduces extraction | Medium | High | the same pinning test; the frontend version bump requirement (§8.6), which makes the change visible in the snapshot identity |
| The vendored C grammar makes a clean build machine need a C toolchain | Medium | Low | documented as a known cost (§8.1); it is a build-time prerequisite, not a runtime one, and it is paid once per machine |
| `ra_ap_syntax` turns out to be the right long-term parser and the migration is expensive | Low | Medium | the port forbids parser types in its signature (§7.2), so the swap is inside Infrastructure; the facts, the IR and every consumer stay unchanged |
| Deferring seven kinds is read as "these relations will never exist" | Medium | Medium | §8.2 records them as `defer`, not `remove`; they stay in RFC-002's vocabulary, and `DependsOn` already has an identified producer candidate on the manifest side |
| An unresolved-reference attribute fact is superseded on every edit that changes the set | Medium | Low | bounded to the referring declaration, visible in the supersession record, and revisitable once RFC-004 resolves instead of recording (§8.5) |
| A TypeScript frontend bump re-identifies a Rust workspace's document | **High** (certain, when it lands) | Medium | stated as cost in §8.6; the cheap fix is RFC-005's incremental persistence, and it is not claimed as free |
| The parse section is added to the document and a decoder breaks | Low | Low | additive under RFC-002 §8.6; no persisted document exists before Phase 7, so the only decoders are tests (RFC-002 §11) |
| Cold-build cost is used to justify a decision it cannot justify | Medium | Low | `PARSER-EVIDENCE.md` §8 records the measurement as unstable and excludes it; this document makes no comparative build-time claim |
| A frontend quietly begins to resolve because "it was easy" | Medium | High | §8.8's refusal list; resolution status is RFC-004's vocabulary and a frontend that emits it would be a second owner of resolution semantics |

## 12. Decision requests

Four requests, each addressed to the document that owns the area. None of them is applied in
this change; the two that touch RFC-002 are explicitly deferred to their own PR.

| Id | Question | Options considered | Request | Owner |
| --- | --- | --- | --- | --- |
| **DR-LF-01** | RFC-002 §8.3's review condition asks for an outcome per core kind now that RFC-003 has landed. | (a) keep all thirteen with a plan per kind · (b) keep six with a named producer, defer seven out of the core, remove none · (c) remove the seven from the vocabulary entirely | **(b)**, recorded in §8.2 with the reason per kind. The amendment to RFC-002 §8.3 is requested **after this document is accepted**, in its own PR, citing RFC-003 as its evidence. | RFC-002 |
| **DR-LF-02** | Where does a partial parse get recorded, and is that addition compatible with §8.6's version rule? | (a) a warning in the diagnostics channel · (b) an additive parse section in `FactSet`, keyed by path, outside fact and snapshot identity, schema stays `1` · (c) a new fact class for "the parser gave up" | **(b)**, §8.7. (a) cannot be queried; (c) makes a diagnostic supersedable as if it were evidence and gives it an identity it does not have. | RFC-002 |
| **DR-LF-03** | The two gated kinds (`Calls`, `Creates`) need a resolution contract to be emitted at all. | (a) the frontend emits them with a synthetic target · (b) they stay gated until RFC-004 publishes resolution status and ambiguity handling · (c) they are withdrawn until a later review | **(b)**, §8.2 and §8.5. This is a request for a contract, not for a code change: RFC-004 need only state what "resolved enough to name the far end" means. | RFC-004 |
| **DR-LF-04** | ROADMAP Phase 2's acceptance criteria include mixed-language workspaces; a Rust-first slice does not meet them. | (a) treat RFC-003 as narrowing Phase 2 · (b) treat the language order as an ordering inside RFC-003's own slices, leaving Phase 2's criteria untouched and open · (c) split Phase 2 | **Resolved 2026-12-09 as (c).** `docs/bible/ROADMAP.md` §5 splits Phase 2 into **Phase 2a — Rust frontend, end to end** and **Phase 2b — TypeScript, TSX, JavaScript and JSX, and mixed-language workspaces**: the mixed-language and mixed-manifest criterion moved to 2b, and 2a is the scope this document serves. The proposal recorded in §8.9 was (b); this decision supersedes it and keeps it as history. | ROADMAP |

**The kind outcome, and the `DependsOn` Phase 3 needs.** The request above leaves six core kinds
with a producer and defers seven out of the *parser* core (§8.2). `DependsOn` is one of the
seven, and "removed from the parser's core" is not "removed from the vocabulary": a dependency
declared for a package is not a parser fact at all. It comes from the manifest, the manifest
adapters are its producer candidate — already Application ports, issue #37 — and Phase 3
therefore still requires `Contains`, `Imports` **and** `DependsOn` for the MVP. The parser was
never the producer that could prove the third, so nothing in Phase 3 depends on it.

**What approval of this document does and does not do.** It approves a design: the parser
choice, the port placement, the emitted kind set, the attribute registry, the versioning
mechanism and the parse record. It authorizes none of §10's steps, it does not amend RFC-002,
and it does not decide RFC-004's resolution semantics or RFC-005's incrementality. DR-LF-01
and DR-LF-02 are requests to RFC-002's owner and are answered there; DR-LF-03 is a note to
RFC-004's owner, and DR-LF-04 was a note to ROADMAP's owner, answered there on 2026-12-09.

## 13. Where each acceptance question is answered

| Issue #24 question | Answered in |
| --- | --- |
| Which parser, and why, with evidence | §8.1, argued from `docs/rfc/rfc-003/PARSER-EVIDENCE.md` |
| What facts a frontend emits | §8.2 (which kinds, and why seven leave), §8.3 (fact shape per construct), §8.4 (the attribute namespaces), §8.5 (unresolved references) |
| How a frontend is versioned without invalidating another language's facts | §8.6, with the cost stated |
| What happens to a file that does not compile | §8.7, including where the parse record lives and why it changes no identity |

## 14. References

- `docs/rfc/RFC-002-canonical-ir.md` — §8.1 fact classes, §8.2 entity/symbol/component, §8.3
  relation core and **the review condition this document discharges**, §8.4 evidence record,
  §8.6 version axes, §8.7 identity and prohibited inputs, §8.8 exclusions, §8.10 the
  cross-language design table, §8.11 fates, §8.12 typed attributes, §11 IR-1..IR-9
- `docs/rfc/RFC-SERIES-MAP.md` — §3 ownership, §4 dependency arrows (and why the two gated
  kinds create no cycle), §5 review rules, §6 the three tracks, §7 research allocation
- `docs/rfc/RFC-006-consumer-agnostic-contract.md` — §7.1 language descriptors are RFC-003's,
  §10.6 `Q-6` the wire carries today's evidence record, §10.7 `Q-7` an empty answer must not
  impersonate success
- `docs/LAYERS.md` §2, §3 — which crate may name which, and the adapter → port direction
- `docs/rfc/RFC-001-refactor-grpc.md` §6.2 and `docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md`
  — the crate graph this document cites and does not change
- `docs/bible/ROADMAP.md` §5 — Phase 2 "Language parsing, extraction and resolution"
- `proto/README.md` §"Field numbering and reservation" — the field-numbering policy RFC-006 §10.6
  applies and this document inherits for anything that reaches the wire
- `docs/rfc/rfc-003/PARSER-EVIDENCE.md` — the measurement record; every measured number here comes from it
