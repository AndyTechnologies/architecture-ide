# RFC series map — the analysis and architecture-model series

- **Status:** shared reference for RFC-002, RFC-003, RFC-004, RFC-005 and RFC-006
- **Date:** 2026-12-06
- **Reference commit:** `33bb4eb` (`main` = `origin/main`), branch
  `refactor/layered-grpc`
- **Purpose:** one short map that every document in the series cites instead of
  restating. It fixes who decides what, what blocks what, and how research effort is
  split. It decides nothing about the product model itself.
- **Applies to:** `docs/rfc/RFC-002-canonical-ir.md` (this series' first document),
  RFC-003, RFC-004, RFC-005, and `docs/rfc/RFC-006-consumer-agnostic-contract.md`, a
  contract document that cites this map without joining the four (§2).
- **Not in this series:** `docs/rfc/RFC-001-refactor-grpc.md` and
  `docs/rfc/f0.2/*` are the transport/layering series from F0.2. They are upstream
  constraints and are cited, never renumbered or restated here.

## 1. Why a series

The product needs four different kinds of knowledge that cannot be designed in one
document without one of them silently deciding the others: what a fact *is*, how a
language is *parsed*, how facts are *analysed*, and how the result is *shown*. Each
kind has different evidence, different failure modes and different consumers, so each
gets its own RFC with its own review. The series map exists so that a decision made
in one document can be traced to the document that owns it.

## 2. The four RFCs and RFC-006

### RFC-002 — Canonical IR

Defines what a canonical architecture fact is and how facts are stored before anything interprets them: entity, symbol, component and relation shape; identity and its generation; provenance and evidence depth; how derived relations are recorded and traced back; how schema and extractors are versioned; and which of today's `architecture-domain` types survive, are demoted to a projection, or are retired. It fixes the boundary between the IR and the architecture model the rest of the system consumes, without choosing a transport or a storage engine. RFC-002 owns identity, fact shape, provenance and schema versioning.

### RFC-003 — Language frontends

Defines how a concrete language is turned into IR facts: parser registry, grammar and mode selection, the per-language capability descriptor (what a frontend can and cannot resolve), the mapping from syntax nodes to IR entity and relation facts, and the fixtures that prove per-language extraction. All parser and grammar library choices belong here. RFC-003 consumes RFC-002's vocabulary and may request an extension to it, but may not redefine it locally.

### RFC-004 — Semantic analysis, graph analysis and the detection engine

Defines how IR facts become resolved semantic facts and how those facts are queried and analysed: resolution and ambiguity handling, graph query structure and its indices, derived relations that need more than one fact, and the rule/detection engine that produces architectural findings. It owns the analysis-side incrementality question (which recomputation a change forces) and the query backend choice. RFC-004 may not redefine the canonical fact shape; it may add derived facts whose provenance points back into the IR.

### RFC-005 — Projections, multi-level architecture and scalability

Defines how the canonical facts become views: projection APIs by level and viewpoint, aggregation and roll-up across levels, layout input contracts, and the scalability envelope (graph size, index size, streaming, memory, persistence). It owns the projection API and the service surface that exposes analysis results. RFC-005 may not introduce facts that do not exist upstream; a projection that needs new information is a request to RFC-002 or RFC-004.

### RFC-006 — A consumer-agnostic contract, not one of the four

`docs/rfc/RFC-006-consumer-agnostic-contract.md` is a **contract** document and not a
member of the series: the four above answer what a fact is, how a language is parsed,
how facts are analysed and how the result is shown, and none of them answers what a
consumer that is not the desktop app may ask for. It fixes the shape of the operations
such a consumer can call, takes its own row in §3 instead of taking one from the four,
renumbers nothing, restates no upstream definition, and records a conflict request
(§5.3) where a proposal of its own lands in an area an existing row already owns. It
consumes RFC-002's identity and versioning decisions and RFC-001's transport and
error-boundary decisions; it decides neither.

## 3. Ownership

Each decision area has exactly one owner. "Must not decide" is binding: a document
that needs a change in another column records a conflict request (§5) instead of
settling it locally.

| Decision area | Owner | Must **not** be decided by |
| --- | --- | --- |
| Identity scheme and identifier generation | RFC-002 | RFC-003, RFC-004, RFC-005 |
| Fact, entity, symbol, component and relation shape | RFC-002 | RFC-003, RFC-004, RFC-005 |
| Provenance and evidence fields and depth | RFC-002 | RFC-003, RFC-004, RFC-005 |
| Schema version and extractor versioning | RFC-002 | RFC-003 (may request a field), RFC-005 |
| What a fact must never contain (layer isolation) | RFC-002 | any later document |
| Parser, grammar and language-library choices | RFC-003 | RFC-002, RFC-004, RFC-005 |
| Per-language capability descriptors and fixture format | RFC-003 | RFC-002 |
| Fact emission contract: which IR facts a frontend may assert from syntax, which it must refuse, and what it records instead | RFC-003 | RFC-002 (the fact, relation and evidence shape and the identity scheme stay its own, §8.1, §8.3, §8.7), RFC-004 (resolution and ambiguity semantics stay its own; a frontend may not resolve) |
| Resolution and ambiguity semantics | RFC-004 | RFC-002, RFC-003, RFC-005 |
| Graph query structure, indices, analysis backend | RFC-004 | RFC-002 (except forbid it in the IR) |
| Rule/detection engine and detection result shape | RFC-004 | RFC-002, RFC-003, RFC-005 |
| Derived-relation registry and recomputation strategy | RFC-004 | RFC-002 (only the *recording* of derived facts is RFC-002's) |
| Projection APIs, viewpoint/level aggregation | RFC-005 | RFC-002, RFC-003, RFC-004 |
| Public service surface for analysis results | RFC-005 | RFC-002, RFC-003, RFC-004 |
| Scalability thresholds and persistence | RFC-005 | RFC-002, RFC-003, RFC-004 |
| Wire-contract shape of any operation a consumer can call: the refusal vocabulary, the concurrency token a write carries, the semantics of an answer about a buffer | RFC-006 | RFC-002 (the identity scheme and the evidence record stay its own, §10.2 and §10.6 of that document), RFC-005 (projection APIs and the public service surface stay its own), RFC-001 + ADR-030..034 (transport, layering and the crate graph stay theirs) |
| Transport, layering, crate graph of today's backend | RFC-001 + ADR-030..034 (F0.2) | the whole series (it may only record conflicts) |
| Product phases and release definitions | `docs/bible/ROADMAP.md` | every RFC in this series |

**Wire shape versus service surface — disjoint by construction.** The RFC-006 row owns the shape
an operation takes on the wire and nothing about which analysis results are exposed: "Public
service surface for analysis results" stays RFC-005's, and the raw-graph read path RFC-006
publishes is the conflict request its §1.1 records under §5.3, not a second claim on that row.

**Crate-graph outcome recorded 2026-12-06 — decided by the F0.2 owners, cited here.** RFC-002 §14.3 raised three decision requests, all three were resolved, and the owning documents were amended in place (log entry L7 in `odd/tasks/refactor-grpc-and-layering.md`). The series map records the outcome so no document in the series states a different architecture:

- **`architecture-domain` has no workspace dependency**, and in particular no edge to `architecture-ir` (DR-001, option O2, answered NO). `architecture-ir` is a leaf consumed by `architecture-models`, `architecture-application` and `architecture-infrastructure`; the IR → `ArchitectureGraph` assembly lives in Application, never in Domain.
- **The manifest discovery and interpretation port is not a Domain trait.** `ManifestAdapter`/`ManifestRegistry` leave Domain; the port is defined in `architecture-application::ports`, split into smaller capabilities, implemented in `architecture-infrastructure`, and Domain keeps only the pure models of projects, packages and manifests (DR-002, option (a), which supersedes RFC-001 P1/S4 and ADR-031).
- **`ArchitectureGraph` is not the canonical source.** The IR is the single canonical source of information; the graph is a canonical **encoding** derived from the IR, used for snapshot and transfer (DR-003, option (a)).

## 4. Decision dependency graph

`A → B` means B cannot be approved consistently until A is approved. An arrow never
means "must be implemented first": approval order and implementation order are
different tracks (§6).

| Decision | Blocks | Why |
| --- | --- | --- |
| RFC-002 identity scheme | RFC-004 derived-relation identity, RFC-005 projection keying, RFC-003 fact emission | a derived fact and a projection row need the identifier shape they store |
| RFC-002 fact and relation shape | RFC-003 extractor output contract, RFC-004 analysis input | an extractor and an analyser both speak the fact vocabulary |
| RFC-002 provenance depth | RFC-004 detection evidence, RFC-005 navigation | a finding or a view can only show evidence that the fact carries |
| RFC-002 schema/extractor versioning | RFC-003 capability descriptors, RFC-004 rule versions, RFC-005 cache validity | version tuples are the invalidation key |
| RFC-002 IR-vs-architecture-model boundary | RFC-004 query ownership, RFC-005 projection ownership | it decides which model is authoritative |
| RFC-003 language capability descriptors | RFC-004 resolution policy | policy depends on what a frontend claims it can resolve |
| RFC-003 fact emission contract | RFC-002 extension mechanism | extension requests come from real frontends |
| RFC-004 resolution semantics | RFC-005 roll-up correctness | a view cannot aggregate ambiguity it cannot see |
| RFC-004 derived-relation registry | RFC-005 level aggregation | aggregation consumes derived relations |
| RFC-005 projection APIs | — (terminal in the series) | nothing downstream is blocked |
| ROADMAP phases | every phase gate in every RFC | a phase claim that contradicts the roadmap is invalid |

No document in the series may create a cycle. If two documents each need the other's
output, the shared element moves up to RFC-002 or the owner of the cycle is recorded
as a conflict request.

## 5. Review and approval

1. **Independence.** Each RFC is reviewed and approved on its own merits and its own status field. Bytes shared between documents do not make one document's approval imply another's.
2. **Status is per document.** A downstream document may be reviewed while an upstream one is still `Proposed`, provided it records which upstream sections it assumed.
3. **Reopening an upstream decision.** A downstream RFC may reopen an upstream decision only by writing an explicit conflict entry naming the upstream document, the section, the exact claim it contradicts, the proposed replacement and the consequence for already-accepted downstream text. A silent override, a paraphrase that quietly changes meaning, and "as discussed" are not reopens.
4. **Escalation.** A conflict is decided by the document that owns the area in §3. The upstream reviewer is the decision owner; the downstream author proposes and stops.
5. **No retro-editing.** A later RFC never rewrites an earlier one in place; the conflict entry is the mechanism, and the earlier document is amended only by its own owner.
6. **Registration.** Series documents are registered in `docs/bible/DECISIONS.md` the same way ADR-030..034 were, so a reader can find the accepted outcome.

## 6. Relationship to `docs/bible/ROADMAP.md`

`docs/bible/ROADMAP.md` stays the **single source of truth for product phases and
release definitions**. The RFCs justify an evolution of a phase, they never become the
phase list.

Consequences that bind every document in the series:

- An RFC names the ROADMAP phase it changes or that changes it, by number and title
  (Phase 2 "Language parsing, extraction and resolution", Phase 3 "Canonical
  Architecture Graph", Phase 4 "Deterministic layout and graph projection", Phase 7
  "Persistence and incremental indexing", Phase 8 "Performance, platform hardening
  and release candidate").
- An RFC never renumbers, splits, merges or redefines a product phase. If a phase's
  acceptance criteria cannot be met under the new design, the RFC records that as a
  roadmap request, not as a roadmap change.
- Implementation phases inside an RFC are scoped to that RFC's own artifact and gate
  on things it can verify alone. They are never a second roadmap.
- The F0.2 implementation phases (F1..F12 in RFC-001) are a *refactor* schedule, a
  third track, and are cited, not extended, by this series.

Three tracks exist and are never conflated: product phases (ROADMAP), the refactor
schedule (RFC-001 F1..F12), and implementation steps inside one RFC.

## 7. Dependency-research allocation

There is no single mega-spike. Each unknown belongs to exactly one document, and a
spike that answers it reports back to that document only.

| Research question | Owner | Why it belongs there |
| --- | --- | --- |
| Is a canonical fact model expressible without a parser, a graph library or a rule engine in its dependency graph? | RFC-002 | it is a shape question, answerable by writing the model and compiling it, not by benchmarking anything |
| Does the existing identity scheme extend to IR-wide identity without a new crate? | RFC-002 | identity is RFC-002's; `blake3`/`hex`/`serde` already exist (`domain/architecture/identifiers.rs:114,134,150,152`) |
| Which parser and grammar libraries, and which language capability claims are true? | RFC-003 | it is a parsing-library evaluation with per-language evidence; RFC-002 must stay library-agnostic |
| Which query backend and index structure sustain analysis over the fact set? | RFC-004 | it is an analysis-performance question; the F0.2 `petgraph` evaluation (`docs/rfc/f0.2/PETGRAPH-EVALUATION.md`) already answers the graph-container half and is cited, not repeated |
| Is a rule/detection engine needed, and which one? | RFC-004 | detection is an analysis concern; the IR must not know a rule engine exists |
| How much recomputation does a change force, and is salsa-style incrementality worth it? | split: RFC-004 owns *what* must recompute, RFC-005 owns *what is persisted to make it cheap* | the split is stated because the two answers can disagree: an analysis can be cheap to recompute and expensive to store, and the storage decision (RFC-005) has cost/correctness consequences the analysis decision does not |
| What is the projection API and the level/viewpoint roll-up contract? | RFC-005 | explicitly out of scope for RFC-002 |
| What graph sizes and thresholds must the product sustain? | RFC-005 | scalability is a view/consumer property, not a fact-shape property |

Rule: RFC-002's dependency research is limited to the single question in §9 of
`RFC-002-canonical-ir.md`. Evaluating a parser library here is a scope violation, not
thoroughness.

## 8. How the series is cited

- Cite the owning document and its section id (`RFC-002 §8.7`, `RFC-004 §5`) and never restate an upstream definition; a restated definition is a fork.
- Cite F0.2 by file and finding id (`H1..H21`, `D1..D12`, `P1`, `S1..S12`, ADR-030..034) and never re-derive its numbers.
- Every document states its reference commit (`33bb4eb`), branch (`refactor/layered-grpc`), status and date, so no reader has to guess which tree a claim describes.
