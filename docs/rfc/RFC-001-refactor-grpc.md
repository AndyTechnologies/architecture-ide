# RFC-001 — Refactor the Tauri backend into layered crates with a gRPC transport

**Status: Proposed. This document does not authorize implementation.** It records
a design review of the code at two refs, states the corrections that were decided,
and defines the target architecture, contracts and phase gates that a later,
separately authorised change would follow.

## 1. Metadata

| Field | Value |
| --- | --- |
| Document | RFC-001, revision 2 (reconciled) |
| Status | Proposed — no implementation is approved by this document |
| Refactor baseline | `main` = `origin/main` = `33bb4eb`, **Phase 1 merged** |
| Refactor branch | `refactor/layered-grpc`, created from `33bb4eb`, in sync with `origin/main` |
| Merged to `main`? | **Yes.** Phase 1 landed on `main` as `0490972`, `ce2dee7`, `b733367`, `7a0203f`, `33bb4eb` (the same five changes replayed from the old branch tip) |
| Worktree state at audit | Tracked files clean; the only untracked paths are the F0.2 deliverables (`docs/rfc/`, `odd/tasks/refactor-grpc-and-layering.md`) |
| Code volume, current `main` `33bb4eb` | 8 842 Rust lines, 119 real `#[test]` (120 textual `#[test]` occurrences, one inside a string literal at `walker_tests.rs:24`) |
| Code volume, pre-Phase-1 `main` `131bb81` (historical) | 3 295 Rust lines, 17 `#[test]` |
| Measurement identity | Rust content is byte-identical between old branch tip `59be556` and current `main` `33bb4eb`; `git diff 59be556..33bb4eb` touches only `.engram/*`, `README.md` and `docs/ENGRAM.md` |
| Code volume, frontend | exactly one `invoke` (`src/lib/tauri/commands.ts:31-34`), zero `listen` |
| Decision owner | architecture-ide maintainers; four decisions already taken by the user (corrections D1–D3, P1 and the F0.2 authorization) |
| Related documents | `docs/rfc/f0.2/*` (eight supporting studies), ADR-030 … ADR-034 (the five F0.2 ADR files), `odd/tasks/refactor-grpc-and-layering.md` |

## 2. Baseline and scope

### 2.1 Reconciliation table

| Property | Pre-Phase-1 `main` `131bb81` (historical) | Current `main` `33bb4eb` (refactor base) |
| --- | --- | --- |
| Rust lines | 3 295 | 8 842 |
| `infrastructure/mod.rs` | 347 | 2 116, plus 4 test files (902 / 549 / 444 / 254) |
| `application/mod.rs` | 226, **0** `crate::infrastructure` code references (one doc-comment mention at line 5) | 523, **8** `crate::infrastructure` references (28, 40, 44, 68, 69, 245, 259, 263) |
| Tauri commands | 1 (`calculate_statistics`) | 13 |
| `tauri::ipc::Channel` | 0 | 3 (`commands/mod.rs:8` import, `infrastructure/mod.rs:1753` field, `:1772` parameter) |
| `error.rs` and RON | no `ron` import or variant | `ron` imports at 1–2, variants at 21 and 23, IPC mapping at 83–84 |
| `#[test]` | 17 | 120 textual occurrences / 119 real |
| `models/mod.rs` | 87 | 604 |
| `domain/architecture/*` | present, same layout and `BTreeMap` graph | present, identifiers 379, snapshot 468, warnings 442, graph 265, node 333, session 249, edge 197 |
| `tauri` in `infrastructure` | no | yes (`tauri::ipc::Channel` in the dead `SessionManager`) |
| Fixtures | `tests/fixtures/` with 11 trees, no Rust consumer | same |

Current `main` is the measurement of record. The old branch tip `59be556` had the
identical Rust content, so every line number, test count and line count in this
RFC applies to `33bb4eb` unchanged.

### 2.2 Why layer names are not evidence

Pre-Phase-1 `main` and current `main` both contain `domain/`, `application/`,
`infrastructure/`, `models/` and `commands/`, and both model
`ArchitectureGraph` as a concrete value with a `BTreeMap` node/edge store and
rebuilt private adjacency. The directory layout is therefore **not** evidence
that the layering works. What differs is the number and direction of real
dependencies: on `131bb81` the application layer had no code reference to
infrastructure (the coordinator and services did not exist), while on `33bb4eb`
application hard-wires eight infrastructure call sites, infrastructure imports
`tauri`, and the graph service is a stub. That contrast is exactly why this RFC
documents *edges and call sites* instead of layer names.

### 2.3 Baseline history and the audit defect this revision corrects

RFC-001 v1 audited `main` at `131bb81` while the Phase 1 worktree was dirty, so its
numbers described a tree that existed in no commit. RFC-001 v2 audited the old
branch tip `59be556`. Neither audited the current `main` at `33bb4eb`. That gap is
now closed: Phase 1 was replayed onto `main` as `0490972` … `33bb4eb` without a
merge commit, the old branch tip is **not** an ancestor of `33bb4eb`, and the Rust
content is byte-identical between the two, so the measurements taken at `59be556`
remain valid for the refactor base. Numbers in this RFC were re-checked per ref
with `git show <ref>:<path>`; `131bb81` appears only as the pre-Phase-1
historical column. The reconciliation is recorded in
`docs/rfc/f0.2/BASELINE-AUDIT.md`, and every F0.2 document must state SHA, ref,
merged yes/no and worktree state.

### 2.4 Scope

In scope: crate boundaries and compilation edges, the graph contract, port
placement, error boundaries, the protobuf contract, the streaming protocol, the
local server security model, the frontend client layer, the phase plan and its
gates.

Out of scope: any code change, any crate creation, any `Cargo.toml` edit, any
`.proto` file, any new product UI, any persistence choice, any crate version, any
Petgraph dependency, and any commit or push. The compatibility spike of
`GRPC-WEB-COMPATIBILITY.md` runs in the OS temp directory outside this repository.

## 3. Current state per layer

| Layer | What it is today (current `main` `33bb4eb`) | Evidence |
| --- | --- | --- |
| domain | 2 855 lines. Identities, snapshot, warnings, node/edge/session models, one concrete `ArchitectureGraph` with `BTreeMap` stores and rebuilt adjacency, one trait (`ManifestAdapter`). | `domain/architecture/graph.rs:11-29` (nodes 22, edges 24, adjacency 25/28, rebuild 198); `domain/project/mod.rs:242` |
| models | 604 lines of DTOs derived from domain types, including `StatisticsSummaryDTO`. | `models/mod.rs` |
| application | 523 lines. `AppState` at 22–30, `new()` at 38–56, five lock unwraps (77, 99, 107, 113, 122), graph service stub at 179 whose calls return "not implemented yet" at 190 and 201. Eight infrastructure call sites. | `application/mod.rs` |
| infrastructure | 2 116 lines in one file partitioned by eight inline `pub mod` blocks, each opened with `use super::*` (20, 60, 198, 217, 324, 408, 863, 1824). Submodules: filesystem 19, ignore 59, hashing 197, config 216, persistence 323, manifest 407, walker 862, indexing_coordinator 1162, workspace_discovery 1823. Test modules declared at 2109–2116. | `infrastructure/mod.rs` |
| transport | **Does not exist.** Business operations are reachable only as 13 Tauri commands; `generate_handler!` registers all 13. | `commands/mod.rs`, `lib.rs:31` |
| desktop host | `lib.rs` installs `AppState` with `.manage()` and registers the handler list. Capabilities: windows `[main]`, permissions `core:default`. | `lib.rs`, `src-tauri/capabilities/*.json` |
| error | One `AppError` enum mixing IPC concerns with `io` and RON, plus `AppErrorIpc` for serialisation. | `error.rs:1-2, 21, 23, 83-84` |
| frontend | One typed wrapper around one `invoke`; no streaming consumer at all. | `src/lib/tauri/commands.ts:31-34` |

## 4. Findings

Severity: **Critical** (blocks the target architecture), **High** (must be fixed
in the named phase), **Medium** (creates debt or hides defects), **Low**
(hygiene). Evidence cites the code location; the measured tree is the Rust
content of current `main` `33bb4eb`, byte-identical to the old branch tip
`59be556`.

| ID | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| H1 | High | Application hard-wires infrastructure at eight call sites, so "application over contracts" is not true today and cannot be tested against a second backend. | `application/mod.rs:28, 40, 44, 68, 69, 245, 259, 263` |
| H2 | High | Infrastructure imports Tauri, so the core depends on the desktop shell. | `infrastructure/mod.rs:1753, 1772`; `commands/mod.rs:8` |
| H3 | Critical | One 2 116-line infrastructure file with eight `use super::*` glob imports; modules cannot be compiled or reviewed in isolation. | `infrastructure/mod.rs:20, 60, 198, 217, 324, 408, 863, 1824` |
| H4 | High | 22 lock unwraps: 17 in infrastructure (1379, 1398, 1406, 1413, 1420, 1436, 1437, 1443, 1453, 1463, 1479, 1493, 1682, 1699, 1715, 1778, 1792) and 5 in application (77, 99, 107, 113, 122). Poisoning panics with `panic = "abort"`. | as listed |
| H5 | Medium | One process-global Rayon pool (`static GLOBAL_THREAD_POOL`, 1180–1186) referenced through a static at 1342 and asserted by identity in a test; it cannot be injected or scoped per session. | `infrastructure/mod.rs:1180-1186, 1342`; `indexing_coordinator_tests.rs:189` |
| H6 | Medium | A dead Tauri-typed `SessionManager` (field 1753, parameter 1772) plus a `std::thread::spawn` at 1787 survives only because tests inspect it. | `infrastructure/mod.rs:1750-1795` |
| H7 | Medium | Four `pub(crate)` functions exist for sibling tests reached through `super::super`, so visibility was widened for testability rather than designed. | `infrastructure/mod.rs:1214, 1251, 1300, 1676`; `indexing_coordinator_tests.rs:770, 791, 845` |
| H8 | High | No transport crate and no in-process service boundary: every business operation is bound to Tauri's IPC, so no non-Tauri consumer can exist and no end-to-end transport test is possible. | 13 commands in `commands/mod.rs`, `lib.rs:31` |
| H9 | Medium | The frontend has no streaming consumer (`0` `listen`) while the backend declares Tauri channel fields, so progress reporting is unexercised end to end. | `commands.ts:31-34`; `infrastructure/mod.rs:1753` |
| H10 | Medium | One error enum carries `io` and RON into the IPC boundary; there is no per-layer error type and no sanitisation point. | `error.rs:1-2, 21, 23, 83-84` |
| H11 | High | `graph_service` is a stub: three functions that return "not implemented yet", with no consumer and no behaviour to migrate. | `application/mod.rs:179-207`, errors at 190 and 201 |
| H12 | Medium | `ArchitectureGraph` is the only graph representation and is materialised for every read; nothing can operate on a graph without building the value object. | `graph.rs:11-29`, rebuild at 198 |
| H13 | Medium | Single crate, no root `Cargo.toml`, no `crates/`, no `rust-toolchain.toml`: the desktop dependency set is compiled for every test, and no dependency direction can be enforced. | repository root; `src-tauri/Cargo.toml` |
| H14 | Low | **RESOLVED.** Dead dependencies (`walkdir`, `num_cpus`, `once_cell`) were pruned in Phase 1; every remaining dependency in `src-tauri/Cargo.toml` has at least one use site. | `src-tauri/Cargo.toml` |
| H15 | Medium | No CI: no workflow file exists, so no gate in this RFC is enforced automatically. | repository root |
| H16 | Low | 11 fixture trees under `tests/fixtures/` (from commit `3917004`) have no Rust consumer. | `tests/fixtures/` |
| H17 | Low | CSP `connect-src` covers only `ipc:` and `http://ipc.localhost`; a loopback transport would be blocked by the WebView. `csp` and `devCsp` are separate objects. | `tauri.conf.json:21-30`, `31-41` |
| H18 | Medium | `panic = "abort"` in the release profile plus 22 unwrap sites means a poisoned lock terminates the process; any panic-recovery policy is deferred. | `src-tauri/Cargo.toml`; H4 |
| H19 | Low | The only trait in the crate is `ManifestAdapter`; there is no graph repository contract, so storage choice is not polymorphic. | `domain/project/mod.rs:242` |
| H20 | Medium | Tests live in sibling modules welded to private internals (test modules at 2109–2116) and no suite runs one contract against two backends. | `infrastructure/mod.rs:2109-2116` |
| H21 | Low | Documentation drift: the Phase 1 document still names `main` as the feature branch although the work was done on a branch whose content was later replayed onto `main`, and two RFC revisions audited different trees. | `odd/tasks/phase-01-workspace-discovery.md`; §2.3 |

## 5. Corrections (decided)

These are decisions, not options.

### D1 — Compilation edges are a table

Compilation edges are documented as a table with one row per crate. Request flow
and the compilation graph are distinct concerns and are never drawn as one
inverted arrow chain.

### D2 — The graph is a value object; the repository is the only polymorphic graph contract

`ArchitectureGraph` stays immutable in `architecture-domain`. The only polymorphic
trait over the graph is `ArchitectureGraphRepository`; there is **no trait for the
graph itself**. Justification (required in ADR-030, graph abstraction): the graph is serialised,
ordered by construction, and consumed as a whole by the snapshot path; every
polymorphic requirement observed in the code is a requirement to swap the storage
engine, not the graph algebra. A graph trait would add a vtable to the hot
snapshot path and a second source of truth for invariants without a consumer.

### D2b — Hybrid B

The repository is the graph engine and mutates by domain IDs. `ArchitectureGraph`
survives only as the canonical snapshot/transfer type. Bulk ingestion goes through
`replace_with(handle, GraphBatch)` so a backend builds its own indices without a
`BTreeMap` round trip.

**Amended 2026-12-06 by DR-003** (RFC-002 §14.2 CF-03 / §14.3; log entry L7). The
word "canonical" is not applied to `ArchitectureGraph` as *authority*. The amended
sentence is: *the IR is the single canonical source of information, and
`ArchitectureGraph` is a canonical **encoding** derived from that IR, used for
snapshot and transfer — never the source of truth.* The original wording is kept
above so the rewording is auditable; hybrid B, mutation by domain ID and the
`replace_with` bulk path are unchanged.

### D3 — `calculate_statistics` is scaffolding, not product API

No `StatisticsService` RPC is created (rejected). The command stays Tauri-only
until F9, then is deleted together with `StatisticsDemo` and its 26 frontend
tests. End-to-end transport validation uses real use cases instead:
`OpenWorkspace` on a temp directory, `StartIndexing` on a fixture and
`WatchIndexingSession`.

### D4 — Frontend scope is the gRPC client layer and streaming only

No new product UI. UI work is Phase 5 roadmap debt.

### D5 — Lock unwraps are eliminated, not contained

The primary fix for the 22 lock unwraps is elimination with typed poison errors,
not `catch_unwind`. `panic = "abort"` stays for now and is documented as deferred
to F11.

### D6 — One listener serves both transports (verified)

Serving gRPC-Web over HTTP/1.1 and native gRPC over HTTP/2 from one listener was a
hypothesis in revision 2; the F0.2 spike executed it and observed one process, one
socket and one port answering both transports in the same run, distinguished by
content type, with no proxy and no second port
(`docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md` §5). The two-listener design is
therefore **not needed**; it stays documented as a fallback (two listeners over
the same service implementations, each enforcing the same token, Origin, Host and
CORS rules) in case a later stack regresses the result.

Two flags are **mandatory** and each was proven by removing it
(`GRPC-WEB-COMPATIBILITY.md` §5 caveats 1–2):

- `accept_http1(true)` — without it the same binary served native HTTP/2 but the
  HTTP/1.1 gRPC-Web request failed at the protocol level.
- a `CorsLayer` outside `tonic_web::GrpcWebLayer` — without it preflight returned
  `400 Bad Request` and every WebView `fetch` failed with a load error.

No listener is configured in this phase, and nothing in the spike was copied into
the repository.

### D7 — CSP for the loopback transport

`connect-src http://127.0.0.1:*` (CSP3 port wildcard, loopback only) is added to
**both** `csp` and `devCsp`. Runtime CSP mutation is considered only if Tauri v2
exposes it, and must be verified first. CSP is a WebView restriction, not
authentication.

### D10 — No crate versions in this phase

No version is pinned. A verified compatibility matrix is required (`tonic`,
`tonic-prost`, `tonic-prost-build`, `tonic-web`, `prost`, `protoc`, the TypeScript
gRPC-Web generator, MSRV) with a source per row. Per-platform WebView support is
marked VERIFIED or NOT VERIFIED; only Linux/WebKitGTK, Node/undici and jsdom/XHR
are locally verifiable.

### D11 — Explicit dual-channel window

The 13 Tauri commands are deprecated during F5–F8. F9 adds a build-failing static
gate. Two business RPC channels never coexist in a released build.

### D12 — Error boundaries and the transport's dependency set

`DomainError` contains no `ron`, `io`, `tonic` or `prost`.
`InfrastructureError` carries `io`, `ron` and filesystem detail.
`ApplicationError` translates; `models` exposes a sanitised `ErrorDto`; transport
maps to `tonic::Status` plus an ASCII error-code metadata entry. Because transport
depends on application and models only, application must return `models` types at
its boundary.

### P1 — Port placement

Domain holds business contracts (`ArchitectureGraphRepository`,
`ManifestAdapter`/`ManifestRegistry`). `architecture-application::ports` holds the
technical capabilities (`FileWalker`, `Hasher`, `ConfigStore`, `TaskExecutor`,
`SessionStore`). Consequence: infrastructure depends on application, which removes
the static Rayon pool without application depending on `rayon`.

**Superseded in part on 2026-12-06 by DR-002** (RFC-002 §14.2 CF-02 / §14.3; log
entry L7). C6 is adopted: `ManifestAdapter` and `ManifestRegistry` are **not**
Domain business contracts. Domain keeps only the pure models of projects,
packages and manifests; the discovery and interpretation port is defined in
`architecture-application::ports` and split into smaller capabilities — manifest
pattern and capability declaration, project detection, package reading, dependency
reading — with concrete implementations in `architecture-infrastructure`. The rest
of P1 stands unchanged: `ArchitectureGraphRepository` is still a Domain business
contract, the technical ports stay in `architecture-application::ports`, and
infrastructure depends on application. The original wording is kept above so the
supersession is auditable.

## 6. Target architecture

### 6.1 Crates and line budgets

Budgets are the current line counts, so F1 is measured against observable
numbers rather than estimates.

| Crate | Source | Budget | Notes |
| --- | --- | --- | --- |
| `architecture-ir` (`NEW`, 2026-12-06) | moved out of `src-tauri/src/domain/architecture/identifiers.rs` (379 lines) | 0 today | **Added 2026-12-06 (DR-004, log entry L8):** born in F1 slice 1.2 alongside `architecture-domain` because the identity derivation moves there; crates `serde`, `blake3`, `hex`, `thiserror`; no workspace dependency |
| `architecture-domain` | `src-tauri/src/domain/` | 2 855 | Plus `DomainError`; no `ron`, no `io` in the error type. **Amended 2026-12-06 (DR-004, log entry L8):** third-party crates reduce to `serde` with `derive`; `blake3`, `hex` and `chrono` leave (`chrono` replaced by `Timestamp(u64)`), and the identity derivation goes to `architecture-ir`. **Amended 2026-12-06 (DR-005, log entry L9):** the four `serde_json` sites (`node.rs:221`, `session.rs:104`, `warnings.rs:142, 237`) become the typed `MetadataMap`/`MetadataValue` model with `METADATA_SCHEMA_VERSION` (RFC-002 §8.12), so `serde_json` is **0** in this crate and its third-party crates are `serde` alone |
| `architecture-models` | `src-tauri/src/models/` | 604 | DTOs and the sanitised `ErrorDto` |
| `architecture-application` | `src-tauri/src/application/` | 523 | Plus `ports/`; no infrastructure reference |
| `architecture-infrastructure` | `src-tauri/src/infrastructure/` | 4 265 (2 116 production + 2 149 tests) | Split into eight files, explicit imports |
| `architecture-transport-grpc` | new | 0 today | Depends on application + models only |
| `apps/desktop` | `commands/` 275 + `error.rs` 97 + `core/` 146 + `lib.rs` 71 + `main.rs` 6 | 595 | Only place `tauri` appears |

### 6.2 Compilation edge table (authoritative)

| Crate | Depends on | Forbidden |
| --- | --- | --- |
| `architecture-ir` **NEW** | *(no workspace crate; `serde`, `blake3`, `hex`, `thiserror`)* — added 2026-12-06 by DR-004: `blake3` and `hex` arrive from `architecture-domain`, no crate is added to the workspace | domain, models, application, infrastructure, transport, desktop, `tauri`, `petgraph`, `tonic`, `prost`, `rayon`, `ron`, any parser or rule engine |
| `architecture-domain` | — (no workspace crate) | infrastructure, application, models, transport, desktop, `tauri`, `petgraph`, `prost`, `tonic`, `rayon`, `ron`. **Amended 2026-12-06 (DR-004, log entry L8):** the only third-party crate permitted is `serde` with `derive`; `blake3`, `hex`, `chrono` and `serde_json` are not. **Amended 2026-12-06 (DR-005, log entry L9):** `serde_json` is not merely forbidden but **absent** — its four Domain sites (`node.rs:221` `NodeAttributes.extra`, `session.rs:104` `language_config`, `warnings.rs:142` `AnalysisWarning.context`, `warnings.rs:237` `with_context`) are replaced by `MetadataMap` over `BTreeMap<String, MetadataValue>` with a `METADATA_SCHEMA_VERSION` (RFC-002 §8.12), so this row is reached by removing uses rather than by leaving broken imports; JSON conversion belongs to `architecture-models` |
| `architecture-models` | domain; `serde_json` for the domain-metadata conversion boundary (DR-005, log entry L9) | infrastructure, application |
| `architecture-application` | domain, models | infrastructure, transport, `tauri`, `petgraph`, `tonic`, `prost`, `rayon` |
| `architecture-infrastructure` | domain, application | transport, `tauri` |
| `architecture-transport-grpc` | application, models | infrastructure, domain, `tauri` |
| `apps/desktop` | all five above, **plus `architecture-ir` (six crates, 2026-12-06)** | — |

`architecture-ir` (RFC-002 §7.2) is not a row of this table: RFC-002 adds it as a
leaf consumed by `architecture-models`, `architecture-application` and
`architecture-infrastructure`, and `architecture-domain` gains **no** edge to it
(DR-001, option O2, answered NO, 2026-12-06; RFC-002 §14.3, log entry L7). The
`architecture-domain` row above is therefore unchanged: domain depends on no
workspace crate.

**Superseded in part on 2026-12-06 by DR-004** (RFC-002 §7.2 / §14.3; log entry
L8). The paragraph above is kept so the change is auditable: `architecture-ir`
**is** now a row of this table and is created in F1, because the identity
derivation moves into it (`NodeId::from_canonical_identity`,
`EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content`).
What does **not** change is the leaf property and the edge set: the IR still has
no workspace dependency and `architecture-domain` still gains no edge to it, so
the two crates stay mutually independent. Domain's third-party budget is the
strict one — `serde` with `derive` only, as a recorded exception — and the
derivation functions take the IR's own canonical input structs, built by the
Application mapper.

**Superseded in part again on 2026-12-06 by DR-005** (log entry L9). Domain's
`serde`-only budget is now reachable in code and not only in policy: the four
`serde_json` sites become the domain-owned `MetadataMap` — a `BTreeMap<String,
MetadataValue>` over a closed enum (`String`, `Int`, `Float`, `Bool`, `List`,
`Nested`, explicit `Null`) with finite floats only and a
`METADATA_SCHEMA_VERSION` constant — and the `serde_json` conversion moves to
`architecture-models`, which already depends on Domain. `BTreeMap` ordering is
what satisfies the determinism contract; the crate and the non-deterministic
`HashMap` ordering therefore leave together. No workspace crate is added, and
transport still never sees domain metadata directly.

Verification:

```text
cargo tree -p architecture-application --depth 1 -e normal     # no architecture-infrastructure
cargo tree -p architecture-transport-grpc --depth 1 -e normal  # no infrastructure, no domain
grep -rn architecture_infrastructure crates/architecture-application   # empty
cargo tree -p architecture-domain -i tauri                     # empty
cargo tree -p architecture-domain --depth 1 -e normal          # only serde (DR-004, 2026-12-06)
cargo tree -p architecture-ir --depth 1 -e normal              # only serde, blake3, hex, thiserror
```

### 6.3 Graph contract

`ArchitectureGraphRepository: Send + Sync` with lifecycle `create(ws)`,
`open(handle)`, `drop_graph(handle)`, `list(ws)` returning an opaque `GraphHandle`;
mutation by domain ID `upsert_node`, `remove_node` (returning the removed
`EdgeId`s), `insert_edge`, `remove_edge`; owned-value reads `node`, `edge`,
`outgoing`, `incoming`, `edges_of_kind`, `counts`; bulk
`replace_with(handle, GraphBatch) -> GraphDiff`; integrity/projection `verify`,
`snapshot -> ArchitectureGraph`, `projection`. The full contract, the seven
resolved questions and the equivalence strategy are in
`docs/rfc/f0.2/GRAPH-REPOSITORY-DESIGN.md`.

### 6.4 Composition root (sketch, not code)

The desktop host is the composition root. It reads RON configuration to choose the
repository backend, builds the pool once and injects it, then wires services.

```text
// Illustrative sketch. Not compiled, not part of any crate in this phase.
config        = ProjectConfig::load(root)            // existing RON config surface
pool          = TaskExecutor::new(bounded_threads)   // injected, not a static
backend       = match config.graph_backend {
                    GraphBackend::Legacy   => Arc::new(LegacyGraphRepository::new()),
                    GraphBackend::Petgraph => Arc::new(PetgraphGraphRepository::new()),
                }
registry      = ManifestRegistry::new()              // application port (DR-002)
walker        = FileWalker::new(pool.clone())        // application port
hasher        = Hasher::blake3()                     // application port
app           = Application::new(backend, registry, walker, hasher, config_store)
services      = TransportServices::from(app)         // transport depends on app + models
listener      = bind_loopback(port = 0)              // OS-assigned ephemeral port
token         = process_token()                      // CSPRNG, per process
host.publish_endpoint(listener.addr(), token)        // to the WebView, not a business command
```

Requirements this sketch encodes, and nothing more: selecting the backend from
RON configuration, injecting the Rayon pool instead of a global, binding loopback
on an ephemeral port, and publishing the endpoint to the WebView outside the
business command surface.

## 7. Protobuf contract

### 7.1 File layout

```text
proto/
  architecture/v1/
    common.proto        # ErrorCode enum, ErrorDetail, PageRequest/PageResponse
    workspace.proto     # WorkspaceService
    config.proto        # ConfigService
    indexing.proto      # IndexingService, WatchIndexingSession
    graph.proto         # GraphService — deferred beyond F6, NOT generated in F5
```

Rules: one package (`architecture.v1`), one service per file, generated code is
checked for staleness by a gate (S11 level C), and `graph.proto` is not added
until F2/F3 stabilise and F4 produces real use cases.

### 7.2 Services and RPCs

| Service | RPC | Request → Response | Notes |
| --- | --- | --- | --- |
| `WorkspaceService` | `OpenWorkspace` | root path → workspace DTO | canonicalises and de-duplicates |
| | `CloseWorkspace` | workspace id → empty | idempotent |
| | `ListWorkspaces` | empty → repeated workspace DTO | deterministic order |
| `ConfigService` | `GetGlobalConfig` | empty → global config DTO | defaults when absent |
| | `SaveGlobalConfig` | config DTO → empty | validation errors → `INVALID_ARGUMENT` |
| | `GetProjectConfig` | workspace id → project config DTO | RON-backed |
| | `SaveProjectConfig` | workspace id + config DTO → empty | RON-backed |
| `IndexingService` | `StartIndexing` | workspace id + config → session DTO | rejects a second non-terminal session |
| | `GetIndexingSession` | session id → session DTO | `NOT_FOUND` when unknown |
| | `ListIndexingSessions` | workspace id → repeated session DTO | terminal and active |
| | `CancelIndexing` | session id → empty | only path that fires the cancellation token |
| | `RetryIndexing` | session id → new session DTO | new session, never continuation |
| | `WatchIndexingSession` | session id + `from_sequence` → stream of `IndexingEvent` | server streaming only |
| `GraphService` | *(deferred)* | — | not in F6; gated on F2/F3 + F4 |

`calculate_statistics` gets no RPC (D3). No client-streaming and no
bidirectional-streaming RPC is a requirement anywhere in this contract.

### 7.3 `WatchIndexingSession` sketch

```text
// Illustrative sketch. Not a .proto file and not generated in this phase.
rpc WatchIndexingSession(WatchIndexingRequest) returns (stream IndexingEvent);

message WatchIndexingRequest {
  string session_id  = 1;
  uint64 from_sequence = 2;   // 0 = "no sequence": current snapshot
}

message IndexingEvent {
  uint64          sequence = 1;   // starts at 1, strictly increasing, gap-free
  oneof payload {
    SessionSnapshot snapshot = 2; // full, idempotent state
    SessionDelta    delta    = 3; // incremental change
  }
}
```

### 7.4 Error mapping

| Application error | gRPC status | ASCII error-code metadata |
| --- | --- | --- |
| validation failure (bad root, empty id, bad range) | `INVALID_ARGUMENT` | `invalid_argument` |
| unknown workspace/session/handle | `NOT_FOUND` | `not_found` |
| duplicate open, terminal state overwrite, second active session | `FAILED_PRECONDITION` | `failed_precondition` |
| cooperative cancellation observed | `CANCELLED` | `cancelled` |
| deadline exceeded | `DEADLINE_EXCEEDED` | `deadline_exceeded` |
| lagged subscriber that still will not drain, queue saturation | `RESOURCE_EXHAUSTED` | `resource_exhausted` |
| server shutting down or not ready | `UNAVAILABLE` | `unavailable` |
| auth token missing/invalid | `UNAUTHENTICATED` | `unauthenticated` |
| disallowed Origin/Host | `PERMISSION_DENIED` | `permission_denied` |
| unexpected internal failure | `INTERNAL` | `internal` |

The status is the coarse channel; the metadata code is the stable machine-readable
discriminator the frontend switches on. Detail messages are sanitised (see
`ERROR-BOUNDARIES.md`) and never carry filesystem paths, RON text or
backtraces.

## 8. Local server security

| Control | Decision | Notes |
| --- | --- | --- |
| Bind address | `127.0.0.1` only | never `0.0.0.0`, never a public interface |
| Port | OS-assigned ephemeral | no fixed port in config |
| Auth token | per-process CSPRNG token, constant-time comparison | injected into the WebView, not a user secret |
| Origin allowlist | per platform (`tauri://localhost`, `http://tauri.localhost`, dev origin) | rejects other origins |
| Host header | strict validation against the bound address | blocks DNS rebinding |
| CORS | explicit origin echo, no `*` | not an authentication mechanism |
| CSP | `connect-src http://127.0.0.1:*` in `csp` **and** `devCsp` | WebView restriction, not auth |
| Limits | max message size, max concurrent connections, max streams per session | protects the loopback process from a local flood |
| Errors | sanitised `ErrorDto` only | no path/RON/backtrace leakage |
| Shutdown | token invalidated, listener closed, in-flight streams drained | reconnect after shutdown fails |

The injected bootstrap token is **not** a security control on its own: any local
process that can read the endpoint and token from the WebView can speak the
protocol. The controls above limit the attack surface to the local user and the
app's own WebView; they do not authenticate the user. The full threat model is in
`docs/rfc/f0.2/LOCAL-SERVER-SECURITY.md`.

## 9. Bootstrap and lifecycle

1. Host starts before the window is created; no business surface is exposed until
   the listener is bound.
2. Host reads configuration (repository backend, limits), builds the bounded
   executor and injects it.
3. Host binds `127.0.0.1:0`, learns the assigned port, generates the process
   token.
4. Host publishes `endpoint` and `token` to the WebView through host-owned
   plumbing (initialisation script or host-only command). Publishing is not a
   business command and is not part of any service in §7.2.
5. Window loads; the frontend builds one client per endpoint and keeps
   `lastSeenSeq` per session.
6. On window close or app exit: mark shutting down, cancel nothing implicitly,
   invalidate the token, close the listener, drain streams with a deadline.
7. Restart generates a new token and a new port; stale clients fail with
   `UNAVAILABLE`/`UNAUTHENTICATED` and reconnect only through a fresh endpoint.

## 10. Frontend client layout (D4 limit)

```text
src/lib/grpc/
  client.ts        # endpoint + token transport, one interceptor chain
  workspace.ts     # WorkspaceService wrappers
  config.ts        # ConfigService wrappers
  indexing.ts      # IndexingService unary + WatchIndexingSession stream
  errors.ts        # status + error-code metadata → typed app error
  types.ts         # generated message types re-exported, no hand-written DTOs
```

Rules: components never import the generated client directly; every stream
consumer tracks `lastSeenSeq`, discards non-increasing sequences and reconnects
from `lastSeenSeq + 1`; the UI is not extended beyond what the existing screens
need. `StatisticsDemo` stays on Tauri IPC until F9 removes it.

## 11. Phase plan and gates

| Phase | Content | Gate |
| --- | --- | --- |
| F0.2 | Nine documents plus ADR-030…034 (the five F0.2 ADR files); no code | documents internally consistent; no repository change beyond `odd/`, `docs/rfc/`, `docs/bible/decisions/` |
| F1 | Workspace, seven slices (1.1 root manifest + toolchain + five empty crates; 1.2 domain 2 855 + `DomainError`; 1.3 models 604; 1.4 infrastructure eight files, zero `use super::*`; 1.5 remove dead `SessionManager`, resolve four test-welded `pub(crate)`; 1.6 application 523; 1.7 `apps/desktop`) | workspace `cargo check`; `cargo test` 119 green; `clippy --all-targets -D warnings`; `fmt --check`; zero `use super::*`; empty `cargo tree -p architecture-domain -i tauri`; explicit review of any widened `pub` |
| F2 | Domain contracts + Legacy repository | level A contract suite green on Legacy |
| F3 | Petgraph repository + shared suite + equivalence | level A green on both; permutation test byte-identical |
| F4 | Application over contracts with DI | no infrastructure reference; both repositories injectable |
| F5 | Protobuf + codegen | generated code compiles; no version without a matrix entry |
| F6 | gRPC server + security for Workspace, Config, Indexing (`WatchIndexingSession` included; **no** GraphService) | level B green; mandatory streaming tests pass; the single-listener proof is **already available** (`GRPC-WEB-COMPATIBILITY.md` §5), so F6 does **not** re-derive it — F6 must still prove auth, limits and ordered shutdown inside the product |
| F7 | Tauri host + bootstrap | app boots, publishes endpoint, no business command needed |
| F8 | Frontend gRPC-Web client | unary + streaming from the real UI layer |
| F9 | Retire business IPC | static gate: no business `#[tauri::command]`, no business `invoke`; `StatisticsDemo` deleted with its 26 tests |
| F10 | Docs, ADRs, report | docs match code |
| F11 | Hardening (panic policy, limits) | poison errors covered; panic policy decided with evidence |
| F12 | Final verification | all level C gates fail the build when violated |

Parallelization: F1 sequential; F2/F3 and F5 independent as two writers; F4 after
F2; F6 onward sequential except F11.

**F1 amendment 2026-12-06 (DR-004, log entry L8).** The F1 row above is
superseded in two places.

1. **F1 creates six crates, not five.** `architecture-ir` is born in the same
   slice as `architecture-domain` (1.2), because the identity derivation moves
   into it; it is therefore **not** an empty crate. It has two real consumers
   today — `architecture-application` and `architecture-infrastructure` — plus a
   conditional third, `architecture-models`, if a DTO exposes an IR fact. The
   slice list stays at seven slices, with 1.1 creating the crates that have no
   code yet and 1.2 creating the two that do: 1.1 root manifest + toolchain +
   the empty crates; 1.2 `architecture-domain` 2 855 lines with `DomainError`
   **and** `architecture-ir` with the moved identity module (`blake3`, `hex`,
   the four derivation functions, the IR's own canonical input structs); 1.3
   models 604; 1.4 infrastructure eight files with zero `use super::*`; 1.5
   remove the dead `SessionManager` and resolve the four test-welded
   `pub(crate)` functions; 1.6 application 523; 1.7 `apps/desktop`.
2. **The gate gains two crate-budget checks** and keeps every existing one:
   `cargo tree -p architecture-domain --depth 1 -e normal` listing `serde` alone
   (no `blake3`, no `hex`, no `chrono`, no `serde_json`) and
   `cargo tree -p architecture-ir --depth 1 -e normal` listing no more than
   `serde`, `blake3`, `hex`, `thiserror` and no workspace crate. Workspace
   `cargo check`, `cargo test` with 119 green, `clippy --all-targets` deny
   warnings, `fmt --check`, zero `use super::*`, the empty
   `cargo tree -p architecture-domain -i tauri` and the review of any widened
   `pub` are unchanged.
3. **Slice 1.2 also replaces the four `serde_json` sites** (DR-005, log entry
   L9): `node.rs:221` (`NodeAttributes.extra`), `session.rs:104`
   (`language_config`), `warnings.rs:142` (`AnalysisWarning.context`) and
   `warnings.rs:237` (`with_context`) become the domain-owned `MetadataMap` of
   RFC-002 §8.12 — `BTreeMap<String, MetadataValue>`, closed enum, finite floats
   only, `METADATA_SCHEMA_VERSION`. The `serde_json` ↔ `MetadataValue`
   conversion is added in slice 1.3 (`architecture-models`), which is where the
   crate is allowed to remain. The gate item above therefore reads literally:
   `cargo tree -p architecture-domain --depth 1 -e normal` lists `serde` alone,
   and `serde_json` reaches the graph only through `architecture-models`.

## 12. Risks

| ID | Risk | Mitigation |
| --- | --- | --- |
| R1 | F1 is not mechanical: it changes visibility, test topology and dependency configuration, so 119 green tests are necessary but not sufficient. | F1 gate includes the diff review of widened `pub` and the test-topology rewrite. |
| R2 | The single-listener result could regress on a later `tonic`/`tonic-web` release. (The original risk — that one listener might not be achievable — was removed by the F0.2 spike: `GRPC-WEB-COMPATIBILITY.md` §5.) | The fallback remains documented: two listeners over the same services, each enforcing the identical token, Origin, Host and CORS rules. |
| R3 | `tonic`-family versions and the MSRV may conflict; the TypeScript gRPC-Web generator may not support the negotiated features. | D10 matrix with sources before F5; the observed rows are now recorded with a source per row and the single-listener result is verified (`GRPC-WEB-COMPATIBILITY.md` §4, §5), while the per-platform WebView rows remain NOT VERIFIED. |
| R4 | Per-platform WebView behaviour (macOS WKWebView, Windows WebView2) is not locally verifiable. | Mark NOT VERIFIED; CI on those platforms or manual evidence required before F8 sign-off. |
| R5 | Frontend `connect-src` needs a CSP3 port wildcard that older WebViews may not honour. | Verify WebView CSP support; fallback to a concrete port in CSP plus re-publish on restart. |
| R6 | Sequence/backpressure semantics are subtle; a wrong lagged path can silently drop progress. | Mandatory streaming tests including saturated buffer and non-draining observer. |
| R7 | Equivalence between Legacy and Petgraph can drift if only one backend is exercised by the suite. | One contract suite compiled against both; permutation test asserts byte-identical snapshots. |
| R8 | Retiring Tauri IPC too early breaks the shipped frontend. | D11 window: 13 commands deprecated F5–F8, gate only in F9. |
| R9 | `panic = "abort"` plus poisoned locks can terminate the app before F11. | D5: eliminate the 22 unwraps with typed poison errors first. |
| R10 | Documentation drift (H21) could invalidate this RFC again. | Every document states SHA, ref, merged yes/no, worktree state. |
| R11 | `protoc` is an external build requirement, not a vendored dependency: the build fails when it is missing, so CI, packaging and a fresh clone can break even though every crate resolves. | Install `protobuf-compiler` (or set `PROTOC`) in CI and packaging; record the version in the matrix; a vendored-`protoc` path is NOT VERIFIED (`GRPC-WEB-COMPATIBILITY.md` §6). |
| R12 | CORS is mistaken for a server-side rejection control. A foreign `Origin` is still served (`200`, only the allow header missing), so relying on the CORS layer would leave the loopback API open to any local client and to pages that ignore CORS. | Origin and Host must be an explicit server check returning `PERMISSION_DENIED` before dispatch (S7, ADR-034, local server lifecycle and security, checklist S-4/S-5); the CORS layer is only a browser-facing allowlist (`GRPC-WEB-COMPATIBILITY.md` §6). |

## 13. Governance

- No commits, no pushes, no rebase and no merge are performed under this RFC.
  Work happens on `refactor/layered-grpc` (currently in sync with `origin/main`
  at `33bb4eb`); `main` is not modified by F0.2.
- RDD (review-driven development) is **not enabled** for this phase.
- The four user decisions stand. The first is already satisfied: Phase 1 is on
  `main` and the refactor proceeds from `main`. The others: hybrid B; technical
  ports in Application; full F0.2 authorisation.
- No crate, no `Cargo.toml`, no `.proto`, no dependency and no version is created
  or changed by this document.
- Any future implementation must be separately authorised and must cite the
  `S#`/`D#` it implements.

## 14. Closing statement

Nothing in this RFC has been executed. No crate, manifest, protocol file,
dependency, version or source file was created, moved or modified while producing
it; the only repository changes are documents under `odd/tasks/`,
`docs/rfc/` and `docs/bible/decisions/`.
