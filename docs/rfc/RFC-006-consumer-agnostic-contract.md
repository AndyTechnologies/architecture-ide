# RFC-006 — A consumer-agnostic contract

**Status: Proposed — the seven questions of §10 are answered as of 2026-12-07.** Acceptance of the
design is requested in the pull request that carries this change. Merging it authorizes the
contract changes this document describes and **not** their implementation, which is tracked
separately in issue #32. The document records what the published contract would have to say so
that a consumer that is not the current desktop application can use the engine, and it fixes the
shape of that proposal — not a single `.proto` file changes until the pull request is merged.

## 1. Metadata

| Field | Value |
| --- | --- |
| Document | RFC-006, revision 2 |
| Status | **Proposed** — the seven questions of §10 are answered as of 2026-12-07; acceptance of the design is requested in the pull request that carries this change, and merging it authorizes the contract changes described here but **not** their implementation, which is tracked separately in issue #32 |
| Date | 2026-12-07 |
| Reference commit | `63602fc`, branch `docs/contribution-rules` — the audited code is unchanged from `6763ee6`: `git diff --name-only 6763ee6..63602fc -- crates proto apps` is empty, and the later commit adds only `AGENTS.md`, `CONTRIBUTING.md`, `docs/PRODUCT_BOUNDARY.md` and two `README.md` lines |
| Contract audited | `proto/architecture/v1/{common,config,indexing,workspace}.proto` (four files, no `graph.proto`) |
| Decision owner | architecture-ide maintainers |
| Decisions already taken | `D-CA-1`, `D-CA-2`, `D-CA-3` (§1.2). Numbering is document-scoped, like RFC-002's `D-IR-nn`, so it cannot be confused with RFC-001's `D1..D12` |
| Related documents | `docs/rfc/RFC-SERIES-MAP.md` (numbering, ownership, conflict mechanism), `docs/rfc/RFC-001-refactor-grpc.md` (§6.2 crate table, §7 protobuf contract, §7.4 error mapping), `docs/rfc/RFC-002-canonical-ir.md` (§8.6 versioning, §8.7 identity, §8.9 graph authority, §8.11 existing types), `proto/README.md`, `docs/bible/ROADMAP.md` |
| Verification method | every claim about current code below was read in this tree at `63602fc` and is cited with `file:line`. Where the brief this document was written from said something the code does not say, the correction is stated in place, at the claim it corrects |

### 1.1 Position in the series

RFC-006 is not one of the four documents in `RFC-SERIES-MAP.md` §2. It is a **contract** RFC: it
consumes RFC-002's identity and versioning decisions and RFC-001's transport and error-boundary
decisions, and it owns exactly one thing — the shape of the operations a consumer that is not the
desktop app can call. It renumbers nothing, restates no upstream definition, and decides no
identity scheme, no resolution semantics and no projection model.

One ownership question is recorded rather than settled here. `RFC-SERIES-MAP.md` §3 assigns
"Public service surface for analysis results" to RFC-005, which is not written yet. This document
proposes the **analysis-result surface a client can read today** (the raw graph, its queries and
its envelope) and leaves the projection surface to RFC-005 under `D-CA-3`. That is a proposal in
RFC-005's area, so it is registered the way §5.3 requires: upstream owner RFC-005, the exact claim
proposed (§3 and §4 below), and the consequence for RFC-005 (`D-CA-3` withdraws projections from
this document, so RFC-005 keeps the whole projection area and loses only the raw-graph read path).
Approval of this document is not approval of RFC-005's area, and RFC-005 may restate the raw-graph
surface when it is written.

### 1.2 The three decisions this document records

These are settled. They are not options and not questions.

**`D-CA-1` — The engine accepts sources that are not files.** A buffer's identity is intrinsically
its content, not its path. A path is an *attribute* of a source, not its key. §7 states what this
changes and what it must not change.

**`D-CA-2` — Revisions are content-derived.** A client compares a revision to detect staleness. A
server counter and a clock are both rejected: RFC-002 §8.7 forbids the wall clock as an identity
input, and a counter would be a second notion of truth beside the canonical one, so two clients
could hold the same revision under different numbers. The revision is the snapshot identity that
already exists (§5.2).

**`D-CA-3` — The raw graph and the projection are two different services.** They are separate
services with separate approval: the raw graph is published here because the engine already holds
it, while a projection is a derived view whose shape RFC-005 owns. Publishing only a projection
would make every new frontend depend on RFC-005 before RFC-005 exists.

`D-CA-3` corrects one premise of the brief this document was written from: **today neither service
is published.** `graph.proto` does not exist (`proto/README.md:19-20, 54-58@sha256:f29e9661bf0fad9f`), the generated module
compiles the other four files only (`crates/architecture-transport-grpc/src/generated.rs:3-5@sha256:25600e9e25b423cc`), and
the raw-graph use case is a stub (§2). The decision is unchanged — two services, two approvals — but
the starting point is "nothing is published", not "the raw graph is published".

### 1.3 Review record: accepted to merge whole

Reviewed and accepted to merge **as one document, not split**, on 2026-12-07. The reading set a
reviewer of this proposal is expected to cover is §2, §5, §6.5 and §7.2; the rest is reference
material for the slices it describes.

The reason is interdependence, not convenience: §5's envelope holds correlation, a content-derived
revision and §6's taxonomy together, so a split that gave the taxonomy its own document would leave
two documents whose shapes must agree with nothing enforcing the agreement — the desynchronisation
this repository's process rules exist to prevent.

Merging accepts neither the design nor implementation: the status stays `Proposed`, no `.proto`
change is approved until the proposal is approved on its own, and each slice of §9 needs its own
authorization — said plainly because a sibling RFC can be accepted for what it already built, while
this one cannot; a reader should not assume so. If the taxonomy later grows past the envelope into
per-operation error catalogs or retry policy, it gets its own RFC then, as an extension of this one
rather than a split of the same shape.

> **Amended — 2026-12-07 (§10).** The record above describes the merge that created this document.
> With all seven questions of §10 answered, the status block states the current rule: merging the
> pull request that carries §10 authorizes the contract changes described here and **not** their
> implementation, which is tracked separately in issue #32. "Does not authorize implementation" is
> unchanged, the registration of `C-5` exists as of revision 2, and the status stays `Proposed`
> until acceptance.

## 2. Context and problem

The contract was written when the only client was the desktop app. Each file was derived from an
IPC command the app happened to have, and `proto/README.md` says so in its own words: "Every RPC
below maps one to one to an operation that exists today; nothing was invented for the contract"
(`proto/README.md:24-25@sha256:2e4150e63096afc6`). That was the right rule for migrating one client. It is the wrong rule
for a product whose definition is *the engine*, with the UI as one interchangeable consumer among
several, because an operation only reaches the wire if the desktop app already had a button for it.

The consequence is verifiable in one sentence. The application layer's graph service returns
`ApplicationError::InvalidState { message: "not implemented yet" }` from `get_full_graph`
(`crates/architecture-application/src/application.rs:216-223@sha256:da5043cbb59fe739`) and from `get_graph_projection`
(`:204-212`), both marked `#[allow(dead_code)]` at `:203` and `:215`, inside a module that is itself
`#[allow(dead_code)]` (`:198`) — and nothing calls either function: not the transport, not the
host's Tauri commands (thirteen when this was measured, none since F9 deleted them on 2026-12-11,
`94b27a8`; `apps/desktop/src-tauri/src/lib.rs:7-11@sha256:9cd65047a5adf20f` is where the host now says so), not the tests.

Three more facts sharpen it, and each corrects a premise worth stating precisely:

1. **The domain carries the distinction, and nothing produces a graph to apply it to.** The
   five-value `ResolutionStatus` (`Resolved`, `External`, `Unresolved`, `Ambiguous`, `Unsupported`)
   is at `crates/architecture-domain/src/architecture/edge.rs:87-98`, with three constructors
   (`external` `:179`, `unresolved` `:199`, `resolved` `:159`) and three ready-made queries on the
   graph — `unresolved_edges` (`graph.rs:123-128`), `ambiguous_edges` (`:131-136`),
   `external_edges` (`:139-144`). But the indexing coordinator never builds a graph: it holds
   sessions, tokens, a bus and a thread pool (`crates/architecture-infrastructure/src/indexing_coordinator.rs:247,249,255,257@sha256:9d2146417bb64105`)
   and mentions no graph at all. The only production-adjacent code that constructs an
   `ArchitectureEdge` is the shared contract suite (`crates/architecture-infrastructure/src/graph/contract_suite.rs:66@sha256:7402eb1db9f67dea`).
   `architecture-ir` is identity only — two files, `identity.rs` and `lib.rs`, 808 lines, no fact
   extraction (`crates/architecture-ir/src/`). So the honest statement is *vocabulary and queries
   exist, unreachably*, not *the domain computes them today*; the producer is Phase 2/3 work
   (`docs/bible/ROADMAP.md:97, 117@sha256:19e6c65d7d9cea1f`).
2. **A third stub lies and no one noticed.** `get_warnings` does not fail: it answers
   `Ok(WarningCollection::new())` (`application.rs:227-232`), so a consumer asking for the
   warnings of a workspace would receive an empty set as if the analysis had found nothing. An
   empty answer that means "not implemented" is worse than an error, because a client cannot
   distinguish it from a clean workspace.
3. **No service exposes any of it.** The four published files serve workspace lifecycle, four
   configuration scopes as two RPCs, and indexing sessions with one stream (`proto/README.md:27-39`).
   No message in them carries a node, an edge, a location, a resolution status, a file decision or
   a revision a request can name (§5.2).

A gap analysis against twelve consumer scenarios (the review that prompted this document) found
that **six of them need no new engine capability at all**: the data is computed or modelled, and
the contract simply does not expose it. §4 names those six. The remaining six need either the
engine work owned by RFC-003/RFC-004 or the projection surface owned by RFC-005, and are out of
scope here.

## 3. The principle

> An operation belongs in the core contract only if it can be justified by a consumer that is not
> the current application.

Four consequences bind this document and every later one:

1. **A capability is justified by a consumer, not by a button.** "The desktop app has no view for
   it" is not a reason to withhold an operation, and "the desktop app has a button" is not a
   reason to publish one. `calculate_statistics` is the existing counter-example: it stays a Tauri
   command and gets no RPC (RFC-001 `D3`, `proto/README.md:60-67@sha256:3446a4a1bc409a04`).
2. **The contract carries data, not a UI's projection of it.** A field whose only justification is
   one frontend's layout is a projection field, and projections belong to RFC-005 (`D-CA-3`). This
   is why `Viewpoint`, `AbstractionLevel` and `Projection`
   (`crates/architecture-domain/src/architecture/node.rs:88, 98, 105@sha256:d99f5dcdc44c7252`) appear nowhere in the
   operations this document proposes, even though RFC-002 §8.11 keeps them in Domain.
3. **Neutrality is testable, not rhetorical.** For each proposed operation §4 names the domain type
   that already exists and the message that would carry it. An operation with no existing type
   behind it is not publishable in this RFC; it is a request to RFC-002, RFC-003 or RFC-004.
4. **The wire vocabulary is part of the contract.** An enum value, a token or a message name,
   once shipped, cannot be withdrawn without a breaking change the field-numbering policy was
   built to prevent (`proto/README.md:101-115`). That is why "publish what exists" means the
   existing five `ResolutionStatus` values and the existing eight `NodeKind` values, and not a
   tidier set invented here.

## 4. What is published without building anything

Six scenarios, ranked by how much is already there. Each row names the **domain type that exists
today** (with `file:line`) and the **message that would carry it**. Message and field names are
proposal-level: they fix a shape and a vocabulary, and they are not a `.proto` file. One
`Revision` concept runs through all six and is defined in §5.2.

| Id | Scenario | What the engine already holds | Shape proposed on the wire |
| --- | --- | --- | --- |
| `S-1` | the graph | `ArchitectureGraph` (`crates/architecture-domain/src/architecture/graph.rs:11-30`), materialised only by `ArchitectureGraphRepository::snapshot` (`crates/architecture-domain/src/architecture/graph_repository.rs:322-331`); node and edge values: `ArchitectureNode` (`node.rs:246-268`), `ArchitectureEdge` (`edge.rs:111-127`) | `GraphService.GetGraph(GetGraphRequest) → GetGraphResponse` carrying `Graph`, `GraphNode`, `GraphEdge` |
| `S-2` | symbol queries | `NodeKind::Symbol` (`node.rs:22`) plus `name`/`qualified_name` (`node.rs:251-255`); no index by name exists — `nodes_by_kind` is a linear filter (`graph.rs:98-100`) | `FindSymbolsRequest → FindSymbolsResponse`, `SymbolMatch` |
| `S-3` | position queries | `SourceLocation`, five zero-based fields (`node.rs:145-156`); nodes carry `source_location` (`node.rs:264`), edges carry it too (`edge.rs:120-121`) | `GetElementsAtPositionRequest → GetElementsAtPositionResponse` |
| `S-4` | analyzer and config versions | `SourceSnapshot.schema_version`, `.analyzer_version`, `.config_hash`, `.adapter_versions` (`crates/architecture-domain/src/architecture/snapshot.rs:84,86,88,90@sha256:34be2023524dbf77`); `ArchitectureGraph.analyzer_version`/`.schema_version` (`graph.rs:16-19`) | `AnalysisVersions` inside every response that answers about a revision |
| `S-5` | per-file admission decision and skip reason | `SnapshotFileEntry.admitted`, `.classification`, `.skip_reason` (`snapshot.rs:31-35`, struct at `:14-36`); `FileClassification`, nine values (`crates/architecture-domain/src/workspace/mod.rs:11-21`) | `FileDecision` |
| `S-6` | the graph diff | `GraphDiff` — added/removed node ids, added/removed edge ids, changed node ids (`graph_repository.rs:116-131`), produced by `replace_with` (`:312-317`) | `GraphChanges` |

### 4.1 `S-1` — the graph

`GetGraphRequest` names a workspace and, optionally, the revision the client already holds (§5.2).
`GetGraphResponse` carries one `Graph`:

- `Graph`: `workspace_id`, `revision` (the `SnapshotId` of the analysis, §5.2), `versions`
  (`S-4`), `repeated GraphNode nodes`, `repeated GraphEdge edges`, `GraphCounts` (the domain type
  already exists: `graph_repository.rs:59-64`).
- `GraphNode`: `id`, `kind` (`NodeKind`, eight values verbatim), `name`, `qualified_name`,
  `project_id`, `package_id`, `parent_id`, `source_location`, `repeated EvidenceRef evidence`,
  `MetadataMap attributes`.
- `GraphEdge`: `id`, `source`, `target`, `kind` (`EdgeKind`, six values verbatim today — RFC-002
  `G-01` extends the core to thirteen, and the contract takes RFC-002's set when it lands),
  `resolution` (`ResolutionStatus`, five values verbatim), `source_location`,
  `repeated EvidenceRef evidence`.
- `EvidenceRef`: `kind` (`EvidenceKind`, four values, `node.rs:216-222`), `location`,
  `adapter_id`, and — under RFC-002 §8.4 — producer id and version. The contract carries the
  evidence record RFC-002 §8.4 defines, not today's optional-only version.

  > **Answered — `Q-6` (§10.6):** the contract does **not** pre-empt RFC-002 §8.4. It carries the
  > record shape that exists today and is extended when §8.4 lands, so the sentence above is the
  > target and not this contract's commitment. `SL-1` publishes today's optional-only shape.

Two ordering rules, both already true in the domain and both load-bearing on the wire: nodes are
ordered by `NodeId` and edges by `EdgeId` (`graph_repository.rs:324-327`), and a `BTreeMap` is the
storage (`graph.rs:22, 24`). A client may rely on that order instead of sorting, and the
`MetadataMap`-style ordering rule of `common.proto` already states why (`common.proto:109-114`).

The reason `S-1` is publishable at all is that the graph is a **canonical encoding derived from
the canonical IR**, not a second source of truth: RFC-002 §8.9 and RFC-001 `D2b` as amended by
`DR-003`. A graph message is therefore a transfer of derived data, and a client that caches it
loses nothing but time.

### 4.2 `S-2` and `S-3` — symbol and position queries

They are separate scenarios because they are separate questions and have different cost profiles,
even though one message could answer both.

- **`S-2`** answers "where is the thing called *X*". `FindSymbolsRequest`: `workspace_id`,
  `revision` (optional), `name`, `qualified_name` (optional), `kind` (optional filter), `path_prefix`
  (optional), `limit`. `SymbolMatch`: `node_id`, `qualified_name`, `kind`, `source_location`.
  The implementation is a **scan**: there is no name index in the domain
  (`graph.rs:98-100`), so the message must carry `limit` and the server must cap it, or the
  operation is an unbounded read dressed as a query. A real index is RFC-004's "Graph query
  structure, indices, analysis backend" (`RFC-SERIES-MAP.md` §3), not this document's.
- **`S-3`** answers "what is at this position". `GetElementsAtPositionRequest`: `workspace_id`,
  `revision` (optional), `path`, `line`, `column`; the response carries the `GraphNode`s whose
  location contains the position and the `GraphEdge`s whose `source_location` does, as
  `repeated PositionMatch`. Two rules the contract must state and today's types only imply: the
  wire coordinates are **zero-based**, matching `SourceLocation`'s documented fields
  (`node.rs:146-155`) and not `SourceLocationOneBased` (`node.rs:192-200`), whose existence is
  proof that the two conventions are already confusable; and "column" means what the engine
  records, not a UI caret offset.

### 4.3 `S-4` — analyzer and config versions

A consumer that caches anything needs to know what produced it. The four axes exist as fields
(`snapshot.rs:84,86,88,90`) and RFC-002 §8.6 makes them the document's version tuple; RFC-002 `G-10`
records the gap that today `analyzer_version` exists at graph level (`graph.rs:19`) and adapter
versions only inside the snapshot identity. `AnalysisVersions` therefore carries exactly RFC-002's
four axes — `schema_version`, `identity_scheme_version`, extractor set (`adapter_id` + `version`),
rule set — and the effective `config_hash`. It is an embedded message on every response that
answers about a revision, not a separate RPC: a version report that can be stale relative to the
data it describes is a second read that can disagree with the first.

### 4.4 `S-5` — the per-file admission decision and the skip reason

This is the scenario with the most value and the least wire-ready model, and the gap is
structural rather than missing data.

- **What exists.** Every admitted file gets a `SnapshotFileEntry` with `admitted: bool`,
  `classification: FileClassification` (nine values, `workspace/mod.rs:11-21`) and
  `skip_reason: Option<String>` (`snapshot.rs:31-35`). The decision is computed in
  `snapshot_entry` (`crates/architecture-infrastructure/src/indexing_coordinator.rs:208@sha256:d5b1f92b757bfc59`).
- **What does not exist.** A *typed* skip reason. `skip_reason` is free text: the classifier's own
  reason when it has one, and otherwise `format!("not analyzed: {:?}", classification)`
  (`indexing_coordinator.rs:228-229`). The same decision is *also* rendered as warnings with
  stable codes for five of the nine classifications — `FileTooLarge`, `BinaryFileSkipped`,
  `FileUnreadable`, `ExcludedByIgnoreRule`, `SymlinkNotFollowed`
  (`indexing_coordinator.rs:111, 148`; the codes are in `indexing.proto:102-126`). So one fact has
  two representations today, one typed and one `Debug`-formatted.
- **What the contract would carry.** `FileDecision { path, classification, admitted, reason }`, with
  `reason` typed. The candidate vocabulary is `FileClassification` (nine values) plus a small
  reason enum; choosing the five reasons the pipeline actually emits against the nine
  classifications is a decision this document deliberately does not make (§10, Q-3), because it
  interacts with RFC-003's per-language capability descriptors (a language frontend adds skip
  reasons, and `RFC-SERIES-MAP.md` §3 gives RFC-003 that area).

  > **Answered — `Q-3` (§10.3):** the wire carries **both**, the classification and a typed reason.
  > The initial reason vocabulary is the five codes the pipeline emits today (listed above), and
  > RFC-003 extends it through its capability descriptors.
- **The retention caveat, stated once.** The decision is computed *during a run* and is not
  retained: the coordinator keeps `file_entries` in the run, derives the snapshot, verifies it and
  then keeps only `snapshot.id` on the session (`indexing_coordinator.rs:536-545, 612-627, 641`).
  `ListFileDecisions` can therefore only answer for a revision the server still holds, which is
  the same blocker §8 records for snapshot validity. It is named here so no reader believes the
  data is one message away.

### 4.5 `S-6` — the graph diff

`GraphDiff` is the one shape that already exists for "what changed": added/removed node ids,
added/removed edge ids, and node ids whose content changed, each list ordered by its identifier so
two repositories that applied the same batch report the same diff (`graph_repository.rs:116-131`).
`S-6` publishes that **shape** as `GraphChanges`, and draws a boundary that must be stated or the
next reader will cross it:

- The report is **ids only**. It says which elements appeared, disappeared or changed; it carries
  no content and no merge semantics. Publishing it is cheap and needs no new engine work.
- A **delta** — the mutation set a client applies to its own graph, plus a stream that carries
  deltas as they happen — is a different object and belongs to RFC-005 (§8, `X-2`). It needs
  content per element, an ordering, and a projection model to decide what a client should even
  receive.
- The report is currently produced by `replace_with` (`:312-317`) inside one repository, comparing the
  stored content with an incoming batch. Answering "what changed since *revision X*" needs both
  revisions to exist at once, so the restrictive clause of §4.4 applies here too: `GraphChanges`
  is publishable when a previous revision is retained, and the retention is Phase 7 work
  (`docs/bible/ROADMAP.md:195@sha256:e3b0c44298fc1c14`).

## 5. The operation envelope

`S-1` to `S-6` are six operations. Without a shared envelope each one would invent its own way of
saying three things, and the three things are the same problem: **the contract has no uniform way
to say what happened to an operation.** Two pieces are added here, and the third — a typed
refusal — is a section of its own (§6) and not a bullet in a list.

That placement is deliberate, and it is the reason this document does not split. A request
identifier, a content-derived revision and a typed refusal are one problem seen three times: the
envelope's job is to make every operation answerable — *what did you do*, *about which state*, and
*why did it not happen*. Two proposals whose shapes must match, in two documents with nothing
enforcing agreement, is the desynchronisation this repository has just written rules against
(`RFC-SERIES-MAP.md` §5.3-§5.5, `proto/README.md:101-115`). The escape hatch is stated so this does
not become a permanent home: if the taxonomy later grows past the envelope into per-operation
error catalogs or a retry vocabulary, it becomes **its own RFC as an extension** — a document
about catalogs, referencing this one — and not a split of the same shape.

### 5.1 `E-1` — a client-supplied request identifier

**Today: no message in the contract has one.** A search of all four files finds no `request_id`, no
idempotency key and no client-correlation field (§12 verification list); the only ordering token
anywhere is `IndexingEvent.sequence` (`indexing.proto:273-284`), which is server-assigned, per
session, and describes an event rather than a request.

**Proposed rule.** Every request carries `request_id`, a client-chosen non-empty string, and every
response echoes it. Two consequences make it worth the field:

1. **A re-sent request after a timeout is recognised, not duplicated.** Without it, a `StartIndexing`
   or a buffer upload that timed out on the client is indistinguishable from a fresh call, and the
   only safe client behaviour is to not retry — or to risk a second session or a second snapshot.
2. **A response can be re-delivered.** A server that has already produced the answer for a
   `request_id` answers the same question instead of re-running it.

**Constraints the rule must state, because they are contract and not implementation.** The
identifier is opaque to the server (no structure, no ordering assumption). Replay is bounded: the
contract states that de-duplication holds *within a bounded window the server documents*, not
forever, because unbounded retention of request ids is a memory leak in a process that has no
persistence (§8). A request id seen with a *different* request is a refusal, not a silent reuse —
that refusal is `E-1`'s entry in the taxonomy of §6.

> **Answered — `Q-4` (§10.4):** the bound is a server setting, configurable per client, with a
> default of 30 seconds and an accepted range of 10 to 60 seconds.

### 5.2 `E-2` — a content-derived revision

**Today: a revision exists in the domain and no request can name it.** `SnapshotId` is a 32-byte
BLAKE3 digest over the canonical identity inputs — workspace, sorted per-file entries, config hash,
analyzer version, sorted adapter versions, schema version (`crates/architecture-ir/src/identity.rs:247@sha256:1b5bf97379795acd`),
and `SourceSnapshot::identity_entries` documents the per-entry projection (`snapshot.rs:159`).
It already reaches the wire — `IndexingSession.snapshot_id` (`indexing.proto:200-202`),
`SessionSnapshot.snapshot_id` (`:321-323`), `SessionDelta`, `SessionTerminal` — but **only in
responses**. Nothing lets a request say which state it means.

**Proposed rule.** `Revision` is carried as the 64-character lowercase hexadecimal form of
`SnapshotId` (`crates/architecture-domain/src/architecture/identifiers.rs:313-315@sha256:9b619cfec529f8d4`), and *never* as
the `Display` form (`snap:<first 8 bytes>`, `:326-329`), which is a diagnostic rendering and
truncates to eight bytes — two different revisions would share a prefix. Requests carry it
optionally (*"answer from this state, or refuse"*); responses always carry the revision they
describe.

Three properties, all already true, are what make it a revision rather than a label:

- **It is content-derived.** Two clients that saw the same content compute the same revision with
  no coordination, which is exactly what `D-CA-2` requires and what a counter cannot give.
- **Its inputs include the analysis axes** — config hash, analyzer version, adapters, schema
  version (`identity.rs:250-253`) — so re-running the engine with a different configuration
  produces a different revision instead of silently re-labelling the old answer.
- **It is also the staleness answer.** A client compares the revision it holds with the one a
  response names. Equal means nothing to do; different means re-read. No extra call is needed, and
  that is why `S-1` to `S-6` all carry it.

What a revision does **not** do is answered in §8 (`X-4`): a revision does not tell a client
whether the snapshot it names is still valid *in the workspace as it is now*, because nothing
retains the snapshot to compare against.

### 5.3 `E-3` — the envelope is uniform, or it is not an envelope

One paragraph, one rule, and it is the whole point: **every operation carries the same two fields
in the same names, and the typed refusal of §6 lives in the same place in every response.** A
per-operation spelling of "which state" or "which request" is how a contract with twelve
operations acquires twelve dialects, and a generated client then has to know the difference. The
existing contract already follows this discipline for emptiness and presence (`proto/README.md:69-75@sha256:d5c59079f140c9ca`, `proto/README.md:95-99@sha256:ca3fef7ddd4fb7cd`);
the envelope extends it to correlation and state.

## 6. The error taxonomy

This section is first-class rather than a bullet in §5, because it is the part of the envelope that
changes every existing operation and because it is a breaking change that is cheap only now (§6.5).

### 6.1 The boundary rule

> **Transport failures stay gRPC statuses. Operation refusals travel as a typed payload in the
> response.**

The rule is the owner's decision and this document records it. The test a reviewer applies to any
new failure is one question:

> **Can the client say *what was wrong with its request*, or only that the call failed?**

If the answer is "what was wrong" — a bad root, an unknown workspace, a revision that is not the
current one, an edge whose endpoint does not exist — the failure is a **refusal** and it travels in
the response body, structurally. If the answer is "the call failed" — the token is wrong, the
origin is refused, the server is shutting down, the deadline expired, the stream fell behind —
it is a **transport failure** and it stays a gRPC status with its `error-code` metadata entry.

Two reasons the line is drawn there and not somewhere else:

1. **A payload has to be decodable by a client that does not have the server's context.** Statuses
   and metadata are the transport's channel: the client's generated stub decides how it surfaces
   them, and the detail is a string. A refusal that names a missing node id, a rejected batch
   position or a set of candidate revisions cannot be spelled as one string without inventing a
   grammar — and an ad-hoc grammar in a human message is a vocabulary nobody versions.
2. **A refusal is a business answer, and business answers belong to the operation.** "Which
   candidate targets remained ambiguous" is analysis output (RFC-004's area), not a transport
   condition. Putting it in a status would make the transport layer the owner of analysis
   vocabulary, which `RFC-SERIES-MAP.md` §3 forbids.

The boundary therefore also has a stated consequence: a response can be **successful and still
refuse**, and a client must check the payload member before using the result. That is a real cost
and it is accepted, because the alternative is what exists today — §6.2.

### 6.2 Evidence of the current hole

**`ErrorDetail` is defined and never built.** The message exists (`proto/architecture/v1/common.proto:67-70@sha256:87adc1c7f0b8c435`,
with its own doc comment at `:57-66`) and appears **zero times** in the Rust crate graph: a search
for `ErrorDetail` across `crates/` and `apps/` returns no construction site, and
`crates/architecture-transport-grpc/src/error_mapping.rs` — "the transport's single error
conversion point", whose doc says "nothing else in this crate builds a [`Status`]" (`:1-16`) —
builds statuses and metadata entries only (`status`, `:80-86`).

**How a failure actually arrives.** A gRPC status plus an `error-code` metadata entry whose value
is the enum name lower-cased (`error_mapping.rs:29, 38-47, 50-63, 80-86`; RFC-001 §7.4). Messages are
**constants**, by policy: `application_status` (`:89-102`) maps `ApplicationError::NotFound` to
`NOT_FOUND "resource not found"` (`:96`), `InvalidState` to `FAILED_PRECONDITION "invalid state"`
(`:97-99`), and `Port` to `INTERNAL "internal error"` (`:100`) — it never formats the application's
own message, because that text may contain a filesystem path or a RON fragment (`:7-16`).

**Now the concrete case the brief asked for, and it is worse than "the message text survives".**
`GraphRepositoryError::OrphanEndpoint` names the rejected edge and the missing endpoint:

```text
// crates/architecture-domain/src/architecture/graph_repository.rs:158-163
OrphanEndpoint {
    /// The rejected edge.
    edge_id: EdgeId,
    /// The endpoint the graph does not hold.
    missing: NodeId,
},
```

and renders as `edge <hex> names missing node <hex>` (`:191-196`), asserted by a test at
`:365-380`. `BatchElement` similarly carries an index and a boxed inner problem (`:165-172`), and
`GraphIssue` carries `MissingSourceNode`/`MissingTargetNode` with both ids (`graph.rs:233-238`).

**What of that reaches a client today: nothing.** Not even the message text. Three filters stand in
series:

1. The domain error is not on the application surface at all: there is no graph repository port in
   `crates/architecture-application/src/ports.rs` (the four traits are `SessionCoordinator:78`,
   `WorkspaceDiscovery:177`, `ProjectConfigStore:207`, `GlobalConfigStore:229`), and the only
   application boundary for adapter failure is `PortError`, which is *a message and nothing else*
   (`ports.rs:47`). The two ids are flattened into a `String` before the application layer could
   ever see them.
2. `ApplicationError::Port { message }` (`crates/architecture-application/src/error.rs:32-34@sha256:55fe8938a5fcf754`)
   wraps that text.
3. `application_status` replaces it with the constant `"internal error"` (`error_mapping.rs:100`).

So the structure is destroyed at the port, and the surviving text is destroyed at the transport.
`GraphRepositoryError::OrphanEndpoint` is the proof that "a domain error carrying structure cannot
reach the client" is not a hypothetical: the structure is designed, tested, and unreachable, and
the wire offers no place to put it.

### 6.3 The mapping problem, named and not solved

The repository has **six error enums with 23 variants, plus `PortError` as a single message shape**:

| Family | `file:line` | Variants | Carries structure? |
| --- | --- | --- | --- |
| `ApplicationError` | `crates/architecture-application/src/error.rs:24-35` | 3 (`NotFound`, `InvalidState`, `Port`) | no — every variant is a message |
| `PortError` | `crates/architecture-application/src/ports.rs:47-49@sha256:ee0506d25e541284` | 1 shape (message) | no, by design |
| `WatchError` | `crates/architecture-application/src/session_event.rs:251-265` | 2 (`SessionNotFound{session_id}`, `SequenceOutOfRange{requested, last_sequence}`) | yes — an id and two numbers |
| `GraphRepositoryError` | `crates/architecture-domain/src/architecture/graph_repository.rs:149-177` | 7 | yes — element ids, an index, a missing endpoint |
| `AppError` | `crates/architecture-infrastructure/src/error.rs:23-40` | 8 (`EmptyInput` … `Walk(String)`) | partly — `NonFiniteValue{idx}`, and `io::Error`/RON payloads |
| `MetadataError` | `crates/architecture-domain/src/metadata.rs:34-39@sha256:ff149ed623501b93` | 1 (`NonFiniteFloat`) | no |
| `IdParseError` | `crates/architecture-domain/src/architecture/identifiers.rs:37-50` | 2 (`InvalidLength{length}`, `InvalidHexDigit{index, byte}`) | yes |

Those 23 variants are funnelled today into **8 of the contract's 11** `ErrorCode` values — the
transport's emit set is `InvalidArgument`, `NotFound`, `FailedPrecondition`, `DeadlineExceeded`,
`ResourceExhausted`, `Unauthenticated`, `PermissionDenied`, `Internal`
(`crates/architecture-transport-grpc/src/error_mapping.rs:38-47`), and its own doc comment says the
remaining proto codes are absent because no operation produces them (`:31-37`).

Three observations, and then the constraint this document will not cross:

1. **The count is not the problem; the collapsing is.** 23 variants onto 8 codes means several
   distinct meanings share a code. `NotFound` alone means "no workspace", "no session" and "no node
   in this graph" — three different client actions.
2. **The structured ones are exactly the ones a consumer needs.** `WatchError::SequenceOutOfRange`
   carries `requested` and `last_sequence`, and the transport deliberately drops both, with the
   reasoning written down: "a client that asked for a position it cannot have learns the rule, not
   the server's state" (`error_mapping.rs:177-184`). For a UI that is acceptable. For a headless
   consumer building a reconnection strategy it is a lost fact.
3. **A typed payload needs one vocabulary, and several families cannot be flattened into it.**
   `OrphanEndpoint`, `BatchElement`, `GraphIssue::MissingSourceNode`, `WatchError::SequenceOutOfRange`
   and `IdParseError::InvalidHexDigit` each carry data that a one-string message destroys.

So the constraint, stated as constraint and not as a design: **the refusal vocabulary is part of
the contract, therefore it must be stable, additive and versioned the way the field-numbering
policy already versions messages.** A refusal code is never reused with a new meaning; a new
meaning gets a new code. This document names the problem and the constraint. The catalog itself —
which refusal codes exist, which family maps to which, and how a refusal carries its structured
detail — is not designed here (§10, Q-1), because it is the piece that cannot be corrected cheaply
after it ships, and it deserves its own review pass with the families above in front of it.

> **Answered — `Q-1` (§10.1):** the catalog is a shared `ErrorDetail` with the fields common to
> every family plus a typed `oneof family`, and a **string** `code`. Decided 2026-12-07, in the
> second pass over this section that this paragraph asked for.

### 6.4 Retryability is part of the contract

A headless consumer retries automatically: a CI job, an agent loop or a second-language client has
no human to decide whether to try again. It therefore needs one answer from the taxonomy that a
status code alone does not reliably give: **is this refusal transient?**

The rule this document records is that the taxonomy **must** answer it, per refusal, as a
contractual property rather than a client-side guess from the code. Two reasons:

1. **A status is too coarse to answer it.** One code covers conditions that pass on a retry and
   conditions that never will: a lagged-subscription close and a message-size rejection both report
   `RESOURCE_EXHAUSTED` (`crates/architecture-transport-grpc/src/error_mapping.rs:195-201@sha256:ba4bcef901c0b879`;
   `crates/architecture-transport-grpc/src/lib.rs:36-40@sha256:020b208364bd4f74`), and a poisoned repository lock and an
   interrupted run are both `INTERNAL` in any taxonomy that stops at the code. Without a stated
   per-refusal property, every consumer invents its own classification and they will disagree.
2. **It is what makes `E-1` useful instead of decorative.** The two facts interlock: without
   retryability the client cannot decide to retry, and without the request identifier the retry is
   **unsafe** — it may duplicate a session, a snapshot or a buffer. A retry policy without an
   idempotency token is a race, and an idempotency token without a retryability answer is an unused
   field.

### 6.5 Timing: the change is free now and expensive later

A typed refusal payload changes the response shape of every operation, so it is a **breaking change
for every generated client**. The cheapest possible moment to make it is before a client exists.

**Verified finding: no production consumer is wired to the transport, so this change is free
today.** The evidence:

- **Rust: zero production clients.** The only `ServiceClient` constructions in the repository are
  the transport's own test support — `WorkspaceServiceClient`, `IndexingServiceClient`,
  `ConfigServiceClient` at `crates/architecture-transport-grpc/tests/support/mod.rs:776-778@sha256:240dce0e09c92ee2` — and
  nothing outside `tests/` names a client type
  (`crates/architecture-transport-grpc/src/lib.rs` describes a server crate).
- **TypeScript: generated, unconsumed.** Message and service-definition modules exist under
  `src/lib/grpc/generated/architecture/v1/` (`common.ts`, `config.ts`, `indexing.ts`,
  `workspace.ts`; no `graph.ts`), and **no module outside that directory imports them** except the
  round-trip test `src/lib/grpc/generated.test.ts`.
- **The desktop app used Tauri IPC for business operations when this was written.** Thirteen
  commands were registered in `apps/desktop/src-tauri/src/lib.rs`, and the frontend's single `invoke`
  call site was `calculate_statistics` (`src/lib/tauri/commands.ts`) — which RFC-001 `D3` said would
  be deleted rather than published. The server exists and the host starts it
  (`apps/desktop/src-tauri/src/bootstrap.rs`). **Corrected 2026-12-11:** `D3` was discharged — F9
  deleted the thirteen commands (`94b27a8`) and the `invoke` went with the demo (`9445c73`), so
  nothing in `src/` invokes a command of ours and `src/lib/grpc/client.ts:2@sha256:42fe4ff51b3df17e` is the frontend's only
  route to the engine. That also retires the "free today" premise of the paragraph above this list:
  F8 has wired a production client, so the window this document measured has closed.

The asymmetry is the argument: regenerate four message files and one service-definition file
nothing imports (cost: a build), versus regenerate and re-test a wired client, its error handling
and its streaming reconnection logic (cost: a migration). The window closes the moment the first
frontend is wired to the transport, which is Phase 5 work (`docs/bible/ROADMAP.md:156@sha256:0e5fe0a066a1407e`).

This paragraph is also the answer to "why not later, with the projection service". A projection
service designed together with a typed-refusal migration would put two breaking changes in one
approval, and the second one — the taxonomy — would be approved for RFC-005's reasons.

## 7. Sources that are not files

Under `D-CA-1`, a source is a unit of analysable content, and a file is one kind of source.

### 7.1 What a buffer request carries

`AnalyzeBufferRequest` — proposal-level name and fields, no numbering:

- `request_id` (§5.1) and `revision` (optional, §5.2);
- `workspace_id` — the scope the analysis is answered in (see §7.3);
- `content` — the text, or `content_hash` when the client asserts the content it already knows and
  the server can verify it;
- `language` — optional; when absent, detection is the engine's, and when present it is a hint the
  engine may refuse. Language descriptors are RFC-003's (`RFC-SERIES-MAP.md` §3), so this field
  names a descriptor reference and not a grammar;
- `classification` — optional, defaulting to `FileClassification::SourceCode`
  (`workspace/mod.rs:11-21`);
- `label` — optional, **not identity**: a display name the client uses to correlate what it sent
  with what comes back.

The response is the same `Graph`-shaped answer `S-1` returns, plus its revision. There is no second
response type: a consumer's question ("what does the engine see in this text?") is answered with the
same vocabulary whatever the source was, which is the whole point of `D-CA-1`.

> **Answered — `Q-7` (§10.7):** that single answer shape holds when the buffer corresponds to a real
> file in a project. An unsaved file with no place in a project gets the typed refusal of §6
> instead of a `Graph` whose fields are all empty, so a physical file to index against is a
> precondition of a valid buffer answer.

Two fields are deliberately absent. `size` and `modified` are attributes of a file, not of content;
`SnapshotFileEntry` carries them as metadata that does not enter identity (`snapshot.rs:20-32` and
its doc comment "Size, timestamps, language, parse state and skip reason are metadata and never
appear here", `snapshot.rs:151-158`). A buffer has no defensible value for either, and putting them
on the wire would invite a client to fill them with something that looks canonical.

### 7.2 The identity consequence, in full

This is the part that must be stated completely, because it is the part that is expensive to get
wrong.

**What is true today.** A snapshot's identity is a BLAKE3 digest over: the workspace, the sorted
per-source entries, the config hash, the analyzer version, the sorted adapter versions and the
schema version (`crates/architecture-ir/src/identity.rs:247@sha256:1b5bf97379795acd`). Each per-source entry is **four
canonical fields** — `path`, `content_hash`, `classification` discriminant, `admitted`
(`identity.rs:195-221`, whose own doc comment calls them "its four identity fields"; projected from
the domain by `snapshot.rs:159`). The path is hashed as bytes (`identity.rs:259`), and entries
are sorted by path before hashing (`:256-257`).

**Therefore, today, the same text under two different paths is two different snapshots** — and,
because every fact identity in RFC-002 §8.7 is workspace-scoped (`FactId`, `EntityId` carry the
workspace id), the same text in two workspaces is two different *analyses*, not one shared one.
That is the divergence `D-CA-1` forbids for buffers: with a synthetic path per buffer, the same
content would hash differently on every client, so two clients could never agree on a revision and
`E-2` would be useless exactly where it is most needed.

**What has to change.** The per-source identity entry stops keying on the path. Concretely, the
proposal is:

1. A non-file source contributes an entry whose **key material is its content** — the content hash,
   the classification discriminant and the admitted flag — with no path component, so two clients
   that submit the same text compute the same entry.
2. The canonical ordering stops being "by path". Ordering must remain **total and content-derived**
   — a documented sort over the entry's own bytes — because the digest is taken over a sorted
   sequence and an ambiguous order means two correct servers produce two revisions. Sorting by
   content is also what makes reordering irrelevant rather than accidental.
3. A file source keeps its four fields byte-for-byte, so **no existing digest moves** for a
   files-only workspace. This is the property that makes the change adoptable in a slice rather
   than a migration: a workspace with no buffers must produce exactly the revision it produces
   today, and that is testable.
4. If those three cannot be satisfied together — if the encoding of an entry cannot distinguish a
   file source from a buffer source without rewriting the existing bytes — then the change is an
   **identity-scheme event**: `IDENTITY_SCHEME_VERSION` is bumped, every stored id is invalidated,
   and RFC-002 §8.6's rule applies ("any change to inputs or encoding bumps it and invalidates
   stored ids"). The cost today is near zero because nothing is persisted (§8); after Phase 7 it is
   a migration.

**What must stay unchanged, so determinism survives.** Everything that makes a revision a
statement about an *analysis* and not merely about *bytes*: the BLAKE3 digest, the
`IDENTITY_SCHEME_VERSION` prefix (`identity.rs:14, 249`), the config hash, the analyzer version,
the adapter set and the schema version as identity inputs (`:250-253`); sorting before hashing; and
RFC-002 §8.7's prohibited-input list, restated here because a buffer tempts every one of them — no
wall clock, no line or column, no traversal or map order, no memory address, no `Debug` formatting,
and no client-chosen label (`label` in §7.1 is not identity). A revision that changed when a client
renamed a buffer would not be content-derived at all.

**Who decides.** The identity scheme is RFC-002's (`RFC-SERIES-MAP.md` §3, "Identity scheme and
identifier generation"). This section is a **decision request to RFC-002's owner**, in the shape
§5.3 requires, with the exact claim it would amend (§8.7's id table: `SnapshotId`'s inputs) and its
consequence (the three rules above, or the version bump). It does not rewrite RFC-002 in place, and
it does not treat approval of this document as approval of that.

### 7.3 The scope question this document does not answer

If a buffer's identity is its content, should the *snapshot* identity still include the workspace?
Today it does (`identity.rs:227, 250`), and RFC-002 §8.7 scopes facts to a workspace on purpose.
Removing it would make the same text in two workspaces share one revision — good for cross-project
cache reuse, wrong for a fact scoped to one workspace. Keeping it makes `E-2` correct *within* a
workspace and useless *across* workspaces. Both are defensible and the choice belongs to RFC-002's
owner; it is recorded as Q-2 (§10) rather than decided here, because a wrong answer either forks the
fact scope or loses the reuse.

> **Answered — `Q-2` (§10.2):** RFC-002's owner decided **workspace-scoped**. Cross-workspace
> comparison is done on the content digest, which is global, and not on the snapshot identity.

## 8. What does not enter this document

Four exclusions, each with the reason and the owner. One of them (`X-4`) is **blocked rather than
rejected**, and the difference is stated because a blocked item has an unblocker to name while a
rejected one has only a reason.

**`X-1` — a projection service. RFC-005, under `D-CA-3`.** The projection surface is RFC-005's
whole subject (`RFC-SERIES-MAP.md` §2, §3), `GraphProjection` is explicitly not frozen
(RFC-002 §8.11), and the repository says so at the type: "There is deliberately **no** `projection`
method: RFC-002 defers projection APIs and RFC-005 owns their shape"
(`graph_repository.rs:18-22`). Publishing only a projection would make every new frontend wait for
RFC-005; publishing the raw graph now is what lets a consumer exist before the projection model
does. `get_graph_projection` therefore stays a stub (`application.rs:204-212`) and this document
does not un-stub it.

**`X-2` — graph deltas and a graph watch stream. Their shape depends on the projection model.**
A delta is a mutation set plus an ordering plus a merge rule, and the merge rule is exactly what a
projection decides (which level, which viewpoint, what a client is even holding). The repository's
one streaming precedent is `WatchIndexingSession`, and its invariants
(`docs/rfc/f0.2/STREAMING-PROTOCOL.md`, restated at `indexing.proto:370-397`) are *session* events
with a server-assigned sequence — a shape that transfers to graph content only after the projection
model says what a graph state is for a client. The id-list report of §4.5 is not this: it carries no
content and no merge semantics.

**`X-3` — pagination for listings.** One listing is *explicitly documented* as not paginated today:
`ListWorkspaces`, "The listing is not paginated because no operation paginates today; a
`PageRequest`/`PageResponse` pair is added, not pre-declared, when a list operation needs one"
(`workspace.proto:41-44`). The other listing, `ListIndexingSessions`
(`indexing.proto:223-231`), carries no such statement — it simply has no pagination, and a reviewer
should read that as an absence, not a decision. Two corrections to the premise this section was
briefed with: RFC-001 §7.1 lists `PageRequest`/`PageResponse` as part of `common.proto`
(`RFC-001-refactor-grpc.md:372`) but **they do not exist there** (`common.proto` has `ErrorCode`,
`ErrorDetail`, `IgnoreConfiguration`, `MetadataValue`, `MetadataList`, `MetadataMap`,
`MetadataEntry` and nothing else), and "explicitly documented as not paginated" is true of exactly
one RPC, not of the listings in general. Nothing is added here; the existing rule already says the
pair arrives with the operation that needs it.

**`X-4` — snapshot validity ("is this snapshot still valid?"). Blocked by persistence, not
rejected.** This one needs the most care, because the brief's reasoning and the code disagree and
the code is what a reviewer will read.

- **The operation exists as a pure function.** `SourceSnapshot::verify(&current_files)` returns
  `SnapshotVerification { snapshot_id, is_consistent, issues }` with per-file issues
  (content changed, size changed, file added, file removed, admission changed) —
  `snapshot.rs:178-232` and `:257-303` — and the indexing coordinator already calls it mid-run to
  abort on a workspace that changed under it (`indexing_coordinator.rs:619`). So a validity
  check is *not* "re-hash files and have nothing to offer back": it has a typed answer with a
  per-file issue list, and RFC-002 §8.9 keeps it.
- **What is missing is the snapshot to compare against.** Nothing retains one:
  `AppState` holds workspaces, a coordinator, discovery and two config stores
  (`application.rs:28-39`) and no snapshot store; the coordinator keeps the snapshot only for the
  duration of a run and then keeps `snapshot.id` (`indexing_coordinator.rs:641`); the graph
  repository is **in memory** — both backends are a `RwLock<BTreeMap<GraphHandle, GraphSlot>>`
  (`crates/architecture-infrastructure/src/graph/repositories/petgraph_repository.rs:54-60@sha256:7d127718ec1b81d6`,
  legacy is the same shape); and the persistence adapter is scaffolding whose four methods all
  return `AppError::Internal { message: "not implemented - Phase 7" }`
  (`crates/architecture-infrastructure/src/persistence.rs:1-4, 28, 38, 48, 57@sha256:3d6a389adba47938`).
- **So the blocker is retention, and the owner is Phase 7.** "Persistence and incremental indexing"
  (`docs/bible/ROADMAP.md:195@sha256:e3b0c44298fc1c14`) is exactly the work that turns the existing `verify` into a
  service operation: with a persisted previous result, `VerifySnapshot` answers with
  `SnapshotVerification` instead of re-deriving, and the same retention is what turns re-indexing
  into **incremental re-indexing** and makes a CI run able to **reuse an earlier analysis** instead
  of repeating it. That is what would make the operation valuable, and it is why the entry is
  "blocked" with a named unblocker rather than "out of scope".

One sentence ties `X-4` to `E-2`: a **revision** answers "is the state I hold the state you have?"
and is available today; **validity** answers "is the state you gave me still true of the
filesystem?" and needs the snapshot retained. `E-2` is delivered now precisely because it does not
need retention, and a reader must not read a revision as a validity answer (§5.2).

## 9. Slices

Four, ordered by value over risk rather than by size. Each is independently mergeable and each
leaves the tree in a state where the previous one is still true. The order is: publish what exists,
make the envelope uniform, accept sources that are not files, then hand projections over.

**`SL-1` — publish what exists.** `graph.proto` with `S-1`, `S-2`, `S-3`, `S-4`; the enums and
messages of §4.1-§4.3; regenerate Rust and TypeScript and commit both.
- *Unblocks:* any consumer that can read the graph — the first frontend that is not this app, a
  CLI, a CI assertion about the architecture, a documentation generator, and the whole "six
  scenarios" list minus the two that need retention.
- *Risk:* the enum sets become frozen wire vocabulary. `ResolutionStatus` (5) and `NodeKind` (8) are
  stable today; `EdgeKind` grows from 6 to 13 under RFC-002 `G-01`, so the slice must either land
  after that extension or publish 6 values and accept an additive 7 later — the numbering policy
  makes the second option safe (`proto/README.md:103-106@sha256:e431dc3ad5167c4e`).
- *Why first:* it is the only slice whose content is already computed, it needs no identity work,
  and it makes the rest of this document reviewable against a real message.

**`SL-2` — the operation envelope.** `request_id`, `Revision`, and the response-side refusal of §6,
applied to **every** existing operation and to `SL-1`'s. This is the breaking slice.
- *Unblocks:* safe retries for headless consumers, staleness detection without an extra call, and
  the taxonomy review that §6.3 deliberately leaves open. It is also what makes `SL-3`'s buffer
  upload safe to retry.
- *Risk:* it touches every message in four files at once, and it is only free while no production
  client exists (§6.5). It should land in the same release window as `SL-1`, not a quarter later.
- *Depends on:* the taxonomy design that this document names but does not write (§6.3, Q-1).

**`SL-3` — sources that are not files.** The buffer request of §7.1 and the identity change of
§7.2, gated on RFC-002's owner answering the decision request in §7.2 and Q-2.
- *Unblocks:* analysis of a buffer — an editor's unsaved document, an agent's proposal, a paste,
  a diff hunk, a generated file that never touches disk — and therefore every consumer that does
  not own a checkout. It also unblocks reuse of one analysis across clients, which is the point of
  a content-derived revision.
- *Risk:* the highest of the four, because it changes identity inputs and the failure mode is
  silent (two clients, two revisions, no error). The three rules of §7.2 are designed so a
  files-only workspace cannot move, which is the reviewable safeguard.
- *Why last of the three:* it has a hard external dependency (RFC-002) and it is the only slice that
  can invalidate stored state.

**`SL-4` — projection and deltas, with RFC-005.** The projection service of `X-1` and the deltas of
`X-2`, designed inside RFC-005 and published against the envelope `SL-2` established.
- *Unblocks:* consumers that need a specific view rather than the whole graph — the level/viewpoint
  roll-up, layout input, and the graph watch stream a live UI needs.
- *Why it is last and why it is not this document's:* its shape depends on a model that does not
  exist yet (`D-CA-3`), and publishing the raw graph in `SL-1` is what lets a consumer exist
  meanwhile instead of blocking on RFC-005.

Each slice's gate is its own: `SL-1` and `SL-2` are verifiable by the generated-code diff plus a
round-trip test per new message in the existing style
(`crates/architecture-transport-grpc/src/generated.rs:31@sha256:07ed004abf9da35c`, `src/lib/grpc/generated.test.ts`);
`SL-3` is verifiable by "a files-only workspace's revision did not move" plus "the same text from two
clients yields one revision"; `SL-4` is verifiable only once RFC-005 defines what a client is
holding.

The two `§10` dependencies named above are resolved, so neither slice waits on a question any more:
`SL-2`'s taxonomy (§6.3, `Q-1`) is written in §10.1, and `SL-3`'s gate (`Q-2`) is decided in §10.2,
which leaves `SL-3` gated on RFC-002's identity-scheme version (§7.2) rather than on an open answer.

## 10. The seven questions, answered

This section used to be the list of things the document deliberately did not decide. On
**2026-12-07** the owner answered all seven, and the section records the answers instead of the
questions. Each subsection keeps its question as the heading, so a reader can still find what was
asked, states the decision in one sentence, and then gives the reasons it was taken. The reasons
are part of the record: a later reader who wants to reopen one of these has to answer them, and
disagreeing with the sentence is not enough.

Two of the seven were never this contract's to decide. `Q-2` belongs to RFC-002's owner (§7.3) and
`Q-6` to RFC-002's §8.4 landing order (§4.1); they are answered all the same, and §10.2 and §10.6
say by whom.

Nothing here moves §1.2's three decisions, the six scenarios of §4 or the four slices of §9. What it
moves is that `SL-2` and `SL-3` stop waiting on an answer (§9), and that the refusal shape of §6 is
no longer described as undesigned.

### 10.1 `Q-1` — the refusal catalog, and what a structured refusal looks like on the wire

**Decision: the refusal carries a `code`, a human `message` and a structured `ErrorDetail`, and
`ErrorDetail` holds the fields common to every error family plus a `oneof family` with one message
per family; the `code` is a string.**

Proposal-level shape, no field numbers, in §7.1's convention — this is not a `.proto` file:

```text
ErrorDetail                    // grows from common.proto:67-70 (`ErrorCode code = 1`, `string message = 2`)
  code: string                 // the wire vocabulary; §10.1 says why it is not an enum
  message: string              // the human line; constants, as error_mapping.rs:89-102 already does
  retryable: bool              // §6.4: a per-refusal property, not a client-side guess from a status
  request_id: string           // `E-1` (§5.1): what makes a retry identifiable instead of new
  documentation_url: string
  oneof family                 // one message per family of §6.3's table
    workspace | session | graph | identity | configuration | adapter
```

**The reasons, in the order the question raised them.**

1. **A shared `ErrorDetail` is one stable extension point; a `oneof` of families at the root is
   not.** With the families at the root of the error, every transversal field — the retry hint of
   §6.4, the request id of `E-1`, a documentation link — is either duplicated inside each family
   message or grown onto the root until the root is a second catalog. `ErrorDetail` holds them
   once, and a family message holds only what belongs to that family.
2. **A new family is a new field in the `oneof`, which is additive and wire-compatible.** An older
   client ignores a member it does not know and still decodes `code` and `message`, so it can still
   report something useful and still forward it. That is the property the field-numbering policy
   already relies on (`proto/README.md:101-115`) and the reason §3's fourth consequence calls the
   wire vocabulary part of the contract.
3. **`google.protobuf.Any` was rejected because it destroys typing in generated clients.**
   `ts-proto` emits `Any`, so a TypeScript consumer receives an opaque blob and loses the
   discriminated union it needs in order to branch — exactly the structure §6.2 shows the current
   contract destroying at the port and then at the transport.
4. **`repeated KeyValue` was rejected because it gives back untyped strings.** A pair list is the
   same defect `Q-3` is fixing elsewhere (§4.4): the values are present and nothing says what they
   mean, so the consumer is back to parsing free text — §6.2's hole in a new field.
5. **The `code` is a string, not an enum, deliberately.** An unknown enum value arrives at the
   client as `UNRECOGNIZED`, and a client cannot even display that; an unknown string code can be
   shown, logged and forwarded, which is what a consumer of a newer server needs. The vocabulary is
   therefore stable **by convention and by test, not by the compiler**. The precedent is in this
   repository and is named for the same reason: `EdgeKind::canonical_token()` returns a string
   frozen by `test_edge_kind_canonical_tokens` and `test_edge_kind_canonical_tokens_are_distinct`
   (`crates/architecture-domain/src/architecture/edge.rs:37@sha256:4904a7fb145531bd`, `:238-262`), and
   `NodeKind::canonical_token()` does the same (`node.rs:25-42`, tests at `:330-345`). In both cases
   the wire meaning is a token fixed by a test, because the compiler cannot freeze a vocabulary and
   a variant rename must not move an identity.

**The 23 variants and the wire vocabulary are two different sets, and they stay two.** §6.3 counts
six error families, 23 variants and 8 codes actually emitted (`error_mapping.rs:38-47`). The catalog
does not publish 23 codes. The internal variants stay internal; the **wire vocabulary is the small
stable set** — one `code` per client action — and the structure a variant carries goes in that
family's message instead of into the code. The field stops being an enum, but the vocabulary does
not change wording: the initial strings are the tokens that reach the wire today, spelled as the
`error-code` metadata entry already spells them (`error_mapping.rs:29`), which the proto comment
already calls "one fact, not two" (`common.proto:19-29`).

**What still binds, from §6.3 and C-4.** The catalog is stable, additive and versioned like any
message: a code is never reused with a new meaning, a new meaning gets a new code, and a new family
gets a new `oneof` field. C-4's second criterion is met by the shape above: the detail carries
**identifiers and counts**, plus the retry property §6.4 requires, never text copied from an
adapter (`error_mapping.rs:7-16`). C-4's first criterion — that the refused case be structurally
visible and not a member a client may ignore — is a constraint on where §6.1 places the payload in
every response (§5.3 makes that placement uniform), not something the catalog's shape decides.

**Owner:** this contract. Answered 2026-12-07, in the second pass over §6 that §6.3 asked for;
`SL-2` implements the result (§9).

### 10.2 `Q-2` — is a snapshot identity workspace-scoped for a buffer?

**Decision: a snapshot identity is workspace-scoped.** Cross-workspace comparison is done on the
**content digest**, which is global, and not on the snapshot identity. Decided by RFC-002's owner,
the owner §7.3 routed the question to.

**The reasons.**

1. **The snapshot identity covers the full manifest, and the manifest is a determinism invariant of
   this project.** The digest is taken over the workspace, the sorted per-source entries, the config
   hash, the analyzer version, the sorted adapter versions and the schema version
   (`crates/architecture-ir/src/identity.rs:247@sha256:1b5bf97379795acd`, inputs at `:250-253`). Dropping the workspace
   from those inputs would mean dropping one input that makes a revision a statement about an
   *analysis* (§7.2's "what must stay unchanged").
2. **The same text in two workspaces resolves against different manifests, and therefore produces
   different facts.** A file's imports resolve against that workspace's manifests and configuration;
   RFC-002 §8.7 scopes facts to a workspace on purpose, and §7.2 already records that `FactId` and
   `EntityId` carry the workspace id.
3. **A workspace-independent snapshot identity would make two different fact sets share one
   identity**, which is precisely what an identity must never do. Two clients in two workspaces
   would see one revision, ask for its graph, and get two different graphs under one name — a
   silent divergence, and the failure mode §9 calls the highest risk of `SL-3` because nothing
   errors.
4. **Two identities exist and both are needed, because they answer two questions.** The content
   digest answers *is this the same text?* and is global, so cross-workspace reuse and cache keys
   are computed from it. The snapshot identity answers *is this the same fact?* and is
   workspace-scoped. Collapsing them into one token would make the contract answer the second
   question with the first one's answer.

**The consequence for `E-2`, stated so it is not misread.** A revision stays correct *within* a
workspace and is not the token for reuse *across* workspaces (§7.3). The reuse that section hoped
for is delivered by the content digest, not by the revision: two clients that submit the same text
agree on the digest, and each still gets the revision of its own workspace. That is the intended
behaviour and not a limitation to be repaired later.

**Owner:** RFC-002. Answered 2026-12-07.

### 10.3 `Q-3` — the typed skip reason

**Decision: the wire carries both — the classification and a typed skip reason.** The classification
says what the file is; the reason says why it was skipped.

**The reasons.**

1. **They are orthogonal, and today they are collapsed into free text.** `FileClassification` has
   nine values (`workspace/mod.rs:11-21`) and the pipeline emits five reason codes
   (`indexing_coordinator.rs:111, 148`, codes at `indexing.proto:102-126`), yet the entry carries
   `skip_reason: Option<String>` filled with the classifier's own text or with
   `format!("not analyzed: {:?}", classification)` (`indexing_coordinator.rs:228-229`, §4.4). One
   fact therefore has two representations — one typed, one `Debug`-formatted — and a consumer can
   read neither reliably: the classification cannot express *why*, and the reason string cannot be
   branched on.
2. **Choosing one instead of both loses an answer a consumer asks for separately.** A client that
   filters "what was skipped and why" needs the reason; a client that colours a file tree needs the
   classification. Making the reason replace the classification forces the reason vocabulary to
   re-encode it, and making the classification replace the reason is what exists today.
3. **The vocabulary is extensible by the rule that already governs the wire.** RFC-003 may extend
   the reason set through its per-language capability descriptors (`RFC-SERIES-MAP.md` §3 gives
   RFC-003 that area), and a new reason is an additive value under the numbering policy
   (`proto/README.md:101-115`). The field is a member of `FileDecision` (§4.4), not a new operation,
   so the extension costs no new surface.

**The vocabulary, and how it grows.** Which five reasons the first version publishes against the
nine classifications is §4.4's list, not a new vocabulary: the reason enum starts as the five codes
the pipeline emits today, and RFC-003 adds to it. The retention caveat of §4.4 is untouched — the
contract carries a typed reason when it can answer at all, and §8 `X-4` still governs whether a
revision is retained.

**Owner:** this contract plus RFC-003. Answered 2026-12-07.

### 10.4 `Q-4` — how long a `request_id` is remembered

**Decision: the retention window is configurable per client, with a server default of 30 seconds and
an accepted range of 10 to 60 seconds.**

**The reasons.**

1. **The bound is justified by the client timeout budget, not by convenience.** §5.1's whole
   value is that a request re-sent after a timeout is recognised; a window shorter than the client's
   own timeout makes `E-1` decorative, because the retry arrives after the id was forgotten and is
   indistinguishable from a fresh call — the duplicate session or duplicate snapshot §5.1 exists to
   prevent. A client whose timeout exceeds the configured window must have the window raised, which
   is why the setting is per client and not global.
2. **It is a server setting, not a constant baked into the contract.** The contract fixes the
   *policy* — the retention is bounded, per client, with a stated default and stated bounds — and a
   deployment fixes the number inside that range. A future change of value is therefore a
   configuration change, and only a change of the policy itself is a contract change.
3. **The range's ceiling is the memory bound §5.1 names.** Retention of request ids is the one piece
   of the envelope that accumulates in a process with no persistence (§8), and 60 seconds is the
   stated limit of that obligation; the floor keeps a deployment from configuring a window that
   cannot answer a retry.

**What stays true.** §5.1's rule is unchanged: de-duplication holds *within a bounded window the
server documents*, never forever, and a request id seen with a different request is a refusal. This
section only gives the window a number, a default and a range instead of a footnote.

**Owner:** `SL-2`. Answered 2026-12-07.

### 10.5 `Q-5` — is a revision acceptable as the *only* concurrency token?

**Decision: no. Every write carries an `expected_revision`, and the server refuses the write when it
does not match.**

**The reasons.**

1. **A lost update is the default outcome without it.** Two clients can both read revision R, both
   compute, and both submit; the second write wins silently and the first client's work is gone with
   no error on either side. `E-2` compares revisions and nothing else (§5.2), so nothing in the
   envelope notices.
2. **The existing element-level errors catch a different conflict.**
   `GraphRepositoryError::AlreadyExists`/`NotFound` (`graph_repository.rs:154-160`) report a
   conflict on *one element*; they do not report "the graph moved underneath the element you sent",
   which is the conflict two writers actually have.
3. **A revision used only as a read token is not a concurrency control.** `E-2`'s optional
   `revision` on a request means "answer from this state, or refuse"; a write needs the stronger
   statement "apply this only if the state is still this one". Those are different questions and
   they need different fields, which is why the write member is **required** and has its own name
   instead of reusing `revision`.

**What follows from the decision, and what does not change.** Reads are untouched: `revision` stays
optional on a request and is always present on a response (§5.2), so `E-2`'s staleness answer is
unchanged. A mismatch is a refusal and travels in the response body under §6.1, with the structured
detail of §10.1. And the rule binds before the operation exists: this document proposes no write
operation (§4's six scenarios are reads), so the rule is recorded here and the first write operation
inherits it instead of choosing its own — which is what the question asked for when it named that
operation as the owner.

**Owner:** the first write operation implements it; the rule itself is decided 2026-12-07, here.

### 10.6 `Q-6` — does the contract carry the evidence record RFC-002 §8.4 defines, or today's?

**Decision: the contract does not pre-empt RFC-002.** It carries the record shape that exists today
and is extended when RFC-002 §8.4 lands.

**The reasons.**

1. **Publishing an intermediate shape means two shape changes in the life of the graph message.**
   One change when today's record is published, another when §8.4 arrives; each one is a `.proto`
   diff, a codegen diff on both sides (§11 `C-2`) and a re-test of every client that reads evidence.
2. **A shape change costs more than a value change.** Extending the record later is additive under
   the numbering policy (`proto/README.md:101-115`) — a new field that starts being populated is a
   *value* change, invisible to a client that ignores it, while a published intermediate shape is a
   *shape* the contract must then also carry until it is retired.
3. **This contract can only carry what exists.** The domain has `EvidenceRef` with `kind`,
   `location`, optional `adapter_id` and optional `context` (`node.rs:202-213`); RFC-002 §8.4's
   `producer` id and version, mode and rule id do not exist yet, and §3's third consequence forbids
   publishing an operation with no existing type behind it.

**Consequence for §4.1, recorded there as a pointer.** §4.1's sentence "The contract carries the
evidence record RFC-002 §8.4 defines, not today's optional-only version" states the target, not this
contract's commitment: `SL-1` publishes today's shape (`EvidenceRef` with `kind`, `location`,
`adapter_id`, `context`) and §8.4's record arrives as an additive extension.

**Owner:** RFC-002's §8.4 landing order. Answered 2026-12-07.

### 10.7 `Q-7` — does a buffer answer include a `Graph` at all, or a per-source subgraph?

**Decision: a buffer answer includes a `Graph` when, and only when, the buffer corresponds to a file
that exists in a project.** When the buffer is a new, unsaved file with no place in a project, the
server returns a **typed refusal**.

**The reasons.**

1. **When there is a real file, the metadata is the file's and only the content is new.** Project,
   package and the manifests a file resolves against come from the workspace, not from the text the
   client sent, so the answer uses the same shape as the single-workspace answer of `S-1` (§4.1) and
   the consumer reads one vocabulary instead of two (§7.1). No second, narrower message is
   introduced, which is why §7.1's "there is no second response type" still holds.
2. **A graph whose fields are all empty teaches the consumer nothing and hides the real condition.**
   For an unsaved file there is no project, no package and no manifest to resolve against, so every
   such `GraphNode` field would be empty; a consumer cannot distinguish that from "analysed and
   found nothing", which is the same silent-empty-answer defect §2 records against `get_warnings`.
3. **The real condition is that there is nothing to index against, and a refusal says so.** A
   refusal is the answer §6 exists to carry: it is decidable by the client, it names the condition
   instead of impersonating success, and it does not invite a consumer to trust an empty graph.

**The precondition, stated as a precondition.** A **physical file to index against is a precondition
of a valid buffer answer.** `D-CA-1` is unchanged by this: the engine still accepts a source that is
not a file, and its content is still analysable; what such a source cannot have is a graph answer,
and §6's typed refusal is how the contract says that instead of returning empty fields. The refusal
uses the payload of §10.1, so this decision adds no vocabulary of its own.

**Owner:** `SL-3`. Answered 2026-12-07.

## 11. Consequences and risks

**C-1 — A contract change is a breaking change for every generated client.** Adding a field is
additive under the numbering policy (`proto/README.md:101-115`), but `SL-2` adds a *response member*
for refusals and a *request member* everywhere, and a generated client that does not send
`request_id` and does not read the refusal member is wrong in the silent way: it retries unsafely
and it reports a refusal as a success with no data. The mitigation is timing, not compatibility:
§6.5 establishes that no production client exists, so today the break is a codegen diff, and the
document's position is that it must happen before Phase 5 wires one.

**C-2 — Generated code must be regenerated and committed, and a stale artifact is a silent bug.**
`crates/architecture-transport-grpc/src/generated.rs:3-10@sha256:c1ddd1437bf09cd8` compiles the four files at build time into
`OUT_DIR`, and the TypeScript side is generated into `src/lib/grpc/generated/` by `bun run proto:gen`
(`proto/README.md:6-8, 178-182@sha256:e65de00ac38ae3d0`). A `.proto` change therefore arrives as two diffs — Rust rebuilds
implicitly, TypeScript does not — so a slice that forgets the TypeScript regeneration passes its
Rust tests and ships a contract the frontend cannot see. Every slice above states "regenerate and
commit both" for this reason.

**C-3 — Six scenarios published against a domain that produces none of the data yet.** The graph,
symbol and position queries, versions, file decisions and the diff all describe data the domain
*models* and nothing *produces*: no analyzer exists (`crates/architecture-ir/src/` is identity only),
and the indexing coordinator does not build a graph (§2). A consumer built against `SL-1` will
receive an empty graph, correctly and for a long time, because Phase 2 and Phase 3 are what populate
it (`docs/bible/ROADMAP.md:97, 117@sha256:19e6c65d7d9cea1f`). This is a real risk of the proposal and the honest mitigation
is a stated one: the contract is published because its *shape* is decidable now, while the engine
that fills it is scheduled work — the same way the four published files already describe sessions
and configuration that the application layer implements below them. A
consumer that treats an empty graph as "no architecture" rather than "not analysed yet" will be
wrong, which is why `S-4`'s versions are embedded in the same response — an empty graph with a
revision and a version tuple is distinguishable from an analysis that ran and found nothing.

**C-4 — A refusal payload is easier to get wrong than a status, in two specific ways.** First, an
error payload that a client forgets to check turns a refusal into a silent success; the contract
must therefore make the refused case structurally visible (`oneof` result, or a required member), not
a member a client may ignore. Second, structure invites leakage: the reason a status message is a
constant is that the alternative names filesystem paths and RON fragments
(`error_mapping.rs:7-16`, `ERROR-BOUNDARIES.md` §4). A typed payload must carry **identifiers and
counts**, never free text copied from an adapter, or §6 re-opens the hole it closes. Both are
review criteria for Q-1, not implementation details.

> **Answered — `Q-1` (§10.1):** the second criterion is met by the catalog's shape: the detail
> carries identifiers and counts — plus the retry property of §6.4 — never text copied from an
> adapter. The first is still a constraint on where §6.1 places the payload in every response.

**C-5 — The record is registered, not announced.** `RFC-SERIES-MAP.md` §5.6 requires a document to
be registered in `docs/bible/DECISIONS.md` so an accepted outcome is findable. The criterion is met
as of revision 2: `RFC-SERIES-MAP.md` §3 gives this document the wire-contract area it owns and §2
records that it is one of that map's documents and not one of its four, and its row in
`docs/bible/DECISIONS.md` registers it as `Proposed`. Acceptance is the reviewer's act and is
requested in the pull request that carries this change, so the status stays `Proposed` here until
that acceptance lands and the registration records a proposal rather than an accepted outcome. The
criterion stays in this section because its reason outlives the gap it named: a record nobody can
find is not a record.

## 12. Verification list

Every claim above that a reviewer may want to re-run, with its evidence, in the tree at `63602fc`:

| Claim | Evidence |
| --- | --- |
| `get_full_graph` is a stub, `#[allow(dead_code)]`, uncalled | `crates/architecture-application/src/application.rs:214-223`; 13 Tauri commands at `apps/desktop/src-tauri/src/lib.rs` when this list was measured — F9 deleted them on 2026-12-11 (`94b27a8`) and `apps/desktop/src-tauri/src/lib.rs:7-11@sha256:9cd65047a5adf20f` records it; no other caller |
| `get_warnings` returns an empty collection instead of failing | `application.rs:226-232` |
| The domain models resolution but nothing builds a graph | `edge.rs:87-98, 159, 179, 199`; `graph.rs:123-144`; `indexing_coordinator.rs:245-264`; `architecture-ir/src/` holds `identity.rs` and `lib.rs` only |
| No graph service is published | `proto/README.md:19-20, 54-58@sha256:f29e9661bf0fad9f`; `crates/architecture-transport-grpc/src/generated.rs:3-5@sha256:25600e9e25b423cc`; `proto/architecture/v1/` contains four files |
| No request carries a correlation identifier | search for `request_id`/idempotency across `proto/architecture/v1/` returns only the pagination comment at `proto/architecture/v1/workspace.proto:44@sha256:b0ed91b22268d6d5` |
| No request can name a revision | `snapshot_id` appears only at `indexing.proto:202, 323, 341, 367` (all response members) |
| `ErrorDetail` is defined and never constructed | `common.proto:57-70`; zero `ErrorDetail` construction sites under `crates/` and `apps/` |
| Failures arrive as status + `error-code`, with constant messages | `error_mapping.rs:7-16, 89-102`; RFC-001 §7.4 |
| `OrphanEndpoint` names edge and missing node, and cannot reach a client | `graph_repository.rs:158-163, 191-196`; `ports.rs:47`; `error.rs:32-34`; `error_mapping.rs:100` |
| Six error families, 23 variants, 8 emitted codes | §6.3 table; `error_mapping.rs:38-47` |
| Per-file decisions are computed and not retained | `snapshot.rs:14-36`; `indexing_coordinator.rs:208-242, 536-545, 612-627, 641` |
| Snapshot identity has four per-source fields including the path | `crates/architecture-ir/src/identity.rs:195-204`; `snapshot.rs:159` |
| The graph repository is in memory; persistence is Phase 7 scaffolding | `crates/architecture-infrastructure/src/graph/repositories/petgraph_repository.rs:54-60@sha256:7d127718ec1b81d6`; `crates/architecture-infrastructure/src/persistence.rs:1-4, 28, 38, 48, 57@sha256:3d6a389adba47938`; `crates/architecture-domain/src/architecture/snapshot.rs:178@sha256:ffb8cf910af47625` |
| Zero production gRPC clients (at `63602fc`) | `crates/architecture-transport-grpc/tests/support/mod.rs:776-778@sha256:240dce0e09c92ee2`; `src/lib/grpc/generated/` imported only by `generated.test.ts`; the last Tauri `invoke` was `src/lib/tauri/commands.ts` — **corrected 2026-12-11:** F9 deleted that file (`9445c73`) and F8 has since wired a production TypeScript client (`src/lib/grpc/client.ts:2@sha256:42fe4ff51b3df17e`), so this row is a measurement at `63602fc` and no longer describes the tree |

## 13. Closing statement

This document proposes one contract change and three decisions it inherits. It does not change a
`.proto` file, does not authorize `SL-1`, and does not settle the two questions that are not its
own — the refusal catalog (`Q-1`) and the identity scheme for a source that is not a file (§7.2,
RFC-002's). **Both are settled as of 2026-12-07:** `Q-1` in §10.1 and `Q-2` in §10.2, the second by
the owner of RFC-002 that §7.3 routed it to.

Its testable claim is narrow: six consumer scenarios need no new engine capability, and the contract
does not expose them. If a reviewer can find a seventh, §3's principle says it belongs here; if a
reviewer can find one of the six that *does* need new engine capability, the row is wrong and should
be removed rather than defended.
