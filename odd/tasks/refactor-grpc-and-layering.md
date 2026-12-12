# Refactor: gRPC transport and layered architecture

Feature: replace the Tauri-only business IPC with a gRPC transport and extract the
monolithic `src-tauri` crate into a workspace of layered crates.
Baseline: `main` = `origin/main` = `33bb4eb`, Phase 1 **merged**; refactor branch
`refactor/layered-grpc` (created from `33bb4eb`, in sync with `origin/main`).
Rust content is byte-identical to the old branch tip `59be556`, so every line
number and count below still holds.
State: F0.2 (architecture and transport design review) in progress. Documentation
only. **Nothing in this document is approved for implementation**, no crate exists,
no `Cargo.toml` was changed and nothing was committed or pushed by this phase.
Worktree: tracked files clean; the only untracked paths are the F0.2 deliverables.

## Specs

### S1 — Compilation edges and forbidden edges

The workspace is cut along five production crates plus a desktop host. The
compilation graph is a table, never an inverted arrow chain; request flow and
compilation edges are separate concerns (D1).

| Crate | May depend on | Must never depend on |
| --- | --- | --- |
| `architecture-domain` | (no workspace crate) | infrastructure, application, models, transport, desktop, `tauri`, `petgraph`, `prost`, `tonic`, `rayon`, `ron` |
| `architecture-models` | domain | infrastructure, application |
| `architecture-application` | domain, models | infrastructure, transport, `tauri`, `petgraph`, `tonic`, `prost`, `rayon` |
| `architecture-infrastructure` | domain, application | transport, `tauri` |
| `architecture-transport-grpc` | application, models | infrastructure, domain, `tauri` |
| `apps/desktop` (host) | all five above | — (this is the only place `tauri` may appear) |

`architecture-ir` (RFC-002 §7.2) is added by RFC-002 as a leaf consumed by
`architecture-models`, `architecture-application` and `architecture-infrastructure`.
`architecture-domain` gains **no** edge to it and keeps zero workspace dependencies
(DR-001, option O2, answered NO, 2026-12-06; log entry L7), so the domain row above
is unchanged.

Verification commands (exact, per crate):

```text
cargo tree -p architecture-application --depth 1 -e normal   # must not list architecture-infrastructure
cargo tree -p architecture-transport-grpc --depth 1 -e normal # must not list architecture-infrastructure nor architecture-domain
grep -rn architecture_infrastructure crates/architecture-application  # must be empty
cargo tree -p architecture-domain -i tauri                   # must be empty
```

Failing any of these is a build-level defect, not a review comment.

### S2 — Value object plus a single repository trait

`ArchitectureGraph` stays an immutable value object in `architecture-domain`
(current shape: `domain/architecture/graph.rs:11-29`, `nodes: BTreeMap` at 22,
`edges: BTreeMap` at 24, private serde-skipped adjacency at 25 and 28 rebuilt by
`rebuild_indices`, 198). It carries no behaviour that requires interior
mutability and no trait is introduced for the graph itself. The only polymorphic
business contract over the graph is `ArchitectureGraphRepository`. The ADR
(ADR-030) must justify the absence of a graph trait with repository evidence: the
graph is a serialised value with public deterministic ordering, and every
polymorphic need in the crate is over storage/engine choice, not over graph
algebra.

### S3 — The repository is the engine; `replace_with` is the bulk path

The repository owns the graph and mutates it by domain IDs
(`upsert_node`, `insert_edge`, `remove_node`, `remove_edge`), not by
`NodeIndex`/`EdgeIndex`. `replace_with(handle, GraphBatch) -> GraphDiff` lets a
backend build its own indices in one pass without a `BTreeMap` round trip.
`ArchitectureGraph` survives only as the canonical snapshot/transfer type
produced by `snapshot` — amended 2026-12-06 (DR-003): that type is a canonical
**encoding** derived from the canonical IR, used for snapshot and transfer, and is
never the source of truth. `index_mapping` is crate-private; `NodeIndex` and
`EdgeIndex` appear in no public signature and a CI gate greps for them outside
infrastructure.

### S4 — Port placement

Business contracts live in domain (`ArchitectureGraphRepository`,
`ManifestAdapter`/`ManifestRegistry` — `ManifestAdapter` is currently the only
trait in the crate, `domain/project/mod.rs:242`). Technical capabilities live in
`architecture-application::ports` (`FileWalker`, `Hasher`, `ConfigStore`,
`TaskExecutor`, `SessionStore`). Consequence (P1): infrastructure depends on
application, which removes the static Rayon pool without application depending on
`rayon`.

**Superseded in part on 2026-12-06 by DR-002** (RFC-002 §14.2 CF-02 / §14.3; log
entry L7). C6 is adopted: `ManifestAdapter` and `ManifestRegistry` are **not**
domain business contracts. Domain keeps only the pure models of projects, packages
and manifests; the discovery and interpretation port is defined in
`architecture-application::ports` and split into smaller capabilities — manifest
pattern and capability declaration, project detection, package reading, dependency
reading — with concrete implementations in `architecture-infrastructure`. The rest
of S4 stands: `ArchitectureGraphRepository` is still a domain business contract,
the technical ports stay in `architecture-application::ports`, and infrastructure
depends on application for both. The original wording is kept above so the
supersession is auditable.

### S5 — Error boundaries

`DomainError` may not contain `ron`, `io`, `tonic` or `prost`.
`InfrastructureError` carries `io`, `ron` and filesystem detail.
`ApplicationError` translates layer errors. `architecture-models` exposes a
sanitised `ErrorDto`. The transport maps errors to `tonic::Status` plus an ASCII
error-code metadata entry. Because transport may not depend on domain, application
returns `models` types at its boundary.

### S6 — Streaming invariants

Snapshot capture and subscriber registration happen in the same critical section,
so the snapshot/subscribe race cannot occur: the server takes the lock, reads
state, assigns a sequence, registers the subscriber with `next_expected =`
sequence plus one, releases the lock, then sends the snapshot first. Sequences
start at 1, are strictly increasing, gap-free; 0 means "no sequence". A snapshot
is full, idempotent state. Replay: 0 → snapshot; contiguous inside the buffer →
snapshot plus deltas; inside range but outside the buffer → snapshot only;
`last + 1` → attach with no replay; beyond → `INVALID_ARGUMENT`. Ring buffer 256
events per session. Per-subscriber buffer 128 events; overflow drops deltas,
marks the subscriber lagged and sends one resync snapshot, and a still-stalled
subscriber is closed with `RESOURCE_EXHAUSTED`; the pipeline never blocks on a
slow observer. Terminal is retained while the in-memory session record lives;
reconnecting after terminal does not reopen the session. Cancelling the stream is
not cancelling the work — only `CancelIndexing` fires the cancellation token, in
both directions, with a test each.

### S7 — Local server security

The server binds loopback only (`127.0.0.1`), on an OS-assigned ephemeral port,
never `0.0.0.0` or a public interface. One per-process CSPRNG token with
constant-time comparison, Origin allowlist per platform, strict Host validation,
CORS without wildcard, CSP covering both `csp` and `devCsp` with
`connect-src http://127.0.0.1:*`, message and connection limits, sanitised errors
and token invalidation on shutdown. The injected bootstrap token is **not** a
security control on its own. CSP is a WebView restriction, not authentication.

### S8 — Transport depends on application and models only

`architecture-transport-grpc` may not reach into infrastructure or domain. This is
enforced by the S1 commands and is the reason application's boundary returns
`models` types (S5).

### S9 — Dual-channel window and the F9 gate

The 13 Tauri commands stay as a deprecated compatibility channel during F5–F8.
F9 deletes the business commands and adds a build-failing static gate: no
business `#[tauri::command]`, no frontend `invoke` for business operations.
`calculate_statistics` is scaffolding, not product API (D3): it is not migrated to
a `StatisticsService` RPC, it stays a Tauri command until F9 and is then deleted
together with `StatisticsDemo` and its 26 frontend tests.

### S10 — No unpinned versions

No crate version is pinned in F0.2. A verified compatibility matrix is required
before F1/F5 (`tonic`, `tonic-prost`, `tonic-prost-build`, `tonic-web`, `prost`,
`protoc`, the TypeScript gRPC-Web generator and the MSRV) with a source per row.
Per-platform WebView support is marked VERIFIED or NOT VERIFIED; only
Linux/WebKitGTK, Node/undici and jsdom/XHR are verifiable locally.
`docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md` records every cell as PENDING.

### S11 — Test levels A/B/C plus the permutation test

- **Level A (contract):** one suite run against both repositories — empty graph,
  isolated nodes, cycles, parallel edges, every `EdgeKind`, `incoming`,
  `outgoing`, `edges_of_kind`, projections, removals and reinsertions, duplicate
  IDs, orphan references, index consistency after multiple operations, `verify`,
  orphan batch with no partial write, identical snapshots, insertion-order
  permutation test.
- **Level B (integration):** Application with both repositories, transport with
  real Application, frontend against a real server, streaming with reconnection,
  shutdown, auth and denied origin.
- **Level C (architecture gates):** no application→infrastructure edge, no
  transport→infrastructure/domain edge, no workspace dependency in domain, no
  `tauri` outside `apps/desktop`, no `NodeIndex`/`EdgeIndex` outside
  infrastructure, no business Tauri command or `invoke` after F9, generated
  protobuf up to date.

Fixtures: the 11 trees under `tests/fixtures/` have no Rust consumer today
(commit `3917004`); F3 should reference them through a `CARGO_MANIFEST_DIR`-relative
const and use them for real-data Legacy/Petgraph equivalence.

### S12 — Binding constraints (verbatim)

```text
No elimines Legacy durante la migracion. Mantene petgraph. No introduzcas tree-sitter-graph. No introduzcas persistencia SQLite anticipadamente. No introduzcas logica de negocio en Tauri. No introduzcas dependencias Tauri en el core. No mantengas dos canales RPC de negocio. No uses gRPC-Web client-streaming o bidirectional-streaming como requisito. No desactives CSP. No expongas el servidor en interfaces publicas. No introduzcas autenticacion ficticia basada solamente en CORS. No crees abstracciones que no tengan consumidores reales. No hagas commits ni pushes.
```

```text
Domain no depende de Infrastructure. Infrastructure implementa contratos de Domain y por tanto depende de Domain. Application consume contratos de Domain nunca implementaciones concretas. Ninguna capa central debe depender de Tauri. Bind exclusivamente a loopback. Preferir 127.0.0.1. Utilizar un puerto efimero asignado por el sistema operativo. No enlazar a 0.0.0.0 ni interfaces publicas. La desconexion del observador no debe cancelar automaticamente la indexacion.
```

Clarification recorded here, not a change to the constraint: "Infrastructure
implements Domain contracts and therefore depends on Domain" is preserved, and P1
adds that infrastructure also implements technical ports owned by
`architecture-application`, so it depends on application as well. Domain still
depends on nothing.

## Tasks

### F0.2 — Architecture and transport design review (this phase)

Documentation only: no crates, no moves, no `Cargo.toml` change, no Petgraph
dependency, no gRPC service, no commit. The compatibility spike runs in the OS
temp directory outside the repository.

- T0.2.1 — `docs/rfc/RFC-001-refactor-grpc.md`: the RFC (Proposed, does not
  authorize implementation) with findings H1–H21, corrections D1–D12 plus P1,
  target architecture, protobuf contract, security, phase plan and governance.
- T0.2.2 — `docs/rfc/f0.2/BASELINE-AUDIT.md`: reconciliation of the current base
  `33bb4eb` (Phase 1 merged) against the pre-Phase-1 trunk `131bb81` and the old
  branch tip `59be556`, structural table per state, ancestry, worktree state,
  which findings apply to which state, and the decision that the refactor starts
  from `main` on `refactor/layered-grpc`.
- T0.2.3 — `docs/rfc/f0.2/DEPENDENCY-GRAPH.md`: the real current edges (8
  hard-wired `crate::infrastructure` call sites in `application/mod.rs`,
  infrastructure importing `tauri`, no transport crate) versus the S1 target table
  with the exact verification commands and the forbidden list.
- T0.2.4 — `docs/rfc/f0.2/GRAPH-REPOSITORY-DESIGN.md`: the repository contract,
  the seven resolved questions, the rejection of design A (a store of whole-graph
  snapshots, originally written as "canonical snapshots") and of a graph trait, the
  `GraphBatch`/`replace_with` path, both implementations' responsibilities and the
  equivalence strategy.
- T0.2.5 — **done (spike executed 2026-12-06)** — `docs/rfc/f0.2/PETGRAPH-EVALUATION.md`:
  `Graph` versus `StableGraph` against the operations the contract requires, each
  library claim marked VERIFIED with a source or NOT VERIFIED; verdict `StableGraph`.
  Evidence: `docs/rfc/f0.2/PETGRAPH-EVALUATION.md` §2 (spike), §6 (verdict) and
  §7–§8 (index map and F3 suite); still no dependency added by this task.
- T0.2.6 — `docs/rfc/f0.2/STREAMING-PROTOCOL.md`: envelope, sequence rules,
  snapshot semantics, replay table, buffer sizes, backpressure and lagged resync,
  terminal retention, cancellation versus disconnection, duplicate handling, the
  atomicity argument and the mandatory test list.
- T0.2.7 — `docs/rfc/f0.2/LOCAL-SERVER-SECURITY.md`: threat model for a loopback
  server inside a desktop app, the controls, the statement that the bootstrap
  token is not a security control on its own, and the verification checklist.
- T0.2.8 — `docs/rfc/f0.2/ERROR-BOUNDARIES.md`: the five-layer error table, the
  application→gRPC status and error-code mapping, sanitisation rules and the rule
  that lock-unwrap elimination precedes any panic-policy change.
- T0.2.9 — **done (spike executed 2026-12-06)** — `docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md`:
  the eight spike cases were run out of tree, the per-platform WebView matrix is
  marked VERIFIED/NOT VERIFIED and the version matrix records observed versions with
  a source per row. Evidence: `docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md` §2 (cases
  G-0…G-8), §5 (D6) and §4 (versions). Also delivers ADR-030 through ADR-034 under
  `docs/bible/decisions/`.

### Implementation phases

- **F1** — Cargo workspace in seven slices (1.1 root manifest + toolchain + five
  empty crates; 1.2 domain 2855 lines with `DomainError`; 1.3 models 604; 1.4
  infrastructure split into eight files with explicit imports and zero
  `use super::*`; 1.5 remove the dead Tauri-typed `SessionManager` and resolve the
  four test-welded `pub(crate)` functions; 1.6 application 523; 1.7
  `apps/desktop`). Gate: workspace `cargo check`, workspace `cargo test` with 119
  green, `clippy --all-targets` deny warnings, `fmt --check`, zero
  `use super::*`, empty `cargo tree -p architecture-domain -i tauri`, and an
  explicit review of any `pub` widened to satisfy tests. **Superseded in part on
  2026-12-06 (DR-004, log entry L8):** F1 creates **six** crates, not five —
  `architecture-ir` is born in slice 1.2 beside `architecture-domain` because the
  identity derivation moves there, and it is not empty because it has two real
  consumers (application and infrastructure). The gate gains
  `cargo tree -p architecture-domain --depth 1 -e normal` listing `serde` alone
  and `cargo tree -p architecture-ir --depth 1 -e normal` listing no more than
  `serde`, `blake3`, `hex`, `thiserror`; every original gate item stands.
- **F1 slicing (owner decision, log entry L10)** — F1 is **eight** slices, and the
  old slice 1.2 is split into **1.2a** and **1.2b**. The split is additive: no
  `S1`–`S12` spec is renumbered and no other slice changes number.
  1. **1.1** — workspace skeleton: root virtual manifest (`crates/*` and
     `src-tauri`, `resolver = "3"`), `rust-toolchain.toml`, the five empty
     crates, one lockfile at the root and the release profile at the root. No
     source code moves.
  2. **1.2a** — create `architecture-domain` and move the domain code **exactly as
     it is**: `blake3`, `hex`, `chrono` and `serde_json` still inside. Gate: 119
     green.
  3. **1.2b** — the purity refactor: identity derivation to `architecture-ir`,
     `Timestamp(u64)`, `MetadataMap`, `serde_json` removed. Gate: 119 green again
     plus the new tests.
  4. **1.3** — models (604 lines).
  5. **1.4** — infrastructure split into eight files with explicit imports and
     zero `use super::*`.
  6. **1.5** — remove the dead Tauri-typed `SessionManager` and resolve the four
     test-welded `pub(crate)` functions.
  7. **1.6** — application (523 lines).
  8. **1.7** — `apps/desktop`.
- **F2** — Domain contracts plus the Legacy repository.
- **F3** — Petgraph repository, the shared suite and equivalence (Graph versus
  StableGraph is decided in F0.2, not F3).
- **F4** — Application over contracts with dependency injection.
- **F5** — Protobuf plus codegen.
- **F6** — gRPC server plus security for Workspace, Config and Indexing, including
  `WatchIndexingSession`. `GraphService` is **not** in F6.
- **F7** — Tauri host plus bootstrap.
- **F8** — Frontend gRPC-Web client.
- **F9** — Retire business IPC and add the static gate.
- **F10** — Documentation, ADRs and report.
- **F11** — Hardening (`catch_unwind`/panic policy deferred here; `panic = "abort"`
  stays until then).
- **F12** — Final verification.

Parallelization: F1 is sequential; F2/F3 and F5 are independent and can run as two
writers; F4 depends on F2; F6 onward is sequential except F11.

`GraphService` is deferred beyond F6, gated on a stable F2/F3 contract and real F4
use cases, because `application/mod.rs:179-207` is a stub whose functions return
"not implemented yet" (190, 201) and there is no behaviour to migrate.

## Log

### L1 — User brief (normative sections recorded)

The user supplied a 19-section design brief. The full original text lives in the
session transcript; this document records its normative sections by number and
records the binding constraint strings verbatim. Section headings below are the
descriptive labels used in this record, because the original heading text is not
reproduced here.

- 2.1 — Layered architecture and compilation edges (the crate table above).
- 2.2 — Port and adapter placement (domain business contracts, application
  technical ports).
- 3 — Graph abstraction: value object plus a single repository trait.
- 4 — Repository as engine: mutation by domain ID and bulk `replace_with`.
- 5 — Error boundaries and sanitisation.
- 6 — Transport decision: gRPC and Protocol Buffers, transport limited to
  application and models.
- 7 — Streaming protocol: sequences, replay, backpressure, terminal retention.
- 8 — Local server lifecycle and security.
- 9 — Protobuf contract and service/RPC layout.
- 10 — Frontend scope limited to the gRPC client layer and streaming.
- 11 — Phase plan F0.2 through F12 with gates.
- 12 — Test strategy: levels A, B and C plus fixtures.
- 13 — Compatibility matrix and the ban on unpinned versions.
- 14 — Baseline and workspace reconciliation.
- 15 — Dual-channel window and the F9 static gate.
- 16 — Deliverables of the F0.2 review.
- 17 — Governance: no commits, no pushes, no rebase, RDD not enabled.
- 18 — Risks, mitigations and deferred work.
- 19 — Acceptance criteria and definition of done for each phase.

Binding constraint strings, quoted verbatim:

> No elimines Legacy durante la migracion. Mantene petgraph. No introduzcas tree-sitter-graph. No introduzcas persistencia SQLite anticipadamente. No introduzcas logica de negocio en Tauri. No introduzcas dependencias Tauri en el core. No mantengas dos canales RPC de negocio. No uses gRPC-Web client-streaming o bidirectional-streaming como requisito. No desactives CSP. No expongas el servidor en interfaces publicas. No introduzcas autenticacion ficticia basada solamente en CORS. No crees abstracciones que no tengan consumidores reales. No hagas commits ni pushes.

> Domain no depende de Infrastructure. Infrastructure implementa contratos de Domain y por tanto depende de Domain. Application consume contratos de Domain nunca implementaciones concretas. Ninguna capa central debe depender de Tauri. Bind exclusivamente a loopback. Preferir 127.0.0.1. Utilizar un puerto efimero asignado por el sistema operativo. No enlazar a 0.0.0.0 ni interfaces publicas. La desconexion del observador no debe cancelar automaticamente la indexacion.

### L2 — Eleven-point F0.2 design review and outcome

| # | Review point | Outcome |
| --- | --- | --- |
| 1 | Is the graph a trait or a value? | Value object; one repository trait. Graph trait rejected (S2). |
| 2 | Which layer owns the graph engine? | The repository, in domain contract and infrastructure implementation (D2b). |
| 3 | How does bulk ingestion avoid a `BTreeMap` round trip? | `replace_with(handle, GraphBatch)` returns `GraphDiff` (S3). |
| 4 | Where do technical ports live? | `architecture-application::ports` (P1), which is why infrastructure depends on application. |
| 5 | How is a lock-free read boundary preserved? | No `get`; all point reads return owned values (question 3 of the graph contract). |
| 6 | How is equivalence proven between backends? | Ordering by `(NodeId, EdgeId)`, content-derived IDs, one shared suite, insertion-order permutation test (S11). |
| 7 | How is the snapshot/subscribe race avoided? | Capture and registration in the same critical section (S6). |
| 8 | What happens to a slow observer? | Drop deltas, one resync snapshot, then `RESOURCE_EXHAUSTED`; never block the pipeline (S6). |
| 9 | What is the security model for a loopback server? | Loopback bind, ephemeral port, CSPRNG token with constant-time compare, Origin/Host allowlists, CORS without wildcard, CSP in both strings (S7). |
| 10 | What happens to `calculate_statistics`? | Scaffolding, not product API; Tauri-only until F9, then deleted (D3). |
| 11 | How are versions chosen? | Not in F0.2; a verified matrix is required and every cell is PENDING (S10). |

### L3 — User decisions

- **Decision 1:** merge Phase 1 into `main` and refactor from `main`.
  **Already satisfied.** Phase 1 landed on `main` as `0490972`, `ce2dee7`,
  `b733367`, `7a0203f`, `33bb4eb`; the work continues on `refactor/layered-grpc`,
  created from `33bb4eb` and in sync with `origin/main`. There is no merge commit:
  the old branch content was replayed, so `59be556` is not an ancestor of
  `33bb4eb`, and the Rust content is byte-identical between them.
- **Decision 2:** confirm hybrid B — the repository is the graph engine and the
  graph is a canonical snapshot/transfer value (D2b). The wording of this recorded
  decision was superseded by DR-003 on 2026-12-06 (see L7); the decision itself —
  hybrid B — stands.
- **Decision 3:** technical ports live in Application (P1).
- **Decision 4:** F0.2 is authorised in full (all nine documents plus ADR-030 to
  ADR-034), with no code change and no commit.

Baseline reconciliation outcome: refactor baseline = `main` = `origin/main` =
`33bb4eb`, merged to main **yes**; refactor branch = `refactor/layered-grpc` at
`33bb4eb`; tracked worktree clean, with only the F0.2 documents untracked. The
pre-Phase-1 trunk was `131bb81` (3 295 Rust lines, 17 `#[test]`), which is now a
historical column only. RFC v1 audited `131bb81` with a dirty Phase 1 worktree and
RFC v2 audited the old branch tip `59be556`, so neither audited the current base;
the reconciliation in `docs/rfc/f0.2/BASELINE-AUDIT.md` is the correction, and it
confirms that all Rust measurements survive because `59be556` and `33bb4eb` differ
only in `.engram/*`, `README.md` and `docs/ENGRAM.md`. Standing rule: every
document states SHA, ref, merged yes/no and worktree state so no audit is
ambiguous about what it read.

### L4 — gRPC-Web compatibility spike executed (D6 answered)

The `GRPC-WEB-COMPATIBILITY.md` spike ran outside the repository (OS temp
directory, deleted with the session) on 2026-12-06 with rustc 1.98.0, protoc 36.1,
tonic/tonic-web 0.14.9 and nice-grpc-web 3.3.13; no repository file, manifest or
lockfile was touched by it. Outcome, recorded with command output in
`docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md`:

- **D6 verified:** one listener, one port and one process served native gRPC over
  HTTP/2 and gRPC-Web over HTTP/1.1 simultaneously (compatibility doc §5). The
  two-listener fallback is not needed and stays documented as a contingency.
- **Two mandatory flags,** each proven by removing it: `accept_http1(true)` (else
  HTTP/1.1 gRPC-Web fails at the protocol level while HTTP/2 keeps working) and a
  `CorsLayer` outside `GrpcWebLayer` (else preflight returns 400 and every WebView
  fetch fails).
- **CORS does not reject a foreign origin:** with `origin: http://evil.example`
  the preflight and the actual POST still returned 200, only without the
  allow-origin header. Origin and Host validation is therefore an explicit
  server-side check returning `PERMISSION_DENIED`; CORS is neither authorization
  nor authentication.
- **`protoc` is an external build requirement,** not vendored: pointing `PROTOC`
  nowhere fails `tonic-prost-build` with `Could not find protoc`. CI and packaging
  must install `protobuf-compiler`; a vendored-`protoc` path was not evaluated.
- **Versions observed** (observations, not pins; matrix authority is the
  compatibility doc §4): tonic 0.14.9, tonic-prost 0.14.9, tonic-web 0.14.9,
  prost 0.14.6, protoc libprotoc 36.1, ts-proto 2.23.13, nice-grpc-web 3.3.13,
  observed MSRV 1.88 with rustc 1.98.0, WebKitGTK 2.54.4 for the standalone
  WebView run. `src-tauri/Cargo.toml` still declares no transport dependency.
- Also observed and carried into the documents: ordered shutdown drains only with
  a handler-level drain (7 ms and exit 0 with one, grace expiry at 3008 ms and
  exit 3 without), a 1 MiB message passes while 4 MiB fails with `OutOfRange`
  (11), and an abrupt client disconnect leaves the work running.

Documents reconciled against this evidence by this entry: ADR-032, ADR-033,
ADR-034, `RFC-001-refactor-grpc.md` (D6, risks, F6 gate) and
`LOCAL-SERVER-SECURITY.md` §3.3.

### L5 — ADR renumbering of the five F0.2 decisions

The five F0.2 ADRs were first written as ADR-008..012, which collided with
accepted register rows owned by `docs/bible/DECISIONS.md`. They were renamed to
ADR-030..034, and every citation that meant one of the new files was remapped;
the register gained five Proposed rows for ADR-030..034 plus a convention note.
The ADR-008..012 mentions that remain (`DECISIONS.md`,
`TECHNOLOGY_EVALUATION.md`) are intentional references to the accepted register
decisions and stay unchanged.

### L6 — Petgraph spike executed (D2b answered: `StableGraph`)

The `PETGRAPH-EVALUATION.md` spike was executed out of tree on 2026-12-06 with
**petgraph 0.8.3** (version read from the spike's `Cargo.lock`) on rustc/cargo
1.98.0. It ran the same body twice, once over `petgraph::graph::Graph` and once
over `petgraph::stable_graph::StableGraph`, including a scale run at 100 000
nodes / 250 000 edges. **Nothing was added to the product manifest:** no
`Cargo.toml` and no lockfile changed, and the spike is not part of the change set.

Four observed facts, recorded in full with the command output in
`docs/rfc/f0.2/PETGRAPH-EVALUATION.md`:

1. **`Graph` is not index-stable under removal.** Removing node id 20 swap-removed
   the surviving node id 50 from `NodeIndex(4)` to `NodeIndex(1)` and silently
   re-pointed 3 of the 6 stored edge handles at *different* edges.
2. **A stale handle is destructive on `Graph`.** Removing the edge through a stale
   handle returned `Some(1004)` instead of the intended edge, i.e. it deleted a
   different edge; on `StableGraph` the same call returned `None` and changed
   nothing. With `StableGraph` the survivors also kept their indices and the
   removed slot read `None`.
3. **Both backends reuse vacated slots on reinsertion**, so the local index map
   must be patched on every removal and every reinsertion, or rebuilt. Only a full
   rebuild was correct on both backends.
4. **The canonical sorted snapshot is backend-independent:** it was byte-identical
   across 3 insertion orders and both backends.

**Verdict: `StableGraph`.** The deciding observation is index stability under
removal (facts 1 and 2): a repository that hands out `NodeId`/`EdgeId` and mutates
through them cannot tolerate a backend that renumbers survivors and re-points
edges, and one stale-handle `remove_edge` is enough to corrupt the graph silently.

Consequence for the F3 equivalence suite: because fact 2 and fact 3 only appear
after churn, the suite must include a **stale-handle case** and a **reinsertion
case** — equality over freshly built graphs alone would have missed exactly the
behaviour that decided the backend. `index_mapping` is therefore maintained by
delete-on-removal and insert-on-add, with the patch applied on every reinsertion.

Documentation reconciled against this evidence: `docs/rfc/f0.2/PETGRAPH-EVALUATION.md`
(rewritten from the run) and task T0.2.5, now marked done. The out-of-tree spike
directory was removed by the parent; no repository path holds it.

### L7 — The three RFC-002 decision requests resolved; one architecture in the tree

On 2026-12-06 the owner answered the three decision requests RFC-002 §14.3 raised
(`docs/rfc/RFC-002-canonical-ir.md`). Documentation only: no code, no manifest, no
protobuf, no dependency and no lockfile changed, and nothing was committed.

1. **DR-001 → option O2, answered NO.** `architecture-domain` must not depend on
   `architecture-ir` or on any other crate outside itself. There is **no** domain →
   IR edge. RFC-002 §7.2 keeps `architecture-ir` a leaf consumed by
   `architecture-models`, `architecture-application` and
   `architecture-infrastructure`, and `architecture-domain` is removed from the IR's
   consumer list. The IR → `ArchitectureGraph` assembly lives in Application, which
   may depend on both, never in Domain. DR-001's two fallbacks are withdrawn as
   unnecessary.
2. **DR-002 → option (a).** C6 is adopted and supersedes RFC-001 P1, S4 and
   ADR-031. `ManifestAdapter` and `ManifestRegistry` leave Domain; Domain keeps
   only the pure models of projects, packages and manifests. The discovery and
   interpretation port is defined in `architecture-application::ports`, split into
   smaller capabilities — manifest pattern and capability declaration, project
   detection, package reading, dependency reading — and the concrete
   implementations live in `architecture-infrastructure`. RFC-001 P1, S4 and
   ADR-031 were amended **in place**, each marked superseded with this date and a
   pointer to this entry, with the original wording kept visible.
3. **DR-003 → option (a).** The IR is the single canonical source of information;
   `ArchitectureGraph` is a **canonical encoding derived from the canonical IR**,
   used for snapshot and transfer, never the source of truth. The wording was
   corrected everywhere "canonical" was applied to the graph as authority: RFC-001
   D2b, ADR-030 decision 1, `GRAPH-REPOSITORY-DESIGN.md` §1/§4.1/§7, S3 of this
   document and RFC-002's own canonical claims.

**Result for the crate graph: `architecture-domain` ends with zero workspace
dependencies.**

**G-07 addendum recorded** in `docs/rfc/RFC-002-canonical-ir.md` §10. G-07 keeps its
decision (defer the progress shape to the Application stage owner) and its **P1**
priority; three verified facts were added to it:

- `IndexingStatus::Parsing`, `Extracting`, `Resolving` and `BuildingGraph` are
  constructed by no production code and no test, so they are dead vocabulary rather
  than code paths.
- The dead values already leak to the frontend: `models/mod.rs:245-248` maps each of
  the four into an `IndexingStatusDTO` variant, so a client can render a stage the
  pipeline never runs.
- The consequence is an **F5 gate**: the protobuf `IndexingStatus` enum must not
  carry unreachable values, so "either implemented or absent" is enforced at the
  moment the enum becomes a wire contract, not later.

Documents amended by this entry: `docs/rfc/RFC-002-canonical-ir.md` (§1, §2, §5
FR-IR-013, §7.2, §7.3, §8.9, §8.11, §10 G-07/G-08/G-09, §12, §14.2, §14.3, §14.4),
`docs/rfc/RFC-001-refactor-grpc.md` (D2b, P1, §6.2, §6.4),
`docs/rfc/RFC-SERIES-MAP.md` (§3), `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` (§3),
`docs/rfc/f0.2/GRAPH-REPOSITORY-DESIGN.md` (§1, §4.1, §7),
`docs/bible/decisions/ADR-030-graph-abstraction-and-repository-migration.md`
(header, decision 1, alternatives) and
`docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md` (header,
crate-table note, supporting decision 1), plus S1, S3 and S4 of this document.

Deliberately untouched: which third-party crates Domain may still use (`serde`,
`thiserror`, `blake3`, `hex`, `chrono`) is an open question and was not answered or
pre-empted here, so every existing statement about them stands. ADR-032, ADR-033,
ADR-034 and `docs/bible/DECISIONS.md` were not edited.

### L8 — The third-party crate question answered: the strict option (a)

On 2026-12-06 the owner answered the question L7 deliberately left open — which
third-party crates `architecture-domain` may use — with the **strict** option (a).
Documentation only: no code, no manifest, no proto, no dependency and no lockfile
changed, and nothing was committed.

**The decision.** `architecture-domain` must not depend on any crate outside
itself. The only permitted third-party crate is `serde` with `derive`, and that
exception is explicit and justified rather than inherited: the domain value
objects need a stable canonical encoding, and removing `serde` would force every
consumer to reimplement that encoding. Verified in the repository at `33bb4eb`
before applying it:

| Crate | Uses in Domain | Where | Fate |
| --- | --- | --- | --- |
| `blake3` | 4 | `domain/architecture/identifiers.rs`, `use blake3::Hasher` at 114, 168, 265, 302 | migrates to `architecture-ir` |
| `hex` | 22 occurrences (12 `hex::` call sites) | same file, 134, 139, 150, 152, 154, 187, 191, 202, 204, 206, 321, 325 | migrates to `architecture-ir`, partly replaced by a hand-written codec |
| `chrono` | 3 | `domain/workspace/mod.rs`: `created_at` 39, `last_indexed_at` 41, `Utc::now()` 144 | removed; replaced by `Timestamp(u64)` |
| `serde` | 36 | 9 files under `domain/` | stays — the recorded exception |

Two counts are worth keeping separate because they are easily conflated: `hex`
has 22 token occurrences in `identifiers.rs`, of which 12 are `hex::encode` /
`hex::decode` / `hex::FromHexError` call sites in the `Display`/`FromStr` path.
`serde` has 36 line occurrences across `architecture/{edge,graph,identifiers,node,
session,snapshot,warnings}.rs`, `project/mod.rs` and `workspace/mod.rs`.

**The four derivation functions move.** `NodeId::from_canonical_identity`,
`EdgeId::from_parts`, `SnapshotId::from_manifest` and `WarningId::from_content`
leave `architecture-domain` for `architecture-ir`, together with the identity
module that owns them, and they take their own canonical input structs instead of
domain types; the Application mapper builds those inputs from domain values.
Consequence recorded explicitly: `architecture-ir` does not depend on
`architecture-domain` and `architecture-domain` does not depend on
`architecture-ir`, so the edge tables keep **zero** new edges between them.
`WarningId::from_content` derives its id from a length-prefixed canonical string,
not a digest, so it moves without dragging a hashing crate; the fourth `blake3`
site is the deprecated legacy `SnapshotId::from_parts` (`identifiers.rs:302`,
announced for removal at 297), which the strict rule deletes with the deprecated
path instead of migrating.

**Identifiers stay as types.** Domain keeps the identifier types as opaque
newtypes — `WorkspaceId`, `ProjectId`, `PackageId`, `NodeId`, `EdgeId`,
`SessionId`, `SnapshotId`, `WarningId` — with `from_bytes`, `as_bytes` and a
hand-written lowercase hex codec for `Display` and `FromStr`, so the `hex` crate is
not needed. The three digest-backed ids already carry `from_bytes`/`as_bytes`
(`identifiers.rs` 123/128, 178/182, and 316 with no `as_bytes`) and the five string-valued newtypes
(`WorkspaceId` 19, `ProjectId` 46, `PackageId` 79, `SessionId` 217, `WarningId`
337) stay opaque; the codec applies to the digest ids, which are the only ones
whose bytes cross this boundary. The codec is a small, testable pair of functions with no dependency
(`encode` over a 16-symbol table, `decode` rejecting odd length and non-hex
digits, one round-trip test plus the two rejection cases). It also removes
`hex::FromHexError` from the `FromStr::Err` of `NodeId` and `EdgeId`, which was a
crate type in Domain's public API.

**`chrono` disappears and Domain becomes deterministic.** `created_at` and
`last_indexed_at` become a domain newtype `Timestamp(u64)` in epoch milliseconds,
and `Utc::now()` is removed from domain construction, so the instant is supplied by
the caller. Determinism gain, stated as a consequence and not as a preference:
`Workspace::new()` currently reads the wall clock inside the domain
(`workspace/mod.rs:144`), which makes the domain non-deterministic and hard to
test; after this change the domain is a pure function of its inputs, which is what
the IR determinism contract requires.

**Consequence for F1: six crates, not five.** `architecture-ir` is born in the same
slice as `architecture-domain`, because the identity derivation moves there, and it
is not an empty crate: it has two real consumers today — `architecture-application`
and `architecture-infrastructure` — plus a conditional third, `architecture-models`,
if a DTO exposes an IR fact. The workspace still gains **no** external crate:
`blake3` and `hex` change owner from `architecture-domain` to `architecture-ir`, so
D-IR-11 in RFC-002 was reworded rather than deleted — no crate is added to the
workspace, two crates change owner.

**Not covered by the exception, and therefore retired by the rule:** `serde_json`
appears at four Domain sites — `node.rs:221` (`NodeAttributes.extra`),
`session.rs:104` (`language_config`), `warnings.rs:142` and `237`
(`WarningContext`/`with_context`). These are a consequence of the strict answer,
not a second exception: RFC-002 §8.11 already assigns `attributes.extra` to the
IR's typed plus namespaced attribute path and G-12 owns the same move, so the
`serde`-only row is reached by removing those sites. The replacement shape for the
warnings `context` map is an F1 detail with no crate impact.

**Documents amended by this entry:** `docs/rfc/RFC-002-canonical-ir.md` (metadata
decision row, §2, §5, §6, §7.2 crate table plus the new third-party crate rule,
§8.7, §8.11, §9, §10 G-11 closed, §11 IR-2, §12, §14.1 D-IR-11 reworded and
D-IR-14 added, §14.3 DR-004, §14.4),
`docs/rfc/RFC-001-refactor-grpc.md` (§6.1 crate budgets, §6.2 edge table and its
note, §6.2 verification commands, §11 F1),
`docs/rfc/f0.2/DEPENDENCY-GRAPH.md` (§3 target edges and note, §4 commands 9–10),
`docs/bible/decisions/ADR-030-graph-abstraction-and-repository-migration.md` and
`docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md` (one
amendment line each, original wording kept), plus the F1 bullet in this document.

**Deliberately untouched:** ADR-032, ADR-033, ADR-034 and `docs/bible/DECISIONS.md`
were not edited. `docs/bible/DOMAIN_MODEL.md`,
`docs/bible/DETERMINISM_AND_SNAPSHOTS.md` and `docs/bible/GRAPH_LAYOUT_AND_UI.md`
still describe the pre-IR model (including `ArchitectureGraph` as canonical) and are
reconciled in F10, not here.

### L9 — The last open question answered: typed metadata, not `serde_json` (DR-005)

On 2026-12-06 the owner answered the question L8 left open — what replaces
`serde_json` inside `architecture-domain`, once the strict third-party rule grants
it no exception — with **option typed-metadata**. Documentation only: no code, no
manifest, no proto, no dependency and no lockfile changed, and nothing was
committed.

**The decision.** `architecture-domain` must not use `serde_json`. All four sites
are replaced by a domain-owned typed metadata model; no crate is added to the
workspace and Domain's third-party crates end at `serde` alone.

| Site | Today | After DR-005 |
| --- | --- | --- |
| `node.rs:221` | `NodeAttributes.extra: HashMap<String, serde_json::Value>` behind `#[serde(flatten)]` | `MetadataMap` |
| `session.rs:104` | `IndexingConfig.language_config: HashMap<String, serde_json::Value>` | `MetadataMap` |
| `warnings.rs:142` | `AnalysisWarning.context: HashMap<String, serde_json::Value>` | `MetadataMap` |
| `warnings.rs:237` | `AnalysisWarning::with_context(key, serde_json::Value)` | takes a `MetadataValue` |

Naming note recorded rather than silently propagated: the type holding
`context` at `warnings.rs:142` is `AnalysisWarning`, not `WarningContext`; the
decision request's label is kept as the intent and the repository name is used in
the documents.

**Model, as specified in `docs/rfc/RFC-002-canonical-ir.md` §8.12.**

```text
METADATA_SCHEMA_VERSION: u32 = 1

struct MetadataMap { entries: BTreeMap<String, MetadataValue> }

enum MetadataValue {
    String(String), Int(i64), Float(f64), Bool(bool),
    List(Vec<MetadataValue>), Nested(MetadataMap), Null,
}
```

Five properties are part of the decision, not of the implementation:

1. **`BTreeMap`, never `HashMap`.** Iteration is key order, so equal metadata
gives identical bytes under any construction order. This is why the answer is a
model and not a newtype over the same map: a wrapper would have removed the crate
and kept the non-deterministic ordering.
2. **Finite floats only.** `NaN` and `+/-inf` are rejected at construction, so a
canonical encoding can never contain a non-finite value; a rejection leaves the
map unchanged.
3. **Closed enum with explicit `Null`.** A new shape is a
`METADATA_SCHEMA_VERSION` event; `Null` and an absent key stay distinguishable;
unknown namespaces are preserved as `String`/`Nested` values, never re-parsed
(FR-IR-015).
4. **`METADATA_SCHEMA_VERSION` is a domain constant** beside
`CURRENT_SCHEMA_VERSION`, bumped by any removal, rename or meaning change. The IR
document tuple keeps its four axes: this is a schema-version event inside the IR
schema axis, not a fifth axis.
5. **JSON conversion moves to `architecture-models`.** That crate may use
`serde_json` and already depends on Domain; it owns `serde_json::Value` ↔
`MetadataValue`, applies the same finite-float rejection and reports it as a
models error. Transport never sees domain metadata directly, and Domain's
canonical encoding stays `serde`'s, not a JSON document.

**Both halves of the problem close together,** and that is the point of the
answer: the external crate leaves Domain *and* the non-deterministic ordering
leaves with it. `architecture-domain` therefore compiles with `serde` alone —
`serde` with `derive`, the recorded exception of DR-004, and nothing else.

**Final dependency statement for `architecture-domain`:** no workspace
dependency; third-party `serde` with `derive` only. Inside it at `33bb4eb`:
`serde_json` 4 sites (all four retired by this entry), `blake3` 4 uses, `hex` 22
token occurrences of which 12 are `hex::` call sites, `chrono` 3 lines
(`workspace/mod.rs:39, 41, 144`), `serde` 36 lines across 9 files, `thiserror` 0.
After DR-004 and DR-005 only the 36 `serde` lines survive.

**Documents amended by this entry:** `docs/rfc/RFC-002-canonical-ir.md` (§1, §2,
§5, §6, §7.2 crate table plus the new `serde_json` row, §8.11 fate table plus
amendment, the new §8.12, §9, §10 G-12 closed, §14.1 D-IR-15, §14.3 DR-005,
§14.4, §15),
`docs/rfc/RFC-001-refactor-grpc.md` (§6.1 crate budgets, §6.2 edge table and its
note, §11 F1 item 3),
`docs/rfc/f0.2/DEPENDENCY-GRAPH.md` (§3 domain row and note, models row),
`docs/bible/decisions/ADR-030-graph-abstraction-and-repository-migration.md` and
`docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md` (one
amendment line each, original wording kept). No task id was renumbered and no
`T0.2.x` task is claimed by this entry; the F1 slice 1.2/1.3 consequence is
recorded in RFC-001 §11 only.

**Deliberately untouched:** ADR-032, ADR-033, ADR-034 and `docs/bible/DECISIONS.md`
were not edited. `docs/bible/DOMAIN_MODEL.md`,
`docs/bible/DETERMINISM_AND_SNAPSHOTS.md` and `docs/bible/GRAPH_LAYOUT_AND_UI.md`
still describe the pre-IR model and, after this entry, also predate the typed
metadata model; they remain an F10 reconciliation and are re-listed for the
parent as a follow-up rather than edited here.

### L10 — F1 slicing decision taken, and slice 1.1 (workspace skeleton) executed

On 2026-12-06 the owner took the F1 slicing decision: **F1 is eight slices**, and
the old slice 1.2 is split into **1.2a** (create `architecture-domain` and move the
domain code exactly as it is — `blake3`, `hex`, `chrono` and `serde_json` still
inside; gate 119 green) and **1.2b** (the purity refactor: identity derivation to
`architecture-ir`, `Timestamp(u64)`, `MetadataMap`, `serde_json` removed; gate 119
green again plus the new tests). The eight-slice list is recorded under
Implementation phases. No `S1`–`S12` spec was renumbered and no other slice
changed number; the split is additive.

Slice 1.1 was then executed. It moves **no source code**:

- Root `Cargo.toml`, a virtual manifest with no `[package]`: `members =
  ["crates/*", "src-tauri"]`, an explicit `resolver = "3"` because every member
  is edition 2024, `[workspace.package]` with `version = "0.1.0"` and
  `edition = "2024"`, `[workspace.dependencies]` mirroring the exact version
  strings of `src-tauri/Cargo.toml` at `33bb4eb` (`serde` 1 with `derive`,
  `serde_json` 1, `thiserror` 2, `blake3` 1, `hex` 0.4, `chrono` 0.4 with `serde`,
  `ignore` 0.4, `directories` 5, `ron` 0.8, `rayon` 1.10, `toml` 0.8,
  `serde_yaml` 0.9, `tempfile` 3.8), and the `[profile.release]` block
  (`codegen-units` 1, `lto` true, `opt-level` 3, `panic = "abort"`, `strip`)
  **moved out of `src-tauri`**, because profiles are only honoured at the
  workspace root.
- `rust-toolchain.toml` pinning the exact compiler version already in use
  (`rustc 1.98.0`), not the `stable` alias, because the determinism contract needs
  a reproducible compiler; no MSRV claim beyond what edition 2024 implies.
- The five crate stubs `crates/architecture-{domain,models,application,
  infrastructure,transport-grpc}`, each a `Cargo.toml` with workspace-inherited
  `version`/`edition` plus a `src/lib.rs` containing only a crate-level doc
  comment that states the crate's responsibility and its permitted dependency
  direction. The manifests reflect those edges: domain → `serde` only; models →
  domain; application → domain, models; infrastructure → domain, application;
  transport-grpc → application, models. No `petgraph`, `tonic`, `prost`, `tokio`,
  `tree-sitter`, `oxc` or parser dependency was added to any crate.
  **`architecture-ir` was deliberately not created**; it arrives in slice 1.2b
  together with the identity code that gives it a consumer.
- `src-tauri/Cargo.toml`: only the `[profile.release]` block was removed. Its
  dependencies deliberately stay **direct** rather than `workspace = true`, so the
  baseline remains a controlled comparison and resolution cannot drift invisibly.
- The lockfile moved to the root: `src-tauri/Cargo.lock` → `Cargo.lock`, then
  regenerated by `cargo check`.
- `.gitignore` gains `/target/`; every existing rule is kept and still meaningful.
- `eslint.config.js` ignores gains `target`: the workspace root now owns the Cargo
  build directory, so generated files under `target/` were being linted.

**Gate, every command from the repository root.** `cargo check --workspace` exit
0; `cargo test --workspace` exit 0 with **119 passed, 0 failed** (the `src-tauri`
test binary; all new crates report 0 tests, as expected for doc-comment-only
libs); `cargo clippy --workspace --all-targets -- -D warnings` exit 0;
`cargo fmt --all -- --check` exit 0. Frontend, untouched by this slice:
`bun run test` exit 0 (26 tests, 3 files), `bun run typecheck` exit 0,
`bun run lint` exit 0 with zero problems.

**The cargo gates ran with `RUSTUP_TOOLCHAIN=stable`.** The pinned `1.98.0`
toolchain entry on this machine is incomplete — its `bin/` holds `cargo`,
`cargo-clippy`, `cargo-fmt`, `clippy-driver` and `rustfmt` but **no `rustc`**, and
a partial component download is on disk — so a plain `cargo` inside the repository
tries to repair that toolchain over the network and stalls. `stable` is the same
compiler: `rustc 1.98.0 (88d9e12ae 2026-08-18)` and
`cargo 1.98.0 (797e8a9bc 2026-08-05)`, identical to the toolchain the base-commit
baseline was measured on, so every gate number above is valid and comparable.
The parent is completing the pinned toolchain install out of band and will re-run
the four cargo gates without the environment prefix afterwards; the pin itself is
unchanged by this entry.

**Lockfile evidence — no third-party drift.** Old `src-tauri/Cargo.lock` versus the
new root `Cargo.lock`: **444 → 449 entries; exactly five added, and all five are
the new workspace crates at `0.1.0`** (`architecture-application`,
`architecture-domain`, `architecture-infrastructure`, `architecture-models`,
`architecture-transport-grpc`); **zero removed, zero version changes, zero
dependency-edge changes** between the shared entries. The workspace resolution is
therefore a pure container change: the slice silently upgraded nothing.

**Two honest gaps.**

1. `[workspace.package]` carries **no `license`**: the repository has no `LICENSE`
   file and no license metadata anywhere, so none was invented. If a license is
   chosen, this is where it belongs.
2. The root `[profile.release]` must be **re-verified in slice 1.7**, when Tauri
   packaging moves under `apps/desktop`, because profiles are only honoured at the
   workspace root and the packaging step will be the first test of that move.

No source `.rs` file under `src-tauri/src` changed, no dependency was added to or
removed from `src-tauri`, and nothing was staged, committed or pushed.

### L11 — Slice 1.2a executed: the domain layer moved into `architecture-domain`

On 2026-12-06 slice 1.2a was executed. It is a **controlled relocation**: no domain
logic, type, field, module or function name, visibility or formatting changed.
Each of the ten moved module files is byte-identical to its `HEAD` version after
substituting the `crate::domain::` prefix for `crate::` — verified by diffing
`git show HEAD:src-tauri/src/domain/<path>` against each new file with only that
substitution applied (zero residual hunks).

**The move — 11 files, 2855 lines.** All of `src-tauri/src/domain` now lives in
`crates/architecture-domain/src` with the same module tree below the crate root:
`lib.rs`, `architecture/{mod,edge,graph,identifiers,node,session,snapshot,warnings}.rs`,
`project/mod.rs`, `workspace/mod.rs`. `src-tauri/src/domain/mod.rs` became
`crates/architecture-domain/src/lib.rs`, concatenated after the crate doc comment
slice 1.1 already wrote there, so the crate root re-exports exactly what
`domain/mod.rs` re-exported — the 60-name `architecture` list plus the `workspace`
and `project` lists, unchanged — and `architecture_domain::architecture::graph::
ArchitectureGraph` and every other path below the crate root are preserved.
`src-tauri/src/domain/` no longer exists.

**Crate manifest.** `crates/architecture-domain/Cargo.toml` gains `serde_json`,
`blake3`, `hex` and `chrono`, each `{ workspace = true }`; the pre-existing
`serde = { workspace = true }` is untouched (its `derive` feature comes from the
workspace entry). `cargo tree -p architecture-domain --depth 1 -e normal` lists
exactly `blake3 v1.8.9`, `chrono v0.4.45`, `hex v0.4.3`, `serde v1.0.229`,
`serde_json v1.0.154`. **The four technical crates are still present and still
used**, 23 call sites over five modules (`architecture/identifiers.rs`,
`architecture/node.rs`, `architecture/session.rs`, `architecture/warnings.rs`,
`workspace/mod.rs`) — `blake3`/`hex` for identity derivation, `chrono` for
timestamps, `serde_json` for typed manifest inputs. **They leave in 1.2b**
(identity derivation to `architecture-ir`, `Timestamp(u64)`, `MetadataMap`),
which is also when the crate doc comment's "its only third-party surface is
`serde`" sentence becomes true again: that sentence is temporarily false as of
this entry and is recorded as a 1.2b follow-up, not edited here.

**Path rewiring — 113 substitutions.**

- Inside the crate, 19 `crate::domain::…` → `crate::…`: `edge` 1, `graph` 3,
  `node` 2, `session` 2, `snapshot` 4, `warnings` 3, `project` 2, `workspace` 2.
- Outside, 94 `crate::domain::…` → `architecture_domain::…` in **8 files**:
  `infrastructure/mod.rs` 11, `models/mod.rs` 8, `application/mod.rs` 7,
  `commands/mod.rs` 3, and the four `#[cfg(test)]` modules
  `infrastructure/indexing_coordinator_tests.rs` 50,
  `infrastructure/manifest_adapters_tests.rs` 8,
  `infrastructure/workspace_discovery_tests.rs` 5,
  `infrastructure/walker_tests.rs` 2.
- `src-tauri/src/lib.rs`: the `mod domain;` declaration removed, nothing else.
  `core/mod.rs`, `error.rs` and `main.rs` contain no `domain` token and were not
  touched. No `crate::domain` remains anywhere in the workspace.

**One manifest change was required and is recorded here.** `src-tauri/Cargo.toml`
carried no `architecture-domain` dependency, so `src-tauri` could not name the
crate at all. It gains exactly one line under `[dependencies]`,
`architecture-domain = { path = "../crates/architecture-domain" }`; nothing else
in that manifest changed (no existing dependency converted to `workspace = true`,
no reordering, `[lib]` untouched, and the `[profile.release]` block it lost in
slice 1.1 stays gone). No other file needed a manifest change. That line and the
four `#[cfg(test)]` modules were **not** in the original 1.2a allowed-edit
surface: the audit that produced that surface read the module roots and never
opened the four test modules, which hold 65 of the 94 outside references. The
move was stopped before the first write, the surface was widened by exactly those
five paths, and only then was any edit made. The non-test share is therefore 29,
not the 8 the handoff estimated, making the outside total 94 rather than 73; the
65-in-the-four-test-modules estimate was exact.

`cargo fmt --all` reformatted only the 8 rewritten files (rustfmt moves
`architecture_domain` into the external import group and reflows three assertions
past 100 columns). Baseline `fmt --check` was clean before the slice, so no
unrelated file was reformatted.

**Toolchain proof — no environment prefix, from the repository root.**
`rustup show active-toolchain` → `1.98.0-x86_64-unknown-linux-gnu (overridden by
'/home/andy/Proyectos/architecture-ide/rust-toolchain.toml')`; `rustc -V` →
`rustc 1.98.0 (88d9e12ae 2026-08-18)`; `cargo -V` → `cargo 1.98.0 (797e8a9bc
2026-08-05)`; `rustfmt -V` → `rustfmt 1.9.0-stable (88d9e12ae1 2026-08-18)`;
`cargo clippy -V` → `clippy 0.1.98 (88d9e12ae1 2026-08-18)`. The pinned toolchain
is now complete, so the `RUSTUP_TOOLCHAIN=stable` workaround L10 had to use is no
longer needed or used.

**Gate.** `cargo check --workspace` exit 0. `cargo test --workspace` exit 0 with
**119 passed, 0 failed**, split across two crates: `architecture-domain` **12**
(`architecture::snapshot::tests` 7, `architecture::warnings::tests` 5 — no other
crate gained tests and the doc-test binaries stay at 0) and `architecture_ide_lib`
**107**; 12 + 107 = 119, unchanged from the pre-slice baseline in L10, with the
zero-test crates unchanged. `cargo clippy --workspace --all-targets -- -D warnings`
exit 0 with zero diagnostics. `cargo fmt --all -- --check` exit 0. Frontend,
untouched by this slice: `bun run test` exit 0 (26 tests, 3 files),
`bun run typecheck` exit 0, `bun run lint` exit 0 with zero problems.

**Two follow-ups for later slices, not touched here.**

1. `crates/architecture-domain/src/architecture/mod.rs:8@sha256:43a2f56e323ac9d5` carries
   `#![allow(dead_code, reason = "public API domain layer")]`. It is harmless now —
   the crate is a real dependency of `src-tauri` — but once 1.3 (models) and 1.4
   (infrastructure) and 1.6 (application) consume it, every public item should have
   a real consumer and this blanket allow should be narrowed in 1.3+ rather than
   left as the crate's permanent posture.
2. The crate doc comment above `lib.rs` (written in 1.1) still promises a
   serde-only surface and names a `DomainError` and an `ArchitectureGraphRepository`
   that do not exist yet. 1.2b restores the first; the second arrives with F2.

No commit, push or branch change; nothing was staged. The working tree carries only
this slice's move plus the pre-existing modifications handed over from L10
(`.gitignore`, `docs/bible/DECISIONS.md`, `eslint.config.js`, the deleted
`src-tauri/Cargo.lock`) and the untracked workspace files created there.

### L12 — Slice 1.2b-1a executed: identity ownership inverted, derivation not yet relocated

On 2026-12-06 the parent split slice 1.2b-1 into **1.2b-1a** (invert identity
ownership — this entry) and **1.2b-1b** (relocate the derivation to
`architecture-ir`). The destination is unchanged and is the option the review
recorded as valid: the domain does not derive identities, callers inject them, and
the IR owns identity. Option 1 was taken as the **end state**, not as one slice,
because the single-slice version was too large to review and moved the gate number.

**The premise that forced the split is recorded here because it is the reason the
slice looks the way it does.** The handoff assumed the six call sites of the four
derivation functions were in `src-tauri`. Verified before any write: **all six were
inside `architecture-domain`** — `edge.rs:121` (`ArchitectureEdge::new`),
`node.rs:275` with the canonical-string builder at `282-315`
(`ArchitectureNode::new`), `snapshot.rs:133` (`SourceSnapshot::new`),
`warnings.rs:155` (`AnalysisWarning::new`) and `warnings.rs:184` (`compute_id`,
reached from `with_file_path:209` and `with_source_location:217` via
`refresh_id:195`). Since DR-001 (O2) forbids the domain → IR edge, the constructors
could not keep deriving. Two options were considered and **rejected in review**:
option 3, a domain digest port (`trait IdentityDigest`) — it adds an abstraction
whose only caller is the constructor that would have to receive it, which is
exactly the "no abstractions without real consumers" rule; and option 4, duplicating
the canonical encodings in both crates for a slice — silent drift. Both rejections
are part of the decision, not of the implementation.

**The trick that made the inversion possible.** While the derivation functions still
live in the domain, no domain **constructor** may call them, but a **caller** can.
So this slice inverts ownership without moving a single line of canonical encoding:
the same byte sequences are computed by free functions, and every constructor takes
the finished id.

**What changed, file by file.** No file was created and no `Cargo.toml` was touched,
so the dependency edge set and the lockfile are byte-identical to L11: `blake3` and
`hex` stay in `architecture-domain` for this slice and leave together in 1.2b-1b.

- `crates/architecture-domain/src/architecture/identifiers.rs` — the four inherent
  derivation methods are gone (`NodeId::from_canonical_identity`,
  `EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content`), the
  node canonical-string builder moved here as the private
  `node_canonical_identity`, and the module gains four free functions
  `node_id(kind, name, qualified_name, workspace_id, project_id, package_id)`,
  `edge_id(source, target, kind)`, `snapshot_id(workspace, file_entries,
  config_hash, analyzer_version, adapter_versions, schema_version)` and
  `warning_id(code, file_path, location, subject, message)`. The deprecated
  `SnapshotId::from_parts` was **deleted outright**, not migrated: the audit found
  zero call sites, which is why the fourth `blake3` site disappears here instead of
  moving. `from_bytes`, `as_bytes`, `hex`, `short_hex`, `Display` and `FromStr` are
  untouched, as are `hex` and `blake3` in the manifest.
- `crates/architecture-domain/src/architecture/mod.rs` — an inline `pub mod identity`
  facade re-exporting the four functions, and
  `crates/architecture-domain/src/lib.rs` re-exports it, so the call path is
  `architecture_domain::identity::*`. **Recorded deviation:** a facade rather than a
  real `src/identity.rs`, because this slice's edit surface enumerated exact paths
  and creating a new file was outside it. The code is not duplicated; 1.2b-1b turns
  the facade into the seam by moving the bodies to the IR.
- `node.rs`, `edge.rs`, `snapshot.rs`, `warnings.rs` — `ArchitectureNode::new`,
  `ArchitectureEdge::new` (plus `resolved`, `external`, `unresolved`, which forward
  to it) and `SourceSnapshot::new` and `AnalysisWarning::new` take the already-derived
  id as their **first parameter**. Every other parameter, the validation and the
  normalisation logic are unchanged. `AnalysisWarning::compute_id` and `refresh_id`
  are deleted and `with_file_path` / `with_source_location` keep the id they were
  given, documented at both methods: a caller whose identity inputs include the path
  or location derives a fresh id with `identity::warning_id` and constructs a new
  value. `SourceSnapshot::new` loses its internal manifest projection and gains
  `SourceSnapshot::identity_entries(&BTreeMap<String, SnapshotFileEntry>)`, so the
  canonical (path, hash, classification discriminant, admitted) projection exists
  once and both the coordinator and the snapshot tests use it.
- `src-tauri/src/infrastructure/mod.rs` — the three call sites the audit predicted:
  `file_warning` derives over `(code, Some(file_path), None, subject, message)` and
  then applies `.with_file_path()`, which no longer refreshes; the `WalkError` arm
  derives over `path.as_deref()` so the presence of a path still splits the identity
  exactly as the old refresh did; the coordinator derives the snapshot id with
  `identity::snapshot_id(&workspace_id, &SourceSnapshot::identity_entries(&file_entries),
  config_hash, env!("CARGO_PKG_VERSION"), &adapter_versions,
  SourceSnapshot::CURRENT_VERSION)` before constructing.
- `src-tauri/src/models/mod.rs` — the DTO test's warning closure derives its id
  explicitly; the assertion it feeds (sorted warning ids) is unchanged.
- `src-tauri/src/infrastructure/indexing_coordinator_tests.rs` — **not edited**.
  `test_session_warnings_carry_deterministic_ids` is the end-to-end proof and it
  passes unchanged.

**Identity preservation — the differential check.** Expected digests were captured
from the **base implementation** (`git show HEAD:src-tauri/src/domain/architecture/
identifiers.rs`, compiled unmodified in a scratch crate) and then re-derived through
the new free functions and the new constructors, in the OS temp directory, never in
the repository:

| Value | Inputs | Base (`HEAD` identifiers.rs) | After 1.2b-1a |
| --- | --- | --- | --- |
| `node` | `Module`, `src/lib.rs`, `crate::lib`, `/workspace` | `ed3669af88cc74105496d85568206fa2fe90700f040101b53a9614c3e98c9bc8` | identical |
| `edge` | node above → `src/other.rs` node, `DependsOn` | `5323b3261cee83804ff6e925c0127716addd9d480288f1ea286bc9d2bdadb484` | identical |
| `warning` | `file_too_large`, `src/main.rs`, `(5,0)`, two messages | `v1\|14:file_too_large\|11:src/main.rs\|3:5:0\|27:File exceeds the size limit\|42:file size 20 exceeds the limit of 10 bytes` | identical |
| `snapshot` | 2 files, `[7;32]` config, `0.1.0`, 2 adapters, schema 1 | `59bddc85afea0772d214c8970e8d5507a85fbb62336665908102bd7ea2c28d5c` | identical |
| end-to-end snapshot | same inventory through `SourceSnapshot::new` | `50e47800cd788fc7ecb563dc9e43277e196b50618625d89050475f4f96ee22ff` | identical |

**One discovery worth carrying into 1.2b-1b.** The canonical edge-kind token is
`format!("{:?}", kind).to_lowercase()`, which yields `"dependson"`, **not** the serde
snake_case `"depends_on"`. The differential check caught the author's own first
baseline, which had passed the serialized form and produced a wrong expected digest.
`edge_id` therefore keeps the `Debug`-based token and decides it internally instead
of accepting a `&str`. When the IR takes a plain kind token in 1.2b-1b, that token
must remain the `Debug`-lowercase form or every edge identity in the workspace
changes silently.

**Tests.** The five `warnings` tests and the snapshot identity test stay where they
are, because derivation still lives in the domain. Exactly **one** existing test had
to change: `test_warning_identity_covers_code_path_location_and_message`
(`warnings.rs:363` before this entry). It asserted the old refresh behaviour —
`other_path = base.clone().with_file_path(...)` followed by
`assert_eq!(other_path.id, other_path.compute_id())` — which is precisely the
behaviour this slice removes, so it now derives `warning_id` per variant and asserts,
as before, that code, path, line and column each change the identity. Its intent and
count are preserved. `test_warning_identity_is_the_canonical_content_encoding` still
pins the exact canonical string, so the encoding is still fixed by a test.

One test was added, the regression guard for the new contract:
`test_mutating_identity_bearing_content_keeps_the_given_id` — `with_file_path` keeps
the given id, a caller that re-derives gets the identity of the new content, and the
two differ.

**Gate, every command from the repository root with no environment prefix on the
pinned 1.98.0 toolchain.** `cargo check --workspace` exit 0.
`cargo test --workspace` exit 0 with **120 passed, 0 failed**: `architecture-domain`
**13** (snapshot 7, warnings 6), `architecture_ide_lib` **107**, all other crates and
all doc-test binaries 0. 12 + 107 = 119 was the L11 baseline, plus the one new test
= 120, with **zero lost**. `cargo clippy --workspace --all-targets -- -D warnings`
exit 0 with zero diagnostics. `cargo fmt --all -- --check` exit 0.
`bun run test` exit 0 (26 tests, 3 files); `bun run typecheck` exit 0;
`bun run lint` exit 0 with zero problems.

**Dependency change: none, by design.**
`cargo tree -p architecture-domain --depth 1 -e normal` still lists exactly
`blake3 v1.8.9`, `chrono v0.4.45`, `hex v0.4.3`, `serde v1.0.229`,
`serde_json v1.0.154`. `architecture-ir` was **not created**, no edge was added in
either direction, and no lockfile entry changed.

**Carried forward, explicitly.**

1. **1.2b-1b (identity relocation).** Move the free functions and
   `node_canonical_identity` to `architecture-ir::identity` with their canonical
   input structs; turn the domain `identity` facade into the wrapping seam or delete
   it; remove `blake3` and `hex` from `crates/architecture-domain/Cargo.toml`.
   `IDENTITY_SCHEME_VERSION` (`identifiers.rs:23`) is still consumed in this slice by
   the four identity functions and the node canonical string, but once the identity
   module leaves the domain the remaining code is only `from_bytes`/`as_bytes`/
   `hex`/`short_hex`/`Display`/`FromStr`, so the constant has **no production
   consumer in the domain** and its own warning tests are the only remaining users.
   1.2b-1b must decide whether it moves to the IR as the identity schema version
   (recommended: it is identity-scheme data, not domain data) or is removed with the
   derivation.
2. **1.2b-1b also owns the edge-token caution above**, and the `architecture-domain`
   crate-doc sentence that claims a serde-only third-party surface. That sentence is
   still false after this slice — `blake3`, `hex`, `chrono` and `serde_json` are all
   still in the manifest — so it was deliberately **not** reworded here; it becomes
   true in two steps, hashing in 1.2b-1b and `chrono`/`serde_json` in 1.2b-2/1.2b-3.
3. **1.2b-2 / 1.2b-3, untouched.** `chrono` (`workspace/mod.rs`) and `serde_json`
   (`node.rs`, `session.rs`, `warnings.rs`) were not touched, and `MetadataMap` does
   not exist.

No commit, push or branch change; nothing was staged. The only repository paths this
entry changed are the ten `.rs`/`.md` files listed above; the digest proofs ran in
`/tmp` scratch crates, which the parent can remove.

### L13 — Slice 1.2b-1b executed: the identity derivation moved to `architecture-ir`

On 2026-12-06 the identity derivation left `architecture-domain`. This is the second
half of the inversion L12 started: L12 removed derivation from every domain
constructor, this entry removes it from the domain **crate**. `architecture-ir` — the
crate L12 recorded as deliberately absent — is created here, and the domain holds no
hashing code at all: no `blake3`, no `hex`, no identity function, no scheme constant.

**The constraint that shaped the design.** DR-001 (log entry L7) forbids the edge in
**both** directions: the domain must not depend on the IR, and the IR must not depend
on the domain. That rules out both shortcuts — no thin domain wrappers that call the
IR, and no second identity module in the domain — and forces three consequences, all
implemented here:

1. The four functions return **raw material**: `node_id`, `edge_id` and `snapshot_id`
   return `architecture_ir::identity::Digest`, a 32-byte newtype with
   `From<Digest> for [u8; 32]`; `warning_id` returns the canonical `String`. No IR
   signature names `NodeId`, `EdgeId`, `SnapshotId` or `WarningId`.
2. `architecture_domain::architecture::identity`, its facade in
   `architecture/mod.rs` and the `pub use architecture::identity` re-export in
   `lib.rs` are **deleted**.
3. Every IR input struct holds primitives only. Where the domain exposes canonical
   material (`SourceSnapshot::identity_entries`) the *caller* maps it field by field
   into `SnapshotFileIdentity`, so no domain type reaches an IR signature.

**What changed, file by file.**

- `crates/architecture-ir/Cargo.toml`, `crates/architecture-ir/src/lib.rs` — **new**
  crate (10 and 18 lines). The manifest declares `serde`, `blake3`, `hex` and
  `thiserror` as `workspace = true`, exactly the four the F1 gate allows. All four
  have a real use: `blake3` hashes, `hex` powers `Digest::to_hex`/`FromStr`, `serde`
  derives on `Digest`, `thiserror` backs `DigestHexError`. It is already a workspace
  member through `crates/*`, so the root manifest is untouched.
- `crates/architecture-ir/src/identity.rs` — **new**, 794 lines including tests. It
  holds `IDENTITY_SCHEME_VERSION` (moved intact from the domain), the `Digest`
  newtype, the four input structs (`NodeIdentity`, `EdgeIdentity`,
  `SnapshotFileIdentity`, `SnapshotIdentity`, `WarningIdentity`), the four free
  functions and the private `node_canonical_identity` builder. The encodings are
  byte-for-byte the ones L12 measured: same scheme-version prefix, same `|`-joined
  node string, same length-prefixed warning string, same path- and adapter-sorted
  snapshot hashing.
- `crates/architecture-domain/Cargo.toml` — `blake3` and `hex` **removed**. Only
  `serde`, `serde_json` and `chrono` remain, with a comment naming the slices that
  remove the last two.
- `crates/architecture-domain/src/architecture/identifiers.rs` — the const, the four
  functions and `node_canonical_identity` are gone. `hex` use is replaced by a
  hand-written lowercase codec (`encode_lower_hex`, `decode_digest_hex`,
  `decode_hex_digit`) and `hex::FromHexError` by `IdParseError`
  (`InvalidLength { length }`, `InvalidHexDigit { index, byte }`, `Display` +
  `std::error::Error`, no dependency). Rejection semantics are the ones the crate
  had: exactly 64 characters, both letter cases accepted, wrong length and non-hex
  rejected. Only `NodeId` and `EdgeId` implement `FromStr` and both were rewired;
  `SnapshotId` never had one.
- `crates/architecture-domain/src/architecture/{edge,node}.rs` — the explicit
  canonical-token table (below) plus its test. `ArchitectureNode::new`,
  `ArchitectureEdge::new` and `SourceSnapshot::new` keep their L12 signatures; only
  their doc comments changed, because the `crate::identity::*` intra-doc links no
  longer resolve and because a stale link would be a lie about where derivation
  lives.
- `crates/architecture-domain/src/architecture/{snapshot,warnings}.rs` — doc comments
  only on the production side. Tests: the four warning identity tests moved to the
  IR (they test the derivation, which now lives there), the domain keeps the two
  tests that pin *domain* behaviour — `with_file_path`/`with_source_location` keep
  the given id, and the collection orders by identity — now passing identities as
  literals instead of deriving them.
- `crates/architecture-domain/src/architecture/mod.rs`, `src/lib.rs` — the identity
  facade and its re-export deleted, `IdParseError` re-exported beside the ids, and
  the crate doc reworded (item 7 below).
- `src-tauri/Cargo.toml` — one line: `architecture-ir = { path = "../crates/architecture-ir" }`.
- `src-tauri/src/infrastructure/mod.rs` — the three call sites (`file_warning`, the
  `WalkError` arm, the coordinator's snapshot derivation) now build the IR input
  structs and wrap the result with `WarningId(...)` / `SnapshotId::from_bytes(...)`.
  The coordinator maps `identity_entries` into `SnapshotFileIdentity` one field at a
  time. The imports moved into the `indexing_coordinator` module that uses them, so
  the crate root import list is unchanged.
- `src-tauri/src/models/mod.rs` — the DTO test's warning closure derives through the
  IR; the identity imports moved into `mod tests`, where they are used.
- `src-tauri/src/infrastructure/indexing_coordinator_tests.rs` — **unchanged**, and
  proven so: it was instrumented once with a temporary capture test for the
  end-to-end differential below and restored byte-identically
  (`sha256 dfde17cc72d757e786a8624019e7eb9d357e0dc0fb9a996b15ff9e48243adfcd`, the
  digest of the file as handed over). No `git` command touched it.

**The edge-token landmine, closed.** Edge identity used
`format!("{:?}", kind).to_lowercase()`, which yields `dependson`, not the serde
snake_case `depends_on`. Carrying a `Debug`-derived string across a crate boundary
would have made that behaviour invisible and rename-fragile, so `EdgeKind` gains an
explicit `canonical_token()` and the IR takes the token as `&str`:

| Variant | Canonical token | Serde `snake_case` | Note |
| --- | --- | --- | --- |
| `Contains` | `contains` | `contains` | identical |
| `Imports` | `imports` | `imports` | identical |
| `DependsOn` | `dependson` | `depends_on` | **deliberately not the serde form** |
| `Calls` | `calls` | `calls` | identical |
| `Implements` | `implements` | `implements` | identical |
| `Extends` | `extends` | `extends` | identical |

`test_edge_kind_canonical_tokens` asserts the six literals, so renaming a variant can
never silently change an identity, and `test_edge_kind_canonical_tokens_are_distinct`
asserts the tokens are pairwise distinct, that `dependson` is present and that
`depends_on` is not. The IR adds the other half:
`test_edge_identity_is_sensitive_to_the_kind_token` proves the two forms produce
different digests, and the captured-digest test fixes the `dependson` form.

**One deliberate extension beyond the mandate, recorded.** The same landmine exists
for node identity (`ExternalDependency` → `externaldependency`, not the snake_case
form) and there is no reason to keep one enum safe and the other fragile, so
`NodeKind::canonical_token()` and its two tests are added symmetrically. It is not a
second identity implementation: it is the token producer the IR's `&str` parameter
needs.

**Identity preservation — the differential check.** The values were captured from the
implementation that ran before this entry (the L12 code, compiled unmodified in a
scratch crate in the OS temp directory) and then re-derived through
`architecture_ir::identity::*`. Every expected digest is now a literal in an IR test,
so the guard survives the scratch directories.

| Value | Inputs | Captured before this slice | After the move |
| --- | --- | --- | --- |
| `node` | token `module`, name `src/lib.rs`, qualified name `crate::lib`, workspace `/workspace`, no project, no package | `ed3669af88cc74105496d85568206fa2fe90700f040101b53a9614c3e98c9bc8` | identical |
| `edge` | that node → (`module`, `src/other.rs`, `crate::other`), token `dependson` | `5323b3261cee83804ff6e925c0127716addd9d480288f1ea286bc9d2bdadb484` | identical |
| canonical warning string | code `file_too_large`, path `src/main.rs`, location `(5, 0)`, subject `File exceeds the size limit`, message `file size 20 exceeds the limit of 10 bytes` | `v1\|14:file_too_large\|11:src/main.rs\|3:5:0\|27:File exceeds the size limit\|42:file size 20 exceeds the limit of 10 bytes` | identical |
| `snapshot` | 2 files (`Cargo.toml` `[3; 32]` Manifest admitted, `src/a.rs` `[1; 32]` SourceCode admitted), config `[7; 32]`, analyzer `0.1.0`, adapters `cargo`+`npm` at `0.1.0`, schema 1, workspace `/workspace` | `818ba03b0294128f750f2bc6e726fc3f5293563bf78831f1c538665f6844ed6b` | identical bytes for that identical input, and pinned as an IR literal |
| end-to-end coordinator snapshot | `IndexingCoordinator::run_indexing` over the fixture at `$TMPDIR/archide-1-2b-1b-differential` (`Cargo.toml`, `src/main.rs`, `blob.bin`, `max_file_size: 8`) | `83baeda32464b8c17bcf16db8b6e028d456512e39becc6cb12ad5792b9c13adb` | identical bytes in that session (same path, before and after); the literal is not reproducible elsewhere — see the correction below |

The first three reproduce the L12 table **byte-for-byte**, including the `dependson`
token.

**Correction to L12 and L13, recorded with slice 1.2b-2 (entry L14).** L12 recorded
only the *shape* of the snapshot identity inputs, so two of its literals cannot be
re-derived. That is a record-keeping defect, not a defect of any move, and it is
corrected here.

(a) **The two snapshot literals in L12 (`59bddc85…`, `50e47800…`) are superseded.**
They were recorded from an input that was never fully captured and are superseded by
the values observed in 1.2b-1b: `818ba03b…` for the snapshot row, whose full
canonical input is the one this table records, and `83baeda3…` for the end-to-end
row. No constant was adjusted to hide the difference. The evidence that L12's input
was never fully captured: L12 records the snapshot input as "2 files, `[7;32]`
config, `0.1.0`, 2 adapters, schema 1" and the path, content hash, classification and
admission flag are all identity inputs — two reconstruction sweeps against the
**pre-change** implementation (about 500 candidate inventories × 6 adapter sets × 3
workspaces × 2 analyzer versions, plus a probe using the BLAKE3 hashes of the real
fixture contents) produced no combination yielding `59bddc85…`; and L12's end-to-end
row is a coordinator run whose workspace path is a `TempDir` path, which differs on
every run and therefore cannot be reproduced by construction.

(b) **The invariant that actually matters is not that a historical literal reappears;
it is that the pre-change and post-change implementations produce identical bytes for
identical inputs.** That is proved for both values: each was printed by the pre-change
code and reprinted by the post-change code with the same inputs, and `818ba03b…` is
additionally pinned as a literal in `architecture_ir::identity`'s captured-digest
test, so the guard outlives every scratch directory. Neither row is a failure of the
move; both are evidence for it.

(c) **Future identity captures must record the full canonical input, not its shape**:
for a snapshot, the workspace string, every file entry as `(path, content hash,
classification, admitted)`, the config hash, the analyzer version, the adapter list
and the schema version, together with the exact fixture bytes. Anything less cannot
be re-derived, as the `59bddc85…` reconstruction sweeps showed.

One consequence of (c) was found while re-deriving these values in 1.2b-2: `$TMPDIR`
is a session-scoped random directory, and the workspace path is an identity input, so
`83baeda3…` is valid for the run that produced it and cannot be reproduced in another
session. L14 replaces it as the durable record with a fixed-path end-to-end value
captured together with its full input. `83baeda3…` remains the observed 1.2b-1b
result, and L13's claim that the relocation changed no bytes is intact.

**Tests.** 140 passed, 0 failed, up from 120 with zero lost: `architecture-domain`
**19**, `architecture-ir` **14**, `architecture_ide_lib` **107**, every other crate
and every doc-test binary 0.

- `architecture-domain` 19 = snapshot 7, warnings 2, `identifiers` 6, edge 2, node 2.
  Ten tests are new (2 edge token, 2 node token, 6 hex codec: round trip and
  rejection for `NodeId` and `EdgeId` plus the error's `Display`), and four left for
  the IR, so 13 − 4 + 10 = 19.
- `architecture-ir` 14 = node 3, edge 2, snapshot 3, warning 4, digest hex 2. Four
  moved from the domain (warning determinism, canonical encoding, input coverage,
  version marker) and ten are new: the three captured digests, the pinned node
  canonical string, node input coverage, edge token sensitivity, snapshot ordering,
  snapshot input coverage, `Digest` round trip and `Digest` rejection.
- One existing domain test changed meaning and is recorded here:
  `test_snapshot_identity_ignores_created_at` became
  `test_snapshot_identity_entries_are_the_canonical_projection`, because the domain
  can no longer derive anything to compare. It still pins the same fact from the
  domain side — `created_at`, `size`, `modified`, `language`, `parsed` and
  `skip_reason` never reach the projection — and additionally asserts that each of
  the four identity fields does. The derivation half of the claim now lives in
  `architecture-ir`, where the input struct has no metadata field to leak.
  `test_session_warnings_carry_deterministic_ids`
  (`src-tauri/src/infrastructure/indexing_coordinator_tests.rs:684`) passes
  unchanged.

**Gate, every command from the repository root with no environment prefix on the
pinned 1.98.0 toolchain.** `cargo check --workspace` exit 0. `cargo test --workspace`
exit 0 with 140 passed, 0 failed (per-crate counts above). `cargo clippy --workspace
--all-targets -- -D warnings` exit 0 with zero diagnostics. `cargo fmt --all --
--check` exit 0. `bun run test` exit 0 (26 tests, 3 files); `bun run typecheck` exit
0; `bun run lint` exit 0 with zero problems.

**Dependency change, proved both ways.**

```text
$ cargo tree -p architecture-domain --depth 1 -e normal
architecture-domain v0.1.0 (…/crates/architecture-domain)
├── chrono v0.4.45
├── serde v1.0.229
└── serde_json v1.0.154

$ cargo tree -p architecture-ir --depth 1 -e normal
architecture-ir v0.1.0 (…/crates/architecture-ir)
├── blake3 v1.8.9
├── hex v0.4.3
├── serde v1.0.229
└── thiserror v2.0.21
```

The domain lists neither `blake3` nor `hex`. Neither direction of the forbidden edge
exists: the full normal trees contain no `architecture-ir` under the domain and no
`architecture-domain` under the IR, and `cargo tree -p architecture-domain -i
architecture-ir` and `cargo tree -p architecture-ir -i architecture-domain` both fail
with `package ID specification … did not match any packages`, which is the invert
query's way of saying the package is not in the graph. `src-tauri` gains the single
path dependency on `architecture-ir`; nothing else in the workspace changed its edges.

**Item 6 and item 7 of the slice.** `IDENTITY_SCHEME_VERSION` moved to
`architecture_ir::identity` as the identity schema version — recorded here as
required. It has no domain consumer left after this entry, and the warning tests that
used it are now IR tests. The `architecture-domain` crate doc no longer claims a
serde-only third-party surface: it states the permitted surface as `serde` **plus**
`chrono` and `serde_json`, and names 1.2b-2 and 1.2b-1c/1.2b-3 as the slices that
remove them, so it describes the manifest it actually has.

**Carried forward, explicitly.**

1. **`chrono` leaves in 1.2b-2** (`workspace/mod.rs`) and **`serde_json` in
   1.2b-1c/1.2b-3** (`node.rs`, `session.rs`, `warnings.rs`). Neither was touched
   here, `MetadataMap` does not exist, and `serde_json` is still in the domain
   manifest; the crate doc says so instead of pretending otherwise.
2. **`node_id` and `edge_id` have no production caller yet.** The derivation call
   sites are exactly the four L12 left: three in `src-tauri/src/infrastructure/mod.rs`
   (`file_warning`, the `WalkError` arm and the coordinator's snapshot) and one in
   `src-tauri/src/models/mod.rs`, a DTO test. Nodes and edges are not derived anywhere
   in production today; their functions exist for F2 and are pinned by the captured
   digests until a caller arrives.
3. **`Digest` is new public API.** It is the transfer type the DR-001 constraint
   requires (raw material, convertible to `[u8; 32]`), not an abstraction with a
   single speculative consumer: it is used by all three digest-returning functions
   and by the domain seam at four call sites.

**Interruption, recorded for accuracy.** The run that produced this slice was
terminated by a harness timeout after every source and documentation edit was already
in the tree and before the final gate report was delivered. Nothing was left
half-written: the follow-up pass found `cargo check --workspace` clean, re-ran the
whole gate once (all seven commands, results above) and the only further change was
removing one unnecessary `#[allow]` from the IR test module. No gate command was
abandoned for time, and no command was run twice.

No commit, push or branch change; nothing was staged. Untracked scratch used for the
differential check lives outside the worktree in `/tmp` and the parent can remove it;
the fixed-path fixture directory the end-to-end capture created was removed by the
capture test itself.

### L14 — Slice 1.2b-2 executed: the domain lost `chrono` and gained a `Timestamp` value type

On 2026-12-06 `chrono` left `architecture-domain`. The domain now stores instants as
milliseconds since the Unix epoch in its own value type, it holds no clock, and
`Workspace::new` takes the instant instead of reading it. `serde_json` stays until
1.2b-3. The identity encodings were not touched.

**What changed, file by file.**

- `crates/architecture-domain/src/time.rs` — **new**, 95 lines including tests.
  `Timestamp(u64)`, epoch milliseconds, with `EPOCH`, `from_millis` and `as_millis`,
  and `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize,
  Deserialize` derived. `#[serde(transparent)]` makes the wire form a plain integer.
  Deliberately absent: clock access, formatting, timezone, calendar arithmetic — the
  type is a value, not a clock, and its doc comment says so.
- `crates/architecture-domain/src/lib.rs` — `pub mod time;` and
  `pub use time::Timestamp;`. The crate doc is reworded again: `serde_json` is now
  **the only remaining third-party crate**, and the doc names 1.2b-3 as the slice
  that removes it. It also states that the crate holds no clock and no formatter, so
  it describes the manifest and the behaviour it actually has.
- `crates/architecture-domain/src/workspace/mod.rs` — `created_at: Timestamp` and
  `last_indexed_at: Option<Timestamp>` replace the two
  `chrono::DateTime<chrono::Utc>` fields, and `Workspace::new(root_path, created_at)`
  takes the instant; `chrono::Utc::now()` is gone, so the constructor is a pure
  function of its inputs. The doc comment says whoever reads the wall clock converts
  it to a `Timestamp` before calling. A test module is added (the module had none).
- `crates/architecture-domain/Cargo.toml` — `chrono` removed; the comment now records
  `serde_json` as the last third-party crate, due to leave in 1.2b-3.
- `src-tauri/src/infrastructure/mod.rs` — the clock read moved to the boundary: the
  `workspace_discovery` module gains a private `now_timestamp()` that reads
  `chrono::Utc::now().timestamp_millis()` and converts to `Timestamp`, falling back to
  `Timestamp::EPOCH` for a pre-epoch value with no representation. `open_workspace`
  passes it to `Workspace::new`.
- `src-tauri/src/models/mod.rs` — a private `rfc3339(Timestamp) -> String` renders the
  chrono RFC3339 form for `WorkspaceDTO`, so the human-readable DTO output is
  preserved; a value the calendar cannot represent renders as the epoch instead of
  panicking inside a DTO conversion. One new test.
- `src-tauri/Cargo.toml` — **unchanged**: it already declared `chrono` directly, and
  `cargo tree -i chrono` shows `architecture-ide` as its only consumer in the
  workspace. No crate *gained* the dependency in this slice; the edge that already
  existed is now the one that owns both the clock read and the formatting, which is
  what a boundary is for.

**Identity preservation — the differential.** The invariant is that the pre-change and
post-change implementations produce identical bytes for identical inputs. Node, edge
and snapshot were re-derived first: the three captured digests are literals in
`architecture_ir::identity`'s tests and all 14 IR tests pass, so they are re-proved on
every run.

| Value | Required literal | This slice |
| --- | --- | --- |
| `node` | `ed3669af88cc74105496d85568206fa2fe90700f040101b53a9614c3e98c9bc8` | **match** (pinned IR test passes) |
| `edge` | `5323b3261cee83804ff6e925c0127716addd9d480288f1ea286bc9d2bdadb484` | **match** (pinned IR test passes) |
| `snapshot` | `818ba03b0294128f750f2bc6e726fc3f5293563bf78831f1c538665f6844ed6b` | **match** (pinned IR test passes) |
| end-to-end coordinator snapshot | `83baeda32464b8c17bcf16db8b6e028d456512e39becc6cb12ad5792b9c13adb` | **mismatch**, cause diagnosed below; superseded by a fully recorded value |

The end-to-end value could not be reproduced, and the cause is not the move: the
workspace path is an identity input and L13's fixture lived at
`$TMPDIR/archide-1-2b-1b-differential`, where `$TMPDIR` is a session-scoped random
directory (`/tmp/gp…/…`), so the literal is bound to a path nobody recorded. That is
the same defect figure (c) of the new L12/L13 correction note describes, now for
1.2b-1b's own number. It was verified rather than assumed: the real
`IndexingCoordinator::run_indexing` was run over the same inventory at seven candidate
workspace paths, before and after this slice, and the digests are

| Workspace path | Digest, pre-change | Digest, post-change |
| --- | --- | --- |
| `/tmp/archide-1-2b-2-differential` | `10393ec0184aa3961b0f32d965c0439e75c6172bbc09d2e60d0ae3022c6a01ed` | identical |
| `/tmp/archide-1-2b-1b-differential` | `748c0ac669c65cce8fee09e10557814085c882623f4038935bb5b460c52d5c1a` | identical |
| `/tmp/gpIC73Q2/gaRAPFd9/archide-1-2b-1b-differential` | `03a8215b78bdb1151fd27585d65658e344baf3fdff7817030e36610e3127bde3` | identical |
| `/tmp/gpIC73Q2/archide-1-2b-1b-differential` | `21e2059a4ae4f482abb188df23ca9be397f56895933a140e5d7dd5d11577a6d0` | identical |
| `/tmp/gpU1yK9I/archide-1-2b-1b-differential` | `e858c7f6dc4305c7a82afd960645e12acc5ecb96cdc6688728dae30dfc0c4e5a` | identical |
| `/tmp/gentle-pi-1000/archide-1-2b-1b-differential` | `a447a8ffde7612dae2c4f9ba6a86f00905b81c74c2444fef897a92a97cb2d5db` | identical |
| `/tmp/archide-1-2b-1b-differential-fixture` | `a1994194a01ef16c9b95bf7c711f6af82faa29dcd32bcb53bbf94165a41a51ec` | identical |

Seven inputs, fourteen prints, seven distinct digests and no difference between pre-
and post-change at any single input: the path is what moves the digest, and this slice
moves nothing. A bounded search of `/tmp` for the L13 fixture path found no residue,
so the old random directory cannot be named.

**The durable end-to-end record, with the full canonical input** (figure (c)), as
required for future captures. Fixture at `/tmp/archide-1-2b-2-differential`, created
by the capture: `Cargo.toml` =
`[package]\nname = "warned"\nversion = "0.1.0"\nedition = "2021"\n` (61 bytes),
`src/main.rs` = `fn main() {}\n` (13 bytes), `blob.bin` = `[0xFF, 0xFE, 0xFD, 0xFC]`
(4 bytes), plus the `.archide.ignore` the discovery service generates (421 bytes — an
input L13 never recorded at all). `IndexingConfig { max_file_size: 8, ..default() }`.
Canonical identity entries, in path order, each as `(path, content hash,
classification discriminant, admitted)`:

```text
(.archide.ignore, 0000…0000, 8 = Oversized, false)
(Cargo.toml,      0000…0000, 8 = Oversized, false)
(blob.bin,        0000…0000, 6 = Binary,    false)
(src/main.rs,     0000…0000, 8 = Oversized, false)
```

`config_hash` `2e6911b24385271e9bbff954c9c877344d149f98599e67e8dbcd80f60808899f`,
analyzer `0.1.0`, adapters `cargo`, `npm`, `pnpm`, `typescript` at `0.1.0`, schema 1,
workspace `/tmp/archide-1-2b-2-differential` → snapshot
`10393ec0184aa3961b0f32d965c0439e75c6172bbc09d2e60d0ae3022c6a01ed`, identical
pre-change and post-change. Every content hash is zero because `max_file_size: 8`
makes all four entries unadmitted, so the fixture bytes drop out of the identity
entirely and the entry list above *is* the whole input.

**Serialisation change, recorded as a deliberate consequence.** `created_at` and
`last_indexed_at` changed wire representation from an RFC3339 string to a `u64`
millisecond count. Nothing stored breaks, because there is no persistence yet. The DTO
boundary keeps the human-readable form it exposed before — `WorkspaceDTO.created_at`
and `last_indexed_at` are still RFC3339 `String`s and the rendering is still chrono's
`to_rfc3339()` — with one honest difference: the domain now stores milliseconds, so a
sub-millisecond fraction that `Utc::now()` used to render as up to nine digits is
rounded at the boundary to millisecond precision. `test_workspace_dto_renders_instants_as_rfc3339`
pins the exact output (`2023-11-14T22:13:20.123+00:00`) and asserts it equals the
`chrono` rendering of the same instant, and that a never-indexed workspace still
converts to `None`.

**Tests.** 144 passed, 0 failed, up from 140 with zero lost: `architecture-domain`
**22**, `architecture-ir` **14**, `architecture_ide_lib` **108**, every other crate
and every doc-test binary 0. Four tests are new: 2 in `time` (serde round trip as a
plain integer; ordering across the range including `EPOCH` and `u64::MAX`), 1 in
`workspace` (a workspace built twice from the same `Timestamp` is equal, which pins the
removal of the ambient clock read), 1 in `models` (the DTO keeps its RFC3339 output).
No existing test was changed.

**Gate, every command from the repository root with no environment prefix on the
pinned 1.98.0 toolchain.** `cargo check --workspace` exit 0. `cargo test --workspace`
exit 0 with 144 passed, 0 failed. `cargo clippy --workspace --all-targets -- -D
warnings` exit 0 with zero diagnostics. `cargo fmt --all -- --check` exit 0.
`bun run test` exit 0 (26 tests, 3 files); `bun run typecheck` exit 0; `bun run lint`
exit 0 with zero problems. `cargo fmt --all -- --check` first reported two diffs, both
in lines this slice added; `cargo fmt --all` was applied and every Rust command above
was then re-run on the formatted tree.

**Dependency change, proved.**

```text
$ cargo tree -p architecture-domain --depth 1 -e normal
architecture-domain v0.1.0 (…/crates/architecture-domain)
├── serde v1.0.229
└── serde_json v1.0.154

$ cargo tree -i chrono -e normal --workspace
chrono v0.4.45
└── architecture-ide v0.1.0 (…/src-tauri)
```

`chrono` is gone from the domain and its only consumer in the workspace is
`architecture-ide`, which already declared it; no crate gained the dependency, and the
`chrono` entry stays in `[workspace.dependencies]` because the host still uses it.
`architecture-ir` is untouched (`blake3`, `hex`, `serde`, `thiserror`).

**Carried forward.**

1. **1.2b-3 owns `serde_json`** in the domain: `node.rs:241` (`NodeAttributes.extra`),
   `session.rs:104` (`IndexingConfig.language_config`) and `warnings.rs:142`
   (`AnalysisWarning.context`). `MetadataMap` does not exist and was not created;
   nothing about identity was touched.
2. **One ambient clock read is still in the domain and is *not* `chrono`:**
   `SourceSnapshot::new` (`crates/architecture-domain/src/architecture/snapshot.rs:127@sha256:75a87f3abd93d2fe`)
   calls `std::time::SystemTime::now()` for `created_at`, redundant work now that the
   caller derives the identity before constructing. It is outside this slice's
   mandate (`Workspace::new` was the named call site) and removing it means changing
   `SourceSnapshot::new`'s signature and its three call sites, so it is reported, not
   changed. `created_at` is metadata and is excluded from identity either way, so no
   digest depends on it.
3. **`architecture-models` still does not consume the DTOs.** `WorkspaceDTO` and the
   rest live in `src-tauri/src/models/mod.rs`; moving them into
   `architecture-models` is a later slice, so the `chrono` formatting edge is on the
   host today and moves with the DTOs when they move.

No commit, push or branch change; nothing was staged. Two temporary capture tests were
added to `src-tauri/src/infrastructure/indexing_coordinator_tests.rs` and removed
again; the file is byte-identical to the state it was handed over in
(`sha256 dfde17cc72d757e786a8624019e7eb9d357e0dc0fb9a996b15ff9e48243adfcd`). Their
fixture directories lived in `/tmp` and were removed by the capture tests themselves;
no scratch path remains in `/tmp` or in the worktree.

### L15 — Slice 1.2b-3 executed: the domain lost `serde_json` and gained typed metadata

On 2026-12-06 `serde_json` left the runtime manifest of `architecture-domain`. The
three untyped metadata fields became `MetadataMap`/`MetadataValue` — a closed enum over
a `BTreeMap` with finite-only floats and a schema version — and the JSON conversion
moved to `architecture-models`, which stopped being a doc stub. The crate now has
**exactly one normal dependency**: `serde`. `serde_json` remains only as a
`[dev-dependencies]` entry so the `time` tests can round-trip a `Timestamp`; it is not
in the normal graph a consumer of the domain compiles against. Identity was not touched.

**The four replaced sites.**

| File:line | Before | After |
| --- | --- | --- |
| `crates/architecture-domain/src/architecture/node.rs:241@sha256:47eafcd2bf5d0677` | `extra: HashMap<String, serde_json::Value>` (`#[serde(flatten)]`) | `extra: MetadataMap` (still flattened) |
| `crates/architecture-domain/src/architecture/session.rs:104@sha256:fabc0a78ca07c566` | `language_config: HashMap<String, serde_json::Value>` | `language_config: MetadataMap` |
| `crates/architecture-domain/src/architecture/warnings.rs:142@sha256:107c084e200b55ab` | `context: HashMap<String, serde_json::Value>` | `context: MetadataMap` |
| `crates/architecture-domain/src/architecture/warnings.rs:220@sha256:522d2e6d3c33fafd` | `with_context(key: String, value: serde_json::Value)` | `with_context(key: String, value: MetadataValue)` |

Line numbers are unchanged because each import replacement kept its line count. The
`HashMap` import left all three modules.

**The model — `crates/architecture-domain/src/metadata.rs`, new, 426 lines including
tests.** `MetadataMap` is a newtype over `BTreeMap<String, MetadataValue>`, not a hash
map, because the canonical encoding needs a defined key order and the determinism
contract forbids an incidental map order. It serialises `#[serde(transparent)]` as a
plain object, so the wire shape of the three fields is still an object; what changed is
that the content is typed and the key order is the key order. `MetadataValue` is a
closed enum — `Null`, `Bool`, `Int(i64)`, `Float(FiniteFloat)`, `Str`, `List`,
`Nested(MetadataMap)` — so no shape outside the declared vocabulary can enter domain
state. `FiniteFloat` keeps its number private: the only ways to build one are
`FiniteFloat::new` and deserialisation, and both reject `NaN` and both infinities with
the typed `MetadataError::NonFiniteFloat`, which makes "a canonical encoding never
carries a non-finite float" structural instead of a convention. `METADATA_SCHEMA_VERSION`
is `1`, re-exported from the crate root and mirrored as `MetadataMap::SCHEMA_VERSION`, so
the encoding is delimited and versioned. The crate root re-exports all five names and
the crate doc now says the domain has one normal dependency, that metadata is typed, and
that JSON conversion is a frontier concern.

**Two traps that were verified, not assumed.** `time.rs:43` and `:46` use `serde_json`
inside a test to round-trip a `Timestamp`; with `serde_json` out of the runtime manifest
they stopped compiling, so `serde_json` was added under `[dev-dependencies]` and the test
was kept unchanged — that test still passes. The `Cargo.toml` comment that said
`serde_json` "leaves in slice 1.2b-3" was rewritten so the manifest and the comment agree.

**Conversion boundary — `crates/architecture-models/src/metadata.rs`, new, 303 lines
including tests.** `to_json`, `to_json_value`, `from_json`, `from_json_value` and the
typed `MetadataConversionError` (`NonFiniteFloat`, `IntegerOutOfRange`,
`ExpectedObject`). The domain-to-JSON direction is total; the JSON-to-domain direction is
fallible because a `serde_json::Value` can hold a `u64` above `i64::MAX`, and that is
refused rather than rounded through `f64`. Trait impls (`From<&MetadataMap> for Value` and
friends) are **not** possible: the orphan rule forbids them because neither type is
defined in `architecture-models`, so the conversion is a function surface and the module
doc says so. `crates/architecture-models/Cargo.toml` gained `serde_json` as a normal
workspace dependency — conversion is that crate's job — and `src/lib.rs` now declares
`pub mod metadata;` and documents that models converts at the frontier and never becomes
the internal model. **Transport never sees the domain metadata type directly**: it carries
bytes or a JSON-shaped value and converts through this module.

**Six conversion tests, every variant in both directions.** `Null`, `Bool`, `Int`,
`Float`, `Str`, `List`, `Nested` each convert domain→JSON to the declared shape and
JSON→domain back to the identical value; a map carrying all seven converts both ways with
an exact byte literal (`{"v0":null,"v1":true,"v2":-9,"v3":1.5,"v4":"text","v5":[null,1],"v6":{"count":2,"flag":true}}`)
proving the key order; an integral float (`2.0`) stays a float and never narrows to an
integer; `u64::MAX` is refused bare and inside a map, and a rejected map stores nothing;
a non-object is refused; every error string is pinned.

**Five domain tests.** Two maps built from the same pairs in different insertion orders
compare equal, have the same `len`, and serialise to byte-identical output with an exact
literal (`{"alpha":1,"beta":"two","gamma":[null,true]}`); `NaN` and both infinities are
rejected through both `MetadataValue::float` and `FiniteFloat::new` with the pinned
message, a rejected float leaves the map empty, and `1.5`/`0.0` are accepted; nested maps
and lists (including an empty nested map and a list inside a list) survive a serde round
trip with an exact literal; the schema version is `1` through both names; and
`NodeAttributes` — whose `extra` is `#[serde(flatten)]` — round-trips typed extras through
that path, which is the interaction the `untagged` value and the flattened field could
have broken.

**Serialisation change, recorded as deliberate.** The three fields changed their encoded
form from an arbitrary JSON object to a typed, key-ordered, versioned map: the same
object shape with sorted keys, but a closed value vocabulary. Two consequences nobody
stored is affected by — there is no persistence yet — but a consumer of the wire form
must know them: a JSON integer above `i64::MAX` inside these fields is now rejected
instead of accepted as a `u64`, and a float must be finite. `IndexingConfigDTO.language_config`
in `src-tauri/src/models/mod.rs` follows the domain: it is now `MetadataMap` rather than
`HashMap<String, serde_json::Value>`, so the IPC object keeps its shape with a defined key
order and a typed content, and no conversion code is duplicated on the host. The host
does **not** depend on `architecture-models` (its `Cargo.toml` was outside this slice's
surface), so the DTO carries the typed map directly; the conversion module exists for the
transport and for the DTOs when they move into `architecture-models`, and the DTO field
doc says exactly that.

**Dependency change, proved.**

```text
$ cargo tree -p architecture-domain --depth 1 -e normal
architecture-domain v0.1.0 (…/crates/architecture-domain)
└── serde v1.0.229

$ cargo tree -p architecture-models --depth 1 -e normal
architecture-models v0.1.0 (…/crates/architecture-models)
├── architecture-domain v0.1.0 (…/crates/architecture-domain)
└── serde_json v1.0.154
```

One normal dependency in the domain, and the JSON implementation now sits one layer up,
in the crate whose job it is.

**Tests.** `cargo test -p architecture-domain -p architecture-ir -p architecture-models`:
**47 passed, 0 failed** — `architecture-domain` **27** (was 22, +5 new, zero lost),
`architecture-ir` **14** (unchanged), `architecture-models` **6** (was 0 — the crate had
no code). No existing test was changed. `architecture_ide_lib` was not run in this slice;
the full workspace suite is the parent's number.

**Gate, every command from the repository root, each run once.** `cargo check
--workspace --all-targets` exit 0. `cargo test -p architecture-domain -p architecture-ir
-p architecture-models` exit 0 with 47 passed. `cargo clippy -p architecture-domain
-p architecture-ir -p architecture-models --all-targets -- -D warnings` exit 0 with zero
diagnostics. `cargo fmt --all -- --check` exit 0 (three files in this slice's own surface
needed formatting first; `cargo fmt -p architecture-domain -p architecture-models` was
applied and every Rust command above was then re-run on the formatted tree). `bun run
test` exit 0 (26 tests, 3 files); `bun run typecheck` exit 0; `bun run lint` exit 0.
`cargo test --workspace` was deliberately **not** run: it links the Tauri host, which
takes many minutes in this workspace.

**Carried forward — a determinism hole worse than `serde_json`, with six production clock
reads, not five.** The domain reads the wall clock in production code at
`session.rs:191` (`started_at` in `IndexingSession::new`), `session.rs:217`, `:225`, `:231`
(`completed_at` in `complete`, `fail`, `cancel`), `snapshot.rs:127`
(`SourceSnapshot::new`), and — the correction this slice verified — `identifiers.rs:281`,
inside `SessionId::new`, where the previous brief assumed a test. It is not: the tests
module of `identifiers.rs` starts at line 343, so `SessionId::new` reads `SystemTime::now()`
in production. **Consequence: session identity is currently non-deterministic by
construction** — the same logical session constructed twice yields different ids, and the
id is derived from a process-start-time nanosecond count plus an atomic counter, so it is
reproducible neither across runs nor within one. The next slice must decide how a session
id becomes reproducible, either derived from its inputs (like the node, edge, warning and
snapshot identities already are) or injected at the boundary the way `Workspace::new`
takes its instant. None of the six lines was changed here; this slice's mandate was
`serde_json`.

No commit, push or branch change; nothing was staged. No temporary tests were added and
no scratch path was created; `git status --short` shows the same pre-existing dirty tree
it was handed over in.

### L16 — Slice 1.2b-4 executed: the domain lost its clock and its session identity generator

On 2026-12-06 `architecture-domain` stopped reading the wall clock. All six production
clock reads are gone — the five L15 already knew about plus the one L15 proved was
production and not a test — and with them the last source of non-determinism in a domain
value. The crate now holds one third-party dependency (`serde`) **and no clock**: every
instant and every session identity is an input, taken at the boundary. This answers the
question L15 carried forward. The identity encodings were not touched.

**The six replaced sites and their new signatures.**

| File | Before | After |
| --- | --- | --- |
| `session.rs:191` (`IndexingSession::new`) | `new(workspace_id, config)`, sets `started_at: SystemTime::now()` and `id: SessionId::new()` | `new(id: SessionId, workspace_id: WorkspaceId, config: IndexingConfig, started_at: Timestamp)` |
| `session.rs:217` (`complete`) | `complete(snapshot_id)`, sets `completed_at: SystemTime::now()` | `complete(snapshot_id: SnapshotId, completed_at: Timestamp)` |
| `session.rs:225` (`fail`) | `fail(error)`, same clock read | `fail(error: String, completed_at: Timestamp)` |
| `session.rs:231` (`cancel`) | `cancel()`, same clock read | `cancel(completed_at: Timestamp)` |
| `snapshot.rs:127` (`SourceSnapshot::new`) | `new(id, workspace_id, analyzer_version, config_hash, adapter_versions, files)`, sets `created_at: SystemTime::now()` | same parameters plus `created_at: Timestamp` |
| `identifiers.rs:281` (`SessionId::new`) | built `sess-<nanos>-<counter>` from `SystemTime::now()` plus an `AtomicU64` | **deleted**; `SessionId::from_string` is the only constructor |

The field types followed: `IndexingSession.started_at: SystemTime` →
`Timestamp`, `completed_at: Option<SystemTime>` → `Option<Timestamp>`,
`SourceSnapshot.created_at: SystemTime` → `Timestamp`. No other parameter, validation or
normalisation rule was touched; `complete`, `fail` and `cancel` keep every side effect
they had (status, message, `processed_files`, `snapshot_id`).

**Two decisions, taken by the parent and implemented as given.** Time is injected, not
read: the crate speaks one time type, `architecture_domain::Timestamp` (epoch
milliseconds), so no `std::time::SystemTime` appears in the signature of anything a
caller must supply an instant to. Session identity is injected, not generated: `SessionId`
is deliberately *not* content-derived — two sessions over the same workspace must stay
distinguishable, and a session is an event rather than a structural fact — so the fix was
to stop the domain inventing it, not to make it deterministic. `SessionId::new` and its
`impl Default for SessionId` are both gone: a `Default` whose only body called `new()`
would have had to return an invented or empty identity, which is the same defect wearing
a different name, so the type now has exactly one way in, `from_string`. The module doc
was corrected with it: the identifiers module previously claimed no type derives its own
identity, which was false for `SessionId` alone, and is now true for all of them.

**Ambient work moved to the boundary — `src-tauri`.** Two functions in
`src-tauri/src/infrastructure/mod.rs`, module `indexing_coordinator`:
`current_timestamp() -> Timestamp` is the boundary's single time source
(`SystemTime::now()` → `duration_since(UNIX_EPOCH)` → `u64::try_from(millis)`, `0` on a
clock before the epoch), and `new_session_id(started_at: Timestamp) -> SessionId` builds
`sess-<hex millis>-<hex counter>` from the **injected** instant plus a process-local
`AtomicU64`. The historical shape is kept (the instant part is now the session's start
millisecond instead of a nanosecond read), and the format is documented there as not
being part of identity — only uniqueness is. `IndexingCoordinator::start_session` reads
the clock **once** and reuses that value for both the id and `started_at`;
`run_indexing` reads it once for `SourceSnapshot::new`, once for `fail` and once for
`complete`, and `cancel_session` once for `cancel`, because each of those is a separate
event. The IPC DTO conversion in `src-tauri/src/models/mod.rs` reads
`.as_millis()` instead of subtracting `UNIX_EPOCH`, which keeps `IndexingSessionDTO`'s
`started_at`/`completed_at` exactly the decimal string of the millisecond count it
carried before, and `use std::time::SystemTime` left that module entirely.

**Two host tests had to change, and neither was deleted.** `models::tests::test_session_id_dto`
called `SessionId::new()`, which no longer exists, so it now calls
`SessionId::from_string("sess-18eecc2ffbfe6a1d-0")` — the same round trip, through the
surviving constructor. `models::tests::test_indexing_session_dto_carries_sorted_warnings`
called `IndexingSession::new` and took the new arity, with a fixed id and instant; its
assertions are untouched. The domain's `snapshot` test helper gained a fixed `created_at`
through a new `snapshot_at(files, created_at)`, so the six verification tests did not
change a line of what they assert. **No test asserted the old `SystemTime` encoded shape**,
which is why the serialisation change needed no test rewrites.

**Empty grep, quoted.** The invariant is proved, not assumed:

```text
$ grep -rn "SystemTime::now\|Utc::now\|Instant::now" crates/architecture-domain/src
$ echo $?
1
```

No match, exit 1. What still mentions a std clock type is
`SnapshotFileEntry.modified: SystemTime` — a file's last-modified attribute, which the
domain never read from a clock even before this slice (the boundary fills it from
`filesystem::file_metadata`). It was deliberately left alone: it is not one of the six
sites, and decision 3 says every other parameter stays untouched. Recorded as carried
forward below rather than changed quietly.

**Tests added, 8 in the domain.** `session.rs` had no tests module at all before this
slice; it has seven now: two sessions built from identical inputs — same injected id, same
injected instant — are equal, in memory and in their encoded form (this is the test that
could not exist before, and the RED probe recorded the old behaviour failing with
`sess-18eecc2ffbfe6a1d-0` against `sess-18eecc2ffbfe7ed7-1`); a different id or a
different instant is a different value; a new session records exactly the injected start
and `completed_at == None` until a transition happens; `complete`, `fail` and `cancel`
each record exactly the instant they were given while keeping their old effects; and the
instant is recorded verbatim rather than compared with or clamped to the start instant.
`snapshot.rs` gained one: two snapshots built with the same `created_at` are equal, a
different instant is not. Both equality tests pin the encoded instant as a plain integer
(`"started_at": 1700000000000`), so the format change is asserted, not just described.

**One share of the requested test shape met differently.** `IndexingSession` cannot derive
`PartialEq` in this slice's surface: one of its fields is `WarningCollection`, which has no
`PartialEq`, and `warnings.rs` is outside the six files the parent authorised. Rather than
edit a seventh file, the determinism test compares
`serde_json::to_value(&first)` with `serde_json::to_value(&second)` — the same claim, and a
stronger one, since it says the values encode identically too — and asserts the individual
fields alongside. `SourceSnapshot` *can* derive it, and now does
(`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`), so the snapshot test uses
plain `assert_eq!`. If the domain should gain `PartialEq` on `IndexingSession`, its
`WarningCollection` and `IndexingConfig`, that is a one-line derive in `warnings.rs` and
one in `session.rs`, and it is a separate decision.

**Serialisation change, recorded as deliberate.** `SystemTime` serialises as a struct of
`secs_since_epoch` and `nanos_since_epoch`; `Timestamp` is `#[serde(transparent)]` over
`u64`, so `started_at`, `completed_at` and `created_at` now encode as a bare millisecond
integer, and precision is milliseconds rather than nanoseconds. Nothing is persisted yet —
there is no store to migrate and no wire consumer between the domain and the DTOs — so
nothing stored breaks. The consequence for a future consumer: any reader of the domain's
encoded form must read a number, not an object. `SnapshotFileEntry.modified` keeps its
struct form, so a serialised snapshot carries both shapes until that field follows, which
is the carried-forward item below. `architecture_domain::Timestamp` itself is unchanged;
it was introduced in 1.2b-2 with this wire form and this slice only made the sessions and
snapshots use it.

**Tests.** `cargo test -p architecture-domain -p architecture-ir -p architecture-models`:
**55 passed, 0 failed** — `architecture-domain` **35** (was 27, +8 new, zero lost),
`architecture-ir` **14** (unchanged, so every pinned identity literal still holds:
`ed3669af…` node, `5323b326…` edge, `818ba03b…` snapshot), `architecture-models` **6**
(unchanged; its tests do not touch the session or snapshot types).
`architecture_ide_lib` was not run in this slice — it links the Tauri host and the full
workspace suite is the parent's number. Three host tests are new or changed and are
compile-checked only until then: two in `infrastructure/indexing_coordinator_tests.rs`
(session ids stay unique for the same injected instant and keep the `sess-<hex>-<hex>`
shape; the coordinator reads its instants at the boundary and a cancellation records its
own instant, not the start instant again) and the one DTO format test above.

**Gate, every command from the repository root, each run once.** `cargo check
--workspace --all-targets` exit 0. `cargo test -p architecture-domain -p architecture-ir
-p architecture-models` exit 0 with 55 passed. `cargo clippy -p architecture-domain
-p architecture-ir -p architecture-models --all-targets -- -D warnings` exit 0 with zero
diagnostics. `cargo fmt --all -- --check` exit 0 (it first reported four diffs, all in
lines this slice added; `rustfmt --edition 2024` was applied to the six edited files and
every Rust command above was then re-run on the formatted tree). `bun run test` exit 0
(26 tests, 3 files); `bun run typecheck` exit 0; `bun run lint` exit 0 with zero problems.
`cargo test --workspace` was deliberately **not** run, per the standing time discipline:
it links the Tauri host and has killed three runs.

**Carried forward.** (a) `SnapshotFileEntry.modified: SystemTime` is the last std clock
type in the domain's public API; converting it to `Timestamp` would make "the whole crate
speaks one time type" literally true and is a four-line change in `snapshot.rs` plus one
in the boundary's `snapshot_entry`, but it changes a parameter decision 3 froze, so it is
the parent's call. (b) `IndexingSession`, `IndexingConfig` and `WarningCollection` have no
`PartialEq`, which is what forced the encoded-form comparison described above. (c) The
host's own clippy was not run in this gate, so any `clippy -D warnings` diagnostic in the
new boundary code will surface first in the parent's full-suite run.

No commit, push or branch change; nothing was staged. No temporary test was left behind —
the RED probe in `session.rs` was replaced by the seven real tests — and no scratch path
was created, so `git status --short` shows the same pre-existing dirty tree it was handed
over in.

### L17 — Slice 1.2b-5 executed: one time type everywhere, and structural equality

On 2026-12-06 the two leftovers L16 carried forward were closed. The domain's public
API now has **no standard-library instant type at all** — the last one,
`SnapshotFileEntry.modified`, is an `architecture_domain::Timestamp` filled at the
boundary from file metadata — and `IndexingSession`, `IndexingConfig` and
`WarningCollection` derive `PartialEq`, so session determinism is asserted on the
values instead of on their JSON encoding. No identity encoding, metadata model,
manifest or behaviour changed. The crate still holds one dependency (`serde`).

**(a) The last std instant type in the domain's public API.** `modified` is a type
inconsistency, not a determinism hole — it was never read from a clock, only copied
from `filesystem::file_metadata` at the boundary — so the fix is a type conversion on
both sides of the boundary and nothing else.

| Site | Before | After |
| --- | --- | --- |
| `architecture/snapshot.rs:25` (field) | `pub modified: SystemTime` | `pub modified: Timestamp` |
| `snapshot.rs:44` (`SnapshotFileEntry::new`) | `modified: SystemTime` | `modified: Timestamp` |
| `snapshot.rs:66` (`skipped`) | `SystemTime::UNIX_EPOCH` | `Timestamp::EPOCH` |
| `snapshot.rs:317` (test helper `entry`) | `SystemTime::UNIX_EPOCH` | `Timestamp::EPOCH` |
| `snapshot.rs:537` (identity-projection test) | `SystemTime::UNIX_EPOCH + Duration::from_secs(3_600)` | `Timestamp::from_millis(3_600_000)` |
| `src-tauri/src/infrastructure/mod.rs:1380` (`snapshot_entry`) | `metadata.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH)` | `…map(timestamp_from_system_time).unwrap_or(Timestamp::EPOCH)` |

`use std::time::SystemTime;` left `snapshot.rs` entirely. The boundary gained one
private helper, `timestamp_from_system_time(SystemTime) -> Timestamp`
(`infrastructure/mod.rs:1203`), which is the conversion the crate already trusted for
the clock: `duration_since(UNIX_EPOCH)` → `u64::try_from(as_millis())`, `0` for an
instant before the epoch. Precision is therefore **milliseconds**, matching every
other instant in the crate, and a sub-millisecond fraction in the file's mtime is
truncated rather than kept. `current_timestamp()`
(`infrastructure/mod.rs:1218`) now delegates to the same helper instead of repeating
the expression, so there is exactly one place where a standard-library instant becomes
a domain instant; its behaviour is unchanged, since the moved expression is the same
code.

**Empty grep, quoted, as required.** The invariant is now total, not "no clock read":
the token appears nowhere under `crates/architecture-domain/src`, comments included —
three comments had described the old encoding by naming the std type and were reworded
to "a standard-library timestamp".

```text
$ grep -rn "SystemTime" crates/architecture-domain/src
$ echo $?
1
```

No match, exit 1. What remains of `std::time` in the crate is one import,
`use std::time::Duration` (`session.rs:10`), for `IndexingProgress.eta` — a duration,
not an instant, and the only remaining std time *quantity*, not a clock type.

**Wire-format consequence, recorded as deliberate.** `modified` encoded as
`{"secs_since_epoch": …, "nanos_since_epoch": …}` and now encodes as a plain
millisecond integer, which is what `started_at`, `completed_at` and `created_at`
already did after L16. Nothing is persisted yet — no store, no wire consumer between
the domain and the DTOs — so nothing stored breaks; the consequence for a future
reader is that a serialised snapshot carries one instant shape instead of two.

**(b) Structural equality.** Three derives, no more:

| Type | File:line | Derive |
| --- | --- | --- |
| `IndexingConfig` | `session.rs:95` | `Debug, Clone, PartialEq, Serialize, Deserialize` |
| `IndexingSession` | `session.rs:173` | `Debug, Clone, PartialEq, Serialize, Deserialize` |
| `WarningCollection` | `warnings.rs:230` | `Debug, Clone, Default, PartialEq, Serialize, Deserialize` |

**No nested derive was needed.** The blockers L16 expected to find were already
`PartialEq`: `IndexingProgress` (`session.rs:56`), `AnalysisWarning`
(`warnings.rs:130`), and — from slice 1.2b-3 — `MetadataMap` (`metadata.rs:185`) and
`MetadataValue` (`metadata.rs:110`), which is why `AnalysisWarning` has carried
`PartialEq` all along.

**No type could take `Eq`, and the reason is the same for all three:** `f64` is
reachable through `MetadataValue::Float(FiniteFloat)` — `metadata.rs:59` derives
`PartialEq, PartialOrd` only, because `FiniteFloat` wraps an `f64` and rejects `NaN`
and the infinities but cannot promise `Eq` for a value type built on `f64`. So
`IndexingConfig` (`language_config`), `IndexingSession` (through `config`) and
`WarningCollection` (through each warning's `context`) are `PartialEq` and deliberately
not `Eq`. This mirrors the pre-existing `AnalysisWarning`, which is `PartialEq` without
`Eq` for exactly this reason. Both new doc comments state the reason where the derive
is, so the omission of `Eq` reads as a decision rather than an oversight.

**The determinism test, rewritten to be honest.** `session.rs`'s
`test_two_sessions_with_identical_inputs_are_equal` compared
`serde_json::to_value(&first)` with `serde_json::to_value(&second)` — a weaker claim
than the one it was named after, because it proves the encoding agrees, not the model.
It now asserts `assert_eq!(first, second)` on the values, keeps the four per-field
assertions beside it, and **keeps both format assertions**: `encoded["started_at"] ==
1700000000000` and `encoded["completed_at"] == null`, so the millisecond integer
encoding is still pinned. No other test was deleted or rewritten; the sibling
`test_session_identity_and_start_instant_come_from_the_inputs` still compares encoded
forms, which is unchanged and out of this slice's scope.

**Tests added.** One in the domain and one in the host:

- `snapshot.rs::test_snapshot_file_entry_modified_is_a_millisecond_integer` — a file
  entry encodes `modified` as a plain integer. Its RED was recorded before the change:
  `left: Object {"nanos_since_epoch": Number(0), "secs_since_epoch": Number(0)}`,
  `right: Number(0)`.
- `infrastructure/indexing_coordinator_tests.rs::test_snapshot_entry_fills_modified_from_file_metadata_in_milliseconds`
  — the boundary fills `modified` from `fs::metadata(…).modified()` converted to
  milliseconds, compared against a millisecond count computed by the test from the
  standard library, and a file whose metadata cannot be read carries
  `Timestamp::EPOCH`. Its honest RED is a compile failure: it compares a `Timestamp`,
  which the field was not before the conversion, so it could not be written against
  the pre-change type.

**Tests.** `cargo test -p architecture-domain -p architecture-ir -p architecture-models`:
**56 passed, 0 failed** — `architecture-domain` **36** (was 35, +1 new, zero lost),
`architecture-ir` **14** (unchanged, so every pinned identity literal still holds:
`ed3669af…` node, `5323b326…` edge, `818ba03b…` snapshot), `architecture-models` **6**
(unchanged). Two focused host runs, which relinked in seconds on the warm cache and did
not run the workspace suite: `cargo test -p architecture-ide --lib snapshot_entry`
**1 passed** (the new boundary test, 111 filtered out) and `cargo test -p
architecture-ide --lib infrastructure::indexing_coordinator_tests` **29 passed, 0
failed** — the PRESERVE evidence for the touched boundary code, including
`test_run_indexing_simple`, `test_run_indexing_mixed_workspace`,
`test_session_warnings_carry_deterministic_ids` and `test_session_instants_are_read_at_the_boundary`
(which asserts the delegated `current_timestamp()` still yields a non-zero instant), so
the coordinator's end-to-end paths that read the clock through the new helper and fill
`modified` through it all still pass.

**Gate, every command from the repository root, each run once.** `cargo check
--workspace --all-targets` exit 0. `cargo test -p architecture-domain -p architecture-ir
-p architecture-models` exit 0 with 56 passed. `cargo clippy -p architecture-domain
-p architecture-ir -p architecture-models --all-targets -- -D warnings` exit 0 with zero
diagnostics. `cargo fmt --all -- --check` exit 0 (no formatting was needed). `bun run
test` exit 0 (26 tests, 3 files); `bun run typecheck` exit 0; `bun run lint` exit 0 with
zero problems. `cargo test --workspace` was deliberately **not** run, per the standing
time discipline: it links the Tauri host and the full-suite number belongs to the
parent.

**Carried forward — nothing blocking.** (a) The host's own `clippy -D warnings` was not
run in this gate either (the same gap L16 recorded), so a diagnostic in the new boundary
helper would surface first in the parent's full-suite run. (b) `SessionResult` carries a
`WarningCollection` but still has no `PartialEq`; nothing needs it yet, and adding it
would be another unrequested derive. (c) `docs/bible/DOMAIN_MODEL.md` and
`docs/bible/DETERMINISM_AND_SNAPSHOTS.md` still describe `modified` as a `SystemTime`
and remain part of the F10 reconciliation.

No commit, push or branch change; nothing was staged. No temporary test was left behind
and no scratch path was created, so `git status --short` shows the same pre-existing
dirty tree it was handed over in.

### L18 — Slice 1.3 executed: the DTO layer moved to `architecture-models`

Slice 1.3 (models, 604 lines) landed in the tree but its run was killed by a machine
restart before it could write this entry, so this record is written from the tree and
from the full gate the parent re-ran after the restart. The move is content-neutral: no
DTO shape, no field name, no serde attribute and no conversion changed.

**(a) What moved.** The DTO layer left `src-tauri` for `architecture_models` as
`crates/architecture-models/src/models.rs`, so the crate now holds three files:

| File | Contents |
| --- | --- |
| `crates/architecture-models/src/lib.rs` | crate documentation plus the module declarations and re-exports |
| `crates/architecture-models/src/metadata.rs` | the JSON rendering of the typed domain metadata (DR-005) |
| `crates/architecture-models/src/models.rs` | the DTOs moved out of the host |

`src-tauri/src/models/` was removed; the host no longer owns a DTO module.

**(b) What stayed, and why.** Two items could not travel because they name a host
type: `StatisticsSummaryDTO` and `from_core`, which converts
`crate::core::Statistics` — the scaffolding computation — into that DTO. They kept a
module of their own, `src-tauri/src/legacy_statistics.rs`, because decision D3
classifies `calculate_statistics` as host-only scaffolding that is **not** migrated to
a `StatisticsService` RPC: it stays a Tauri command until F9 deletes it together with
`StatisticsDemo`, its 26 frontend tests and this conversion. Nothing here is rewired
into a layer that is going to lose it, and `architecture-models` does not depend on the
host.

**(c) Every host reference rewired.** `crate::models::…` became `architecture_models::…`
at every call site (`commands/mod.rs`, `application/mod.rs`, `core/mod.rs` where it
applied); `src-tauri/Cargo.toml` declares
`architecture-models = { path = "../crates/architecture-models" }`.

**(d) Test accounting proving the move was neutral.** No test was rewritten, so the
counts are the proof that the migration was exactly seven tests wide:

| Package | Before | After | Delta |
| --- | --- | --- | --- |
| `architecture-ide` (host) | 112 | 105 | −7 |
| `architecture-models` | 6 | 13 | +7 |
| total | **168** | **168** | 0 |

Exactly seven tests migrated and none were lost: the DTO tests that came with
`models.rs` (`models.rs` 7, `metadata.rs` 6 = 13), and the host's remaining 105 are the
infrastructure, application, commands and statistics tests it had before.

**Full gate, run by the parent after the restart, each command from the repository
root.** `cargo test --workspace` **168 passed, 0 failed**. `cargo clippy --workspace
--all-targets -- -D warnings` exit 0. `cargo fmt --all -- --check` exit 0. `bun run
test` exit 0 (**26 tests**). `bun run typecheck` exit 0. `bun run lint` exit 0.

**Carried forward.** Nothing blocking. The `calculate_statistics` command, its
`core::summarize` and `legacy_statistics` are now the only host computation that is
scheduled to be deleted rather than migrated, which is what F9 will do.

No commit, push or branch change; nothing was staged.

### L19 — Slice 1.4 executed: the infrastructure layer split into `architecture-infrastructure`

The layer left the host as a directory of files instead of one module. What arrived as
`src-tauri/src/infrastructure/mod.rs` — **2220 lines**, not the 2116 the brief named,
because it had grown since the brief was written — plus four sibling test modules
(2279 lines) is now nine files in `crates/architecture-infrastructure/src`, one per
module, plus the layer error type, with the four test modules at the crate root. The
module boundaries were derived from the `pub mod` blocks and their matching column-0
closing braces, not from line numbers, and the code was split mechanically: every body
was moved by line range and dedented one level, so no item was retyped.

**(a) The split, with line counts.**

| New file | Lines | Was |
| --- | --- | --- |
| `crates/architecture-infrastructure/src/lib.rs` | 42 | the crate root; module declarations only |
| `crates/architecture-infrastructure/src/error.rs` | 105 | the host's `error.rs` (see (c)) |
| `crates/architecture-infrastructure/src/filesystem.rs` | 35 | `pub mod filesystem` |
| `crates/architecture-infrastructure/src/ignore.rs` | 135 | `pub mod ignore` |
| `crates/architecture-infrastructure/src/hashing.rs` | 19 | `pub mod hashing` |
| `crates/architecture-infrastructure/src/config.rs` | 105 | `pub mod config` |
| `crates/architecture-infrastructure/src/persistence.rs` | 101 | `pub mod persistence` |
| `crates/architecture-infrastructure/src/manifest.rs` | 484 | `pub mod manifest` |
| `crates/architecture-infrastructure/src/walker.rs` | 305 | `pub mod walker` |
| `crates/architecture-infrastructure/src/indexing_coordinator.rs` | 685 | `pub mod indexing_coordinator` |
| `crates/architecture-infrastructure/src/workspace_discovery.rs` | 292 | `pub mod workspace_discovery` |
| `crates/architecture-infrastructure/src/indexing_coordinator_tests.rs` | 1005 | sibling test module, moved |
| `crates/architecture-infrastructure/src/manifest_adapters_tests.rs` | 564 | sibling test module, moved |
| `crates/architecture-infrastructure/src/walker_tests.rs` | 444 | sibling test module, moved |
| `crates/architecture-infrastructure/src/workspace_discovery_tests.rs` | 257 | sibling test module, moved |
| `src-tauri/src/infrastructure/mod.rs` | 114 | the host-only remainder (see (d)) |

Nine module files, not eight: the F1 summary said "eight files" and the brief said
nine submodules; the tree has **nine** `pub mod` blocks. The words count, the code
decides.

**(b) Every `use super::*` replaced by explicit imports.** Eight of the nine modules
opened with `use super::*` (the indexing coordinator did not — it was already explicit).
The glob inherited four things: the root's `architecture_domain` list,
`std::collections::BTreeMap`, `std::path::{Path, PathBuf}`, and the sibling module names
themselves. Each file now names only what it uses:

| File | Explicit imports that replaced the glob |
| --- | --- |
| `filesystem.rs` | `std::path::Path` |
| `ignore.rs` | `std::path::{Path, PathBuf}` (its own `Write`, `Arc`, `::ignore::gitignore::…` kept) |
| `hashing.rs` | `std::path::Path`, `crate::filesystem` |
| `config.rs` | `std::collections::BTreeMap`, `std::path::{Path, PathBuf}`, `architecture_domain::IgnoreConfig` |
| `persistence.rs` | `std::path::Path`, `architecture_domain::{ArchitectureGraph, SourceSnapshot, WorkspaceId}` |
| `manifest.rs` | `std::path::{Path, PathBuf}`, `architecture_domain::{ManifestAdapter, ManifestRegistry, Package, PackageDependency, Project, ProjectKind, WorkspaceId}` |
| `walker.rs` | `std::path::{Path, PathBuf}`, `architecture_domain::{FileClassification, IndexingConfig}`, `crate::{filesystem, hashing, ignore}` |
| `indexing_coordinator.rs` | already explicit; its `crate::infrastructure::…` paths became `crate::…` and `super::manifest::…` became `crate::manifest::…` |
| `workspace_discovery.rs` | `std::collections::BTreeMap`, `std::path::{Path, PathBuf}` (its own `AppError`, `config` and domain list kept) |

`use super::*` appears **nowhere** in the nine production modules:

```text
$ grep -rn "use super::\*" crates/architecture-infrastructure/src
crates/architecture-infrastructure/src/lib.rs:20://! ... no module relies on an inherited `use super::*` any more.
```

One hit, and it is the crate documentation sentence that records the invariant. The
globs that remain elsewhere in the workspace are all inside `#[cfg(test)] mod tests`
blocks — the same shape `architecture-domain`, `architecture-ir` and `architecture-models`
already have, so the F1 gate keeps its operative reading (no module-level glob in
production code) rather than a blanket ban on an idiomatic test prefix.

**(c) The error type had to travel, and the host re-exports it.** Every one of the 34
fully-qualified `crate::error::AppError` references plus the `AppError` alias and
`crate::error::AppError::Internal` constructions in the moved code target a host type,
so the move was impossible until the type moved with it. `AppError` and `AppErrorIpc` now live in
`architecture-infrastructure::error`, and `src-tauri/src/lib.rs` declares a
four-line module instead of `mod error;`:

```rust
mod error {
    pub use architecture_infrastructure::error::{AppError, AppErrorIpc};
}
```

This is why no host call site changed: `crate::error::AppError` (used by `core::`,
`application::` and `commands::`) resolves to the same type it did before, so the slice
introduced **no error-translation layer** between the host and the crate. Error
rendering is byte-identical: the same variants, the same `#[error]` strings, the same
`#[serde(tag = "code", content = "message")]` projection.

Three consequences, all deliberate:

1. `#[expect(dead_code)]` was removed from `AppError::Walk`. The expectation became
   *unfulfilled* — an error under `-D warnings` — because the enum is now reachable
   public API of a library crate, where `dead_code` does not apply to public items.
   The variant is still never constructed; that is unchanged.
2. `AppErrorIpc::to_tuple` lost its `#[cfg(test)]`. The three command tests that assert
   `("empty_input", "empty input")` and friends call it from *another* crate, where a
   `#[cfg(test)]` impl of a dependency is not compiled. Keeping the mapping in one
   place was preferred over copying the table into the host's test module.
   `to_ipc_tuple`, which had no callers at all, did not travel.
3. Seven `impl Default` blocks were added (`IndexingCoordinator`, the four manifest
   adapters, `GraphDatabase`, `CacheDatabase`). Clippy's `new_without_default` does not
   fire on `pub fn new` inside a private host module tree but does fire once the types
   are exported by a library crate. `Default` builds exactly what `new` builds, and the
   codebase already answers this lint that way (`IgnoreConfig`, `GlobalConfig`,
   `AppState`); the alternative — allowing the lint — would have been a suppression.

**(d) The Tauri reference: one, and it stayed behind.** `SessionManager`
(`src-tauri/src/infrastructure/mod.rs`) holds
`Arc<RwLock<HashMap<SessionId, tauri::ipc::Channel<IndexingProgress>>>>` at line 32 and
takes `tauri::ipc::Channel<IndexingProgress>` at line 51. It therefore could not enter a
crate that must never depend on `tauri`, and it was **not** deleted: slice 1.5 owns its
removal and it must not travel silently with a move. It stayed in the host, in a
114-line module that is now the only content of `src-tauri/src/infrastructure/`, with
its `dead_code` allowances unchanged. Its one test, `test_session_manager`, stayed
beside it for the same reason: the crate's test modules cannot name a host type.

`grep -rn "tauri" crates/architecture-infrastructure/src` finds **one** line, and it is
the crate documentation sentence that forbids the edge. No other Tauri type travelled.

**(e) Dependency direction, as measured.**

```text
$ cargo tree -p architecture-infrastructure --depth 1 -e normal
architecture-infrastructure v0.1.0
├── architecture-domain v0.1.0
├── architecture-ir v0.1.0
├── architecture-models v0.1.0
├── blake3 v1.8.9
├── chrono v0.4.45
├── directories v5.0.1
├── ignore v0.4.35
├── rayon v1.12.0
├── ron v0.8.1
├── serde v1.0.229
├── serde_json v1.0.154
├── serde_yaml v0.9.34+deprecated
├── thiserror v2.0.21
└── toml v0.8.23
```

No `architecture-application`, no `architecture-transport-grpc`, no `tauri`. The
brief's list was almost the full set; four edges it did not name are real and were
added with their reason: `architecture-ir` (the indexing coordinator's identity tests
use the canonical derivation), `chrono` (the wall clock is read at exactly one place,
`workspace_discovery::now_timestamp`), `serde_yaml` (the `pnpm-workspace.yaml` adapter)
and `thiserror` (the error type). Two edges from the brief were **not** added: `hex`,
because nothing in the layer renders a digest as text (`grep hex` is empty), and
`architecture-application`, which was removed from the crate manifest because the brief
forbids the edge and no port exists yet. **`architecture-models` is declared but nothing
in the nine modules references it** — the brief asked for the edge and the earlier
inventory of "a few DTO references" no longer holds, so it is recorded here as a
declared-but-unused edge for the parent to keep or drop; nothing was moved into
infrastructure that would need it.

`cargo tree -p architecture-application --depth 1 -e normal` still lists only
`architecture-domain` and `architecture-models`, and
`grep -rn architecture_infrastructure crates/architecture-application` is empty, so the
application→infrastructure edge the RFC forbids was not created. Nothing in the move
wanted an infrastructure→application edge either: no moved module imports an application
type, so the inversion the RFC assigns to application (S4/P1) remains application's to
declare.

**(f) The four test modules still resolve their paths unchanged.** They are declared at
this crate's root (`mod indexing_coordinator_tests;` …), so from each inner
`mod tests` the prefix `super::super::` still means the module that owns the crate root
— exactly what it meant when the root was `crate::infrastructure`. All 14
`super::super::…` paths (`indexing_coordinator`, `walker`, `ignore`,
`workspace_discovery`, `manifest`) therefore compile untouched. Only three paths inside
them were mechanical rewrites, because they were absolute:
`crate::infrastructure::manifest::register_default_adapters` →
`crate::manifest::…` (twice) and `crate::infrastructure::config::GlobalConfig` →
`crate::config::GlobalConfig`.

**(g) Test accounting: 77 stayed 77, and the total is unchanged at 168.**

| Suite | Before | After |
| --- | --- | --- |
| the four modules, in the host | 77 | — |
| `indexing_coordinator_tests` | 29 | 28 in the crate + 1 in the host |
| `manifest_adapters_tests` | 24 | 24 |
| `walker_tests` | 15 | 15 |
| `workspace_discovery_tests` | 9 | 9 |
| `architecture-infrastructure` total | 0 | **76** |
| `architecture-ide` (host) | 105 | **29** |
| `architecture-domain` | 36 | 36 |
| `architecture-ir` | 14 | 14 |
| `architecture-models` | 13 | 13 |
| whole workspace | **168** | **168** |

76 + 1 = 77: the only test that is not in the crate is `test_session_manager`, which
could not travel with the item it pins. Nothing was dropped in the split, and no test
was rewritten: the four modules moved verbatim apart from the three path rewrites in (f)
and that one test's relocation.

**(h) Gate, every command from the repository root, each run once.** `cargo check
--workspace --all-targets` exit 0 with no warnings. `cargo test -p
architecture-infrastructure` **76 passed, 0 failed**. `cargo test -p architecture-domain
-p architecture-ir -p architecture-models` **63 passed, 0 failed** (36 + 14 + 13). `cargo
clippy -p architecture-infrastructure --all-targets -- -D warnings` exit 0 with zero
diagnostics. `cargo fmt --all -- --check` exit 0. `bun run test` exit 0 (**26 tests, 3
files**); `bun run typecheck` exit 0; `bun run lint` exit 0. `cargo test --workspace` was
deliberately **not** run, per the standing time discipline: it links the Tauri host and
the full-suite number belongs to the parent.

**Carried forward — three items for the parent, none blocking the green gate.**

1. **`src-tauri/src/error.rs` is now dead code on disk.** Its contents moved to
   `crates/architecture-infrastructure/src/error.rs` and `lib.rs` no longer declares it,
   but it was outside this slice's edit surface, so it was neither converted nor
   deleted. The clean follow-up is to make it the four-line re-export that `lib.rs`
   currently inlines, or to delete it; either needs an authorisation this slice did not
   have.
2. **`architecture-models` is a declared edge with no reference** (see (e)).
3. **`SessionManager` and `test_session_manager`** are slice 1.5's, and the four
   test-welded `pub(crate)` functions were not touched: nothing was widened to `pub`,
   and the crate's new public surface is exactly the layer's existing `pub` items plus
   the `Default` impls and `AppErrorIpc::to_tuple` recorded in (c).

No commit, push or branch change; nothing was staged. The only scratch left outside the
tree is `/tmp/diffcheck` (a baseline copy used to compare the split against the original)
and `/tmp/session_manager_body.rs`; both are in the system temp directory, not in the
repository.

### L20 — Slice 1.4 loose ends closed: the dead error copy, the unused models edge, and who owns `AppErrorIpc`

L19 carried three items forward and left one question open. Two are resolved here, the
third is answered as a finding, and nothing else in the slice changed. Every command
below was run once, from the repository root.

**(a) The dead error copy is gone.** `src-tauri/src/error.rs` — the full duplicate of
`crates/architecture-infrastructure/src/error.rs` that L19 could neither convert nor
delete because it was outside its edit surface — is deleted. It was reachable from
nowhere: `lib.rs` already declares `mod error { pub use
architecture_infrastructure::error::{AppError, AppErrorIpc}; }`, and the only remaining
mention of the path in the tree is the sentence that records the deletion. Nothing
broke: `cargo check --workspace --all-targets` exits 0 with no warnings, so every host
target — including the `#[cfg(test)] mod tests` that call `unwrap_err().to_tuple()` —
compiles against the single definition. There is now one error module to drift from, not
two.

**(b) The unused `architecture-models` edge is removed, with the grep that proves it.**
The proof, over every Rust file in the crate:

```text
$ grep -rn "architecture_models" crates/architecture-infrastructure/src
(no matches — exit 1)
```

The only other occurrences in the crate were the manifest line itself and the crate
documentation sentence that listed it, both now rewritten. The manifest keeps
`architecture-domain` and `architecture-ir` and gains a comment saying why the third
workspace edge is absent. After the removal:

```text
$ cargo tree -p architecture-infrastructure --depth 1 -e normal
architecture-infrastructure v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-infrastructure)
├── architecture-domain v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-domain)
├── architecture-ir v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-ir)
├── blake3 v1.8.9
├── chrono v0.4.45
├── directories v5.0.1
├── ignore v0.4.35
├── rayon v1.12.0
├── ron v0.8.1
├── serde v1.0.229
├── serde_json v1.0.154
├── serde_yaml v0.9.34+deprecated
├── thiserror v2.0.21
└── toml v0.8.23
```

No `architecture-models`, no `architecture-application`, no `architecture-transport-grpc`,
no `tauri`. The infrastructure row of the S1 table is now exactly what the crate
declares: domain, ir, and third-party adapters.

**(c) Review only — the seven `impl Default` blocks and `AppErrorIpc::to_tuple`.**

| Type | Where | Why it exists | Real call site |
| --- | --- | --- | --- |
| `CargoManifestAdapter` | `manifest.rs:17` | clippy `new_without_default` once the type is exported by a library crate | none |
| `NpmManifestAdapter` | `manifest.rs:160` | same | none |
| `PnpmManifestAdapter` | `manifest.rs:277` | same | none |
| `TsConfigManifestAdapter` | `manifest.rs:361` | same | none |
| `GraphDatabase` | `persistence.rs:17` | same | none |
| `CacheDatabase` | `persistence.rs:72` | same | none |
| `IndexingCoordinator` | `indexing_coordinator.rs:259` | same | none |

Seven, matching L19(c)3. `GlobalConfig::default` (`config.rs:19`) is **not** one of
them — it existed before the move and is genuinely used (the workspace-discovery service
and a host default in `application/mod.rs:70`).

**Plainly: none of the seven has a real need, and none exists to satisfy a test either.**
A grep for `CargoManifestAdapter::default()`, `NpmManifestAdapter::default()`,
`PnpmManifestAdapter::default()`, `TsConfigManifestAdapter::default()`,
`GraphDatabase::default()`, `CacheDatabase::default()` and `IndexingCoordinator::default()`
across `crates/` and `src-tauri/src/` returns **no** call sites. They are five-line
forwards to `new()` that exist only because `-D warnings` rejects `pub fn new` without a
`Default` sibling. The honest options are to drop the lint exemption (keep the impls), or
to narrow the types' public surface in slice 1.5 — deleting three of them is not on the
table, because `GraphDatabase` and `CacheDatabase` are unused scaffolding themselves and
`IndexingCoordinator::new` is the crate's real entry point. Left in place; slice 1.5
decides, as instructed.

`AppErrorIpc::to_tuple` lost its `#[cfg(test)]` because the type moved crate and a
`#[cfg(test)]` impl of a dependency is not compiled into the dependent. Exactly **three**
host tests call it, all in `src-tauri/src/commands/mod.rs`:

- `test_calculate_statistics_empty` (line 218) — `("empty_input", "empty input")`
- `test_calculate_statistics_too_many` (line 228) — code `"too_many_values"`
- `test_calculate_statistics_non_finite` (line 237) — code `"non_finite_value"`, message
  contains `"index 1"`

`to_ipc_tuple` — the `#[allow(dead_code)]` helper with no callers — did not travel, and
its disappearance is not a behaviour change.

**(d) Who actually uses `AppErrorIpc`: only the host.** Inside
`architecture-infrastructure`, `AppErrorIpc` has no consumer at all. The grep over the
crate finds it only in the file that defines it (`error.rs:45`, the `AppError::to_ipc`
return type at 58, and the `to_tuple` impl at 80) — no adapter, coordinator, walker or
manifest module names it, and no other workspace crate names it either
(`grep -rn AppErrorIpc crates/ | grep -v infrastructure/src/error.rs` is empty).

Every consumer is the desktop host:

- 13 command signatures in `src-tauri/src/commands/mod.rs` return
  `Result<_, AppErrorIpc>` (lines 15, 25, 34, 46, 71, 80, 89, 99, 120, 130, 138, 149,
  158) — exactly the 13 Tauri commands;
- 13 `.map_err(|e| e.to_ipc())` / `AppError::*.to_ipc()` conversions inside them;
- the 3 test calls to `to_tuple` above.

So: the infrastructure crate carries a transport concern because the host still reaches
for it, not because infrastructure needs it. It is a pure `serde` projection of the
layer error with no Tauri type in it, which is why it *can* live there without breaking
S1, but it is not infrastructure's business. The decision this feeds — move it to
`architecture-models` beside the other DTOs, or leave the mapping in the host as a thin
adapter over `AppError` — is separate work and was not taken here. `to_tuple`, being a
test-only `(code, message)` table owned by the caller, would follow the host under either
option.

**(e) Gate, every command from the repository root, each run once after the deletion and
the dependency removal.**

| Command | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | exit 0, no warnings |
| `cargo test -p architecture-infrastructure` | 76 passed, 0 failed |
| `cargo test -p architecture-domain -p architecture-ir -p architecture-models` | 63 passed, 0 failed (36 + 14 + 13) |
| `cargo clippy -p architecture-infrastructure --all-targets -- -D warnings` | exit 0, zero diagnostics |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo tree -p architecture-infrastructure --depth 1 -e normal` | no `architecture-models` (see (b)) |
| `bun run test` | exit 0, 26 tests, 3 files |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |

`cargo test --workspace` was **not** run: the parent owns it. No commit, push or branch
change; nothing was staged. No scratch remains outside the worktree from this step.

### L21 — Slice 1.5: the dead Tauri-typed `SessionManager` is deleted, and the four `pub(crate)` functions are left alone

Slice 1.4 left exactly one item below the transport layer in the host:
`SessionManager`, a 114-line module that wrapped `IndexingCoordinator` and forwarded
progress through `tauri::ipc::Channel`. It is deleted here, together with its one test,
its module file and its declaration. Nothing else in the slice moved. Every command
below was run once, from the repository root.

**(a) The proof it was dead, taken before the deletion, not inherited from the brief.**
The tree-wide grep, with the binary index and vendor directories excluded:

```text
$ grep -rn "SessionManager" --exclude-dir={.git,vendor,node_modules,target,.codegraph} .
src-tauri/src/infrastructure/mod.rs:9://! Exactly one item stayed behind: [`SessionManager`]. It is dead code whose field
src-tauri/src/infrastructure/mod.rs:29:pub struct SessionManager {
src-tauri/src/infrastructure/mod.rs:39:impl SessionManager {
src-tauri/src/infrastructure/mod.rs:101:    use super::SessionManager;
src-tauri/src/infrastructure/mod.rs:103:    /// Moved here with `SessionManager`: the crate's test modules cannot name a
src-tauri/src/infrastructure/mod.rs:108:        let manager = SessionManager::new();
```

plus documentation that *describes* it, none of it compiled: `docs/ARCHITECTURE.md:120@sha256:c1fcdd9d1da7ccf5`
and `:133`, `docs/bible/DATA_PERSISTENCE_AND_IPC.md:202@sha256:4738293edea911f3`,
`docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md:158@sha256:272296bb6030c6e8`, `:182` and `:308`,
`docs/rfc/RFC-001-refactor-grpc.md:40@sha256:b8ec48555607bc62`, `:114`, `:506` and `:536`,
`docs/rfc/f0.2/BASELINE-AUDIT.md:128@sha256:16453d73cef1c088`, `docs/rfc/f0.2/DEPENDENCY-GRAPH.md:28@sha256:2c5c681407ae43e8`, `:47`
and `:159`, and this document's own plan lines (`:246`, `:275`, `:2126`, `:2233`).

Every **Rust** hit was inside the file about to be deleted: its module doc, the struct,
its `impl`, and the test that constructed it. No host module, no command, no
`application/`, nothing under `crates/` named it, and `grep -rn "crate::infrastructure"`
over `src-tauri/src` matched only that same file's own imports. It was never
constructed anywhere, which is what the earlier audit meant by dead. The bare-Rust grep
after the deletion:

```text
$ grep -rn "SessionManager" --include=*.rs .
(no matches — exit 1)
```

The documentation lines above are left as they are: they are the audit trail that named
the finding (H6), and rewriting history to hide a dead item is not this slice's job. The
present-tense descriptions of `SessionManager` in `docs/ARCHITECTURE.md`,
`docs/bible/DATA_PERSISTENCE_AND_IPC.md` and `docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md`
are now stale, and are carried forward below rather than edited from a Rust slice.

**(b) What was deleted.** `src-tauri/src/infrastructure/mod.rs` (the `SessionManager`
struct, its `impl` block with the `dead_code` allowances, the `#[cfg(test)] mod tests`
holding `test_session_manager`, and the module doc that explained why the item had
stayed behind) is gone, the now-empty `src-tauri/src/infrastructure/` directory is gone,
and `src-tauri/src/lib.rs` no longer declares `mod infrastructure;`. The five `use`
statements that existed only for it — `architecture_domain::{IndexingConfig,
IndexingProgress, IndexingSession, SessionId, WorkspaceId}`,
`architecture_infrastructure::error::AppError`,
`architecture_infrastructure::indexing_coordinator::IndexingCoordinator`,
`std::collections::HashMap`, `std::sync::{Arc, RwLock}` — went with the file;
`cargo check --workspace --all-targets` reports no unused import, no unused `mut`, no
dead code and no warnings.

Test accounting: 168 → **167**. The one test that did not travel in the 1.4 split,
`test_session_manager` (host, in the deleted `src-tauri/src/infrastructure/mod.rs`), could not survive the item it
pinned, so the host suite drops from 29 to 28. Nothing was dropped silently: the count
before this slice was 76 crate + 29 host + 36 + 14 + 13 = 168, and the only test removed
is the one that constructed a deleted type. `cargo test --workspace` (which would show
the 167) was **not** run — the parent owns it.

**(c) The boundary, proved by grep after the deletion.** This is the point of the slice:
nothing below the command layer may mention Tauri.

```text
$ grep -rn "tauri::ipc::Channel" src-tauri/src
src-tauri/src/commands/mod.rs:8:use tauri::ipc::Channel;
```

One hit, and it is the expected one. Classification of every remaining hit in the host:

| Hit | Layer | Verdict |
| --- | --- | --- |
| `src-tauri/src/commands/mod.rs:8` (`use tauri::ipc::Channel`) | command layer | expected until F9 — the Tauri commands still exist and legitimately take a `Channel` argument |
| `src-tauri/src/commands/mod.rs:45`, `:98`, `:193` (`progress_channel: Channel<IndexingSessionDTO>`) | command layer | same: the two commands that stream progress (`start_indexing`, `retry_indexing`) and the `run_indexing_background` helper they share |
| `src-tauri/src/commands/mod.rs` — `tauri::async_runtime`, `#[tauri::command]`, `tauri::State<'_, AppState>` | command layer | the 13 business commands themselves; F9 deletes them |
| `src-tauri/src/lib.rs` — `tauri::Builder`, `generate_handler!`, `tauri::mobile_entry_point`, `tauri::generate_context!` | bootstrap | the host entry point; the one place S1 allows `tauri` |
| `docs`-only mentions in the crate roots (`architecture-application/src/lib.rs:10`, `architecture-domain/src/lib.rs:27`, `architecture-infrastructure/src/lib.rs:16`, `architecture-models/src/lib.rs:17`, `architecture-models/src/models.rs:3`, `architecture-transport-grpc/src/lib.rs:9`) | documentation | sentences that *forbid* the edge or record a move; not code |

```text
$ grep -rn tauri crates/*/src
(only the six documentation lines above — no type, no attribute, no use)
$ cargo tree -p architecture-infrastructure --depth 1 -e normal | grep -i tauri
(no matches — exit 1)
```

So the five workspace crates are Tauri-free both in source and in the dependency graph,
and the host's `application/`, `core/` and `legacy_statistics/` modules no longer see a
Tauri type. What remains is exactly the command layer and the bootstrap that F9 and F7
own. The `infrastructure → tauri` edge of the S1 table — the two references the
dependency graph counted at `infrastructure/mod.rs:1753` and `:1772` of the pre-split
file — is now zero, and it is not replaced by a new edge anywhere else.

**(d) The four `pub(crate)` functions: no change, and the tests are in the same crate.**
`classification_warnings` (`indexing_coordinator.rs:108`), `diagnostic_warnings` (`:145`),
`snapshot_entry` (`:205`) and `update_session_status` (`:618`) were not touched. The
reasoning the parent supplied holds, and it is visible in the tree: the four test modules
moved into the crate in slice 1.4 and are declared at the crate root —

```text
crates/architecture-infrastructure/src/lib.rs:38  mod indexing_coordinator_tests;
crates/architecture-infrastructure/src/lib.rs:40  mod manifest_adapters_tests;
crates/architecture-infrastructure/src/lib.rs:42  mod walker_tests;
crates/architecture-infrastructure/src/lib.rs:44  mod workspace_discovery_tests;
```

— so every caller of the four is inside `architecture-infrastructure`, in an inner
`mod tests` of a root test module, reaching them through `super::super::indexing_coordinator::…`:

| Function | Call sites in the same crate |
| --- | --- |
| `classification_warnings` | `indexing_coordinator.rs:443` (production) and `indexing_coordinator_tests.rs:847`, `:882` (`test_classification_warning_code_mapping`) |
| `diagnostic_warnings` | `indexing_coordinator.rs:444` (production) and `indexing_coordinator_tests.rs:823`, `:827` (`test_walk_errors_become_internal_error_warnings`) |
| `snapshot_entry` | `indexing_coordinator.rs:508`, `:583` (production) and `indexing_coordinator_tests.rs:901`, `:916` (`test_unreadable_file_never_gets_a_verified_hash`) and `:938`, `:961`, `:974` (`test_snapshot_entry_fills_modified_from_file_metadata_in_milliseconds`) |
| `update_session_status` | `indexing_coordinator.rs:420`, `:430`, `:458`, `:516`, `:562` (production) and `indexing_coordinator_tests.rs:537` (`test_update_session_status_never_overwrites_terminal_status`), `:605` (`test_cancel_during_run_indexing_prevents_publication`) |

A cross-crate proof of the same fact:

```text
$ grep -rn "classification_warnings\|diagnostic_warnings\|snapshot_entry\|update_session_status" --include=*.rs crates src-tauri
(only the two files above: indexing_coordinator.rs and indexing_coordinator_tests.rs)
```

No file outside `architecture-infrastructure` names any of the four. `pub(crate)` is
therefore the correct visibility — it is the widest visibility their callers need — and
nothing was widened to `pub` to satisfy a test. This closes the 1.5 half of the F1 gate
item "explicit review of any `pub` widened to satisfy tests": there is none.

**(e) Gate, every command from the repository root, each run once after the deletion.**

| Command | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | exit 0, no warnings |
| `cargo test -p architecture-infrastructure` | **76 passed, 0 failed** |
| `cargo test -p architecture-domain -p architecture-ir -p architecture-models` | **63 passed, 0 failed** (36 + 14 + 13) |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, zero diagnostics |
| `cargo fmt --all -- --check` | exit 0 |
| `bun run test` | exit 0, **26 passed**, 3 files |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |

`cargo test --workspace` was **not** run: the parent owns the full-suite number, which is
now 167 (168 − `test_session_manager`).

**Carried forward — three items, none blocking the green gate.**

1. **Stale present-tense prose about `SessionManager`.** `docs/ARCHITECTURE.md:120@sha256:c1fcdd9d1da7ccf5` and
   `:133` still describe it as the component that runs indexing on a dedicated thread,
   `docs/bible/DATA_PERSISTENCE_AND_IPC.md:202@sha256:4738293edea911f3` still describes its channel map, and
   `docs/bible/PHASE-01-IMPLEMENTATION-REPORT.md:158@sha256:272296bb6030c6e8`, `:182` and `:308` still describe
   its behaviour. They are now false in the present tense. This slice's edit surface was
   two Rust paths and this log, so they were not edited; the fix is a documentation-only
   pass (F10 owns the documentation phase).
2. **The host manifest still declares an edge nothing in it names.**
   `grep -rn architecture_ir src-tauri/src` is empty, and it was empty before this slice
   too — the deleted module never used it — so this is pre-existing manifest hygiene, not
   a consequence of the deletion. `src-tauri/Cargo.toml` is outside this slice's edit
   surface. The host also still declares `rayon`, `serde_yaml`, `blake3`, `hex`,
   `directories`, `chrono`, `ron`, `ignore` and `toml`, which travelled to the
   infrastructure crate in slice 1.4 and have no host call site left; L19/L20 recorded
   the same class of item and left it, and so does this slice.
3. **The seven `impl Default` blocks remain** (L20(c)) — untouched here, as no
   visibility was changed and no lint demanded them.

No commit, push or branch change; nothing was staged. No scratch was created: this slice
ran no baseline copy and wrote no temporary file inside or outside the tree.

### L22 — Slice 1.6: the application layer moved into `architecture-application`, with one documented temporary edge

`src-tauri/src/application/mod.rs` (523 lines) is now
`crates/architecture-application/src/application.rs` (529 lines) and the host no longer
has an `application/` module. Nothing else in the F1 gate moved. Every command below was
run once, from the repository root.

**(a) What moved, with item names unchanged.**

| Item | New home (`crates/architecture-application/src/application.rs`) |
| --- | --- |
| `AppState` + `impl Default` + `impl AppState::new` | `:26-60` |
| `workspace_service` | `:63-133` |
| `indexing_service` | `:138-181` |
| `graph_service` (still a stub) | `:185-219` |
| `config_service` | `:223-275` |
| `mod tests` (11 tests) | `:278-529` |

All four service modules, `AppState`, its constructor and all eleven tests travelled as
one unit. Nothing was renamed, nothing was split and nothing was widened: `AppState`'s
fields and `Arc`/`RwLock` near-server state are byte-for-byte what they were, and
`graph_service` still returns `AppError::Internal { message: "not implemented yet" }` at
two sites (`application.rs:196`, `:207`) because RFC-002 defers `GraphService` out of F6
on purpose. The four service modules keep their existing `#[allow(dead_code)]`, so the
move introduced no new lint suppression and removed none.

**(b) The diff inside the moved file, measured against `HEAD`, not asserted.**

```text
$ diff <(git show HEAD:src-tauri/src/application/mod.rs) crates/architecture-application/src/application.rs
```

Every hunk is one of exactly two kinds:

1. **The module doc** (`:5`): one line replaced by six. `"It coordinates between domain,
   infrastructure, and IPC commands."` was false once the file left the host — the
   application layer does not name IPC — so it reads "the adapters the host selects",
   followed by the five-line note that points at the temporary edge.
2. **The import rewiring that slices 1.2a and 1.4 had already made in the working copy**
   before this slice started: `crate::domain::` → `architecture_domain::`,
   `crate::infrastructure::` → `architecture_infrastructure::`, in exactly the lines the
   earlier slices rewrote. This slice did not touch them; they were already the
   pre-slice working-copy text, and the diff shows them only because `HEAD` still
   carries the pre-split paths.

One consequence: the `crate::error::AppError` spellings (13 call sites) are unchanged.
The host passed that path through `src-tauri/src/lib.rs`'s `mod error` re-export (L20), so
the crate reproduces the same shim privately at
`crates/architecture-application/src/lib.rs:49@sha256:c76c0b5e03659ef2` (`pub(crate) mod error { pub use
architecture_infrastructure::error::AppError; }`). It is `pub(crate)` deliberately:
`AppError` is infrastructure's type and not this crate's public contract, so nothing new
is exported. F4 replaces it with the application-level error S5 requires.

**(c) The temporary edge: the owner's decision, implemented and recorded.**

The parent's decision for this slice is that it stays a mechanical move and accepts a
**TEMPORARY, explicitly documented** application → infrastructure dependency rather than
starting the F4 inversion here. The reason is attributable counts: a move whose test
totals are unchanged can be verified, a move plus a redesign cannot, and the inversion
needs `FileWalker`, `Hasher`, `ConfigStore`, `TaskExecutor` and `SessionStore` in
`architecture_application::ports`, which do not exist yet.

The sentence recorded verbatim, in the crate documentation at
`crates/architecture-application/src/lib.rs:12-16@sha256:2474e7ea812c8df3`, and restated in condensed form as
the comment above the new dependency in `crates/architecture-application/Cargo.toml`:

> The dependency on `architecture-infrastructure` in this crate is TEMPORARY:
> F1.6 introduced it so the move of the application layer could stay mechanical,
> and F4 removes it when it introduces the ports.

The edge, on the record:

```text
$ cargo tree -p architecture-application --depth 1 -e normal
architecture-application v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-application)
├── architecture-domain v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-domain)
├── architecture-infrastructure v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-infrastructure)
└── architecture-models v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-models)
```

So two **S1** checks now report the debt instead of passing, and that is the intended,
visible state of this slice:

```text
$ cargo tree -p architecture-application --depth 1 -e normal | grep architecture-infrastructure
├── architecture-infrastructure v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-infrastructure)
$ grep -rn architecture_infrastructure crates/architecture-application
src/lib.rs:50  (the pub(crate) error shim)
src/application.rs:9, :33, :45, :49, :74, :75, :251, :265, :269
```

The eight code sites are exactly the ones the host file already had — the eight
`crate::infrastructure` call sites `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` counted: `AppState`'s
concrete `IndexingCoordinator` field, `register_default_adapters`,
`IndexingCoordinator::with_registry`, `WorkspaceDiscoveryService`,
`GlobalConfig` and the three `ProjectConfig` calls — plus `:9`, which is prose, and the
shim. Nothing new reaches
into infrastructure, and no infrastructure module was changed to accommodate the move.
**F4 owns closing both checks**: it introduces the ports, makes the services take them,
and deletes the shim. The crate doc states the same and names F4 as the owner, so this is
the documented debt the refactor is allowed to carry — not an undocumented edge.

**(d) The rewiring, host side.**

| Change | Path |
| --- | --- |
| `architecture-application = { path = "../crates/architecture-application" }` added | `src-tauri/Cargo.toml` |
| `mod application;` removed; `.manage(architecture_application::AppState::new())`; crate doc now names `architecture_application` | `src-tauri/src/lib.rs` |
| `use architecture_application::{config_service, indexing_service, workspace_service};` and 13 `crate::application::AppState` → `architecture_application::AppState` path rewrites | `src-tauri/src/commands/mod.rs` |
| `src-tauri/src/application/` deleted (`mod.rs` moved, empty directory removed) | `src-tauri/src/application/` |

The command layer changed in import paths and parameter types only: no command body, no
signature shape, no `#[tauri::command]`, no `Channel` usage and no logic were touched, and
nothing moved into the command layer.

```text
$ grep -rn "crate::application\|mod application" src-tauri/src --include=*.rs
(no matches — exit 1)
$ ls src-tauri/src
commands  core  legacy_statistics.rs  lib.rs  main.rs  models
```

**Test accounting: the move is neutral, proved per package.**

| Package | Before | After | Delta |
| --- | --- | --- | --- |
| `architecture-application` | 0 | **11** | +11 (`application::tests`) |
| host `architecture-ide` (`--lib`) | 28 | **17** | −11 (exactly `application::tests`) |
| `architecture-infrastructure` | 76 | 76 | 0 |
| `architecture-domain` | 36 | 36 | 0 |
| `architecture-ir` | 14 | 14 | 0 |
| `architecture-models` | 13 | 13 | 0 |
| **Workspace total** | **167** | **167** | **0** |

The host's 17 remaining tests are the ones it had outside `application::tests`:
`core::tests` (8), `legacy_statistics::tests` (2), `commands::tests` (5) and the
crate-root `tests::` (2). The eleven that left it are the eleven that
arrived, with identical names (`test_app_state_registers_default_manifest_adapters`,
`test_open_workspace_rejects_missing_path`, `test_open_workspace_rejects_file_path`,
`test_open_workspace_discovers_cargo_project`,
`test_open_workspace_reopen_returns_same_workspace`,
`test_list_workspaces_is_deterministically_ordered`, `test_project_config_round_trip`,
`test_project_config_missing_file_returns_defaults`,
`test_project_config_corrupt_ron_is_error`,
`test_project_config_unknown_workspace_is_error`,
`test_start_indexing_twice_for_same_workspace_is_rejected`). `cargo test --workspace`
was **not** run: the parent owns the full-suite number.

**(e) Gate, every command from the repository root, each run once after the move.**

| Command | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | exit 0, no warnings |
| `cargo test -p architecture-application` | **11 passed, 0 failed** |
| `cargo test -p architecture-domain -p architecture-ir -p architecture-models -p architecture-infrastructure` | **139 passed, 0 failed** (36 + 14 + 13 + 76) |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, zero diagnostics |
| `cargo fmt --all -- --check` | exit 0 (two import blocks were ordered by hand: the crate-root re-export list and `commands/mod.rs`) |
| `bun run test` | exit 0, **26 passed**, 3 files |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |

**Carried forward — three items, none blocking the green gate.**

1. **The application → infrastructure edge and the `error` shim.** F4 removes both when
   the ports exist. Recorded here, in the crate docs and in the crate manifest, with the
   `cargo tree` output above as the baseline F4 has to clear.
2. **Host manifest hygiene.** `src-tauri/Cargo.toml` still declares `tempfile`, `rayon`,
   `serde_yaml`, `blake3`, `hex`, `directories`, `chrono`, `ron`, `ignore` and `toml`;
   after this move the host names none of them (`tempfile` was only used by the eleven
   tests that left). Slice 1.7 rewrites the host manifest into `apps/desktop`, so the
   cleanup belongs there rather than to a move whose diff must stay attributable.
3. **Stale present-tense prose outside the edit surface.** `docs/ARCHITECTURE.md`,
   `docs/bible/DATA_PERSISTENCE_AND_IPC.md` and `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` still
   describe `application/mod.rs` as a host module and still count its 8
   `crate::infrastructure` call sites. Those documents are the audit trail of the finding;
   F10 owns the documentation pass, as it does for the `SessionManager` prose L21 carried.

No commit, push or branch change; nothing was staged. No scratch was created: this slice
ran no baseline copy and wrote no temporary file inside or outside the tree.

### L23 — Slice 1.7: the host moved to `apps/desktop/src-tauri`, the manifest was pruned, and a real dev run opened a window

`src-tauri/` is now `apps/desktop/src-tauri/` and the host manifest names only what the
host uses. F1 is structurally complete: `apps/desktop` was its last slice. This is the one
slice no Rust test can verify — the desktop dev loop breaks silently if a path is wrong —
so it ends with a real `tauri dev` run under a virtual display and a screenshot of the
rendered window. Every command below was run once, from the repository root.

**(a) The manifest prune, each crate proved unused before removal.**

`grep -rn "<crate>" apps/desktop/src-tauri/src apps/desktop/src-tauri/build.rs` was run
for each declared dependency. Every one of these printed nothing (exit code 1, the grep
code for "no match") **before** the line was removed:

| Removed | Kind | grep result |
| --- | --- | --- |
| `tempfile` | dev-dependency | no output, exit 1 |
| `rayon` | dependency | no output, exit 1 |
| `serde_yaml` | dependency | no output, exit 1 |
| `blake3` | dependency | no output, exit 1 |
| `hex` | dependency | no output, exit 1 |
| `directories` | dependency | no output, exit 1 |
| `chrono` | dependency | no output, exit 1 |
| `ron` | dependency | no output, exit 1 |
| `ignore` | dependency | no output, exit 1 |
| `toml` | dependency | no output, exit 1 |
| `architecture-ir` | path dependency | no output, exit 1 |
| `thiserror` | dependency | no output, exit 1 |

Two of these were not on the slice's own list and are justified by the same evidence:
`thiserror` is unused (the host returns `AppError`/`AppErrorIpc` re-exported from
`architecture-infrastructure`, L20), and `architecture-ir` is unused, which confirms the
question the brief left open — the host never named the IR directly, only through
infrastructure and the identity types that moved with the layers.

What the host keeps, and why each survives: `tauri` (`commands/mod.rs`, `lib.rs`),
`tauri-build` (`build.rs`), `serde` and `serde_json` (`legacy_statistics.rs`), and the
path dependencies the host actually names — `architecture-models`, `architecture-domain`,
`architecture-infrastructure`, `architecture-application`. **Four path dependencies, not
six.** The brief says six; the specification's S1 row lists five production crates plus
`architecture-ir`, but `architecture-transport-grpc` exists as a stub that nothing
consumes until F5/F6 and `architecture-ir` is the one this slice removes. Adding either
back would have been new wiring, not a prune, so the manifest carries the four the host
uses.

```text
$ cargo tree -p architecture-ide --depth 1 -e normal
architecture-ide v0.1.0 (/home/andy/Proyectos/architecture-ide/apps/desktop/src-tauri)
├── architecture-application v0.1.0 (…/crates/architecture-application)
├── architecture-domain v0.1.0 (…/crates/architecture-domain)
├── architecture-infrastructure v0.1.0 (…/crates/architecture-infrastructure)
├── architecture-models v0.1.0 (…/crates/architecture-models)
├── serde v1.0.229
├── serde_json v1.0.154
└── tauri v2.13.0
```

`cargo check --workspace --all-targets` was run **immediately after the prune and before
any file moved** (exit 0, no warnings), so a manifest mistake could only be attributed to
the prune and not to the move. It was not: the check was green on the pruned manifest at
the old path.

**(b) The move, and the arithmetic the brief got wrong.**

```text
$ mv src-tauri apps/desktop/src-tauri
```

The whole directory travelled — `build.rs`, `tauri.conf.json`, `Cargo.toml`, `src/`,
`capabilities/`, `icons/`, `gen/` and the host's own `.gitignore`. Nothing was deleted and
no file inside moved separately. The root member list is now
`members = ["crates/*", "apps/desktop/src-tauri"]`.

`apps/desktop/src-tauri` is **three** levels below the root, not two, so every
root-relative path gained one `..` more than the brief prescribed. The first attempt used
the brief's arithmetic (`../..`) and the Tauri CLI caught it immediately:

```text
$ tauri dev -c apps/desktop/src-tauri/tauri.conf.json …
failed to run 'cargo metadata' command to get workspace directory:
  failed to read `/home/andy/Proyectos/architecture-ide/apps/crates/architecture-application/Cargo.toml`
Caused by: No such file or directory (os error 2)
```

**(c) Every path repaired, before and after.**

| File | Field | Before | After |
| --- | --- | --- | --- |
| root `Cargo.toml` | `members` | `["crates/*", "src-tauri"]` | `["crates/*", "apps/desktop/src-tauri"]` |
| host `Cargo.toml` | four path deps | `path = "../crates/<crate>"` | `path = "../../../crates/<crate>"` |
| `tauri.conf.json` | `build.frontendDist` | `"../dist"` | `"../../../dist"` |
| `package.json` | new `tauri:dev` | — | `tauri dev --config apps/desktop/src-tauri/tauri.conf.json` |
| `package.json` | new `tauri:build` | — | `tauri build --config apps/desktop/src-tauri/tauri.conf.json` |
| `.gitignore` | stale comment + coverage of the new location | `/target/` with a comment naming `src-tauri/target` | `/target/` unchanged, plus `/apps/desktop/src-tauri/target/` and `/apps/desktop/src-tauri/gen/schemas/` |
| root `Cargo.toml` | two comments naming `src-tauri/Cargo.toml` | — | the new path |

Paths that did **not** need repair, verified rather than assumed: `capabilities/default.json`
names `../gen/schemas/desktop-schema.json`, relative to the capabilities directory, so it
resolves under the new home unchanged; the `bundle.icon` list is relative to
`tauri.conf.json` and moved with it; the host's own `.gitignore` holds `/target/` and
`/gen/schemas`, which are relative to that file and therefore still match; the root
`/target/` entry still covers the workspace build directory Cargo writes at the root.

**`beforeDevCommand`/`beforeBuildCommand` were verified, not assumed.** The CLI's working
directory for them is the invocation directory, not the config directory — measured by
replacing the hook with a `pwd` print and reading its output:

```text
$ tauri dev -c apps/desktop/src-tauri/tauri.conf.json -c '{"build":{"beforeDevCommand":"echo CWD-PROBE=$(pwd)"}}'
     Running BeforeDevCommand (`echo CWD-PROBE=$(pwd)`)
CWD-PROBE=/home/andy/Proyectos/architecture-ide
```

So `bun run dev` and `bun run build` keep working unchanged from the documented location
and were left byte-identical. One consequence worth knowing: the hooks depend on where the
CLI is invoked, so the documented command runs from the repository root.

**The `package.json` choice.** `--config` is a per-subcommand option in the Tauri CLI
(`tauri --config <path> dev` is rejected: `error: unexpected argument '-c' found`), so a
single generic `tauri` script cannot inject it for an arbitrary subcommand. The generic
`"tauri": "tauri"` script is kept unchanged — bare `tauri dev` still works, because the
CLI resolves the project directory by walking the tree (`[tauri_cli::helpers::app_paths]
Found Tauri project directory …/apps/desktop/src-tauri`) — and the two scripts the
lifecycle actually uses carry the config explicitly, so the move does not depend on that
walk finding the right `tauri.conf.json` in a tree that may later hold more than one:

```text
$ bun run tauri:dev      # tauri dev --config apps/desktop/src-tauri/tauri.conf.json
$ bun run tauri:build    # tauri build --config apps/desktop/src-tauri/tauri.conf.json
```

**(d) The dev loop, run for real, on a virtual display.**

The machine has no display (the ambient `DISPLAY=:1` has no server behind it), so the run
used `xvfb-run`. Under Xvfb the WebKit DMA-BUF renderer cannot initialise — `MESA-EGL:
warning: DRI3 error: Could not get DRI3 device`, and with it no toplevel window is ever
mapped: the process stays alive with zero windows on the display. The standard headless
workaround was therefore exported **for the run only**, not written into the repository:

```text
$ xvfb-run -a --server-args="-screen 0 1280x800x24" \
    env WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 GDK_BACKEND=x11 \
    timeout 180 bun run tauri:dev
```

Captured, then ended by the timeout (exit 124, no orphan left — `Xvfb`, `vite`,
`tauri dev` and the app binary were all gone after shutdown):

| Observed | Evidence |
| --- | --- |
| Vite dev server started | `VITE v8.4.1 ready in 259 ms` / `Local: http://localhost:1420/` |
| Tauri found the moved crate | `Compiling architecture-ide v0.1.0 (…/apps/desktop/src-tauri)`, `Finished dev profile` |
| The app opened its window, 3 s after launch | window id 2097156, `title=[architecture-ide]`, `Geometry: 800x600` — exactly `app.windows[0]` |
| A real webview ran | 4 `WebKitWebProcess` processes, dev server answering `HTTP 200` |
| No configuration error | no `frontendDist`, missing-asset or CSP complaint anywhere in the log |
| The frontend and the Rust IPC worked | screenshot: the calculator UI rendered with `Count 5`, `Sum 15`, `Mean 3` computed for `1, 2, 3, 4, 5` |

The screenshot is the part that matters: `Edge`/`Sum`/`Mean` can only appear if the React
bundle loaded from the Vite server *and* the `calculate_statistics` IPC round trip through
the moved crate returned real values.

`dev` loads `devUrl`, so that run does **not** prove `frontendDist`. It was proved
separately, by asking for a debug build that embeds the frontend and then running the
binary with no dev server alive at all:

```text
$ bun run tauri:build --debug --no-bundle
   dist/index.html                   0.46 kB │ gzip:  0.30 kB
   dist/assets/index-CDA6P66C.js   223.83 kB │ gzip: 70.17 kB
   Compiling architecture-ide v0.1.0 (…/apps/desktop/src-tauri)
   Finished `dev` profile [unoptimized + debuginfo] target(s) in 36.30s
   Built application at: /home/andy/Proyectos/architecture-ide/target/debug/architecture-ide
```

Exit 0 means `../../../dist` resolved: the CLI ran `beforeBuildCommand` (`bun run build`,
which wrote to the root `dist`) and the crate embedded those assets through
`generate_context!`. The resulting binary was then run on the virtual display with Vite
stopped — window `title=[architecture-ide]`, `Geometry: 800x600`, and the same calculator
UI rendered with `Count 5`, `Sum 15`, `Mean 3`. A wrong `frontendDist` fails this build
outright, so the value is now evidenced rather than merely un-erroneous. No bundle was
produced (`--no-bundle`).

**(e) Gate, every command from the repository root, each run once after the move.**

| Command | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | exit 0, no warnings (also green after the prune alone, before the move) |
| `cargo test -p architecture-domain -p architecture-ir -p architecture-models -p architecture-infrastructure -p architecture-application` | **150 passed, 0 failed** (36 + 14 + 13 + 76 + 11) |
| `cargo test -p architecture-ide --lib` | **17 passed, 0 failed** |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, zero diagnostics |
| `cargo fmt --all -- --check` | exit 0 |
| `bun run test` | exit 0, **26 passed**, 3 files |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |
| the dev run in (d) | window opened, rendered, no config error |

Test accounting: **167 total, unchanged, host at 17** (17 + 150). No number moved, so
nothing was adjusted to make the gate pass.

```text
$ ls            # top level, after the move
apps  bun.lock  Cargo.lock  Cargo.toml  crates  dist  docs  eslint.config.js  index.html
LICENSE  node_modules  odd  package.json  public  README.md  rust-toolchain.toml  src
target  tests  tsconfig.json  tsconfig.node.json  vite.config.ts
```

`src-tauri` no longer exists at the root; the workspace is `crates/*` plus
`apps/desktop/src-tauri`.

**Carried forward — stale `src-tauri` references outside this slice's edit surface.**

`grep -rn src-tauri` excluding `docs/` still reports these, none of which is a broken
build and none of which this slice was allowed to edit:

1. `eslint.config.js:8` ignores `"src-tauri/target"` and `"src-tauri/gen"`. Both are now
   dead patterns. `bun run lint` is green anyway because ESLint lints JS/TS only and
   neither directory holds any, but the entries should be repointed at the new path.
2. `vite.config.ts:28` uses `"**/src-tauri/**"`, which still matches
   `apps/desktop/src-tauri/**` because of the `**/` prefix — correct as written, but the
   comment above it still says "`src-tauri`".
3. `README.md:95`, `:168`, `:170`, `:248`, `:253` still describe the host as living at the
   repository root and the workspace as `crates/*` + `src-tauri`. F10's documentation pass
   owns these, as it owns the prose L21 and L22 carried.
4. `src/lib/tauri/types.ts` (line 3 when this slice read it) points at `src-tauri/src/models/mod.rs`, a file that moved in
   slice 1.3; the comment is doubly stale. **F9, 2026-12-11 (`9445c73`):** the file itself is
   gone now, deleted with the rest of the Tauri IPC surface, so this item is the record of a
   correction and of a deletion, and the path is named without a line.
5. Historical prose that names the pre-split paths on purpose — the `mod error` re-export's doc
   comment in `apps/desktop/src-tauri/src/lib.rs` (line 23 when this slice read it),
   `crates/architecture-application/Cargo.toml:9@sha256:9d065a594fb0b423`, `crates/architecture-application/src/lib.rs:25,30,46@sha256:db6aee2619f26b8b`,
   `crates/architecture-application/src/application.rs:7@sha256:4bc47d33ab28a8a5`, `crates/architecture-models/src/models.rs:3@sha256:4c6306d2a6a0fad9` —
   was left alone: each records where a file came from, and rewriting them would erase the
   audit trail those sentences exist to preserve. **F9, 2026-12-11 (`94b27a8`):** the `mod error`
   re-export was one of the things S1 deleted, so the `lib.rs` line this item names is no longer
   in the file and cannot be re-pointed; what it recorded — that `src-tauri/src/error.rs` was
   deleted and the type lives in `crates/architecture-infrastructure/src/error.rs` — survives
   here and in that crate, which is why the path above is named without a line.

No command body, DTO, layer or manifest outside the host changed. No commit, push or
branch change; nothing was staged. Scratch: the dev-loop logs and the screenshot at
`/tmp/tauri-dev.log`, `/tmp/tauri-app-direct.log`, `/tmp/architecture-ide-dev.png` and two
earlier probe logs, all outside the tree; no file was written inside the repository
outside the tracked change.

### L24 — Slice 1.7b/1.7c: the stale `src-tauri` references repointed, and two documentation claims that were no longer true corrected

Slices 1.7b and 1.7c close F1. Neither changes Rust: 1.7b repointed the references the
move in L23 left behind, 1.7c fixes the two findings 1.7b reported as outside its
enumerated scope, and both are documentation/config surfaces. The parent verified both
findings on the tree before this slice started. No commit, nothing staged.

**(a) The stale references 1.7b repointed, and the two corrections that were not path
substitutions.**

| File | Before | After |
| --- | --- | --- |
| `eslint.config.js:8` | ignores `"src-tauri/target"` and `"src-tauri/gen"`, and no root `target` | `"apps/desktop/src-tauri/target"`, `"apps/desktop/src-tauri/gen"` **and** `"target"` |
| `vite.config.ts:27-28` | the comment above the watch ignore said `` `src-tauri` `` | the comment names `apps/desktop/src-tauri` and records that the `**/` prefix is what lets the pattern match the nested path; the pattern itself is untouched |
| `src/lib/tauri/types.ts` (lines 2-5 when this slice read it) | "Matches the Rust DTOs in src-tauri/src/models/mod.rs exactly." | names `StatisticsSummaryDTO` in `apps/desktop/src-tauri/src/legacy_statistics.rs` and `AppErrorIpc` in `crates/architecture-infrastructure/src/error.rs` — **F9, 2026-12-11:** both of those paths have since been deleted, `types.ts` with the frontend's IPC surface (`9445c73`) and `legacy_statistics.rs` with the demo's host half (`94b27a8`), so this row records the correction as it was made and not two files that exist |
| `README.md` workspace section, dependency-direction paragraph, migration-state paragraph and repository tree | host at `src-tauri` in the root and `members = ["crates/*", "src-tauri"]` | `apps/desktop/src-tauri` everywhere, including the member line |

Two of these needed a factual correction, not a substitution:

1. **`eslint.config.js` gained the root `"target"`.** Cargo now writes its build directory
   at the repository root (L23(e)), so repointing the two nested entries alone would have
   left the largest generated directory in the tree unlinted while linting a `target/`
   that no longer exists under the host. The nested entries were repointed *and* the root
   one added.
2. **`src/lib/tauri/types.ts` was retargeted, not re-pathed.** The file it named,
   `src-tauri/src/models/mod.rs`, does not exist at any path: the DTO moved in slice 1.3
   and `AppErrorIpc` moved to `architecture-infrastructure` in slice 1.4 (L20). A
   substituted path would have pointed at nothing, so the comment now names the two real
   files that hold the two types.

`vite.config.ts` is the third case: the pattern `"**/src-tauri/**"` was verified still
correct for the nested path rather than changed, so only the comment was corrected. A
"fix" there would have broken a working ignore.

**(b) 1.7c, fix 1: the documented run commands did not work as documented.**

`package.json` defines `tauri:dev` and `tauri:build`, both carrying
`--config apps/desktop/src-tauri/tauri.conf.json`; the plain `"tauri": "tauri"` script
stays a bare passthrough (L23(c)). With no `src-tauri` at the root any more, the README
told a new contributor to run `bun tauri dev` and `bun tauri build`: bare commands that
carry no configuration, in a tree where the config is the one thing the two package
scripts were introduced to pin. L23(c) measured CLI tree-walking discovery succeeding on
the moved tree, so the failure is not guaranteed — which is exactly why the README must
document the configured scripts instead of an instruction whose correctness depends on a
walk finding a single `tauri.conf.json`.

| Location | Before | After |
| --- | --- | --- |
| `README.md` script table, where the `bun run preview` row used to be followed by a Tauri row | one row: `bun run tauri` described as "CLI de Tauri" | three rows: `bun run tauri:dev` (quoting `tauri dev --config apps/desktop/src-tauri/tauri.conf.json`), `bun run tauri:build` (quoting the `build` form), and the `tauri` row reworded as a passthrough without `--config` that needs its own arguments because `--config` is a per-subcommand option |
| `README.md` command block | `bun tauri dev` / `bun tauri build` | `bun run tauri:dev` / `bun run tauri:build`, plus `bun run dev` for the frontend alone |
| `README.md` paragraph under the block | "`bun tauri dev` requiere display gráfico y no se verificó en un entorno sin display." | names `bun run tauri:dev`, states that the Tauri scripts must be run from the repository root because the config path resolves from the invocation directory and the plain `tauri` script does not carry it, and states that a machine with no display can use a virtual one (`xvfb-run`) |

The last row is a correction, not a rephrasing: L23(d) does verify the app on a virtual
display, so "no se verificó en un entorno sin display" was false. The table format,
every other row and every other command in the section are unchanged; the rows were
checked string by string against `package.json` and match it exactly (`dev`, `build`,
`preview`, `tauri`, `tauri:dev`, `tauri:build`, `lint`, `typecheck`, `test`,
`test:watch`).

**(c) 1.7c, fix 2: the purity sentence that contradicted its own result.**

`README.md:95` said the domain's strict purity "está pendiente" and then, in the same
sentence, that the manifest declares `serde_json` only as a dev-dependency. The second
half was the truth and the first half was not: the result landed in slices 1.2b-3 to
1.2b-5 (L15–L17).

| Before | After |
| --- | --- |
| "La pureza estricta del dominio (solo `serde`) está pendiente: el manifiesto declara `serde_json` únicamente como `dev-dependency`." | "El dominio compila con `serde` como única dependencia normal: `serde_json` queda confinado a `dev-dependencies` para los tests, y el crate no tiene reloj ni `SystemTime` en su API pública." |

Evidence for each clause, in the untouched Rust workspace: `cargo tree -p
architecture-domain --depth 1 -e normal` lists `serde` alone (the F1 gate run in the
parent's last full pass); `crates/architecture-domain/Cargo.toml` lists only `serde` in
`[dependencies]` and only `serde_json` in `[dev-dependencies]`; `grep -rn "SystemTime"
crates/architecture-domain/src` prints nothing, and the one time type is the value type
`Timestamp(u64)` that reads no clock (L14). The rest of the row is unchanged, including
the honest note that `architecture-ir` holds only the identity module and that the
canonical IR is designed in RFC-002 and not built.

**(d) Gate for this slice, every command from the repository root, each run once.**

| Command | Result |
| --- | --- |
| `bun run lint` | exit 0, no problems |
| `bun run typecheck` | exit 0 |
| `bun run test` | exit 0, **26 passed**, 3 files |
| anchor parity, headings versus the index table | 0 mismatches: every heading has one index entry and every index entry resolves; no heading was renamed, added or removed |

No `cargo` command was run: the Rust workspace is untouched by this slice, and the last
full gate belongs to the parent's pass. It recorded **167 tests, 0 failed**, split as 36
domain, 14 IR, 13 models, 11 application, 76 infrastructure and 17 host, with `cargo
clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check` clean,
26 frontend tests, and the desktop app proved to start with a real window under a
virtual display plus a debug build that renders offline (L23(d)). **F1 is complete.**

**(e) Carried forward.** Two more README sentences are stale in the same way and were
outside this slice's enumerated corrections, so they are left for F10's documentation
pass, as L21–L23 carried their own prose:

1. `README.md:161`, the `architecture-domain` crate table row, still reads "Terceros:
   `serde` (`serde_json` está saliendo)." The parenthetical is now behind the crate:
   `serde_json` has left the normal manifest, so the row should read "solo `serde`".
2. `README.md:279`, in "Estado del proyecto", still lists "cerrar la pureza del dominio
   sacando `serde_json`" among the work that follows. That work is done (L15–L17), so
   the list should start at the `serde_json`-free IR and the syntax analysis.

### L25 — F2 executed: the graph repository contract in the domain, the Legacy backend in infrastructure, and one reusable contract suite

F2 lands the graph contract and its first backend. The domain gains the business
contract and its value types; the infrastructure gains the Legacy repository, its
crate-private storage and the reusable Level A suite F3 will run unchanged against
Petgraph. No dependency was added, `ArchitectureGraph` keeps its shape, and no
projection API exists yet. Nothing staged, no commit.

**(a) The contract, as written.**

`crates/architecture-domain/src/architecture/graph_repository.rs` declares
`trait ArchitectureGraphRepository: Send + Sync`, object safe (no generics, no
`impl Trait`, no `Self` in a return position), every method `&self`, every read
returning an owned value:

| Group | Methods |
| --- | --- |
| Lifecycle | `create(&WorkspaceId) -> GraphHandle`, `open(&GraphHandle)`, `drop_graph(&GraphHandle)`, `list(&WorkspaceId) -> Vec<GraphHandle>` |
| Mutation by domain id | `upsert_node(h, ArchitectureNode) -> NodeWrite`, `remove_node(h, &NodeId) -> Vec<EdgeId>`, `insert_edge(h, ArchitectureEdge) -> EdgeWrite`, `remove_edge(h, &EdgeId)` |
| Reads | `node`, `edge` (`Ok(None)` when absent), `outgoing`, `incoming`, `edges_of_kind(h, EdgeKind) -> Vec<ArchitectureEdge>`, `counts` |
| Bulk and integrity | `replace_with(h, GraphBatch) -> GraphDiff`, `verify`, `snapshot -> ArchitectureGraph` |

There is **no** `projection`: RFC-002 defers projection APIs and RFC-005 owns their
shape. The F0.2 draft's `DomainError` return type became `GraphRepositoryError` in
this module, because the domain has no `DomainError` type and inventing one here would
have pre-empted S5's error-boundary phase.

**(b) The supporting types, and the three decisions the draft left open.**

`GraphHandle(u64)` is opaque (private field, derived `Debug`/`Clone`/`Eq`/`Ord`/`Hash`),
`GraphCounts { nodes, edges }`, `NodeWrite`/`EdgeWrite` (`Inserted`/`Updated`),
`GraphBatch { nodes, edges, replace }` with `GraphBatch::replacement`, `GraphDiff`
(`added_nodes`, `removed_nodes`, `added_edges`, `removed_edges`, `nodes_changed`),
`GraphElement` (`Node`/`Edge`, used by `NotFound`/`AlreadyExists`) and
`GraphRepositoryError`: `InvalidHandle`, `NotFound`, `AlreadyExists`,
`OrphanEndpoint { edge_id, missing }`, `BatchElement { index, problem }`,
`UnsupportedBatch`, `Poisoned`. `Display` and `std::error::Error` are hand-written
because the domain may not depend on `thiserror`.

Three decisions were needed and are recorded here rather than left to F3:

1. **Minting a handle needs one public seam.** A private field plus a cross-crate
   backend is impossible without one, so `GraphHandle::from_repository_token(u64)` is
   the single documented seam. Opacity is then enforced by the repository, not by the
   type: a handle is a `BTreeMap` key in the issuing repository and every other handle
   is `InvalidHandle` before storage is touched, and each repository mints tokens from
   a process-wide `AtomicU64`, so two instances' token spaces are disjoint and a
   hand-minted token cannot address anyone's data. The suite asserts both halves
   (`unknown_handles_are_rejected`, `handles_are_repository_scoped`).
2. **The encoding carries no snapshot identity.** `create` receives only a
   `WorkspaceId`, and identity derivation belongs to `architecture-ir`, so `snapshot`
   encodes with `schema_version = CURRENT_SCHEMA_VERSION`, the all-zero
   `SnapshotId` and an empty `analyzer_version`; the boundary that materialises a
   snapshot assigns identity. This is also what makes two backends encode
   byte-identically, and the suite pins it.
3. **`replace = false` is `UnsupportedBatch`.** F0.2 froze full replacement as the F2
   mode; the incremental merge is rejected explicitly instead of being silently
   treated as a replacement.

**(c) Where the Legacy storage lives, and how it relates to the value object.**

`crates/architecture-infrastructure/src/graph/legacy/legacy_graph.rs` holds
`LegacyGraph`, and its field *is* `ArchitectureGraph`: the value object was promoted
from snapshot-only value to storage, not re-implemented. `graph.rs` was not modified —
no accessor was added, because the value object already exposes what the contract
needs (`add_node`/`add_edge` maintain its private adjacency indexes, `get_node`/
`get_edge`, `outgoing_edges`/`incoming_edges`, `edges_by_kind`, `rebuild_indices`,
`verify`, and the `pub nodes`/`pub edges` maps used only for removal and the diff).
Removal and endpoint-changing updates go through the existing `rebuild_indices`
instead of a second inline index rebuild. `snapshot` re-encodes through `add_node`/
`add_edge` in `NodeId`/`EdgeId` order, so the encoding's own indexes are consistent
and insertion order cannot reach the bytes.

`graph/repositories/legacy_repository.rs` holds `LegacyGraphRepository`: one
`RwLock<RepositoryState>`, reads cloning owned values under the read lock,
`replace_with` building the replacement off-lock and swapping it under the write lock,
and two helpers (`read_state`/`write_state`) that map a poisoned lock to
`GraphRepositoryError::Poisoned`. `legacy` is crate-private; only
`graph::repositories` is public.

**(d) The suite, and what it covers.**

`crates/architecture-infrastructure/src/graph/contract_suite.rs` exposes 18 functions,
each taking `&dyn ArchitectureGraphRepository` (plus one taking two repositories) and
asserting one part of the contract through the trait only — no backend name, no storage
type, no index. F3's job is one `#[test]` per function against `PetgraphGraphRepository`:

| Suite function | Rule |
| --- | --- |
| `empty_graph` | empty reads, counts, `verify`, encoding metadata, `list` |
| `lifecycle` | distinct handles, workspace-scoped `list`, `drop_graph` releases, double drop rejected |
| `unknown_handles_are_rejected` | all 15 handle-taking methods answer `InvalidHandle` |
| `handles_are_repository_scoped` | another repository instance refuses a foreign handle |
| `isolated_nodes` | nodes without edges |
| `upsert_node_is_insert_then_update` | `Inserted` then `Updated`, one node per id |
| `edge_lifecycle` | insert/read/update/remove, both directions, second remove is `NotFound` |
| `cycles_and_parallel_edges` | parallel edges and a cycle are ordinary content |
| `every_edge_kind` | all six kinds, each filtered exactly, ordered by `EdgeId` |
| `orphan_endpoint_is_rejected` | `OrphanEndpoint` names the missing node; snapshot unchanged, either endpoint |
| `remove_node_returns_removed_incident_edges` | returns exactly the incident ids; each later read is `Ok(None)`; `NotFound` on repeat |
| `replace_with_reports_the_diff` | every `GraphDiff` list, and an unchanged batch reports an empty diff |
| `replace_with_is_atomic` | a rejected batch leaves the previous encoding intact |
| `batch_validation` | duplicate node id, duplicate edge id, `replace = false`; nothing written |
| `snapshot_is_insertion_order_independent` | three build orders, equal snapshots, byte-identical `ron`, nodes and edges ascending by domain id |
| `reads_are_owned_values` | a node, a list, an edge and a snapshot stay unchanged across the next mutation |
| `verify_reports_inconsistent_content` | self-reference reported for `DependsOn`, allowed for `Contains` |
| `index_consistency_after_many_operations` | removal, reinsertion and an endpoint change still encode like a fresh build of the same content |

The two rules a suite cannot express are pinned next to the Legacy backend instead:
`poisoned_lock_maps_to_typed_error` (a writer panics holding the lock; a later read, an
operation, a `create` and a `drop_graph` each report `Poisoned`) and
`legacy_repository_is_an_object_safe_send_sync_contract` (used through
`&dyn ArchitectureGraphRepository` and `Box<dyn …>`).

The byte comparison uses `ron`, not JSON: `BTreeMap<NodeId, …>` cannot be a JSON object
key (`serde_json` fails with `key must be a string`), and `ron` is already a dependency
of this crate, so no dependency was added for the test.

**(e) Tests, per crate.**

| Crate | Before | After | New |
| --- | --- | --- | --- |
| `architecture-domain` | 36 | **40** | 4: handle value semantics, orphan message names the missing node, `BatchElement` index plus `Error::source`, `GraphBatch::replacement` versus the default |
| `architecture-infrastructure` | 76 | **96** | 20: the 18 suite functions, the object-safety/Send/Sync check and the poison test |
| Workspace total | 167 | **191** (parent owns the full run) | 24 |

Test-first: the suite and the 20 tests were written before the implementation and run
against a repository skeleton whose methods were `todo!()` — 19 tests failed, the 76
pre-existing infrastructure tests and the object-safety check passed. The
implementation then turned all 20 green.

**(f) Gate, every command from the repository root, each run once.**

| Command | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | exit 0, `Finished dev profile` |
| `cargo test -p architecture-domain -p architecture-infrastructure` | exit 0: domain **40 passed**, infrastructure **96 passed**, 0 failed (136 total, 24 of them new) |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo fmt --all -- --check` | exit 0 |

Supporting evidence: `cargo tree -p architecture-domain --depth 1 -e normal` still
lists `serde` alone, and `grep -rn "NodeIndex\|EdgeIndex"` over both crates prints
nothing. `grep -rn "use .*::\*;"` finds nothing in `crates/architecture-infrastructure`
and nothing in the new domain module outside its `#[cfg(test)]` block, which follows the
crate's existing test convention. `cargo test --workspace` was deliberately not run: it
belongs to the parent.

**(g) Left for F3, explicitly.** The Petgraph backend
(`StableGraph`, per `PETGRAPH-EVALUATION.md`), its crate-private
`index_mapping` (`BTreeMap<NodeId, NodeIndex>`/`BTreeMap<EdgeId, EdgeIndex>`,
delete-on-removal and insert-on-add only), and running this same 18-function suite
plus the permutation test against it. Also deferred: `replace_with`/`GraphDiff`
correctness for that backend, the real-fixture corpus, index-space compaction policy,
and any projection API (RFC-005). Nothing in F2 pre-empts them; the only F2 surface F3
must honour is that `snapshot` stays the single encoding point and the suite stays
backend-agnostic.

### L26 — F3 executed: the Petgraph backend over `StableGraph`, proved by the same 18-function suite and by Legacy/Petgraph equivalence

F3 adds the second `ArchitectureGraphRepository` backend and the comparison that makes
the abstraction real: the same Level A suite proves both, and a new integration test
proves the two hold identical logical content and encode byte-identically. Legacy, the
domain contract and the suite's assertions were **not** modified, and no backend
selector was added — choosing between the two belongs to the composition root (a later
slice). Nothing staged, no commit, no push.

**(a) The dependency, and why it earns its place.**

`petgraph` is the first third-party dependency added since the refactor started, and it
is added because the product decided on this backend, not because it is convenient.
`docs/rfc/f0.2/PETGRAPH-EVALUATION.md` §6 is that decision and §3.2/§3.3 are the
evidence: with `petgraph::Graph`, one node removal swap-removed a survivor and silently
re-pointed 3 of 6 stored edge handles at *different* edges, and `remove_edge` through a
stale handle removed an edge nobody requested (it returned `Some(1004)`); with
`StableGraph` the same call returned `None` and changed nothing. The dependency is
declared once in `[workspace.dependencies]` in the root `Cargo.toml` and referenced by
`crates/architecture-infrastructure/Cargo.toml`; no other member may name it (S1).

**Resolved version: `petgraph 0.8.3`** — read from the workspace `Cargo.lock` after the
resolution, not copied from the spike, and it happens to agree with the spike's
`0.8.3`. Features are the crate defaults, which is what the spike observed:
`graphmap`, `matrix_graph`, `stable_graph`, `std` enabled; `serde`, `serde-1`,
`serde_derive`, `rayon`, `quickcheck`, `dot_parser`, `generate`, `unstable`, `all`
disabled. No feature is enabled by this workspace, so the backend uses `stable_graph`
from the default set (`cargo add --dry-run --package architecture-infrastructure
petgraph`: "Adding petgraph v0.8.3", exit 0).

**(b) File layout.**

| Path | Role |
| --- | --- |
| `graph/petgraph/mod.rs` | crate-private module, doc comment only; no item is exported |
| `graph/petgraph/index_mapping.rs` | `IndexMapping`: `BTreeMap<NodeId, NodeIndex>` + `BTreeMap<EdgeId, EdgeIndex>` |
| `graph/petgraph/petgraph_graph.rs` | `PetgraphGraph`: `StableGraph<ArchitectureNode, ArchitectureEdge>` + `IndexMapping` + workspace |
| `graph/repositories/petgraph_repository.rs` | `PetgraphGraphRepository`: the trait, one `RwLock`, 20 tests |
| `tests/petgraph_equivalence.rs` | the cross-backend comparison and permutation test (4 tests) |

`graph/mod.rs` now declares `pub(crate) mod petgraph` beside `pub(crate) mod legacy`;
`graph/repositories/mod.rs` re-exports `PetgraphGraphRepository` beside
`LegacyGraphRepository` with **no default**. `graph/petgraph` is crate-private for the
reason S3 gives: `NodeIndex`/`EdgeIndex` are an implementation detail and appear in no
public signature.

**(c) How `index_mapping` maintains itself.**

Insert on add, delete on removal, nothing else — and the evaluation is the recorded
justification, cited in the module comment rather than re-litigated. Two rules are
enforced in code:

1. **Insert on add**: `upsert_node`/`insert_edge` call `insert_node`/`insert_edge` only
   after `StableGraph::add_node`/`add_edge` returned the index.
2. **Delete on removal**: `remove_node` deletes the node entry and one edge entry per
   incident edge it collected; `remove_edge` deletes the edge entry; both fire before
   the graph call that vacates the slot, so no entry ever outlives its element.
3. **Reinsertion**: `StableGraph` reuses the freed slot (§3.4), so an identifier that is
   removed and re-added maps to the reused index. Because the old entry was deleted, the
   new insertion simply overwrites nothing and no stale index can survive; the
   `upsert_node`/`insert_edge` paths also check liveness (`node_weight`/`edge_weight`)
   before trusting a stored index, which is the belt-and-braces rule §7 asks for.
4. **No rebuild path exists.** There is no `rebuild_indices`, no O(V+E) repair and no
   `REPAIR B`; the backend keeps its own adjacency end to end. That is the difference
   the evaluation measured (local patch: 0 of 8 inconsistent on `StableGraph`, O(V+E)
   rebuild required on `Graph`) and the reason the Legacy shape was not copied.

`replace_with` builds the replacement natively in one pass: `from_batch` adds nodes to a
fresh `StableGraph` in batch order while filling the mapping, then resolves edges
against that mapping. No `ArchitectureGraph` is materialised and no `BTreeMap` of
content is filled, so the batch path does not round-trip through the Legacy shape. On
rejection the half-built `StableGraph` is dropped, so a rejected batch writes nothing.

**(d) The same 18 suite functions, unchanged, against both backends.**

`contract_suite.rs` was not touched. All 18 functions —
`empty_graph`, `lifecycle`, `unknown_handles_are_rejected`,
`handles_are_repository_scoped`, `isolated_nodes`,
`upsert_node_is_insert_then_update`, `edge_lifecycle`, `cycles_and_parallel_edges`,
`every_edge_kind`, `orphan_endpoint_is_rejected`,
`remove_node_returns_removed_incident_edges`, `replace_with_reports_the_diff`,
`replace_with_is_atomic`, `batch_validation`,
`snapshot_is_insertion_order_independent`, `reads_are_owned_values`,
`verify_reports_inconsistent_content`, `index_consistency_after_many_operations` — ran
unchanged against `PetgraphGraphRepository`, one `#[test]` each, exactly as they run
against `LegacyGraphRepository`. None of them needed a change, so the Petgraph backend
required no contract defect to report. The two rules a suite cannot express are pinned
beside the backend again, the same way as for Legacy:
`petgraph_repository_is_an_object_safe_send_sync_contract` and
`poisoned_lock_maps_to_typed_error` (writer panics holding the lock; a later read, an
operation, a `create` and a `drop_graph` each report `Poisoned`).

Lock discipline is identical to Legacy: reads clone under a read lock,
`replace_with` builds off-lock and swaps under a write lock, and both lock helpers map
poison to `GraphRepositoryError::Poisoned` with no `unwrap`. Handle tokens are minted
from a process-wide `AtomicU64` that starts at `1 << 32`; the Legacy backend's counter
starts at 1, so the two backends' token ranges are disjoint by construction and a handle
is still refused by every repository that did not issue it, including the other backend
(`a_handle_from_one_backend_is_rejected_by_the_other` asserts both directions).

**(e) Equivalence and permutation results (`tests/petgraph_equivalence.rs`, 4 tests).**

| Test | What it proves |
| --- | --- |
| `identical_content_encodes_byte_identically_in_both_backends` | 8 nodes / 12 edges (all six kinds, a parallel pair, a cycle, a self-referential `Contains`) encode to identical `ron` bytes through both backends |
| `insertion_order_permutations_produce_one_snapshot_on_both_backends` | four build orders — forward, reversed, and two deterministic xorshift permutations — give one identical snapshot per backend and the same snapshot across backends |
| `churn_produces_the_same_trace_in_both_backends` | the same scripted sequence (inserts, counts, snapshot, `remove_node` returning incident edges, per-edge reads, reinsertion into the freed slot, endpoint change, `edges_of_kind` for every kind, `verify`, a `replace_with` batch and its unchanged repeat, `remove_edge`, the two `NotFound`s, final snapshot) produces an identical 36-entry trace in both backends: same returned values, same counts, same `verify`, same snapshot bytes after every step |
| `a_handle_from_one_backend_is_rejected_by_the_other` | each backend refuses the other's handle with `InvalidHandle` and still opens its own |

The permutation test is the one that matters: the evaluation observed raw
`edges_directed` order and `algo::toposort` order changing with insertion order (§3.7),
so a backend that let library order reach the encoding would fail it. Neither does.

**(f) Index containment, by grep, quoted.**

```text
$ grep -rn "NodeIndex\|EdgeIndex" --include="*.rs" crates apps | grep -v "^crates/architecture-infrastructure/"
(no output; grep exit 1)
$ grep -rln "NodeIndex\|EdgeIndex" --include="*.rs" crates/architecture-infrastructure
crates/architecture-infrastructure/src/graph/petgraph/index_mapping.rs
crates/architecture-infrastructure/src/graph/petgraph/mod.rs
crates/architecture-infrastructure/src/graph/petgraph/petgraph_graph.rs
crates/architecture-infrastructure/src/lib.rs
```

Every hit is inside `crates/architecture-infrastructure`, and every one is in a
crate-private module or a doc comment (`lib.rs` names them in prose only). No
`NodeIndex`/`EdgeIndex` appears in a public signature: `PetgraphGraph` and
`IndexMapping` are `pub(crate)`, and `PetgraphGraphRepository` speaks only in domain
identifiers.

**(g) Tests, per crate.**

| Crate | Before | After | New |
| --- | --- | --- | --- |
| `architecture-domain` | 40 | **40** | 0 (the contract was not touched) |
| `architecture-infrastructure` | 96 | **123** (119 lib + 4 integration) | 27: the 18 suite functions, the object-safety/Send/Sync check, the poison test, 3 `index_mapping` unit tests, 4 equivalence tests |
| Workspace total | 191 | **218** (parent owns the full run) | 27 |

Test-first: the 27 tests were written before the implementation, against an
`IndexMapping`/`PetgraphGraph` skeleton whose methods were `todo!()`. Observed RED:
`cargo test -p architecture-infrastructure petgraph` → "21 failed; 2 passed" over the
lib tests (the two that passed never reach storage) and
`cargo test -p architecture-infrastructure --test petgraph_equivalence` → "0 passed; 4
failed", every failure `not yet implemented` in `index_mapping.rs:44`. The
implementation then turned all 27 green.

**(h) Gate, every command from the repository root, each run against the final tree.**

| Command | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | exit 0, `Finished dev profile` |
| `cargo test -p architecture-infrastructure` | exit 0: lib **119 passed**, integration **4 passed**, 0 failed |
| `cargo test -p architecture-domain` | exit 0: **40 passed**, 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo fmt --all -- --check` | exit 0 |

`cargo test --workspace` was deliberately not run: it belongs to the parent. No
dependency mutation beyond adding `petgraph`, no installer and no destructive command was
run; the only lockfile change is the one `cargo` made for `petgraph 0.8.3`.

**(i) Left for the following slices.** Backend selection (composition root), the real
fixture corpus for equivalence (S11's `tests/fixtures/` note: the 11 trees have no Rust
consumer yet and building graphs from them needs an analyzer that does not exist),
`GraphDiff` consumption by the application layer, index-space compaction policy
(tombstones are unbounded by design; §9.2 of the evaluation still stands), and any
projection API (RFC-005).

### L27 — F4 executed: the application layer runs on ports, and the temporary application → infrastructure edge is closed

F4 inverts the dependency the L22 entry recorded as debt. `architecture-application` now
declares three ports, `AppState` holds `Arc<dyn Trait>` instead of concretes, the
adapters are built by a composition root in the host, and the crate manifest no longer
names `architecture-infrastructure`. The two S1 checks that L22 left red are green
today, and application tests construct no infrastructure at all. Nothing staged, no
commit, no push, no dependency added anywhere.

**(a) The nine infrastructure sites, and where each went.**

| Removed site (pre-F4) | Now |
| --- | --- |
| `lib.rs:50` `pub(crate) mod error` re-export of `AppError` | `src/error.rs`: `ApplicationError`, `Display` and `std::error::Error` written by hand |
| `application.rs:33` `coordinator: Arc<IndexingCoordinator>` | `coordinator: Arc<dyn SessionCoordinator>` (`application.rs:33`) |
| `application.rs:45` `register_default_adapters` | `composition.rs` `build()` (`:52`) |
| `application.rs:49` `IndexingCoordinator::with_registry` | `composition.rs` `build()` (`:52`) |
| `application.rs:74-75` `WorkspaceDiscoveryService::new` plus its discovery call | `composition.rs` `DiscoveryAdapter` (`:121`) |
| `application.rs:251` `ProjectConfig::load(...).ignore` | `composition.rs` `ConfigStoreAdapter::load` (`:147`) |
| `application.rs:265`, `:269` `ProjectConfig` construction and `save` | `composition.rs` `ConfigStoreAdapter::save` (`:147`) |
| `Cargo.toml` dependency on `architecture-infrastructure` | deleted, with the comment that declared it temporary |

The lockfile change is exactly the two edges that left `architecture-application` —
`architecture-infrastructure` and the now-unused `tempfile` dev-dependency — and nothing
else: no package added or removed, no version moved.

```text
$ git diff Cargo.lock
@@ -52,9 +52,7 @@ name = "architecture-application"
 dependencies = [
  "architecture-domain",
- "architecture-infrastructure",
  "architecture-models",
- "tempfile",
 ]
```

**(b) The three ports, method by method.**

Declared in `crates/architecture-application/src/ports.rs`. All three are object safe
and `Send + Sync`, every return value is owned, and every method has exactly one caller
in `application.rs` — quoted by line. `PortError` (`ports.rs:37`) carries an adapter
message and no typed mechanism, and `ApplicationError` wraps it.

`SessionCoordinator` (`ports.rs:68`) — the six calls the indexing use cases make:

| Signature | Caller (`application.rs`) |
| --- | --- |
| `fn start_session(&self, workspace_id: WorkspaceId, config: IndexingConfig) -> Result<SessionId, PortError>` | `indexing_service::start_indexing`, `:129` |
| `fn cancel_session(&self, session_id: &SessionId) -> Result<(), PortError>` | `indexing_service::cancel_session`, `:142` |
| `fn retry_session(&self, session_id: &SessionId) -> Result<SessionId, PortError>` | `indexing_service::retry_session`, `:150` |
| `fn get_session(&self, session_id: &SessionId) -> Option<IndexingSession>` | `indexing_service::get_session_status`, `:134` |
| `fn list_sessions(&self) -> Vec<IndexingSession>` | `indexing_service::list_sessions`, `:155` |
| `fn list_active_sessions(&self) -> Vec<IndexingSession>` | `indexing_service::list_active_sessions`, `:161` |

`manifest_registry` is **not** on the port, as F4 required: it is a construction detail,
not a capability the application uses. `run_indexing` is **not** on the port either, and
this is the one place the brief's inventory needed a decision: that call is made by the
host's background task, not by any service, so putting it on the port would have created a
method with no caller in `application.rs` (the invariant this slice has to hold) and would
have handed the application a capability it does not use. It stays on the concrete the
composition root keeps.

`WorkspaceDiscovery` (`ports.rs:107`) — one method,
`fn open_workspace(&self, root_path: PathBuf) -> Result<Workspace, PortError>`, called by
`workspace_service::open_workspace` (`:71`). It covers what
`WorkspaceDiscoveryService::new` plus `open_workspace` plus `discover_projects` did
together: validation, canonicalization, workspace creation and project discovery,
returning a workspace whose projects are already populated.

`ProjectConfigStore` (`ports.rs:123`) — two methods,
`fn load(&self, workspace_root: &Path) -> Result<IgnoreConfig, PortError>` (called by
`config_service::get_project_config`, `:233`) and
`fn save(&self, workspace_root: &Path, config: IgnoreConfig) -> Result<(), PortError>`
(called by `config_service::save_project_config`, `:245`).

**(c) `ApplicationError`, and how the commands map it.**

`crates/architecture-application/src/error.rs:24@sha256:acb6e64739fecf8d` declares `NotFound { message }`,
`InvalidState { message }` and `Port { message }` — use cases, not mechanisms — with a
hand-written `Display` (`not found: …`, `invalid state: …`, and the adapter message
unchanged for `Port`) and a hand-written `Error` impl. No `thiserror`, no new dependency.
`Port { message }` holds only text: there is no `io::Error`, no parser error and no
path-typed field through which a caller could reach the filesystem, and the path an
adapter chooses to name in its message is the same text it produced before the inversion.
The two graph stubs keep returning "not implemented yet" (now `InvalidState`), because
RFC-002 still defers `GraphService` out of F6.

The command layer kept returning `AppErrorIpc` and gained one mapping, in the host
(`apps/desktop/src-tauri/src/commands/mod.rs`, line 23 when this slice read it): every `ApplicationError` variant maps
to `AppErrorIpc::Internal { message }` with the message carried unchanged. That one-way
mapping is deliberate, not an oversight: the wire codes belong to this compatibility
channel, `AppErrorIpc` lives in `architecture-infrastructure` (which this slice does not
touch) and has no `NotFound`/`InvalidState` variants to map onto, and the pre-inversion
code produced `internal` for every one of these failures. A richer code per variant is
the gRPC transport's job (S5), not this channel's.
`commands::tests::test_application_error_maps_onto_the_unchanged_ipc_shape` pins it, and
it pins the payload as well as the code: `AppErrorIpc::to_tuple()` sanitises internal
messages to `"internal error"`, so the test asserts the serialised variant too.

**F9, 2026-12-11 (`94b27a8`):** `commands/mod.rs` is deleted, and the one-way mapping it gained
went with it — the compatibility channel it mapped onto no longer exists, and the test that pinned
the mapping is deleted with its module, so the richer codes this slice left to the transport are
the only encoder left, in `crates/architecture-transport-grpc/src/error_mapping.rs`.

**(d) What the composition root constructs.**

`apps/desktop/src-tauri/src/composition.rs` is new and `lib.rs:14` declares it; `run()`
calls `composition::build()` once (`lib.rs:54`) and manages the result (`:57`, `:58`).
`build()` (`:52`) constructs, in this order: a `ManifestRegistry` filled by
`register_default_adapters`; one `Arc<ManifestRegistry>`; the real
`IndexingCoordinator::with_registry` over **that** registry; a
`WorkspaceDiscoveryService` over `GlobalConfig::default()` wrapped with the same registry
in `DiscoveryAdapter`; a `ConfigStoreAdapter`; a `CoordinatorAdapter` over the same
coordinator; and finally `AppState::new(coordinator_port, discovery_port, config_store_port)`.
The object graph is therefore the one `AppState::new` used to build for itself: one
registry, one coordinator over it, one discovery service, one config store.

Two consequences of moving concretes out of `AppState`, both deliberate:

1. `run_indexing_background` no longer takes the application state; it takes
   `Arc<IndexingCoordinator>` from Tauri managed state (`commands/mod.rs`), so
   `run_indexing` and the status query still observe the same instance. `start_indexing`
   and `retry_indexing` gained that `State` parameter; their JavaScript argument shape is
   unchanged, because Tauri injects `State` parameters rather than reading them from the
   caller.
2. The language overrides are preserved by `ConfigStoreAdapter::save`, not by the service.
   Application read them only in order to hand them back (`:265`), so keeping them out of
   the port avoids giving the application a `serde_json` dependency it would need to name
   `BTreeMap<String, serde_json::Value>`. Behaviour is proven by
   `composition::tests::test_composition_project_config_preserves_language_overrides`.

**(e) Tests: fakes, RED, GREEN, counts.**

`crates/architecture-application/src/testing.rs` is new, `#[cfg(test)]` only, and holds
three in-memory fakes — `FakeSessionCoordinator` (which enforces the real contract's
one-active-session-per-workspace rule, so a rejected second start is application
behaviour rather than a stub that never fails, and records started/cancelled/retried),
`FakeWorkspaceDiscovery` (an answer plus a failure mode, recording the roots it was asked
for) and `FakeProjectConfigStore` (a `HashMap` keyed by root, with a scripted load failure
for the corrupt-file case). No temporary directory, no adapter and no I/O is used by any
application test.

All eleven pre-F4 application tests were rewritten onto the fakes; ten keep their names
(`test_open_workspace_rejects_missing_path`, `…_rejects_file_path`,
`…_registers_discovered_projects` — formerly `…_discovers_cargo_project`,
`…_reopen_returns_same_workspace`, `test_list_workspaces_is_deterministically_ordered`,
the four `test_project_config_*`,
`test_start_indexing_twice_for_same_workspace_is_rejected`), and two are new:
`test_app_state_uses_the_injected_ports` (the state serves the ports it was given) and
`test_cancel_and_retry_sessions_go_through_the_coordinator_port` (cancel, retry,
`list_sessions` and `list_active_sessions`, which had no application coverage before).
`test_app_state_registers_default_manifest_adapters` moved to the host, because that
behaviour belongs to the composition root now, and it kept its assertions: the four
default manifests resolve, and the registry the coordinator holds is the same instance.

The real-filesystem behaviour that left the application — canonicalization, Cargo
manifest discovery and the `Project` → `ProjectRef` mapping — is covered in the host by
`composition::tests::test_composition_open_workspace_discovers_a_cargo_package`, which
builds a package in the OS temp directory and opens it through the application service.

**RED, observed:** with the new tests and fakes in place and the ports not yet written,
`cargo test -p architecture-application` failed to compile:

```text
error[E0432]: unresolved import `crate::ports`
  --> crates/architecture-application/src/testing.rs:15:12
   |
15 | use crate::ports::{PortError, ProjectConfigStore, SessionCoordinator, WorkspaceDiscovery};
   |            ^^^^^ could not find `ports` in the crate root
error: could not compile `architecture-application` (lib test) due to 1 previous error
```

**GREEN, observed:** `cargo test -p architecture-application` → **12 passed, 0 failed**.

| Package | Before F4 | After F4 | Delta |
| --- | --- | --- | --- |
| `architecture-application` | 11 | **12** | +1 (net: −1 moved to the host, +2 new) |
| host `architecture-ide` (`--lib`) | 17 | **22** | +5 (default adapters moved from application, workspace discovery, language-override preservation, one-coordinator wiring, IPC mapping) |
| `architecture-domain` | 40 | 40 | 0 |
| **Workspace total** | **218** | parent owns the run (delta +6 → 224 expected) | +6 |

**(f) The two invariants, quoted from the final tree.**

```text
$ cargo tree -p architecture-application --depth 1 -e normal
architecture-application v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-application)
├── architecture-domain v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-domain)
└── architecture-models v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-models)

$ grep -rn architecture_infrastructure crates/architecture-application
(no matches — exit 1)
```

The grep covers doc comments: the crate docs and the module docs no longer spell the crate
identifier at all, and the manifest comment that recorded the temporary edge is deleted
rather than reworded.

**(g) Gate, every command from the repository root, each run against the final tree.**

| Command | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | exit 0, `Finished dev profile` |
| `cargo test -p architecture-application -p architecture-domain` | exit 0: application **12 passed**, domain **40 passed**, 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, no diagnostics |
| `cargo fmt --all -- --check` | exit 0 (the touched files were formatted with `rustfmt --edition 2024` first) |
| `bun run test` | exit 0, **26 passed**, 3 files |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |

`cargo test --workspace` was deliberately not run: the parent owns the full-suite number.
A focused `cargo test -p architecture-ide --lib` was run to exercise the new host tests
(**22 passed, 0 failed**); it is not the workspace suite.

**(h) Documented consequences, and what is carried forward.**

1. **Re-opening an open workspace now discovers before it deduplicates.** The discovery
   port does open and project discovery in one call, so the registered-workspace
   short-circuit runs after the walk instead of before it. The value returned is
   unchanged — `test_open_workspace_reopen_returns_same_workspace` proves the registered
   copy wins even when discovery would answer differently — but the walk now happens on a
   reopen, and an adapter failure there would surface instead of being skipped. This is
   the one behavioural edge the single-method port could not preserve; the alternative was
   a second port method with a caller the application does not have.
   **Amended by L28:** the second port method exists now — `resolve_root` — with that
   caller, and a reopen no longer discovers; the paragraph above is the pre-L28 record.
2. **`apps/desktop/src-tauri/Cargo.toml` was not touched.** It already declares the four
   workspace crates the host consumes; no dependency was added or removed, and `serde_json`
   (used by the language-override host test) was already there.
3. **Documentation outside this slice's surface still describes the temporary edge.**
   `README.md:164` and `README.md:282` still say `architecture-application` carries a
   temporary dependency that "F4 elimina"; both sentences are now false. They are outside
   the F4 edit surface and were left for F10, which already owns the documentation pass.
   `docs/rfc/f0.2/DEPENDENCY-GRAPH.md:158@sha256:ea18724e057a26f6` and `docs/rfc/f0.2/ERROR-BOUNDARIES.md:142@sha256:5f5163395abdda6d` are
   audit records of the pre-F4 state and read correctly as history.
   **Amended by L28:** `README.md` is corrected in all three places that asserted the
   temporary edge (the crate-table row, the dependency-direction paragraph and the
   `Estado del proyecto` paragraph); the two RFC audit records above stay as history.
4. **Test scratch.** The two real-filesystem host tests create
   `<os temp>/architecture-ide-composition-<label>-<pid>-<nanos>` and remove it with
   `fs::remove_dir_all` at the end of the test; nothing is created inside the worktree and
   no tool cache or scratch path is left in `git status`.

No commit, no push, no branch change; nothing was staged. No install, no dependency
mutation beyond the two edges `cargo` removed from the lockfile, and no destructive
command.

### L28 — F4b executed: a reopen deduplicates before it discovers, and the README drops the temporary edge

F4b closes the one behavioural edge L27(h)(1) recorded instead of documenting it away.
`WorkspaceDiscovery` grows by exactly one method, `workspace_service::open_workspace`
resolves the root and consults the registry **before** it discovers anything, the two
README sentences (three, counting the dependency-direction paragraph) that still asserted
a temporary `application → infrastructure` dependency are corrected, and a host-level test
covers the real adapter's canonicalization. Nothing staged, no commit, no push, no
dependency added, removed or moved; `architecture-domain`, `architecture-infrastructure`,
`architecture-models` and the contract suite were not touched.

**(a) The one new port method, and its adapter.**

`crates/architecture-application/src/ports.rs:120@sha256:604cdaa30094c477`:

```text
fn resolve_root(&self, root_path: PathBuf) -> Result<PathBuf, PortError>;
```

Its caller is `workspace_service::open_workspace` (`application.rs:73`) — the dedup — so it
is the one method the reorder needs and nothing more. Three properties are stated in its
documentation rather than implied:

1. **It discovers nothing.** It returns the canonical root of the workspace that *would* be
   opened, so the caller can compare it against the registry before paying for the walk.
2. **Validation lives in it.** A root that cannot be opened fails here with the message the
   open would have reported, so a caller never receives a canonical root for a path
   `open_workspace` would reject — the failure surface is the same one the pre-F4 code had
   before its dedup, not a new one after it.
3. **Canonical, not raw, is the point.** A relative path, a symlink or a trailing separator
   must resolve to the root the registry already holds; comparing raw paths would have
   registered a second workspace for the same directory, which is the opposite regression.

The adapter is `DiscoveryAdapter::resolve_root` (`apps/desktop/src-tauri/src/composition.rs:127@sha256:2c2a9b4603ae455a`)
and it delegates to the service call the open itself starts with:

```text
self.service
    .open_workspace(root_path)
    .map(|workspace| workspace.root_path)
    .map_err(port_error)
```

That is deliberately **not** a fresh `path.canonicalize()` in the adapter: the service owns
existence validation, the not-a-directory rejection and the two failure messages, so
re-implementing canonicalization here would have duplicated the logic and let the resolver
and the open disagree (the parent's stated condition for proposing an alternative instead
of guessing — it does not apply, because the reuse is available and cheap).

Honest cost of that choice, recorded rather than hidden: the resolve constructs the
`Workspace` value and reads `<root>/.architecture-ide/config.ron` exactly as the pre-F4
`open_workspace` did *before* its dedup — so the reopen path is back to the pre-F4 cost, not
below it — and an unregistered root now canonicalizes twice (once in the resolve, once
inside the open). That is one extra `canonicalize` chain; there is no walk and no manifest
detection on either path, which is what the regression was about.

**(b) The reordered `open_workspace`.**

`crates/architecture-application/src/application.rs:66@sha256:c759a80a68330c61`:

```text
let root = state.discovery.resolve_root(root_path)?;

let already_open = state
    .workspaces
    .read()
    .unwrap()
    .values()
    .find(|candidate| candidate.root_path == root)
    .cloned();
if let Some(existing) = already_open {
    return Ok(existing);
}

let workspace = state.discovery.open_workspace(root)?;
```

So the order is resolve → registry → discover, which is the pre-F4 order, and the dedup
compares the canonical root the port resolved against the canonical roots in the registry.
`open_workspace` is reached only for a root that is not registered.

**(c) RED, observed before the reorder.**

Two tests were added to `application.rs` first, against the unchanged implementation:
`test_open_workspace_reopen_does_not_discover_again` (open `/fake/root`, reopen it, assert the
registered workspace comes back **and** `requested_roots()` — the fake's `open_workspace`
log — is unchanged) and `test_open_workspace_unknown_root_still_discovers` (two distinct
roots, two discovery calls, two registered workspaces). `cargo test -p architecture-application`:

```text
running 14 tests
...
test application::tests::test_open_workspace_reopen_does_not_discover_again ... FAILED
test application::tests::test_open_workspace_unknown_root_still_discovers ... ok

failures:
---- application::tests::test_open_workspace_reopen_does_not_discover_again stdout ----
thread '...' panicked at crates/architecture-application/src/application.rs:412:9:
assertion `left == right` failed: re-opening a registered root must not discover it a second time
  left: ["/fake/root", "/fake/root"]
 right: ["/fake/root"]

test result: FAILED. 13 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
```

That is the regression reproduced as a count: the reopen ran the discovering method a second
time.

**(d) GREEN, observed after the reorder.**

```text
running 14 tests
test application::tests::test_open_workspace_reopen_does_not_discover_again ... ok
test application::tests::test_open_workspace_unknown_root_still_discovers ... ok
...
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

The reopen test also asserts `resolved_roots()` is `["/fake/root", "/fake/root"]`, so the
reopen path is proven to have taken the new port method and skipped the discovering one —
not to have short-circuited somewhere else. `FakeWorkspaceDiscovery` gained `resolve_root`
plus `resolved_roots()` (`testing.rs:229`); its `resolve_root` shares the scripted failure
with `open_workspace`, so the two rejection tests (`…_rejects_missing_path`,
`…_rejects_file_path`) now fail in the resolve step and keep their original assertions and
messages. The fake echoes the path it was given because it holds no filesystem: it cannot
canonicalize, and the wording of the port contract says so.

**PRESERVE.** The real adapter's canonicalization is pinned in the host by a new
`composition::tests::test_composition_open_workspace_reopen_resolves_the_same_root`: it opens
a Cargo package in the OS temp directory, reopens it through the same directory spelled
`<root>/.`, and asserts the same workspace value comes back and only one workspace is
registered. It exercises `DiscoveryAdapter::resolve_root` against real canonicalization.

**(e) README: three false statements, not two.**

The brief named two; the dependency-direction paragraph directly under the table carried the
same falsehood, so it was corrected in the same pass rather than left contradicting the row
three lines below it.

1. `README.md:164`, the crate-table row: `architecture-application` now lists
   `architecture-domain` and `architecture-models` only, and states what it has instead —
   it declares its ports (`SessionCoordinator`, `WorkspaceDiscovery`, `ProjectConfigStore`)
   and the concrete adapters live in the host's composition root
   (`apps/desktop/src-tauri/src/composition.rs`). Column shape unchanged.
2. `README.md:168`, the dependency-direction paragraph: `application` de `domain` y `models`;
   the "de forma temporal y documentada, de `infrastructure`" clause is gone. The rest of the
   sentence (`domain` and `ir` with no workspace dependency, `models` → `domain`, `ir` as a
   dev-dependency of `models`, `infrastructure` → `domain`/`ir`/`application`,
   `transport-grpc` → `application`/`models`, no central layer on `tauri`) is unchanged and
   still true.
3. `README.md:282`, `Estado del proyecto`: the pending-work clause
   "`architecture-application` conserva una dependencia temporal documentada sobre
   `architecture-infrastructure` que la inversión de F4 elimina" is removed. The paragraph
   keeps its other claims: six crates, one lockfile, the host consuming four workspace
   crates, `architecture-domain` with `serde` alone and no clock, identity in
   `architecture-ir`, the verified window, `architecture-transport-grpc` as a stub, and the
   absent transport/graph engine/graph view.

**(f) The invariant, re-quoted after the port grew by one method.**

```text
$ cargo tree -p architecture-application --depth 1 -e normal
architecture-application v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-application)
├── architecture-domain v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-domain)
└── architecture-models v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-models)
```

Still two edges, still no `architecture-infrastructure`. The port declaration is a trait in
this crate and adds no dependency; the adapter that implements the new method lives in the
host, which is the only crate that names both layers.

**(g) Gate, every command from the repository root, each run against the final tree.**

| Command | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | exit 0, `Finished dev profile` |
| `cargo test -p architecture-application -p architecture-domain` | exit 0: application **14 passed**, domain **40 passed**, 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, no diagnostics |
| `cargo fmt --all -- --check` | exit 0 (the new tests were formatted with `cargo fmt --all` first) |
| `cargo test -p architecture-ide --lib` | exit 0, **23 passed**, 0 failed |
| `bun run test` | exit 0, **26 passed**, 3 files |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |

`cargo test --workspace` was not run: the parent owns the full-suite number.

| Package | Before F4b | After F4b | Delta |
| --- | --- | --- | --- |
| `architecture-application` | 12 | **14** | +2 (reopen call count, unknown root discovers) |
| host `architecture-ide` (`--lib`) | 22 | **23** | +1 (real-adapter canonicalization on reopen) |
| `architecture-domain` | 40 | 40 | 0 |
| **Workspace total** | **224** (as F4 left it) | parent owns the run (delta +3 → 227 expected) | +3 |

**(h) Notes carried forward.**

1. **The port has two methods and both have one caller** — `resolve_root` and
   `open_workspace` are both called from `workspace_service::open_workspace`, the second only
   on the unregistered path. No second port was introduced and no other service changed.
2. **The unregistered path canonicalizes twice** (resolve, then open). Chosen over a raw
   `path.canonicalize()` in the adapter so the two can never disagree; the cost is one extra
   syscall chain and no filesystem walk. If a later slice wants to remove it, the honest way
   is an infrastructure `resolve_root` the port's adapter delegates to — not ad-hoc
   canonicalization in the host.
3. **Test scratch.** The new host test creates
   `<os temp>/architecture-ide-composition-reopen-<pid>-<nanos>` and removes it with
   `fs::remove_dir_all`; nothing is created inside the worktree and `git status` shows no
   scratch path.
4. **`docs/rfc/f0.2/DEPENDENCY-GRAPH.md:158@sha256:ea18724e057a26f6`** and **`ERROR-BOUNDARIES.md:142`** were left
   untouched: they are audit records of the pre-F4 state, as L27(h)(3) already ruled.

No commit, no push, no branch change; nothing was staged, no install and no destructive
command.

### L29 — F5 executed: the Protocol Buffers contract is the source of truth, and the Rust is generated from it

F5 defines the business contract and nothing else. Four `.proto` files under
`proto/architecture/v1/` are now the single source of truth, `build.rs` compiles them with
`tonic-prost-build`, and `crates/architecture-transport-grpc/src/generated.rs` includes the
result, so the generated messages and service stubs are reachable as
`architecture_transport_grpc::generated::*`. No server, no service implementation, no
TypeScript and no behavior was added: F6 implements against this surface. Nothing staged,
no commit, no push, no branch change.

**(a) The contract, file by file.**

| File | Package | Contents |
| --- | --- | --- |
| `common.proto` | `architecture.v1` | `ErrorCode` (10 codes + `_UNSPECIFIED`), `ErrorDetail`, `IgnoreConfiguration`, `MetadataValue`/`MetadataList`/`MetadataMap`/`MetadataEntry` |
| `workspace.proto` | `architecture.v1` | `WorkspaceService`, `Workspace`, `ProjectReference`, three request/response pairs |
| `config.proto` | `architecture.v1` | `ConfigService`, `ConfigScope`, `ConfigTarget`, `GlobalConfiguration`, `ProjectConfiguration`, `Configuration`, two request/response pairs |
| `indexing.proto` | `architecture.v1` | `IndexingService`, `IndexingStatus`, `Severity`, `WarningCode`, `Warning`, `IndexingConfiguration`, `IndexingProgress`, `IndexingSession`, five unary request/response pairs, `WatchIndexingSessionRequest`, `IndexingEvent` with `SessionSnapshot`/`SessionDelta`/`WarningBatch`/`SessionTerminal` |

Services and RPCs, one to one with the operations that exist today: `WorkspaceService`
(`OpenWorkspace`, `CloseWorkspace`, `ListWorkspaces`), `ConfigService` (`GetConfig`,
`UpdateConfig`), `IndexingService` (`StartIndexing`, `GetIndexingSession`,
`ListIndexingSessions`, `CancelIndexing`, `RetryIndexing`, `WatchIndexingSession` as server
streaming). No `GetWorkspace` (no such operation), no `GraphService`, no
`StatisticsService`. Every request and response is a named message, every enum opens with
an `_UNSPECIFIED` zero, and every instant is a `google.protobuf.Timestamp`.

**(b) Where the contract departs from a recorded sketch, and why.**

1. **`ConfigService` is two RPCs, not four.** RFC-001 §7.2 sketched
   `GetGlobalConfig`/`SaveGlobalConfig`/`GetProjectConfig`/`SaveProjectConfig`. F5 states
   the global/project distinction once, as `ConfigScope` inside `ConfigTarget`, so adding
   a scope is a new enum value and not a new RPC. Two operations times two scopes is one
   distinction, which is exactly what the four IPC commands carry today.
2. **The stream envelope has four payload members and an `emitted_at`.** `STREAMING-PROTOCOL.md`
   §2 sketches a two-member oneof (`snapshot | delta`) whose delta also carries
   `warnings_added`, `warnings_removed` and a `terminal` flag; F5 names the four payloads
   the task specifies (`snapshot`, `delta`, `warnings`, `terminal`) and adds `emitted_at`
   beside the sequence. Every §2–§10 invariant is preserved and copied as a comment onto
   the field it constrains: one payload per event, snapshot replaces and is idempotent,
   delta mutates and never restates the warning list, sequences start at 1 and are strictly
   increasing and gap-free, `0` means "no sequence", the terminal event consumes the next
   sequence, assign-and-register happen in one critical section, 256-event replay ring and
   128-event per-subscriber channel with a lagged resync, disconnect is not cancellation,
   terminal retention and no reopening. **This is the one place where the F5 instruction
   and the F0.2 document differ, and it is recorded rather than silently resolved:**
   `proto/README.md` states both shapes, and the document itself was not edited (it is an
   F0.2 audit record).
3. **`IndexingStatus` carries seven stages, not eleven.** The F5 gate recorded at L7
   (RFC-002 G-07) forbids unreachable values the moment the enum becomes a wire contract:
   `Parsing`, `Extracting`, `Resolving` and `BuildingGraph` are constructed by no production
   code path and no test, so they are absent. A stage that becomes reachable is a new value;
   numbers 8 and up stay free.
4. **`ListIndexingSessions` is workspace-scoped** (RFC-001 §7.2) although today's IPC command
   lists every session: the filter is one comparison over a value each session already
   carries, and an unscoped RPC would be a contract F6 could not honour per workspace.
5. **Unknown identifiers are statuses, not nulls.** `GetIndexingSession` answers `NOT_FOUND`
   instead of the `null` today's command returns, and `StartIndexing`/`RetryIndexing` return
   the session rather than only its identifier, so a client needs no follow-up read.
   `CloseWorkspace` returns an empty message because the target contract defines it as
   idempotent; the boolean today's command carries is not part of it.

**(c) Versions: verified against crates.io, and they match ADR-032.**

Verified with `cargo search <name> --limit 1` (crate metadata, not the ADR table) and then
read back from `Cargo.lock` after resolution:

```text
tonic = "0.14.9"                tonic-prost = "0.14.9"
tonic-prost-build = "0.14.9"    tonic-web = "0.14.9"
prost = "0.14.6"                prost-build = "0.14.6"
```

| Crate | Requirement | Resolved (`Cargo.lock`) |
| --- | --- | --- |
| `tonic` | `0.14.9` | **0.14.9** |
| `tonic-prost` | `0.14.9` | **0.14.9** |
| `tonic-prost-build` | `0.14.9` | **0.14.9** |
| `prost` | `0.14.6` | **0.14.6** |
| `prost-types` | `0.14.6` | **0.14.6** |
| `prost-build` (transitive) | — | 0.14.6 |
| `tonic-build` (transitive) | — | 0.14.9 |
| `protoc` (external) | — | libprotoc 36.1 |

`cargo tree -p architecture-transport-grpc --depth 1 -e normal` lists
`architecture-application`, `architecture-models`, `prost 0.14.6`, `prost-types 0.14.6`,
`tonic 0.14.9`, `tonic-prost 0.14.9` — still two workspace edges, still no
`architecture-infrastructure` and no `architecture-domain`. **No discrepancy against
ADR-032**, so no stop was needed; the table is an observed spike record and it still holds.
`tonic-web` is deliberately **not** declared: nothing listens in F5 and this workspace
declares no dependency it does not use; it arrives in F6 with the listener.

**(d) `protoc` is an external requirement, and CI must install it.**

Observed on this machine: `protoc --version` → `libprotoc 36.1`, at `/usr/bin/protoc`. It is
**not** vendored: `prost-build` resolves it from `PROTOC` and then `PATH` and fails with
`Could not find protoc` when it is absent (ADR-032, RFC-001 R11). `build.rs` therefore
checks it before generating and reports every way to satisfy it instead of a bare spawn
error. Documented in `proto/README.md` §"`protoc` is an external requirement" and in the
`build.rs` module comment. **CI must install `protobuf-compiler` (or set `PROTOC`)**; the
same applies to packaging. A vendored-`protoc` route is NOT VERIFIED.

**(e) The generated surface, and where it comes from.**

`cargo build -p architecture-transport-grpc` writes one module,
`target/debug/build/architecture-transport-grpc-*/out/architecture.v1.rs` (2 567 lines),
because all four files share the `architecture.v1` package.
`src/generated.rs:17` includes it with <!-- check-docs: intentional-dead-citation -->
`include!(concat!(env!("OUT_DIR"), "/architecture.v1.rs"));`, and `src/lib.rs` exposes it as
`pub mod generated;`. Two symbols, named from the generated file itself:

```text
$ f=target/debug/build/architecture-transport-grpc-*/out/architecture.v1.rs
$ grep -n "pub trait WorkspaceService\|pub struct IndexingEvent" $f
457:    pub trait WorkspaceService: std::marker::Send + std::marker::Sync + 'static {
1475:pub struct IndexingEvent {
$ grep -n "pub trait IndexingService\|pub trait ConfigService" $f
1040:    pub trait ConfigService: std::marker::Send + std::marker::Sync + 'static {
2092:    pub trait IndexingService: std::marker::Send + std::marker::Sync + 'static {
```

So `generated::workspace_service_server::WorkspaceService` is the generated service trait
F6 implements, and `generated::IndexingEvent` is the generated message the stream carries;
both are the direct output of `tonic-prost-build` over `indexing.proto`/`workspace.proto`,
included by `generated.rs`. The crate's tests implement the trait and encode/decode both
messages, so the surface is proven reachable rather than merely present.

**(f) Four tests, and the honest TDD note.**

`crates/architecture-transport-grpc/src/generated.rs` carries four tests: one generated
message round-trips through the protobuf wire format and keeps explicit-presence values
distinct from zeros; the event envelope carries exactly one payload with its sequence and
`emitted_at`; the generated `WorkspaceService` trait is implementable by a stub (compile-time
proof that F6 can build on it); and every enum opens at `_UNSPECIFIED` while `IndexingStatus`
stops at `FAILED` with no wire value for the four unreachable stages.

**RED is not obtainable for generated code** and is not claimed: the tests assert properties
of output that a build produces, so the only way to watch them fail first is to break the
contract. That mutation was performed once, as an observation rather than as a cycle:
removing `emitted_at` from `IndexingEvent` in `indexing.proto` and rebuilding gave

```text
error[E0560]: struct `generated::IndexingEvent` has no field named `emitted_at`
   --> crates/architecture-transport-grpc/src/generated.rs:102:13
test result: FAILED. could not compile `architecture-transport-grpc` (lib test) due to 3 previous errors
```

and the file was restored byte-identically (`cmp` against the backup: identical, exit 0).
That shows the assertions track the contract rather than passing vacuously.

**(g) Gate, every command from the repository root, each run against the final tree.**

| Command | Result |
| --- | --- |
| `cargo clean` | removed 37 524 files, 21.6 GiB |
| `cargo check --workspace --all-targets` (after the clean) | exit 0, `Finished dev profile … in 1m 22s` — codegen reran from nothing |
| `cargo test -p architecture-domain -p architecture-ir -p architecture-models -p architecture-application -p architecture-infrastructure` | exit 0: domain **40**, ir **14**, models **13**, application **14**, infrastructure **119** + **4** integration, 0 failed |
| `cargo test -p architecture-transport-grpc` | exit 0: **4 passed**, 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, no diagnostics |
| `cargo fmt --all -- --check` | exit 0 (the new files were formatted with `cargo fmt --all` first) |

`cargo test --workspace` was not run: the parent owns the full-suite number. The workspace
total rises from 227 to **231** (4 new), all inside `architecture-transport-grpc`.

**(h) Notes carried forward.**

1. **`graph.proto` does not exist** and is recorded as a decision in `proto/README.md`:
   `GraphService` is deferred beyond F6, the application graph service is a stub, and RFC-002
   owns the projection shape, so a `.proto` now would freeze an API that does not exist.
2. **`calculate_statistics` gets no RPC** (D3): it is scaffolding, it stays a Tauri command
   until F9 and is then deleted with `StatisticsDemo` and its 26 frontend tests.
3. **No `PageRequest`/`PageResponse`.** RFC-001 §7.1 listed them for `common.proto`, but no
   operation paginates today, and S12 forbids abstractions without a real consumer; the pair
   is added when a list RPC needs one, not pre-declared. `proto/README.md` says so in the
   `ListWorkspaces` comment instead of leaving a silent gap.
4. **Generated code is not committed.** It is produced on every clean build, so there is no
   checked-in copy that could go stale; the staleness gate is the clean build itself, since
   `build.rs` declares `rerun-if-changed` on the proto directory, on each file and on
   `PROTOC`.
5. **`MetadataMap` is repeated entries, not a protobuf `map`**, because a protobuf map
   serialises in an unspecified order and the determinism contract requires equal metadata to
   encode equally; the transport sorts by key, which is the domain `BTreeMap`'s order.
6. **Test scratch:** one backup copy at `/tmp/f5-mutation-backup/indexing.proto` was created
   for the mutation observation in (f) and is outside the worktree; `git status --short` shows
   no scratch path, only `proto/`, `build.rs`, `generated.rs` and the three modified manifests
   plus `Cargo.lock`.

No commit, no push, no branch change; nothing was staged, no install and no destructive
command.

### L30 — F5a reconciled: the streaming document now describes the four-member envelope that was built

The F5a brief contradicted the document it told the writer to follow, and that
contradiction is the parent's to own: it carried the four-member envelope while
`docs/rfc/f0.2/STREAMING-PROTOCOL.md` §2 still sketched two members. The result was two
sources of truth for one wire contract. This slice removes the second: §2 of the document
now describes `proto/architecture/v1/indexing.proto` as implemented, and the proto is
unchanged — the proto is the approved, implemented shape.

**(a) The discrepancy, precisely.** §2 sketched a oneof over `snapshot | delta`, with the
warning additions and removals (`warnings_added` / `warnings_removed`) and the `terminal`
flag living inside the delta. The proto has a **four-member** oneof — `snapshot`, `delta`,
`warnings` (`WarningBatch`), `terminal` (`SessionTerminal`) — and an `emitted_at`
(`google.protobuf.Timestamp`) on the envelope beside `sequence`. L29(b.2) already recorded
that difference as noted-but-unresolved and left the document untouched on the argument that
it is an F0.2 audit record. That argument was wrong for this section: a design document that
describes a shape nobody built is not an audit record, it is a competing contract.

**(b) The decision, not re-opened: the four-member envelope is adopted.** The reasons, now
written into the document:

1. **The terminal state is a lifecycle event that ends the stream.** A consumer must be able
to match on it directly instead of digging for it inside a delta.
2. **Warnings are produced in batches per pipeline step, not incrementally**, so a warning
batch is its own payload rather than a field pair on a progress delta.
3. **Every event carrying its own instant makes replay and the lagged-resync path easier to
reason about**, which is why `emitted_at` is on the envelope and `sequence` remains the only
ordering fact.

The two-member sketch was a **shape, not a requirement**, and it was written before the
envelope had to carry four distinct payload kinds.

**(c) What changed in the document.** §2, plus two lines outside it:

| Location | Before | After |
| --- | --- | --- |
| Header status | "No `.proto` file exists" | "Written in F0.2, before any `.proto` existed; §2 now describes the envelope implemented in F5a (log entry L30). Still no server." |
| Header related | — | adds `proto/architecture/v1/indexing.proto` |
| §2 code block | two-member oneof; delta carries `warnings_added`/`warnings_removed`/`terminal`; `WatchIndexingRequest` | four-member oneof; `emitted_at` on the envelope; `SessionDelta` without the warning and terminal fields; `WarningBatch`; `SessionTerminal`; `WatchIndexingSessionRequest`; proto type names (`IndexingProgress`, `Warning`) |
| §2 rules | "exactly one of `snapshot` or `delta`" | "exactly one payload"; snapshot replaces, delta and warning batch mutate, terminal ends; `emitted_at` informative and `sequence` the sole ordering fact |
| §2 (new) | — | "Supersession: the two-member sketch": the old oneof kept visible, the three reasons above, and the pointer to L29/L30 |
| §8 | terminal "published with its own sequence and the `terminal` flag" | published "as its own `SessionTerminal` payload with its own sequence, not as a flag on a delta" |

**(d) Invariants verified intact, not reworded.** `git diff -U0` over the document shows
only eleven hunks: nine inside §2, one header line and one §8 bullet from (c); nothing else
in the file moved. Each invariant was read back in the final text: sequences start at 1 and
are strictly increasing and gap-free, 0 reserved and never on an event (§3.1–§3.3); the
terminal event consumes the next sequence (§3.6); the snapshot is the full state, idempotent,
and arrives first (§4); capture-and-subscribe happens in one critical section with
`next_expected = sequence + 1`, and the ring buffer is explicitly not part of that argument
(§5); the five-row replay table is unchanged (§6); the 256-event replay ring, the 128-event
per-subscriber channel, the drop-mark-resync-close lagged path and the never-block rule are
unchanged (§7); terminal retention, no reopening, retry-is-a-new-session and
cancelled-is-terminal are unchanged (§8); disconnection is not cancellation and only
`CancelIndexing` fires the token, with a test each (§9); deduplication by `lastSeenSeq`, gap
handling and snapshot-wins are unchanged (§10); and ST-1…ST-10 are unchanged (§12). No
section was renumbered and no invariant was weakened.

**(e) Deliberately not touched.** `proto/architecture/v1/indexing.proto` (the approved
shape), every other document, and §13's note that F5 fixes the progress and warning field
sets — it names the F0.2-era type names and is a scope note, not a shape claim. §7's "the
deltas are dropped" keeps the F0.2 wording on purpose: it is an invariant this reconciliation
was not authorized to change, and a resync snapshot still restores the subscriber.

**(f) Verification.** Documentation only: no code, no build, no test. `git diff --stat` on
the streaming document reports 82 insertions and 26 deletions, all inside §2 and the two
lines in (c); `proto/` is byte-unchanged by this slice.

No commit, no push, no branch change; nothing was staged.

### L31 — F5b executed: the TypeScript side is generated from the same proto files, and the output is committed

F5 generated the Rust from `proto/architecture/v1/`. F5b generates the **TypeScript** from
the same four files with `ts-proto` into `src/lib/grpc/generated/`, so one `.proto` is the
only source of truth for both languages and the two cannot drift. No service is implemented,
no client layer, no connection state machine and no streaming hook was written — that is F8.
Nothing staged, no commit, no push, no branch change.

**(a) Resolved versions: exactly what ADR-032 records, no discrepancy.**

Read back from each installed `package.json` after `bun install` (`bun.lock` agrees):

| Package | Requirement | Resolved (`bun.lock`) | Role |
| --- | --- | --- | --- |
| `ts-proto` | `2.23.13` | **2.23.13** | generator (build-time, devDependency) |
| `nice-grpc-web` | `3.3.13` | **3.3.13** | runtime client, consumed by F8 (devDependency) |
| `@bufbuild/protobuf` | `2.17.0` | **2.17.0** | encoder/decoder the generated code imports (`@bufbuild/protobuf/wire`) |
| `nice-grpc-common` | *(transitive)* | 2.0.4 | arrives through `nice-grpc-web`; generated code does not import it |
| `protoc` | external | libprotoc 36.1 | `protoc --version` |

`@grpc/grpc-js` is **not** installed and no generated file mentions it.

**One deviation from the brief, recorded rather than hidden.** The brief said to add "the
generator and the runtime client" as devDependencies. `ts-proto` 2.x stopped emitting its own
wire reader/writer and emits `import { BinaryReader, BinaryWriter } from
"@bufbuild/protobuf/wire"` in every message file, so `@bufbuild/protobuf` is a **runtime
dependency of committed source**; it is declared in `dependencies` at the resolved 2.17.0
(not left implicit through `ts-proto`, which is a devDependency). No other dependency was
added, and `nice-grpc-web` stays a devDependency because nothing in F5b imports it — F8 does.

**(b) The command, reproducible from the repository root and plugin-local.**

```text
bun run proto:gen
```

which runs, in one shell invocation:

```text
protoc -I proto \
  --plugin=protoc-gen-ts_proto=./node_modules/.bin/protoc-gen-ts_proto \
  --ts_proto_out=src/lib/grpc/generated \
  --ts_proto_opt=outputServices=generic-definitions,esModuleInterop=true,useExactTypes=false,env=browser \
  proto/architecture/v1/common.proto proto/architecture/v1/config.proto \
  proto/architecture/v1/indexing.proto proto/architecture/v1/workspace.proto
```

The plugin is resolved from `./node_modules/.bin/protoc-gen-ts_proto`, never from a global
install, so a fresh clone works after `bun install`. The script checks the plugin and then
`${PROTOC:-protoc}` on `PATH` **before** generating and exits 1 with an actionable message
instead of a bare spawn failure; observed with `PROTOC=/nonexistent/protoc bun run proto:gen`
→ `proto:gen: protoc not found; install protobuf-compiler (Debian/Ubuntu: apt-get install
protobuf-compiler) or set PROTOC to its path`, exit 1. `-I proto` is the include root, so the
output mirrors the proto path (`architecture/v1/*.ts`); protoc rejects a proto file outside
its `--proto_path`.

**(c) Generator flags, and why each one is there.**

| Flag | Why |
| --- | --- |
| `outputServices=generic-definitions` | Emits the `IndexingServiceDefinition` object `nice-grpc-web` consumes. Without it ts-proto emits `@grpc/grpc-js` shaped services (`ServiceClient`, `handleUnaryCall`), which cannot run in a WebView — this is the flag the brief asked to be named. |
| `esModuleInterop=true` | Import style matching the repository's `moduleResolution: "bundler"`. |
| `useExactTypes=false` | Call sites pass plain message objects (the ergonomics `nice-grpc-web` expects) instead of exact message types. |
| `env=browser` | No Node-only import anywhere in the output: this code runs in the WebView. Verified by grepping the output for `node:`, `require(`, `fs`, `path`, `@grpc/grpc-js` and `nice-grpc*` → no match (exit 1). |
| `importSuffix` (default, empty) | Generated imports stay extensionless (`./common`, `../../google/protobuf/timestamp`), which TypeScript's bundler mode and Vite resolve. |

Messages are plain interfaces plus `encode`/`decode`/`fromJSON`/`toJSON`/`fromPartial`;
timestamps decode to `Date`; `uint64` decodes to `number` (protobuf `forceLong` default), so
presence — not width — is what the test pins.

**(d) The generated output is committed, and here is what it is.**

```text
src/lib/grpc/generated/
  architecture/v1/common.ts        900 lines
  architecture/v1/config.ts        861
  architecture/v1/indexing.ts     3070
  architecture/v1/workspace.ts     887
  google/protobuf/struct.ts        670   # NullValue, for MetadataValue
  google/protobuf/timestamp.ts     259   # Timestamp
                                  6647 total
```

Committing is the opposite of the Rust choice and it is deliberate: the frontend must build
and test on a machine **without** `protoc`, so the committed output is the build input and
regeneration is a separate check. `src/lib/grpc/generated` joined the eslint ignores rather
than gaining annotations — a hand edit there is overwritten by the next run, and no disable
was hand-added (ts-proto's own `/* eslint-disable */` header is generator output, untouched).
`tsconfig.json` needed no change: `tsc --noEmit` passes over the generated files as they are.
Under `src/lib/grpc/` the only non-generated file is `generated.test.ts`.

**(e) What the test asserts (`src/lib/grpc/generated.test.ts`, 2 tests).**

1. An `IndexingEvent` built with `fromPartial` — a nested `SessionSnapshot`, a nested
   `IndexingProgress`, `emittedAt` as a `Date`, `etaMillis: 0` **present**, `currentFile: ""`
   **present** and `message` absent — round-trips through `IndexingEvent.encode(...).finish()`
   and `IndexingEvent.decode(...)`. Asserted after decoding: `sequence` 42, `emittedAt`
   is a `Date` with the same instant (a JSON round trip would hand back a string),
   `snapshot.sessionId`/`status`/`sequence`, `progress.totalFiles`/`processedFiles`, and the
   three presence facts that a truthiness-based JSON copy loses — `etaMillis` is `0`, not
   `undefined`; `currentFile` is `""`, not `undefined`; `message` stays `undefined`.
2. `IndexingServiceDefinition.fullName` is `architecture.v1.IndexingService`, and
   `methods.watchIndexingSession` has `name: "WatchIndexingSession"`, `requestStream: false`,
   `responseStream: true` and `responseType === IndexingEvent`; `startIndexing` is asserted
   non-streaming so the flag is proved not to be set on everything.

The transport is not exercised: this is the wiring proof the brief asked for.

**(f) Gate.**

| Command | Result |
| --- | --- |
| `bun install` | exit 0 — "Checked 246 installs across 281 packages (no changes)" |
| `bun run proto:gen` | exit 0 |
| `bun run test` | exit 0 — 4 files, **28 tests** (26 before this slice) |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |
| reproducibility (second run) | exit 0, six files byte-identical by `sha256sum -c` |

The reproducibility gate as the brief words it — "run `proto:gen` again and `git diff
--exit-code` is clean" — cannot hold yet in the exact form because this slice commits
nothing: the generated files are untracked, so `git diff` does not see them (it exits 1 only
for this slice's own tracked edits: `bun.lock`, `eslint.config.js`, `package.json`,
`proto/README.md`). It was therefore proved three ways on three consecutive runs, each after
the first: all six generated files byte-identical (`sha256sum -c` → six `OK`), `git status
--porcelain` identical, and `git diff | sha256sum` identical. Once the parent commits, the
literal `git diff --exit-code` check becomes available and correct.

No commit, no push, no branch change; nothing was staged.

### L32 — F6a executed: the reusable server, the security model and `WorkspaceService` end to end

F6a delivers the reusable gRPC server, its security model and **one** service:
`WorkspaceService` with its three unary RPCs. That is enough to prove the whole path —
bind, token, origin, conversion, error mapping, shutdown — against a real listener.
`IndexingService`, `WatchIndexingSession` and `ConfigService` are **not** implemented
(F6b/F6c), no `.proto` file was touched, and no TypeScript was generated. Nothing
staged, no commit, no push, no branch change. Branch: `feat/grpc-server`.

**(a) The server API surface — caller-owned runtime, caller-owned shutdown.**

| Item | Shape | Why it is shaped this way |
| --- | --- | --- |
| `server::ServerSettings` | `for_desktop()`, `with_bind_address(SocketAddr) -> Result`, `with_allowed_origins(I) -> Result`, `with_max_decoding_message_size(usize) -> Result`, `with_request_timeout(Duration) -> Result`, plus accessors | one infallible desktop constructor; every other setter validates and reports `SettingsError` instead of correcting silently. No `Default`, no public field, so an unvalidated address/origin/limit cannot exist |
| `server::GrpcServer` | `new(settings)`, `with_workspace_service(AppState)`, `async prepare() -> Result<PreparedServer, ServerError>` | the composition point: settings plus the registered service set. F6b/F6c register theirs with the same call |
| `server::PreparedServer` | `endpoint() -> ServerEndpoint`, `shutdown_handle() -> ShutdownHandle`, `async serve() -> Result<(), ServerError>` | `prepare` **binds the listener first** and reads back the OS-assigned port, so the endpoint and credential can be handed to a frontend before serving. `serve` is a plain future: the caller provides the runtime, so this crate owns no `tokio::Runtime` |
| `server::ServerEndpoint` | `address()`, `uri()` (`http://127.0.0.1:<port>`), `token()` | the two facts a host publishes to its own WebView |
| `server::ShutdownHandle` | `shutdown()` (idempotent, any thread) | a `watch` edge; dropping the handle is **not** a shutdown request, and a request already made is observed by a late waiter |
| `server::ServerToken` | `generate()`, `credential() -> Option<&str>`, `bearer() -> Option<String>`, `verify_bearer(Option<&str>)`, `verify_credential(&str)`, `is_valid()`, `invalidate()` | cloning shares one validity flag, so the server invalidating its copy invalidates every clone an endpoint handed out. `Debug` is `ServerToken(<redacted>)`; there is no `Display` and no serde impl |
| `server::ServerError` | `NoServiceRegistered`, `Bind(io::Error)`, `Token(TokenError)`, `Transport(tonic::transport::Error)` | a server with no service is refused at `prepare`, not served as an `UNIMPLEMENTED` endpoint |

Layer order inside `serve`, outermost first, each with its measurement in (b):
request timeout → CORS → explicit Host/Origin/token guard → `GrpcWebLayer` → status
mapper (`OutOfRange` → `RESOURCE_EXHAUSTED`) → registered services.

**(b) Each security control, tied to the measurement that justifies it.**

| Control | Implementation | Measurement it answers |
| --- | --- | --- |
| loopback + ephemeral port | `ServerSettings::for_desktop` binds `127.0.0.1:0`; `with_bind_address` refuses `0.0.0.0`, any non-loopback address and any fixed port with `NonLoopbackAddress`/`FixedPort` | `S-1`, threats `T1`/`T2`; a fixed port is scannable and squattable, a public bind is reachable from the network (`LOCAL-SERVER-SECURITY.md` §2) |
| bearer token | 32 bytes from `getrandom` (OS CSPRNG), lower-case hex (64 chars, URL-safe, no padding), compared with a non-early-exiting XOR/OR fold through `std::hint::black_box`, invalidated on stop | `S-2`/`S-3`; the spike observed `code=16` for a missing and a wrong token. Hex avoids a base64 dependency and keeps a fixed length for the comparison |
| explicit Host check | `Host` header (HTTP/1.1) **or** URI authority (HTTP/2) must equal the bound `127.0.0.1:<port>`; otherwise `PERMISSION_DENIED` | `S-4`, threats `T3`/`T6`: rebinding and virtual-host tricks. Checked in a middleware that sees the URI, because an h2 request has no `Host` header and an interceptor could not read `:authority` |
| explicit Origin check | a present `Origin` must be in the explicit allowlist; otherwise `PERMISSION_DENIED`. Absence is allowed: it is the native gRPC path the spike exercised, and the token still applies | the measured fact that CORS does **not** reject server-side: with `origin: http://evil.example` the preflight and the POST both returned `200`, only without an allow header (`GRPC-WEB-COMPATIBILITY.md` §2 G-6, §6). This check is the rejection control; the CORS layer is not |
| CORS | `tower_http` `CorsLayer` outside `GrpcWebLayer`: exact origin echo, `POST,OPTIONS`, `content-type,authorization,x-grpc-web,x-user-agent,grpc-timeout`, exposes `grpc-status,grpc-message,grpc-status-details-bin`, **no wildcard, no credentials** | without the layer preflight returned `HTTP/1.1 400` and every WebView fetch failed with `TypeError Load failed` (G-6); the header/method/expose lists are the ones that worked |
| `accept_http1(true)` | set on the builder | removing it made HTTP/1.1 gRPC-Web fail at the protocol level while HTTP/2 kept working (§5 caveat 1); both transports were re-proved on one port by `native_grpc_and_grpc_web_share_one_listener` |
| decoded message cap | `max_decoding_message_size` (default and ceiling 4 MiB, lowered in tests); the overrun `OutOfRange` (11) is rewritten to `RESOURCE_EXHAUSTED` (8) + `error-code: resource_exhausted` by the status-mapping layer | `S-10` and the spike's `request_bytes=4194304 … code=OutOfRange code_num=11`; the observed code was **not** `RESOURCE_EXHAUSTED`, so the mapping had to be explicit |
| request timeout | a hand-written layer returning `DEADLINE_EXCEEDED` (4) + `error-code: deadline_exceeded`, rather than tonic's bare `TimeoutExpired` whose client-visible rendering was never measured | `ERROR-BOUNDARIES.md` §3.1 `Timeout → DEADLINE_EXCEEDED / deadline_exceeded` |
| sanitised errors | one conversion point (`error_mapping.rs`); every message is a constant | `S-11`, `ERROR-BOUNDARIES.md` §4: no path, no RON, no source chain, no backtrace |
| token invalidation on stop | a `TokenLifecycle` guard invalidates on any exit of `serve` (clean, error, or dropped future); `Drop` of `PreparedServer` covers prepare-without-serve | `S-12`/`S-13`: a captured endpoint must expire; the test asserts the credential stops verifying in process memory, not merely that the socket closed |

**Not a control:** CORS is not authorization or authentication, the token is not user
authentication (§3.1), and CSP is a WebView restriction (F7 owns `csp`/`devCsp`). A
same-user process with memory-read access is out of scope, as §3.2 records.

**(c) The error mapping table, as implemented.**

| Source | gRPC status | `error-code` | Message |
| --- | --- | --- | --- |
| `ApplicationError::NotFound` | `NOT_FOUND` | `not_found` | `resource not found` |
| `ApplicationError::InvalidState` | `FAILED_PRECONDITION` | `failed_precondition` | `invalid state` |
| `ApplicationError::Port` (adapter failure) | `INTERNAL` | `internal` | `internal error` |
| transport validation (blank/NUL path, empty id) | `INVALID_ARGUMENT` | `invalid_argument` | `invalid argument: <field>` |
| missing/malformed/wrong credential | `UNAUTHENTICATED` | `unauthenticated` | `invalid or missing bearer token` |
| foreign `Origin` / foreign `Host` | `PERMISSION_DENIED` | `permission_denied` | `origin not allowed` / `host not allowed` |
| decoded message above the cap | `RESOURCE_EXHAUSTED` | `resource_exhausted` | `request message exceeds the configured size limit` |
| request timeout | `DEADLINE_EXCEEDED` | `deadline_exceeded` | `deadline exceeded` |

The application match is exhaustive, so a new `ApplicationError` variant cannot compile
without a mapping decision; there is no "unknown becomes INTERNAL" fallback to hide
one. `CANCELLED`, `UNAVAILABLE` and the rest of the proto `ErrorCode` vocabulary are
deliberately **not** in the Rust enum yet: no operation in this slice produces them,
and a code is added with its producer (F6b/F6c), never in advance.

**(d) Dependencies added, each justified by what it does that nothing else does.**

| Crate | Version (resolved) | What it does here |
| --- | --- | --- |
| `tonic-web` | 0.14.9 | translates gRPC-Web on the same listener; the spike proved the WebView path does not exist without it |
| `tower-http` (`cors`) | 0.7.1 | the CORS layer the spike proved mandatory; its `cors` feature is the only part used |
| `tower` | 0.5.3 | `Layer`/`Service`, which the two hand-written middleware layers implement; tonic's builder consumes tower layers, so the traits are the extension point |
| `tokio` | 1.54.1 | the bound `TcpListener`, the `watch` shutdown edge and `time::timeout` in the timeout layer. The **runtime** is still the caller's: no `Runtime::new`, no `#[tokio::main]` in the crate |
| `tokio-stream` (`net`) | 0.1.19 | adapts the already-bound listener into the incoming stream `serve_with_incoming_shutdown` consumes, which is what lets `prepare` bind first |
| `http` | 1.6.0 | the middleware signatures are `http::Request`/`Response`/`HeaderValue`, so the crate must name the types it implements against |
| `getrandom` | 0.3.4 | 32 bytes from the OS CSPRNG; nothing else in the workspace produces unpredictable bytes, and a userspace PRNG is not a credential |
| `architecture-domain` | path | the recorded amendment (e) |

Rejected: `base64` (hex is URL-safe and dependency-free), `subtle` (the fold is three
lines and is documented at the point of use; adding a crate for it would not change the
comparison), `axum`/`hyper` directly (tonic's transport owns the HTTP server),
`rand` (it would pull a userspace PRNG in front of the OS CSPRNG for no gain).

`cargo tree -p architecture-transport-grpc --depth 1 -e normal`:

```text
architecture-transport-grpc v0.1.0 (crates/architecture-transport-grpc)
├── architecture-application v0.1.0
├── architecture-domain v0.1.0          # the amendment in (e)
├── architecture-models v0.1.0
├── getrandom v0.3.4
├── http v1.6.0
├── prost v0.14.6
├── prost-types v0.14.6
├── tokio v1.54.1
├── tokio-stream v0.1.19
├── tonic v0.14.9
├── tonic-prost v0.14.9
├── tonic-web v0.14.9
├── tower v0.5.3
└── tower-http v0.7.1
```

**Absent, verified by the command above:** `architecture-infrastructure` (absolute
prohibition, unchanged), `tauri` (absolute prohibition, unchanged), `petgraph`, `ron`,
`rayon`, and any parser. Domain is present by the amendment below and for no other
reason. Note recorded rather than hidden: `architecture-models` remains a declared
edge because the RFC-001 §6.2 table names it, but F6a's conversions go proto ↔ domain
directly and no `models` DTO is consumed by this crate yet; it becomes real when the
graph/streaming DTO surface is used (F6b+), or it is removed with a recorded reason if
that never happens.

**(e) The domain-edge amendment, recorded not hidden.**

The RFC edge table lists only application and models for this crate, and S1/S8 say
"never domain". F6a cannot honour that: `architecture-application`'s public surface is
domain typed (`workspace_service::open_workspace` returns
`architecture_domain::Workspace`, takes a `PathBuf`, and `close_workspace` takes a
`&WorkspaceId`), so the conversion module must name `Workspace`, `WorkspaceId`,
`ProjectId`, `IgnoreConfig` and `Timestamp`. The alternative — re-exporting domain
types through `architecture-models` — was rejected because it would keep the import
path looking clean while the dependency stayed real, which is the opposite of what the
gates are for.

Recorded in `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 (target table row, forbidden-edge
bullet superseded in place, new amendment table) and §4 command 2 (expected output).
The prohibitions that **do not** change: no `architecture-infrastructure`, no `tauri`,
no repository/file/clock access from this crate.

**(f) Tests: 46, each with what it proves.**

Unit (33, in-crate):

| Test | Proves |
| --- | --- |
| `server::settings::for_desktop_binds_loopback_on_an_ephemeral_port` | the desktop constructor is `127.0.0.1:0` with the measured default limit/timeout and an explicit origin list |
| `server::settings::a_public_or_fixed_bind_address_is_refused` | `0.0.0.0`, two private/lab addresses and `127.0.0.1:50051` are refused with typed errors; loopback v6 is still loopback |
| `server::settings::the_origin_allowlist_must_be_explicit` | `*`, an empty list and five non-origin strings are refused; duplicates collapse |
| `server::settings::the_decode_limit_is_capped_at_the_measured_value` | 1 KiB and 4 MiB accepted, 0 and 4 MiB+1 refused |
| `server::settings::a_zero_timeout_is_refused` | zero refused, positive accepted |
| `server::token::a_token_is_64_hex_characters_and_unique_per_instance` | 32 CSPRNG bytes → 64 lower-case hex chars, two instances differ |
| `server::token::only_the_exact_bearer_credential_verifies` | exact bearer accepted (scheme case-insensitive); missing, empty, scheme-less, other scheme, one byte different and one byte short all rejected |
| `server::token::the_credential_never_appears_in_debug_output` | `Debug` is `<redacted>` and contains neither the credential nor its prefix |
| `server::token::invalidation_is_shared_and_final` | invalidating one clone invalidates all; no credential, no bearer, no verification afterwards |
| `server::shutdown::{a_shutdown_request_completes_the_wait, a_late_waiter_observes_the_request, dropping_the_handle_does_not_stop_the_server}` | the shutdown edge is idempotent, not racy, and a dropped handle is not a request |
| `error_mapping::the_application_error_table_is_mapped_and_sanitised` | the three application variants map to the table's status/token and their own messages (which contain paths) never appear |
| `error_mapping::transport_rejections_carry_their_allowlisted_code` | every transport-level rejection carries the allowlisted token |
| `error_mapping::every_code_token_is_lowercase_ascii` | the tokens are the proto enum's lower-cased names |
| `middleware::security::{only_the_bound_authority_is_an_acceptable_host, an_unexpected_origin_is_refused_and_absence_is_the_native_path, the_token_is_required_in_bearer_form, the_host_is_checked_before_the_token}` | the guard's three checks and their order, in both host-carrying forms |
| `middleware::status_mapping::{an_out_of_range_failure_becomes_resource_exhausted, every_other_status_is_preserved, a_successful_response_is_untouched}` | the rewrite is narrow: only `OutOfRange` changes, the limit is not echoed, metadata survives |
| `middleware::timeout::an_expired_request_becomes_deadline_exceeded` | a request that never answers becomes `DEADLINE_EXCEEDED` (4) + `deadline_exceeded`, using a never-completing inner service |
| `middleware::cors::the_layer_is_built_from_an_explicit_origin_list` | the layer consumes the validated list, never a wildcard |
| `conversion::{a_domain_instant_becomes_seconds_and_nanos, an_absent_instant_stays_absent}` | millisecond → `Timestamp` is exact, including 999 ms; absence stays absence |
| `conversion::workspace::{a_workspace_is_presented_field_by_field, a_listing_preserves_the_application_order, request_validation_rejects_blank_and_nul_but_not_a_real_path}` | every proto field is filled from the domain value, ordering is preserved, and only non-values are rejected |
| `generated::*` (4, from F5) | the generated surface is still intact |

Integration (13, real listener on an ephemeral loopback port, real tonic client):

| Test | Proves |
| --- | --- |
| `workspace_service::the_three_workspace_rpcs_round_trip_against_fakes` | `OpenWorkspace`, `ListWorkspaces`, `CloseWorkspace` end to end: ids, paths, projects, ignore rules, `created_at`/`last_indexed_at` presence, idempotent close, close empties the listing, clean shutdown |
| `workspace_service::reopening_the_same_root_returns_the_registered_workspace` | the reopen path works over the wire and discovers once |
| `workspace_service::transport_level_validation_rejects_before_the_use_case_runs` | a blank root and an empty id are `INVALID_ARGUMENT` **and** the application is never called |
| `workspace_service::an_application_failure_is_sanitised_before_it_crosses_the_boundary` | an adapter message containing `/secret/workspace/config.ron` reaches the client as `INTERNAL` / `internal` / `internal error` |
| `security::a_missing_token_is_unauthenticated` | `UNAUTHENTICATED` + `unauthenticated` |
| `security::a_wrong_token_is_unauthenticated` | wrong 64-byte value, one-byte mutation and a non-bearer scheme all `UNAUTHENTICATED` |
| `security::a_foreign_origin_is_permission_denied_by_an_explicit_check` | a foreign origin is `PERMISSION_DENIED` **before the service runs** (no root resolved), while the allowed origin reaches it |
| `security::a_foreign_host_is_permission_denied` | HTTP/1.1 with `Host: evil.example` → `grpc-status: 7`; the bound host passes on the same listener |
| `security::a_grpc_web_call_over_http1_succeeds_with_the_cors_layer` | preflight echoes the exact origin, names POST/OPTIONS and the gRPC-Web headers, allows no credentials; a foreign-origin preflight still returns 200 with no allow header (the measured CORS behaviour); the actual POST returns 200 with `access-control-allow-origin` echoed and `grpc-status:0` in the trailer frame |
| `security::a_foreign_origin_over_http1_is_refused_before_the_service` | the same refusal on the gRPC-Web path, so the explicit check is not native-only |
| `security::native_grpc_and_grpc_web_share_one_listener` | native HTTP/2 and gRPC-Web HTTP/1.1 on one port, one process |
| `lifecycle::an_oversized_request_is_mapped_to_resource_exhausted` | a request above a lowered cap is `RESOURCE_EXHAUSTED` + `resource_exhausted`, never `OutOfRange`, and never reaches the application |
| `lifecycle::shutdown_releases_the_port_invalidates_the_token_and_leaves_no_task` | after shutdown: `serve` returned `Ok`, the credential no longer verifies in process memory, the socket refuses, the port can be bound again, and live task count returns to the pre-server baseline |

**RED observed as the intended failure:** the integration tests were written first and
`cargo test -p architecture-transport-grpc` failed to compile with
`error[E0432]: unresolved import architecture_transport_grpc::server` (exit 101) —
the whole server/service/middleware surface was absent. GREEN after implementation: 46
passed, 0 failed (33 + 2 + 7 + 4). No test was weakened to pass: the gRPC-Web body
assertion was corrected from `grpc-status: 0` to the wire's `grpc-status:0` (the trailer
frame's exact bytes, observed in the raw response), which is a fix to the expectation,
not a relaxation of the check.

**Three mutation observations, so the controls are proven load-bearing rather than
merely present.** Each was applied, the focused tests run, and the code restored:

1. `check_origin` changed to always `Ok`: both origin tests fail — the foreign-origin
   request is served with `grpc-status: 0`, exactly the measured CORS behaviour.
2. `accept_http1(false)`: the gRPC-Web test fails with
   `ConnectionReset` on the HTTP/1.1 request, while the native tests keep passing.
3. The configured CORS layer replaced with a bare `CorsLayer::new()`: the preflight
   test fails on the missing exact-origin echo.

**(g) Gate.**

| Command | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | exit 0 |
| `cargo test -p architecture-transport-grpc` | exit 0 — **46 passed**, 0 failed (33 unit, 2 lifecycle, 7 security, 4 workspace; 0 doc-tests) |
| `cargo test -p architecture-domain -p architecture-ir -p architecture-models -p architecture-application -p architecture-infrastructure` | exit 0 — 204 passed, 0 failed (14 + 40 + 119 + 4 + 14 + 13 across the binaries) |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |
| `bun run test` | exit 0 — 4 files, 28 tests |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |
| `cargo tree -p architecture-transport-grpc --depth 1 -e normal` | as printed in (d); no `architecture-infrastructure`, no `tauri`, no `petgraph`, no `ron` |

`cargo test --workspace` was deliberately **not** run: the parent owns it.

**(h) Deliberately absent.**

* **No health service.** Nothing in this workspace consumes one, so adding
  `tonic-health` would be an unused endpoint and a dependency with no consumer. F7 adds
  it when the host has a real readiness check.
* **No `IndexingService`, no `WatchIndexingSession`, no `ConfigService`.** F6b/F6c. The
  proto declares them and the server accepts their registration; answering
  `UNIMPLEMENTED` today is honest, and no stub service was written.
* **No nested runtime, no signal handling, no environment reads.** The host supplies
  the runtime and the shutdown trigger (F7 wires window-close/`SIGTERM`).
* **No TLS, no second listener.** The spike proved one listener serves both transports;
  a second listener would be a second policy (`LOCAL-SERVER-SECURITY.md` §6).

**(i) Risks and open items carried forward.**

1. **The request timeout is unit-tested against a never-completing inner service, not
   against the listener.** No operation in F6a can be made slow without inventing a
   delay, and a blocking application call would not yield to a timer inside the same
   task. The layer's mapping is proven; the end-to-end timing is F6b's, with a real
   streaming/indexing operation.
2. **`architecture-models` is declared but not consumed by F6a** (see (d)). It is
   kept because the edge table names it; removed with a recorded reason if it never
   gains a consumer.
3. **The `Host` check accepts loopback by exact bound authority only.** `localhost:<port>`
   is refused. That is the strict reading of S-4; if F7's WebView is observed to send
   `localhost`, the allowlist is extended there with that observation.
4. **No token rotation while the process lives** (§6 of the security document). A new
   token per server instance in tests shows the per-instance property; rotation is
   deferred and must keep S-2/S-3.
5. **Token stack hygiene**: the raw 32 bytes are cleared after hex encoding, but the
   hex string is never zeroized (no `zeroize` dependency was added). The threat is a
   same-user memory reader, which is out of scope per §3.2.

No commit, no push, no branch change; nothing was staged.

### L33 — F6b-1 executed: the session event bus and the streaming protocol proved without gRPC

F6b is split. **F6b-1 (this slice)** builds the session event vocabulary, the watch port,
the bus that satisfies every invariant of `docs/rfc/f0.2/STREAMING-PROTOCOL.md` §3–§12
and the coordinator that emits into it. It touches **no** `.proto` file, **no**
transport crate and adds **no** dependency to `architecture-application`: the wire
projection is F6b-2. The reason for the split is recorded here because it decides where
the code lives — the protocol's hard part is the concurrency contract (sequence
assignment, atomic subscribe, replay, lagged resync, terminal retention), which belongs
to the layers that own the state, not to the adapter that serialises it.

**(a) The event vocabulary and the watch interface — `architecture-application`.**

`session_event.rs` is the envelope of §2 in Rust, and the only session event model in
the workspace. The four payloads are named for what they do to a watcher's state:

| Item | Shape | What it is |
| --- | --- | --- |
| `SessionSnapshot` | `session_id`, `status`, `progress`, `warnings: WarningCollection`, `snapshot_id`, `terminal`; `capture(&IndexingSession)` | full state; **replaces** the watcher's state, idempotent (§4) |
| `SessionDelta` | `status: Option`, `progress`, `snapshot_id: Option` | incremental change; **mutates** status/progress/published snapshot id |
| `WarningBatch` | `added: Vec<AnalysisWarning>`, `removed: Vec<WarningId>` | **mutates** the warning list; never restates it |
| `SessionTerminal` | `status`, `snapshot_id: Option`; `of(&IndexingSession)` | **ends** the stream; always the last payload |
| `SessionEventPayload` | `Snapshot / Delta / Warnings / Terminal` | exactly one payload per event |
| `SessionEvent` | `sequence: u64`, `emitted_at: Timestamp`, `payload` | the sequenced envelope; `0` never appears (§3) |
| `WatchPoll` | `Event(SessionEvent)` \| `Finished(WatchEnd)` | one result of a pull |
| `WatchEnd` | `Terminal` \| `Lagged` | why the stream ended |
| `SessionWatch` | `fn pull(&mut self) -> WatchPoll` | a blocking pull, the handle's only operation |
| `WatchError` | `SessionNotFound` \| `SequenceOutOfRange`, with `Display` | the two rejections the transport maps to `NOT_FOUND` / `INVALID_ARGUMENT` |

Two shapes are deliberate and differ from the brief's sketch:

* **The end of a stream is `WatchPoll::Finished`, not `None`.** §7 requires a closed
  transport status for a lagged subscriber (`RESOURCE_EXHAUSTED`) and an orderly end for
  a terminal one; `Option<SessionEvent>` cannot carry that difference, and the
  transport's later mapping needs it. `Finished` is still a single pull-based,
  synchronous, runtime-free operation — the interface has exactly one method.
* **The payloads carry no sequence of their own.** The proto repeats `sequence` on
  every payload message; the wire projection copies it from the envelope, so the two
  cannot disagree and there is one place the counter lives.

No `tokio`, no `async-trait`, no `futures` and no `Stream` appears in the crate.
`WatchError` is a typed error rather than a `PortError` message because the transport
must choose a status without parsing a string.

**(b) The port method and its one caller.**

`SessionCoordinator::watch_session(&self, &SessionId, from_sequence) ->
Result<Box<dyn SessionWatch>, WatchError>`. Its doc comment states that its caller is
the streaming transport in F6b-2, the only method of the port with no caller inside
`architecture-application`; the module doc of `ports.rs` records the same so the
"every port method has a caller" rule is not quietly broken. Its doc comment also states
the replay contract for each `from_sequence` case.

**The P1 edge became real.** `architecture-infrastructure` gained
`architecture-application` in `Cargo.toml` — the adapter-to-port direction the RFC states
(P1) and S1 permits, with no cycle because application depends only on domain and models.
Until this slice the host carried the only adapter (`CoordinatorAdapter`), which is why
the edge was absent and why `lib.rs` used to say it was.

**(c) The host adapter was deleted.**

`IndexingCoordinator` now implements `SessionCoordinator` itself, so the desktop host's
pass-through `CoordinatorAdapter` — seven methods that each forwarded one call — is gone;
`composition.rs` passes the one coordinator instance to both `AppState` and the
background runner (`Arc::clone(&coordinator) as Arc<dyn SessionCoordinator>`). No reason
was found to keep a wrapper: the only thing the port shape changes is the error type,
translated once in the impl with the message kept verbatim.

**(d) The bus — `architecture-infrastructure::session_bus`.**

One lock, one lock order, no blocking on the producer.

| Piece | Design |
| --- | --- |
| `SessionBus` | a cheaply cloned handle over `Arc<BusInner>`; the coordinator owns one and every watch shares it |
| `BusInner` | `state: Mutex<BusState>` + `published: Condvar` |
| `BusState` | `HashMap<SessionId, SessionRecord>` |
| `SessionRecord` | `sequence`, `snapshot: SessionSnapshot` (the state the newest event describes), `ring: VecDeque<SessionEvent>`, `subscribers: Vec<Subscriber>`, `next_subscriber`, `terminal`, `emitted_at` |
| Ring buffer | `REPLAY_CAPACITY = 256`; overwrites oldest; used **only** for replay, never to paper over the subscribe window (§5) |
| Subscriber registry | `Vec<Subscriber>` per record, each `{ id, queue: VecDeque<SessionEvent>, lagged: bool, closed: Option<WatchEnd> }`; `SUBSCRIBER_CAPACITY = 128` |
| Delivery | push, never wait: full queue → drop the deltas for that subscriber → one resync snapshot → still full on the next event → close as `Lagged` |
| Lock order | coordinator session lock **first**, bus lock **second**, and the bus never calls back into the coordinator; a waiting watcher holds no lock because `Condvar::wait` releases the mutex |
| One condvar for all sessions | a waiter may wake for another session's event; `pull` re-checks its own queue and waits again, so a spurious wake-up costs no event |

`publish(&IndexingSession, Timestamp)` **diffs** the state it is given against the state
the newest event describes and emits only what changed: a `WarningBatch` for warnings
added or removed (by `WarningId`, which is content derived), a `SessionDelta` for status,
progress or a newly published snapshot id, and a `SessionTerminal` for the transition
into a terminal status. A publish that changes nothing emits nothing, so gap-freeness is
a property of the bus rather than of the coordinator's discipline. The state is advanced
before delivery so a resync snapshot describes the newest state, and `terminal` latches
so nothing is published after the terminal payload (§8).

`watch(&SessionId, from_sequence)` does all of it under the one lock — read the state,
label the snapshot, validate the request, queue the replay, register the subscriber —
which is the atomicity §5 requires.

**(e) Where the coordinator emits.**

Every mutation funnels through three private helpers, and each publishes the state the
map now holds (not the argument, so a stale clone cannot make the stream disagree with
`get_session`): `update_session_status`, `update_session_progress`, `update_session`.
`start_session` calls `bus.register` (the creation snapshot is sequence 1), `cancel_session`
publishes the cancelled terminal, and `remove_session` calls `bus.remove`. `run_indexing`
needed **no** change at all: it already went through those three helpers, so the whole
run is now observable — discovery, hashing, per-file progress, warnings, verification and
the terminal — instead of only its final snapshot.

**(f) The Tauri single-snapshot delivery is unchanged, and why.**

`start_indexing` / `retry_indexing` still drive `run_indexing` on the concrete
coordinator and still push one final snapshot through their `Channel`. It cannot be
served from the bus without changing what the frontend receives: `IndexingSessionDTO`
carries `workspace_id`, `config`, `started_at` and `completed_at`, and a
`SessionSnapshot` carries none of them (`STREAMING-PROTOCOL.md` §2 fixes the snapshot's
fields). Serving it from the bus would therefore be a behaviour change in a compatibility
channel F9 deletes, so it is left as it is. No file in the host's command layer was
modified.

**(g) Each streaming invariant, with the test that pins it.**

Bus tests (`session_bus::tests`, 12):

| Invariant | Test | What would fail without it |
| --- | --- | --- |
| §3 rules 1–3: sequences start at 1, strictly increase, gap-free, never 0 | `test_sequences_start_at_one_and_increase_gap_free` | the delta sequences would not be `2,3,4` and a no-op publish would consume a sequence |
| §2/§4: snapshot replaces, delta mutates, warnings batch, snapshot id on the delta | `test_the_opening_snapshot_replaces_and_deltas_mutate` | a status change delivered as a snapshot, or a warning restated as a delta, breaks the client's state machine |
| **§5: snapshot capture and registration are one critical section** | `test_no_event_slips_between_reading_the_state_and_subscribing` | a hot producer races 2 000 watch opens; a single hole in the sequence right after the opening snapshot (`previous + 2`) fails the test |
| §6: every replay row (0; contiguous; past buffer; `last + 1`; beyond) | `test_replay_follows_from_sequence` | attaching at `last + 1` sending a snapshot, or `beyond` being accepted, would fail |
| §6/§11: ring holds the last 256; one position earlier is snapshot-only | `test_the_ring_keeps_the_last_256_events` | a 300- or 257-event window would shift every assertion |
| §7: overflow → dropped deltas, **one** resync snapshot, then `Lagged` | `test_a_lagged_subscriber_gets_one_resync_snapshot_then_ends` | more than one snapshot, or a stream that never ends, fails |
| §7 rule 5: the producer never waits for a watcher that does not pull | `test_the_producer_never_waits_for_a_watcher_that_does_not_pull` | a blocking push makes this test hang after the 128th event instead of finishing 10 000 |
| ST-5: two watchers, one lagging, the other untouched | `test_lag_is_isolated_between_two_watchers` | a shared queue would break the drained watcher's contiguity |
| §8: terminal is the last payload, closes the stream, cannot be extended | `test_the_terminal_event_is_last_and_closes_the_stream` | a publish after the terminal changing the newest sequence fails |
| ST-3/§8: watching after terminal replays the end, no reopen | `test_watching_after_the_terminal_replays_the_end_without_reopening` | replaying deltas or reopening the session fails |
| §9: dropping a watch removes the subscription and nothing else | `test_dropping_a_watch_removes_only_the_subscriber` | the record, its sequence and its ring survive; a second watch continues at `2` |
| §3 rule 4/ST-6: per-session sequences, no cross-delivery | `test_sessions_have_independent_sequences_and_no_cross_delivery` | a shared registry would deliver the right session's events into the left one |

Coordinator tests (`indexing_coordinator_tests::session_stream_tests`, 4):

| Invariant | Test | Evidence |
| --- | --- | --- |
| the coordinator emits the run (§2/§3) | `test_run_indexing_publishes_the_whole_run_into_the_bus` | a watch opened **before** the run receives the creation snapshot, then contiguous deltas, then one terminal `Completed`; the newest bus snapshot equals `get_session` field by field (no drift) |
| §9(a)/ST-9: disconnect ≠ cancel | `test_dropping_a_watch_does_not_cancel_the_indexing` | with zero subscribers after the drop, the run still completes and publishes its snapshot id |
| §9(b)/ST-9: cancel with zero observers | `test_cancelling_with_no_observers_reaches_the_terminal_state` | the cancelled terminal is published with no watcher attached; reconnecting replays one terminal snapshot and ends; no snapshot id on a cancelled run |
| ST-7: a stalled observer does not stop the run | `test_the_run_completes_while_a_watcher_never_pulls` | 400 files: the run completes while the watcher never pulls, and that watcher ends `Lagged` after receiving its resync snapshot |

**No-lost-event evidence.** `test_no_event_slips_between_reading_the_state_and_subscribing`
runs one producer thread publishing as fast as it can while the test opens 2 000 watches
and requires the first non-snapshot event after each opening snapshot to be exactly
`snapshot + 1`. A resync snapshot (§7) is the only tolerated interruption, and it must
move the position forward; the delta path admits no hole. The test also asserts at least
one contiguous step was observed, so it cannot pass vacuously.

**Lagged-resync evidence.** The lagged test fills the queue to exactly
`SUBSCRIBER_CAPACITY`, overflows it once and stays stalled: the drained stream contains
**exactly one** snapshot (the resync at the overflow sequence) and then contiguous
deltas; a second overflow while still stalled closes the stream with `WatchEnd::Lagged`
while keeping the queued resync so the promise of §7 — the watcher receives it — holds.

**(h) Two protocol seams resolved here, recorded not hidden.**

1. **The replay base.** §6 says "snapshot, then deltas for `from ..= last`", while §10
   forbids sending one subscriber a sequence twice and §5 fixes the snapshot at the
   captured sequence. Labelling the base snapshot `last` and then replaying `from..=last`
   duplicates a sequence; labelling it `from - 1` (clamped to 1, replay then starting at
   2) keeps the stream duplicate-free and contiguous, and because a `SessionDelta`
   carries the complete progress value and a `WarningBatch` is relative, replaying the
   contiguous suffix over that base ends exactly at the state the newest event describes.
   This is the reading implemented; F6b-2 must put it on the wire as it is.
2. **Replay against the 128-event channel.** §6 (256-event ring) and §11 (128 in-flight
   per subscriber) meet when a reconnect replays a full window: the opening queue holds
   up to 257 events. The ring bound wins at subscription time — capping the replay at
   128 would have to drop events the caller explicitly asked for — and the 128 limit
   governs live delivery from the moment the watch is open. Recorded in the module doc
   where the two bounds meet.

Two smaller decisions, both in the module doc: registration publishes the creation
snapshot as sequence 1, so a snapshot can never carry the reserved 0 and a watch opened
before the run has a position; and a terminal transition emits the progress `Delta`
first and the `SessionTerminal` second, so a live watcher and a watcher that reconnects
afterwards agree on the final state while the terminal stays its own last payload (§8).

**(i) Counts and gate.**

| Package | Tests before | Tests now |
| --- | --- | --- |
| `architecture-application` | 14 | **16** (+2: the fake's watch contract) |
| `architecture-infrastructure` (lib) | 119 | **135** (+12 bus, +4 coordinator stream) |
| `architecture-infrastructure` (integration) | 4 | 4 |
| `architecture-ide` (host lib) | 23 | **24** (+1: the port serves a watch built by the composition root) |

| Gate | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | **fails**, one error, not in this slice: `crates/architecture-transport-grpc/tests/support/mod.rs:202@sha256:16a467fda3736d79` `impl SessionCoordinator for FakeCoordinator` is missing `watch_session`. That file is in the transport crate, which this slice was told not to touch; the fix is one method returning `Err(WatchError::SessionNotFound { .. })`, or any watch fake the transport prefers, added in F6b-2 when it consumes the method for real |
| `cargo test -p architecture-application -p architecture-infrastructure` | pass: 16 + 135 + 4 |
| `cargo clippy --workspace --all-targets -- -D warnings` | **fails on the same one error**; `cargo clippy -p architecture-application -p architecture-infrastructure -p architecture-ide --all-targets -- -D warnings` passes |
| `cargo fmt --all -- --check` | pass |
| `cargo test -p architecture-ide --lib` | pass: 24 |
| `bun run test` / `bun run typecheck` / `bun run lint` | pass: 28 tests / exit 0 / exit 0 |

**(j) What F6b-2 must do to project this onto the wire.**

1. Implement `IndexingService.WatchIndexingSession` as an **adapter**, not a second
   model: `coordinator.watch_session(id, req.from_sequence)` for the handle, then
   `pull()` on a blocking task (`spawn_blocking` or a dedicated thread) and map each
   `WatchPoll` onto the `IndexingEvent` envelope. Copy the envelope `sequence` into
   every proto payload's `sequence` field; nothing else may invent one.
2. Map the two rejections **before** the first message: `WatchError::SessionNotFound` →
   `NOT_FOUND`, `WatchError::SequenceOutOfRange` → `INVALID_ARGUMENT`, both with the
   sanitised ASCII `error-code` metadata entry the F6a table already uses.
3. Map the two ends: `WatchPoll::Finished(WatchEnd::Terminal)` → end of stream with `OK`;
   `WatchPoll::Finished(WatchEnd::Lagged)` → `RESOURCE_EXHAUSTED`, and dropping the
   stream there must not touch the cancellation token (§9).
4. Add `watch_session` to its `FakeCoordinator`, which is the missing item that keeps the
   workspace gate red today.
5. Keep `architecture-application` and this bus untouched: the transport may not acquire
   a second session event model, and the sequence, replay, lag and terminal rules are
   already decided here.

Nothing was staged, no commit, no push, no branch change.

### L34 — F6b-2 executed: `IndexingService` and the streaming adapter on a real listener

F6b-2 projects the F6b-1 bus onto the wire. It adds **no** protocol logic: the
sequence, replay, lagged-resync and terminal rules stay behind
`SessionCoordinator::watch_session`, and `architecture-application::session_event`
remains the only session event model in the workspace. No `.proto` file was touched,
no TypeScript was generated, `architecture-transport-grpc` acquired no dependency, and
`architecture-application` gained none. Branch: unchanged. Nothing staged.

**(a) The port method, and its two callers.**

| Item | Shape |
| --- | --- |
| port method | `SessionCoordinator::run_indexing(&self, &SessionId) -> Result<(), PortError>` — blocking, documented as such |
| caller 1 | `services::indexing` (`StartIndexing`, `RetryIndexing`), which calls it inside `tokio::task::spawn_blocking` so a synchronous engine never occupies an async worker |
| caller 2 | the desktop host's background command, unchanged: it still calls `IndexingCoordinator::run_indexing` on the concrete coordinator, and the port impl delegates to that same method, so there is one engine and one behaviour |

The method is on the port because the transport may not name
`architecture-infrastructure` (S1) and, before this slice, only the host could start a
run. `ports.rs` and the port's module doc record both callers; `IndexingCoordinator`
implements it as `Self::run_indexing(self, id).map_err(port_error)`, the same
translation its other six methods use.

One application service was added for the workspace-scoped listing:
`indexing_service::list_sessions_for_workspace(&AppState, &WorkspaceId)` selects one
workspace's sessions in the coordinator's order. The RPC is workspace-scoped
(RFC-001 §7.2) while the port lists every session, and "which sessions belong to this
workspace" is a business rule, so it lives in the use case and not in the encoder.

**(b) The adapter shape.**

`WatchIndexingSession` is five steps and no state:

1. validate `session_id`, convert `from_sequence` verbatim;
2. `state.coordinator.watch_session(&id, from_sequence)` — the two rejections are
   answered **here**, so the RPC fails and no stream exists;
3. `mpsc::channel(1)`: the one hand-off between a blocking puller and an async stream;
4. `spawn_blocking(move || forward(watch, sender))` — `forward` pulls in a loop and
   `blocking_send`s each mapped event;
5. the response stream is a three-line `tokio_stream::Stream` over the channel
   (`WatchStream`), so no adapter type from a stream crate is named.

`forward` ends on three conditions: the port's `Finished(Terminal)` (drop the sender →
clean close), a failed `blocking_send` (the client disconnected → drop the watch, which
removes the subscription and nothing else), and `Finished(Lagged)` (send the one status
that is a failure, then close). The channel capacity is 1 on purpose: a client that
stops reading must fall behind in the bus's bounded subscriber queue — where the
documented resync lives — not in a second queue the transport invented.

**(c) The oneof mapping table.**

| Application payload | Proto oneof member | Fields taken from the payload |
| --- | --- | --- |
| `SessionEventPayload::Snapshot` | `snapshot` | `session_id`, `status`, `progress`, `warnings`, `snapshot_id` (hex), `terminal`; `sequence` from the envelope |
| `SessionEventPayload::Delta` | `delta` | `status` (only when changed), `progress`, `snapshot_id`; `sequence` from the envelope |
| `SessionEventPayload::Warnings` | `warnings` | `added` (each warning), `removed` (each `WarningId.0`); `sequence` from the envelope |
| `SessionEventPayload::Terminal` | `terminal` | `status`, `snapshot_id`; `sequence` from the envelope |

`IndexingEvent.sequence` and `emitted_at` come from the envelope and nowhere else, and
every payload's own `sequence` is copied from it, so the number on the wire and the
number the bus assigned cannot disagree. `SessionSnapshot`/`SessionDelta`/
`SessionTerminal` in `architecture-application` deliberately carry no sequence of their
own (L33 (a)); this is the projection that fills it.

Unary conversions, all in `conversion::indexing`: session (id, workspace, config,
progress, warnings, `started_at`, `completed_at`, `snapshot_id`), configuration
(`language_config` as the ordered `MetadataMap`/`MetadataValue` entries), progress
(including `eta_millis` as explicit presence, so `0` and "unknown" stay distinct),
warnings (id, code, severity, workspace, project, file, adapter). `IndexingStatus` maps
1:1 for the seven reachable values; `Parsing`, `Extracting`, `Resolving` and
`BuildingGraph` map to `INDEXING_STATUS_UNSPECIFIED` because the wire enum has no
member for them and no production path constructs them (F5 gate, RFC-002 G-07). A
`NaN`/infinite `language_config` float is `INVALID_ARGUMENT`: the domain's floats are
finite by construction, so the value cannot be represented and is not silently replaced.

**(d) The end-condition table.**

| Port outcome | Wire result | Cancellation token |
| --- | --- | --- |
| `WatchError::SessionNotFound` | `NOT_FOUND` + `error-code: not_found`, before any message | untouched |
| `WatchError::SequenceOutOfRange` | `INVALID_ARGUMENT` + `error-code: invalid_argument`, before any message | untouched |
| `WatchPoll::Finished(WatchEnd::Terminal)` | the stream closes cleanly (`OK`) | untouched |
| `WatchPoll::Finished(WatchEnd::Lagged)` | `RESOURCE_EXHAUSTED` + `error-code: resource_exhausted` | untouched |

The existing table in `error_mapping.rs` was **extended**, not duplicated:
`session_not_found`, `session_not_readable`, `watch_status` (exhaustive on `WatchError`)
and `watch_lagged`. No `ErrorCode` variant was added — `NOT_FOUND`,
`INVALID_ARGUMENT` and `RESOURCE_EXHAUSTED` were already there — and no second place in
the crate builds a `Status`. Messages are constants: neither the identifier the client
sent nor the session's newest sequence is echoed.

**(e) The live-stream fixture.**

`tests/support/mod.rs` keeps `FakeCoordinator` exactly as it was — every method
refuses, every watch is `SessionNotFound` — and adds `ScriptedCoordinator` beside it:
sessions, one scripted event log per session, a `runs`/`cancelled`/`watched` record and
a `lag` switch. Its `watch_session` follows the port's replay contract in the shape the
bus implements it (L33 (h)1): `0` → the current snapshot and no replay; in range → the
snapshot labelled `from_sequence - 1` then the contiguous events; `last + 1` → attach
with nothing; beyond → `SequenceOutOfRange`. The fixture holds **no producer and no
per-sequence state**, and says so in its doc: the protocol's concurrency contract is
tested against the real bus, and what these tests pin is the projection and the
adapter's behaviour around a disconnect, a reconnect and a lagged close.
`Fixture::scripted` and `Harness`'s `indexing` client register both services over **one**
`AppState`, the way the host composes them.

**(f) Tests: 20 new, each with what it proves.**

Unit (8, in-crate):

| Test | Proves |
| --- | --- |
| `conversion::indexing::every_field_of_a_session_is_presented` | every session field crosses, including `eta_millis: Some(0)` and the hex snapshot id |
| `conversion::indexing::the_envelope_copies_its_sequence_into_every_payload` | all four oneof members carry the envelope's sequence and no payload invents one |
| `conversion::indexing::the_reachable_statuses_map_one_to_one` | seven statuses 1:1, four unreachable stages have no wire value |
| `conversion::indexing::the_ordered_metadata_round_trips_through_the_entries` | typed metadata survives in the domain map's key order, nesting and null included |
| `conversion::indexing::a_non_finite_metadata_float_is_refused` | a client `NaN` is `INVALID_ARGUMENT`, not a silent default |
| `conversion::indexing::an_absent_configuration_is_the_defaults` | absent config = defaults; a present one is taken as given |
| `conversion::indexing::request_validation_rejects_a_blank_or_nul_session_id` | only non-identifiers are refused at the transport |
| `error_mapping::the_streaming_table_is_mapped_and_sanitised` | the four rows above, with no path, identifier or sequence in any message |

Integration (12, real listener on an ephemeral loopback port, real tonic clients):

| Test | Proves |
| --- | --- |
| `indexing_service::start_indexing_creates_the_session_and_starts_the_work` | the response carries the created session and the run reaches the coordinator port |
| `indexing_service::get_indexing_session_presents_the_session_and_unknown_is_not_found` | field-by-field read; unknown → `NOT_FOUND`; blank → `INVALID_ARGUMENT`; no identifier echoed |
| `indexing_service::list_indexing_sessions_is_scoped_to_the_workspace` | one workspace's terminal and active sessions, in order; empty listing is not an error |
| `indexing_service::cancel_indexing_marks_the_session_cancelled` | cancel reaches the port and the session reads back terminal |
| `indexing_service::retry_indexing_creates_a_new_session_and_starts_the_work` | a new identity and its own run; the retried session keeps its state |
| `indexing_stream::a_watch_delivers_the_snapshot_the_deltas_and_the_terminal_then_closes` | opening snapshot, deltas with strictly increasing gap-free sequences, terminal, clean close; `from_sequence` forwarded verbatim |
| `indexing_stream::a_first_watch_receives_the_current_state_and_no_replay` | `0` is the current state only, and a finished session's snapshot is `terminal` |
| `indexing_stream::a_reconnect_with_from_sequence_resumes_without_duplicating` | replay base, no event before it resent, `last + 1` attaches with no snapshot |
| `indexing_stream::two_concurrent_watchers_see_the_same_sequences` | two open watches, identical streams, no cross-delivery |
| `indexing_stream::a_client_that_disconnects_leaves_the_indexing_running_and_the_session_queryable` | dropping the stream leaves the run in progress, the session queryable and nothing cancelled |
| `indexing_stream::the_two_rejections_arrive_before_any_message` | `NOT_FOUND` / `INVALID_ARGUMENT` on the call itself, and no subscriber registered |
| `indexing_stream::a_lagged_watch_ends_with_resource_exhausted` | queued events delivered, then `RESOURCE_EXHAUSTED`, with no cancellation |

**RED observed as the intended failure:** the two integration binaries were written
first and `cargo test -p architecture-transport-grpc --test indexing_service --test
indexing_stream` failed with `error[E0599]: no method named with_indexing_service found
for struct GrpcServer` (exit 101) — the service, its conversions and its registration
were absent. **GREEN:** 66 passed, 0 failed. The two application-level tests were also
observed RED first (`cannot find function list_sessions_for_workspace`, `no method named
ran`, exit 101) and GREEN after the implementation. No test was weakened to pass: two
test-code borrow errors (`progress` behind a shared reference) were fixed with
`.as_ref()`, which is a correction to the test, not a relaxation of the check.

**(g) Counts and gate.**

| Package | Tests before | Tests now |
| --- | --- | --- |
| `architecture-application` | 16 | **18** (+2: the scoped listing, the run through the port) |
| `architecture-infrastructure` (lib) | 135 | 135 (the port impl adds no behaviour of its own) |
| `architecture-infrastructure` (integration) | 4 | 4 |
| `architecture-transport-grpc` | 46 | **66** (+7 conversion, +1 error table, +5 unary RPCs, +7 stream) |

| Command | Result |
| --- | --- |
| `cargo check -p architecture-application -p architecture-infrastructure -p architecture-transport-grpc --all-targets` | exit 0 |
| `cargo test -p architecture-transport-grpc` | exit 0 — 66 passed, 0 failed (41 unit, 5 indexing, 7 stream, 2 lifecycle, 7 security, 4 workspace; 0 doc-tests) |
| `cargo test -p architecture-application -p architecture-infrastructure` | exit 0 — 18 + 135 + 4 |
| `cargo clippy -p architecture-application -p architecture-infrastructure -p architecture-transport-grpc --all-targets -- -D warnings` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |
| `bun run test` | exit 0 — 4 files, 28 tests |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |

`cargo check --workspace --all-targets`, `cargo clippy --workspace` and `cargo test
--workspace` were **not** run: the parent owns the workspace gate. The only implementors
of `SessionCoordinator` in the tree are the infrastructure coordinator and the two test
fakes, so the new required method cannot break a host implementor (there is none since
F6b-1 deleted `CoordinatorAdapter`); the host's background command still resolves to the
concrete `run_indexing`.

**(h) Carried forward, recorded not hidden.**

1. `architecture-application/src/lib.rs` (module doc, "a capability that the services do
   not use — `run_indexing` …") still says `run_indexing` stays with the concrete. It is
   now a port method. That file is outside this slice's allowed edit surfaces; the
   sentence must be corrected where the surfaces permit it.
2. `CancelIndexing` on an unknown identifier arrives as `INTERNAL`: the application's
   cancel forwards the coordinator's failure as a `PortError` message, and the transport
   may not parse a message to recover a `NOT_FOUND`. The proto specifies `NOT_FOUND`
   only for `GetIndexingSession`, so this is left as it is rather than pre-checking the
   session (which would be a read-then-cancel race for a status the contract does not
   require).
3. The stream's hand-off channel is capacity 1 and its backpressure is intentional. A
   client that reads slowly is throttled by the bus's subscriber queue, not by the
   transport; the end-to-end timing of a real, slow indexing run is still the host's
   (F7) to observe.
4. `run_indexing`'s failure on the transport path is not a wire result: it is already
   reflected in the session state the coordinator publishes. A run started by
   `StartIndexing` that fails reports `INDEXING_STATUS_FAILED` on the stream and in
   `GetIndexingSession`, which is what a client observes.

Nothing was staged, no commit, no push, no branch change.

### L35 — F6c executed: `ConfigService` over both scopes, and the per-user configuration becomes a domain value

F6c serves the last of F6's three services. `config.proto` promised two scopes while the
application could serve only one: `config_service::get_global_config()` was a
`#[allow(dead_code)]` stub returning `IgnoreConfig::default()`, there was no save, and the
real per-user configuration lived in `architecture-infrastructure` as a type application
could not name. The slice closes that gap by moving the value into the domain and putting
persistence behind a port, exactly as the project scope already works. No `.proto` file was
touched, `architecture-transport-grpc` acquired no dependency and
`architecture-application` gained none. Branch unchanged, nothing staged, no commit, no
push.

**(a) The domain type, and where it lives.**

`GlobalConfig` is defined once, in `crates/architecture-domain/src/workspace/mod.rs`
beside `IgnoreConfig` and the workspace concepts, and re-exported from the crate root next
to them. Four fields, unchanged from the infrastructure struct it replaces:
`max_file_size: usize`, `default_worker_threads: usize`,
`enable_incremental_parsing: bool`, `cache_directory: Option<PathBuf>`. `Default` is part
of the contract rather than a convenience — a missing document and a default document mean
the same fact — and it is `10 * 1024 * 1024`, `0`, `false`, `None`, with a domain test
pinning those four values. The crate keeps its S1 purity: the type carries `serde` derives
and nothing else, so no `ron`, no `io`, no `blake3` and no `directories` reached the domain.

**(b) What infrastructure does with it: the type *became* the domain type.**

Of the two shapes the brief allowed, this slice implements the first: there is **one**
`GlobalConfig` in the workspace. `crates/architecture-infrastructure/src/config.rs`
re-exports the domain type (`pub use architecture_domain::GlobalConfig;`) and defines no
struct of its own, so a second definition cannot drift from it. What the module keeps is
everything that is genuinely infrastructure:

| Item | Role |
| --- | --- |
| `GlobalConfigStore` | the adapter for the application's port: `platform()` (the platform configuration directory), `at(path)` (an explicit document, which is what tests use), read = "missing document means defaults", write = create the directory and encode |
| `hash_global_config(&GlobalConfig) -> [u8; 32]` | the RON + `blake3` content hash the indexing pipeline stamps into a snapshot |
| `ProjectConfig` | unchanged; the project document is out of this slice's scope |

The document did **not** change. RON of the default configuration is still
`(max_file_size:10485760,default_worker_threads:0,enable_incremental_parsing:false,cache_directory:None)`
and `hash_global_config(&GlobalConfig::default())` is still
`2e6911b24385271e9bbff954c9c877344d149f98599e67e8dbcd80f60808899f`. Both were captured
from the pre-move implementation (`GlobalConfig::default().hash()`) **before** the type
moved and are pinned by tests, because that digest feeds snapshot identity: a change there
would have moved every snapshot id in silence. `crates/architecture-infrastructure/src/indexing_coordinator.rs:554@sha256:de70608469e2befe`
is the one call site that changed, from `.hash()` to
`config::hash_global_config(&GlobalConfig::default())`.

Two adapter behaviours are worth naming because they are decisions, not translations. A
corrupt document is an error and never a silent default (pinned by a test). A platform that
reports **no** configuration directory answers defaults on read and now fails the write:
the pre-F6c adapter returned `Ok` for a save that stored nothing, which would make the new
wire contract's "save then read returns what was saved" false; the change is deliberate and
pinned by a test.

**(c) The port and its callers.**

`architecture_application::ports::GlobalConfigStore` mirrors `ProjectConfigStore` — `load`,
`save` — and carries the domain value whole, because unlike the project document nothing in
it is the adapter's to preserve. Two callers, both real, both in the application:

| Port method | Caller |
| --- | --- |
| `load()` | `config_service::get_global_config(&AppState)` |
| `save(config)` | `config_service::save_global_config(&AppState, config)` |

`AppState` gained the fourth `Arc<dyn GlobalConfigStore>`; `AppState::new` gained the
argument and its only three construction sites are the application tests, the transport's
integration fixture and the desktop composition root. `config_service` lost the
`allow(dead_code)` module attribute and the stub: both scopes are now one port call, and
the project scope keeps its workspace resolution. A missing document means defaults in both
scopes, and the application tests prove the two scopes are two stores — a per-user write
does not touch the project store and a project write does not touch the per-user one.

**(d) The two host lines, and the IPC payload.**

`apps/desktop/src-tauri/src/commands/mod.rs`: `get_global_config` and `save_global_config`
stopped calling `GlobalConfig::load()` / `config.save()` on an infrastructure type and now
delegate to `config_service`, exactly as the two project-config commands already did — so the
deprecated Tauri channel and the gRPC transport reach the same use case. The command
signatures keep their IPC shape; the only visible difference is the type's path
(`architecture_domain::GlobalConfig`), which serialises to the same four fields the
frontend already sends and receives. `apps/desktop/src-tauri/src/composition.rs` builds the
adapter (`GlobalConfigStore::platform()`) and passes it to `AppState::new`, which is the one
place allowed to name it.

The delegated gate cannot see the host, so it was checked separately and bounded:
`cargo check -p architecture-ide --all-targets` exited **0** in 54.87 s with the two edits in
place. That command is outside the brief's gate list and is reported as extra evidence, not
as a delegated gate.

**(e) Scope dispatch, and one recorded divergence.**

`ConfigService` (`services::config`) is the same five steps as the other services —
validate, convert, call the use case, convert the answer, map the failure — plus the
dispatch, which `conversion::config` decides before any use case runs:

| `target` | Result |
| --- | --- |
| `CONFIG_SCOPE_GLOBAL`, any `workspace_id` | `config_service::get_global_config` / `save_global_config`; the identifier is ignored |
| `CONFIG_SCOPE_PROJECT` + non-blank identifier | `config_service::get_project_config` / `save_project_config`; resolved through the workspace registry, so an unknown workspace is `NOT_FOUND` |
| `CONFIG_SCOPE_PROJECT` + blank identifier | `INVALID_ARGUMENT: workspace_id` |
| `CONFIG_SCOPE_UNSPECIFIED`, no target, or an integer the enum does not define | `INVALID_ARGUMENT: scope` |
| a `Configuration` whose oneof does not match the scope, no oneof, or a `ProjectConfiguration` without `ignore` | `INVALID_ARGUMENT: config` |

The global row **diverges from the comment in `config.proto`**, which says a global target
must carry an empty `workspace_id` and that either mismatch is `INVALID_ARGUMENT`. F6c's
brief fixes the rule as "GLOBAL ignores `workspace_id`", the proto is not this slice's to
change, and refusing an identifier the answer does not depend on would invent a client
error the brief does not ask for. The divergence is recorded here, asserted positively by a
test (a global target carrying an identifier is answered), and flagged for the proto's next
revision — it is a documentation-vs-implementation mismatch, not a silent one.

The error table was **extended, not duplicated**: every row above is
`error_mapping::invalid_argument(field)`, and an application failure goes through the
existing `application_status`. No `ErrorCode` variant was added — `NOT_FOUND` and
`INVALID_ARGUMENT` already existed — and `error_mapping.rs` did not change.

**(f) The conversion table.**

| Wire | Domain | Notes |
| --- | --- | --- |
| `GlobalConfiguration.max_file_size` (`uint64`) | `GlobalConfig.max_file_size` (`usize`) | `try_from`; a count the domain cannot hold is `INVALID_ARGUMENT` (unreachable on a 64-bit target, asserted only where `usize` is narrower) |
| `default_worker_threads` | same | `0` keeps meaning "decide automatically" |
| `enable_incremental_parsing` | same | verbatim |
| `cache_directory` (explicit presence) | `Option<PathBuf>` | absence stays absence; a blank string is `INVALID_ARGUMENT: cache_directory`, because absence is how the proto says "none" |
| `ProjectConfiguration.ignore` | `IgnoreConfig` | field for field; `custom_patterns` order preserved |
| `Configuration` oneof | `Value::Global` / `Value::Project` | the response's member is chosen by the value's own type, so it always matches the request's scope |

`GlobalConfig` carries no instant, so no `Timestamp` conversion is involved; the module doc
says so rather than leaving the absence unexplained. Conversions live in
`conversion::config`; `conversion::workspace` keeps its own private `ignore_config_to_proto`
because that file is outside this slice's edit surfaces, so the five-field mapping exists
twice. It is field-identical and both directions are covered by tests, but it is a
duplication to remove when `conversion/workspace.rs` is in scope (see (i)).

**(g) Tests: 27 new, each with what it proves.**

Domain (1): `workspace::test_global_config_defaults_are_the_documented_ones` — the four
defaults, and equality by value.

Infrastructure (6): `config::test_the_default_configuration_hash_is_unchanged_by_the_move`
— the pinned digest; `…test_the_stored_encoding_of_the_default_configuration_is_unchanged`
— the pinned RON bytes; `…test_a_missing_document_is_the_defaults` — absence is defaults and
a read creates nothing; `…test_a_saved_document_reads_back` — a write creates its directory,
round-trips every field and keeps "no cache directory" as absence; `…test_a_corrupt_document_is_an_error`
— a corrupt file is an error, never a default; `…test_a_platform_without_a_configuration_directory_cannot_store`
— defaults on read, a refusal on write.

Application (5): `test_global_config_round_trip` — the save reaches the port and the read
answers it; `test_global_config_missing_document_returns_defaults`;
`test_global_config_unreadable_document_is_error`; `test_the_two_config_scopes_do_not_share_state`
— the application-level cross-scope rule; `testing::test_fake_global_config_store_behaves_like_the_adapter`
— the fake honours the port's contract.

Transport, unit (8, `conversion::config`): `a_global_target_ignores_the_workspace_identifier`
(the divergence, asserted positively), `a_project_target_requires_an_identifier`,
`an_unspecified_or_unknown_scope_is_refused`, `a_global_configuration_round_trips_field_by_field`,
`an_unrepresentable_global_value_is_refused`, `a_configuration_whose_member_does_not_match_the_target_is_refused`,
`a_response_is_tagged_by_the_scope_of_its_value`, `a_rejection_message_carries_no_client_data`.

Transport, integration (7, `tests/config_service.rs`, real listener, real tonic client):
`no_configuration_document_answers_the_defaults_in_both_scopes` — defaults in both scopes and
no store written by a read; `a_global_configuration_round_trips_over_the_wire` — update then
read is what was saved, and clearing the cache directory clears it;
`a_project_configuration_round_trips_over_the_wire` — the same for the project scope, written
at the root the application resolved; `an_unknown_workspace_on_a_project_target_is_not_found`
— `NOT_FOUND` for read and write, no identifier echoed, no store reached;
`a_malformed_target_is_rejected_before_any_use_case_runs` — the four `INVALID_ARGUMENT` target
rows with both stores proved untouched, and the global-ignores-identifier row answered;
`a_mismatched_configuration_is_rejected_before_any_write` — the four oneof rows, with the
stored values verified unchanged afterwards;
`a_global_update_does_not_disturb_the_project_configuration` — the cross-scope test, in both
directions, with each store's write count asserted.

**RED observed as the intended failure:** with `.with_config_service(state)` removed from the
fixture's server, `cargo test -p architecture-transport-grpc --test config_service` failed
7 of 7 with `Status { code: Unimplemented }` (exit 101), and passed 7 of 7 once restored. The
unit conversions and their tests landed in the same edit, so their RED would have been the
compile-level failure the previous slices record (`cannot find function config_target`); that
exact run was not observed and is not claimed.

**(h) Counts and gate.**

| Package | Tests before | Tests now |
| --- | --- | --- |
| `architecture-domain` | 40 | **41** (+1) |
| `architecture-application` | 18 | **23** (+5) |
| `architecture-infrastructure` (lib) | 135 | **141** (+6) |
| `architecture-infrastructure` (integration) | 4 | 4 |
| `architecture-transport-grpc` | 66 | **81** (+8 unit, +7 integration) |

That is +27 on the Rust side, 337 with the 28 frontend tests, derived from F6b-2's recorded
310.

| Command | Result |
| --- | --- |
| `cargo check -p architecture-domain -p architecture-application -p architecture-infrastructure -p architecture-transport-grpc --all-targets` | exit 0 |
| `cargo test -p architecture-transport-grpc` | exit 0 — 81 passed, 0 failed (49 unit, 7 config, 5 indexing, 7 stream, 2 lifecycle, 7 security, 4 workspace) |
| `cargo test -p architecture-domain -p architecture-application -p architecture-infrastructure` | exit 0 — 41 + 23 + 141 + 4 |
| `cargo clippy -p architecture-domain -p architecture-application -p architecture-infrastructure -p architecture-transport-grpc --all-targets -- -D warnings` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |
| `bun run test` | exit 0 — 4 files, 28 tests |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |
| `cargo check -p architecture-ide --all-targets` (outside the delegated gate, host-only) | exit 0 — 54.87 s |

`cargo check --workspace`, `cargo clippy --workspace` and `cargo test --workspace` were **not**
run. The scoped gate cannot see `apps/desktop`; the host was checked with the bounded
package-scoped command above and the parent still owns the workspace gate.

**(i) Carried forward, recorded not hidden.**

1. `conversion/workspace.rs` keeps a private `ignore_config_to_proto` that
   `conversion/config.rs` now duplicates for `ProjectConfiguration`. The file was outside this
   slice's edit surfaces; when it is inside them, the shared helpers belong in one place and
   `config.rs` should call them. **Closed by (j) below.**
2. The GLOBAL row of (e) diverges from `config.proto`'s `ConfigTarget.workspace_id` comment.
   Either the comment drops the "must be empty when GLOBAL" sentence in the proto's next
   revision, or a later slice adopts the stricter rule — a contract decision, not a code one.
   **Closed by (j) below: the comment was corrected, the rule kept.**
3. F6 is complete as scoped: `WorkspaceService`, `IndexingService` (with
   `WatchIndexingSession`) and `ConfigService` all run on the real listener.
   `GraphService` remains deferred beyond F6 (RFC-001 D6, RFC-002), the frontend client for
   `ConfigService` is F8's, and the deprecated Tauri business commands stay until F9.
4. `GlobalConfigStore::platform()` points at the real per-user configuration directory, so no
   test may exercise it: the transport fixture and the application fakes are all in memory,
   and the infrastructure tests use `GlobalConfigStore::at` inside a `TempDir`. The composition
   root's own tests still do not round-trip the per-user document for that reason.

**(j) F6c-b — the two carried-forward debt items closed, no behaviour change.**
`config.proto`'s `ConfigTarget.workspace_id` comment now states the rule the server
actually implements: required by `CONFIG_SCOPE_PROJECT` (a project target without an
identifier is `INVALID_ARGUMENT`, an unknown workspace is `NOT_FOUND`) and **ignored** by
`CONFIG_SCOPE_GLOBAL`, where any value including an empty one is accepted; the previous
sentence — "must be empty when `scope` is `CONFIG_SCOPE_GLOBAL`, either mismatch is
`INVALID_ARGUMENT`" — described a rejection the server never performs and was the false
half of the contract. Comments only: no field, number, type or message changed, proto3
rules intact. `bun run proto:gen` regenerated
`src/lib/grpc/generated/architecture/v1/config.ts` (comment text only, 6 insertions,
4 deletions) because ts-proto embeds field comments, and the reproducibility proof is
re-running the generator over its own output and getting an empty diff. Item (i)1 is
closed too: the five-field `IgnoreConfiguration` mapping exists **once**, in
`conversion/mod.rs` beside `timestamp_to_proto`, because `IgnoreConfiguration` is a
`common.proto` vocabulary type with two consumers and `conversion/workspace.rs` already
imported from that parent module; `conversion/workspace.rs` and `conversion/config.rs`
both call it, same fields in the same order and the same proto message. Gate, all exit 0:
`cargo check -p architecture-transport-grpc --all-targets`,
`cargo test -p architecture-transport-grpc` (81 passed, 0 failed — 49 unit, 7 config,
5 indexing, 7 stream, 2 lifecycle, 7 security, 4 workspace, the pre-change counts
unchanged), `cargo clippy -p architecture-transport-grpc --all-targets -- -D warnings`,
`cargo fmt --all -- --check`, `bun run proto:gen` twice, `bun run test`,
`bun run typecheck`, `bun run lint`. Nothing was staged, no commit, no push.

### L36 — F7 executed: the Tauri host starts the server, publishes the endpoint behind two guards, and stops it on exit

F7 is the host side of the gRPC transport. Tauri's setup path now builds the composition,
starts the F6 server on `tauri::async_runtime`, publishes the endpoint and credential to
its own WebView through an initialization script, guards that publication with an origin
check and a frame check, refuses navigation outside the allowlist, and stops the server
on the exit event. The frontend is **not** switched to gRPC (F8) and can ignore the
published object; no bootstrap IPC command was added because the initialization script
proved sufficient on this platform. No commit, no push, nothing staged.

**(a) The startup sequence, and where each step lives.**

| Step | Code | Why there |
| --- | --- | --- |
| build the object graph | `composition::build()` (unchanged) | one composition root, one `AppState` |
| validated transport settings | `composition::transport_settings()` → `ServerSettings::for_desktop()` | loopback, port 0, explicit origin allowlist: the host never hand-builds settings |
| the server takes the services | `AppComposition::grpc_server(settings)` | `WorkspaceService`, `IndexingService`, `ConfigService` over the *same* state; the host takes the server |
| bind before serving | `GrpcServer::prepare()` via `tauri::async_runtime::block_on` | the endpoint must exist before any page does, and the runtime is Tauri's — no nested `tokio::Runtime` |
| serve | `tauri::async_runtime::spawn(prepared.serve())` | the transport owns no runtime; the host owns the trigger |
| window | `WebviewWindowBuilder::from_config(...)` + `.initialization_script(...)` + `.on_navigation(...)` | an init script cannot be attached to an existing window |

`tauri.conf.json`'s single window gained `"label": "main"` and `"create": false`, so the
host creates it inside setup. That is what makes the script carry a real endpoint instead
of a guessed port; everything else about the window (title, 800×600) is still the
configuration's. `capabilities/default.json` needed no change: initialization scripts and
navigation handlers are host-side APIs, not permissions.

One risk was checked before relying on it: `WindowConfig::create` filters Tauri's own
window-creation loop *before* the user setup hook runs (`tauri-2.13.0/src/app.rs:2894`,
called from `setup` at 1520), so with `create: false` no unguarded window exists even
briefly.

**(b) What is published, and the two guards.**

Property `window.__ARCHITECTURE_IDE_BOOTSTRAP__`, value frozen and defined
non-writable/non-enumerable/non-configurable:

```json
{"schemaVersion":1,"endpoint":"http://127.0.0.1:<port>","token":"<64 hex>"}
```

The generated script is a main-frame initialization script, so it runs on every top-level
document before the document is parsed. It publishes nothing unless **both** guards hold,
checked in this order, with the publication as the only side effect:

1. `window.top !== window.self` → `return`. A subframe is never the app frame.
2. the page origin ( `location.origin`; when it is `""`/`"null"` — the opaque origin
   WebKit reports for the custom `tauri:` scheme — `protocol + "//" + host` ) is in the
   allowlist → else `return`.

The allowlist is the transport's own (`tauri://localhost`, `http://tauri.localhost`,
`http://localhost:1420`), read through `BootstrapPolicy::from_settings` and canonicalised,
so the script cannot check a different list from the server. The payload is embedded once,
appears exactly once in the script, and nothing is written to `localStorage`,
`sessionStorage` or `document.cookie` — asserted, not assumed.

The Rust side mirrors the rule in `BootstrapPolicy::decide_publication(location_origin,
protocol, host, is_top)` (`Publication::Publish` / `Withhold(NotTheTopFrame |
OriginNotAllowlisted)`) over `page_origin(...)`. The JavaScript must run in the page because
the origin is only known at navigation time; the tests pin both the truth table and the
script's guard order so the two cannot drift apart silently.

**(c) Navigation policy.** `on_navigation` allows only a URL whose origin (scheme, host,
explicit port) is allowlisted and refuses everything else: foreign hosts, suffix tricks,
another scheme or port, URLs carrying credentials, `file:`, `about:blank`, and the
server's own loopback origin. `BootstrapPolicy::decide_navigation(&Url)` is a pure
function; the handler is a one-line adaptor so the decision is testable.

**(d) CSP: both strings, before and after.**

| String | Before `connect-src` | After |
| --- | --- | --- |
| `csp` | `ipc: http://ipc.localhost` | `ipc: http://ipc.localhost http://127.0.0.1:*` |
| `devCsp` | `ipc: http://ipc.localhost http://localhost:1420 ws://localhost:1420` | `ipc: http://ipc.localhost http://localhost:1420 ws://localhost:1420 http://127.0.0.1:*` |

Nothing else moved: no `unsafe-eval`, no `default-src` widening, and the wildcard is a
**port** wildcard on `127.0.0.1`, not a bare `*`. The trade-off is stated in the contract
document: any process listening on loopback becomes reachable *for an attempt* from the
app's own page, and the token plus the Origin/Host checks are what stop an actual
conversation. `http://127.0.0.1:*` is the rule the F0.2 spike already measured working in
WebKitGTK 2.54.4 (`GRPC-WEB-COMPATIBILITY.md` §4).

**(e) Shutdown, and where the handle lives.** `HostServer` — the `ShutdownHandle`, the
serving task handle and a completion channel — is registered with `app.manage`, so it
survives the setup closure and is reachable from the exit event; a local would have been
dropped the moment setup returned, and a dropped handle is not a shutdown request by the
transport's own rule. `RunEvent::Exit` calls `shutdown_and_drain(2 s)`: request, then wait
for `serve` to return, then the transport's lifecycle invalidates the credential and
releases the port; if the deadline expires the task is aborted and the cancellation is
logged. A second request, or an exit with no server, is a no-op.

**(f) Failure modes, decided rather than improvised.** Bind or token failure logs one
sanitised line and the window still opens with the object **absent** — during F7–F8 the
deprecated IPC channel is what the frontend uses, so the missing server must not take the
window with it; after F9 that must become a startup failure, recorded in the contract as a
follow-up. A server crash after the window opened logs the transport's sanitised error and
invalidates the token: the object stays but no longer authenticates. No configuration
directory is not a startup failure (defaults on read, sanitised refusal on write). An
unusable allowlist or a missing window entry fails setup, because a window without the
navigation guard is the hole the guard exists for. No message contains the credential; the
payload's `Debug` is redacted and it has no `Display`.

**(g) Tests: 9 new, each with what it proves.**

| Test | Proves |
| --- | --- |
| `the_payload_is_the_documented_shape` | exactly `{"schemaVersion":1,"endpoint":…,"token":…}`, fixed key order, schema version 1 |
| `the_payload_never_shows_the_credential_in_debug_output` | `Debug` shows `<redacted>`, neither the token nor its prefix |
| `the_payload_comes_from_the_prepared_endpoint_and_is_withheld_once_the_credential_dies` | a real prepared server: payload = `endpoint.uri()` + the server's own credential, no token in the endpoint, and `None` after the prepared server is dropped |
| `a_page_origin_is_read_as_the_engine_reports_it_and_composed_when_opaque` | `location.origin` is used as reported; `"null"`/empty falls back to `protocol + "//" + host` |
| `publication_happens_only_in_the_top_frame_and_only_on_an_allowed_origin` | the publication truth table: 3 allowed origins publish only in the top frame; 8 foreign/opaque forms withhold with the right reason |
| `navigation_is_allowed_only_on_the_allowlist` | 5 allowed pages, 10 refused forms including suffix, scheme, port, userinfo, `file:`, `about:blank` and the server's own origin |
| `the_guard_is_evaluated_before_anything_is_published` | frame guard before origin guard before publication; payload embedded once; the token appears exactly once; the script names the same allowlist and no storage API |
| `the_policy_refuses_a_meaningless_allowlist` | empty, `*` and a non-origin are refused; duplicates collapse |
| `the_exit_path_drains_the_server_and_releases_the_port` | a real spawned server drains within the deadline, the port can be bound again, the credential is invalidated, a second request is `AlreadyStopped` |

**RED observed as the intended failure:** the tests were written before the implementation
and `cargo test -p architecture-ide --lib --no-run` failed with **25 compile errors**
(`E0425`/`E0433`/`E0599`: `BootstrapPolicy`, `PolicyError`, `BootstrapPayload`,
`page_origin`, `transport_settings`, `grpc_server` and the guard types were absent), exit
**101**. GREEN after implementation: **33 passed, 0 failed**. Two of the nine
(`the_exit_path_drains…` and the payload-from-endpoint test) exercise a real listener; the
rest are pure functions over `Url` and strings. The shutdown test landed after
`HostServer::start` existed, so its own RED was not separately observed and is not claimed.

Host test count **24 → 33** (+9); no existing test was changed or weakened. `composition`'s
existing tests still pass unchanged, which is the PRESERVE check for the composition root's
previous wiring.

**The generated script was also executed, out of tree, so the guard is behavioural and not
only textual.** A temporary test printed the script generated for the desktop policy, the
print was removed again, and `bun` evaluated it against six fake `window` objects
(`/tmp/archide-guard-check.js`, outside the repository):

| Scene | Result |
| --- | --- |
| top frame, `http://localhost:1420` | published, endpoint `http://127.0.0.1:45123`, token length 64, value frozen, descriptor `writable:false` |
| top frame, `tauri://localhost` with `location.origin === "null"` | published — the opaque-origin fallback composes the right origin |
| top frame, `https://evil.example` | not published |
| top frame, `tauri://evil.example` with `"null"` | not published |
| subframe of `http://localhost:1420` | not published |
| top frame, `file:///` | not published |

`GUARD_CHECK=PASS`, exit 0. This is a validation run, not a committed test: the host crate
has no JavaScript engine and adding one for a guard that runs in the WebView would be a
dependency with one consumer.

**(h) The dev loop, run for real, on a virtual display.** The machine has no display, so
the F1.7 invocation was repeated:

```text
$ xvfb-run -a --server-args="-screen 0 1280x800x24" \
    env WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 GDK_BACKEND=x11 \
    timeout 200 bun run tauri:dev
```

| Observed | Evidence |
| --- | --- |
| Vite started, the crate compiled, the binary ran | `Running /home/andy/Proyectos/architecture-ide/target/debug/architecture-ide` |
| **The server bound loopback** | app's own log line: `architecture-ide: the local server is listening on http://127.0.0.1:33041`; `ss -ltnpH` → `LISTEN 0 128 127.0.0.1:33041 0.0.0.0:* users:(("architecture-id",pid=299887,fd=22))` — loopback, ephemeral, the app's own process, never `0.0.0.0` |
| **The window opened** | window id `2097156`, `title=[architecture-ide]`, `X=0 Y=0 WIDTH=800 HEIGHT=600` |
| A real webview ran | `WebKitWebProcess` processes on the display (2 in the first run, 1 in the repetition — the count is sampled, the screenshot is the evidence) |
| **The page loaded and the IPC still works** | screenshot: the calculator UI with `Count 5`, `Sum 15`, `Mean 3` — only possible if the bundle loaded from Vite *and* the Tauri IPC round trip answered |
| **No configuration error** | no `frontendDist`, missing-asset, CSP or `Failed to setup` line anywhere in the log |
| **Shutdown** | a real `WM_DELETE_WINDOW` ClientMessage (sent with `libX11` `XSendEvent`; `xdotool windowclose` destroys the window and made GTK exit with `BadDrawable`, so it was replaced) → the app exited, `RUNNER_EXIT=0`, no `did not drain` line, and no listening socket owned by the app afterwards |

The run in the table is the one executed against the final tree, after the last code
change; the earlier run showed the same facts with port `37019` and pid `280086`. A different
ephemeral port per run is the contract working (`S-1`, `S-13`).

The graceful-close attempt order is worth recording: the first try used
`xdotool windowclose`, which issues `XDestroyWindow` rather than a WM close request, and the
app died with `The error was 'BadDrawable (invalid Pixmap or Window parameter)'` and exit 1.
That is a test-harness artefact, not the product path; the real `WM_DELETE_WINDOW` run is
the one reported above.

**What the dev run does not prove:** that the WebView executed the guards and published the
object. The run does not read the WebView's JavaScript context (Tauri's `tauri-driver` is
not installed and the frontend does not consume the object until F8), so publication is
proven as a function and as generated text, not as an observed assignment. Recorded in the
contract document §9 together with two more open observations: which `Origin` the
production `tauri://localhost` document sends on Linux (a `fetch` may send `Origin: null`,
which the transport refuses), and whether WKWebView/WebView2 honour the port wildcard.

**(i) Gate.**

| Command | Result |
| --- | --- |
| `cargo check -p architecture-ide --all-targets` | exit 0 |
| `cargo test -p architecture-ide --lib` | exit 0 — **33 passed, 0 failed** |
| `cargo clippy -p architecture-ide --all-targets -- -D warnings` | exit 0, zero diagnostics |
| `cargo fmt --all -- --check` | exit 0 |
| `bun run test` | exit 0 — 4 files, **28 tests** |
| `bun run typecheck` | exit 0 |
| `bun run lint` | exit 0 |
| the dev run in (h) | window opened, server bound, exited 0 on a real close request |

No workspace-wide cargo command was run: the parent owns those.

**(j) Dependency and lockfile.** One path dependency was added to the host:
`architecture-transport-grpc = { path = "../../../crates/architecture-transport-grpc" }`.
No crate, no version and no feature changed: the `Cargo.lock` diff is exactly one edge from
`architecture-ide` to the workspace crate, which already existed in the lockfile.

**(k) Documents written or touched.** `docs/rfc/f0.2/HOST-BOOTSTRAP-CONTRACT.md` is new
(220 lines): what the host publishes and when, the exact payload shape, the two guards and
why each exists, the navigation policy, the CSP rule and its trade-off, the shutdown
sequence, the failure-mode table, what a future web host must do differently, and what is
proved versus not. It is a contract, not an implementation narrative.

**(l) Carried forward, recorded not hidden.**

1. **Bind failure is not fatal while the IPC channel exists.** After F9 deletes that
   channel, `bootstrap::install` must fail setup instead of opening an unserved window. The
   contract says so; the code does not yet.
2. **The published object is not withdrawn when the server stops.** The credential is
   invalidated, so calls fail; F8's client must treat that as terminal rather than retrying
   with the same value.
3. **The production asset origin is unverified** (see (h)); if Linux sends `Origin: null`,
   the transport's allowlist needs the observed value, not a relaxed check.
4. **No health service, no republish, no restart.** A crashed server means restart the app;
   this is documented as the contract, not left implicit.
5. **Scratch outside the tree** created by this slice and to be removed by the parent:
   `/tmp/archide-f7-dev.*` (four dev-run directories), `/tmp/archide-f7-devrun.sh`,
   `/tmp/archide-wm-close.py`, `/tmp/archide-f7-devrun.out`,
   `/tmp/archide-f7-devrun-final.out`, `/tmp/archide-f7-window.png`,
   `/tmp/archide-bootstrap-script.js`, `/tmp/archide-script-dump.txt`,
   `/tmp/archide-guard-check.js`, `/tmp/archide-gate-*.log`. Nothing was written inside the
   repository by a run.

### L37 — DR-002 executed: the manifest port and its registry leave the domain

DR-002 was decided on 2026-12-06 and recorded as resolved in L7, but the code kept
contradicting it: `ManifestAdapter` and `ManifestRegistry` still lived in
`crates/architecture-domain/src/project/mod.rs`, a trait and a runtime container in the
layer of pure values. This slice executes the decision. `FR-IR-013` is met: the domain
keeps the project/package/manifest models unchanged in meaning, the discovery and
interpretation port is Application's, and Infrastructure implements it. No `.proto` file,
no transport file and no RFC text was touched. Nothing staged, no commit, no push.

**(a) The port, and why it is one trait rather than four.**

`architecture_application::ports::ManifestAdapter` is declared beside
`SessionCoordinator`, `WorkspaceDiscovery`, `ProjectConfigStore` and `GlobalConfigStore`.
It carries the same five methods the domain trait had — `id`, `manifest_patterns`,
`detect_projects`, `extract_packages`, `extract_dependencies` — with the same signatures
(`&Path`, `&Project`, `&Package`, owned `Vec` results), so every implementor and every
call was a mechanical re-path, not a rewrite. It is `Send + Sync` and object safe like the
other ports, because the registry stores `Box<dyn ManifestAdapter>`.

RFC-002 §14.3 (DR-002) and G-08 record the port as **split into smaller capabilities**.
The code does not justify that split and this slice does not perform it. The unit of
selection is the manifest format — a file belongs to exactly one adapter — and the adapter
that declared the pattern is the same object the discovery service then asks for projects
and packages. Splitting pattern declaration from project detection would hand one consumer
two trait objects for one adapter, and no consumer here owns an object that needs only one
capability: the registry needs `id` + `manifest_patterns` from the object it will later
call `detect_projects` on, and `extract_dependencies` has no non-test caller at all. The
split therefore stays available for the day a real consumer needs it, recorded here rather
than silently diverging from the register.

The port's caller is **below** it, and that is deliberate, not an unused abstraction: the
infrastructure discovery adapter implements `WorkspaceDiscovery` over it. Application
services call none of these methods; the trait is here because DR-002 says manifest
discovery and interpretation are an Application concern, and because a
`BTreeMap<String, Box<dyn ManifestAdapter>>` can never be encoded, compared or
snapshotted — it cannot live where only values live even though every value it returns is
a domain value. `architecture-application/src/lib.rs` used to say the manifest registry
"stays with the concrete the composition root wires"; that sentence is now wrong and was
corrected to name this port as the one whose caller sits below.

**(b) The registry infrastructure now owns.**

`ManifestRegistry` is now defined in `crates/architecture-infrastructure/src/manifest.rs`,
beside the four adapters it holds: `BTreeMap<String, Box<dyn ManifestAdapter>>` keyed by
`id`, with `new`, `register`, `get`, `find_for_file` and `all`. The bodies are the ones the
domain had, verbatim, including `find_for_file`'s first-match-in-key-order walk, so the
same adapters are tried in the same order for the same file. `register_default_adapters`
is unchanged apart from the type it takes. `get` keeps a `dead_code` allowance because no
non-test caller reads by id; `all` is the deterministic-order surface the registry tests
use.

No second edge appears: infrastructure already depended on `architecture-application` for
`SessionCoordinator` (P1, L33). `ManifestAdapter` is the same edge, not a new one, and the
registry holds port objects rather than reaching back to a domain trait.

**(c) The signature that stopped naming a domain type.**

`WorkspaceDiscoveryService::discover_projects` keeps its shape —
`(&self, workspace: &Workspace, manifest_registry: &ManifestRegistry)` — and changes only
the type that `ManifestRegistry` now names: `crate::manifest::ManifestRegistry`, this
crate's container of application-port objects, instead of the domain type. The application
port `WorkspaceDiscovery` never had a registry parameter (`open_workspace(PathBuf)` and
`resolve_root(PathBuf)` take a path), so there was no port signature to change and no
reason to invent a second, registry-shaped port for one caller.

Callers updated, all of them:

| Caller | Change |
| --- | --- |
| `composition::DiscoveryAdapter::open_workspace` (`apps/desktop/src-tauri/src/composition.rs`) | passes the `Arc<ManifestRegistry>` it already held; the type it names changed, the call did not |
| `workspace_discovery_tests::tests::{test_discover_projects_cargo_single,cargo_workspace,inferred}` | same construction, one `use` line |
| `manifest_adapters_tests` (registry lookup + deterministic order) | same construction, two `use` lines |

`IndexingCoordinator` also changed type rather than shape: its `manifest_registry:
Arc<ManifestRegistry>`, `with_registry`, `new` and `manifest_registry()` now speak the
infrastructure container, and `IndexingCoordinator::new` still registers the four default
adapters into it. `AppComposition`'s public field and its one sharing assertion kept their
meaning, so discovery and indexing still share exactly one registry instance
(`std::ptr::eq` in `test_composition_registers_default_manifest_adapters`).

**(d) What the domain kept.**

Nothing moved out of the domain except the trait and the container. `Project`, `Package`,
`PackageDependency`, `ProjectKind`, `DependencyKind`, `ManifestInputs` and the identity
types around them are untouched; the only edits in
`crates/architecture-domain/src/project/mod.rs` delete the trait, delete the registry and
drop the now-unused `std::collections::BTreeMap` import, and
`crates/architecture-domain/src/lib.rs` drops the same two names from its `project`
re-export while keeping the other six. The domain gained no dependency and lost none, so
the `serde`-only rule still holds by `cargo tree`, not by argument. The RFC's own criterion
is now literal: the grep in (f) finds no mention of either name anywhere under the domain.

**(e) The composition root.**

`apps/desktop/src-tauri/src/composition.rs` keeps its wiring exactly: build one registry,
register the defaults, hand the same `Arc` to `IndexingCoordinator::with_registry` and to
`DiscoveryAdapter`, and keep it on `AppComposition` for the command layer. What changed is
the path it imports the registry from — `architecture_infrastructure::manifest`, where the
container lives now — and the `architecture_domain` import that no longer names it. The
object graph and the sharing are the pre-move ones.

**(f) The three read-only checks, pasted.**

```text
$ cargo tree -p architecture-domain --depth 1 -e normal
architecture-domain v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-domain)
└── serde v1.0.229

$ cargo tree -p architecture-application --depth 1 -e normal
architecture-application v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-application)
└── architecture-domain v0.1.0 (/home/andy/Proyectos/architecture-ide/crates/architecture-domain)

$ grep -rn 'ManifestAdapter\|ManifestRegistry' crates/architecture-domain/src/
(no output; exit 1)
```

The domain tree lists `serde` and no workspace crate; the application tree lists the domain
and nothing else; the domain source no longer contains either name.

**(g) Tests, and what was not added.**

The move is behaviour-preserving, so the existing suites are the proof, and they are
unchanged in substance: `workspace_discovery_tests.rs` changed one `use` line and no
assertion, and `manifest_adapters_tests.rs` changed two `use` lines and no assertion. No
test was added. No rule is left unproven: adapter output per manifest kind, registry lookup,
deterministic iteration order and end-to-end discovery already have tests, and the refactor
changed which module a type is declared in, not what any of them does. A new test asserting
that "the type now lives elsewhere" would pin a file layout, not behaviour.

| Suite | Result |
| --- | --- |
| `cargo test -p architecture-domain` | **41 passed, 0 failed** (+ 0 doc-tests) |
| `cargo test -p architecture-application` | **23 passed, 0 failed** (+ 0 doc-tests) |
| `cargo test -p architecture-infrastructure` | **141 passed, 0 failed** unit + **4 passed, 0 failed** `petgraph_equivalence` |
| `cargo test -p architecture-ide` | **33 passed, 0 failed** (lib) + 0 (bin, doc-tests) |

Counts are identical to the pre-move suites because no test was added, removed or
rewritten.

**(h) Gate.**

| Command | Result |
| --- | --- |
| `cargo test -p architecture-domain` | exit 0 — 41 passed |
| `cargo test -p architecture-application` | exit 0 — 23 passed |
| `cargo test -p architecture-infrastructure` | exit 0 — 141 + 4 passed |
| `cargo test -p architecture-ide` | exit 0 — 33 passed |
| `cargo clippy -p architecture-domain --all-targets -- -D warnings` | exit 0, zero diagnostics |
| `cargo clippy -p architecture-application --all-targets -- -D warnings` | exit 0, zero diagnostics |
| `cargo clippy -p architecture-infrastructure --all-targets -- -D warnings` | exit 0, zero diagnostics |
| `cargo clippy -p architecture-ide --all-targets -- -D warnings` | exit 0, zero diagnostics |
| `cargo fmt --all -- --check` | exit 0 |
| the two `cargo tree` commands and the domain `grep` in (f) | as pasted |

No workspace-wide cargo command was run: the parent owns those. No scratch directory was
created outside the worktree; the tests that need one use their own temp directories.

**(i) Two edits outside the brief's first surface list, granted before they were made.**

The move could not compile without them, and both were approved with exactly the lines
stated:

- `crates/architecture-domain/src/lib.rs` — only the `pub use project::{…}` line, drop the
  two names. Without it the domain crate root fails with `E0432`.
- `crates/architecture-infrastructure/src/manifest_adapters_tests.rs` — only the two
  `use` lines, because a test file that imports the moved types from `architecture_domain`
  is part of the seam. Every test body and assertion is byte-identical.

**(j) Carried forward, recorded not hidden.**

1. **The register still says "four ports".** RFC-002 §14.3 and G-08 describe the port as
   split into four capabilities; the tree has one trait with four methods, and this entry
   records the divergence with its reason instead of amending the RFC. The RFC is ratified
   in a later step; if the owner wants the register to match the tree, that is a text
   decision, not a code one.
2. **`extract_dependencies` still has no non-test caller.** It is carried because the port
   keeps the four capabilities the domain trait had, and because the dependency reader is
   part of manifest interpretation. A future consumer (the IR's declared facts) is the one
   that will exercise it; nothing here should be read as proof that it is used today.
3. **`ManifestRegistry::get` is still test-only.** It keeps its allowance and its
   behaviour; if a consumer appears it loses the allowance without another change.

### L38 — The register lost five rows to two merges, and the rule that catches it

The five rows `ADR-030` to `ADR-034` of `docs/bible/DECISIONS.md` read `Proposed` while their ADR
files read `Accepted` and `Accepted with amendments (2026-12-08)`. PR #34 (`68bd3de`, 2026-12-07)
had put them in their final state; two merges reverted them and the result reached `main` in the
merge of PR #35 (`8f19da9`, 2026-12-08). Nobody saw it because a merge resolution is not read as a
diff, and because the file that lost the content was documentation.

**(a) What was lost, and which merge lost it.**

| Commit | What it is | `ADR-030` state in the file |
| --- | --- | --- |
| `68bd3de` | squash of PR #34 into `main`: the good state | `Accepted (2026-12-08)` |
| `cc2d0fc` | RFC-006 branch opened before #34; adds the `RFC-006` row | `Proposed` |
| `a470412` | `Merge branch 'main' into docs/rfc-006-answers`; parents `cc2d0fc` and `68bd3de` | `Proposed` — **first loss** |
| `176fbb1` | #36 branch created on `68bd3de`; corrects the ADR-031 and ADR-032 cells | `Accepted (2026-12-08)` |
| `f7b1267` | merge of #36 into `main` | `Accepted (2026-12-08)` |
| `743bbd9` | `Merge branch 'main' into docs/rfc-006-answers`; parents `a470412` and `f7b1267` | `Proposed` — **second loss, with the good parent in front of it** |
| `8f19da9` | merge of PR #35 into `main`; today it is `origin/main` | `Proposed` |

`a470412` had the good content in its second parent (`68bd3de`) and resolved the file from the
first. `743bbd9` had it in front again, this time in `f7b1267`, and kept the reverted side once
more: not a single accident, but the same resolution applied twice, the second time choosing the
tree the first had already lost.

**(b) The evidence, as measured.**

```text
$ for c in 68bd3de cc2d0fc a470412 176fbb1 f7b1267 743bbd9 8f19da9; do printf '%-9s ' $c; \
    git show $c:docs/bible/DECISIONS.md | grep '^| ADR-030' | awk -F'|' '{print $4}'; done
68bd3de    Accepted (2026-12-08)
cc2d0fc    Proposed
a470412    Proposed
176fbb1    Accepted (2026-12-08)
f7b1267    Accepted (2026-12-08)
743bbd9    Proposed
8f19da9    Proposed

$ git diff 68bd3de 8f19da9 -- docs/bible/DECISIONS.md | grep '^-' | grep -v '^---' | cut -c1-68
-| ADR-030 | ArchitectureGraph is a domain value object and Architec
-| ADR-031 | Layered Cargo workspace with a domain that cannot depen
-| ADR-032 | gRPC over Protocol Buffers as the business transport, w
-| ADR-033 | gRPC-Web as the WebView transport, served by the same s
-| ADR-034 | Local gRPC server binds loopback only with an ephemeral
```

The two merges that carried the loss towards `main` show no diff for that file:
`git show 743bbd9 -- docs/bible/DECISIONS.md` and `git show 8f19da9 -- docs/bible/DECISIONS.md`
return 0 lines each, because the result matches one of their parents and a merge's combined diff
suppresses that file. There is the hole: the commit that deleted the rows has no diff to review.

**(c) What the restoration contains.**

The five rows, status and consequence cell, copied from
`git show 68bd3de:docs/bible/DECISIONS.md`, which is the source and not memory. The restore itself
touched nothing else in that file: `git diff --stat` over it is five lines replaced, and
`git diff 68bd3de -- docs/bible/DECISIONS.md` leaves **one single insertion**, the `RFC-006` row a
later PR added and which is kept (`grep -c '^| RFC-006'` = 1, same as `origin/main`).
`grep -c 'Accepted' docs/bible/DECISIONS.md` goes from **29** to **34**. A verbatim restore brings
back claims that were true at the source, so every restored consequence cell was then read against
the tree; two clauses had stopped being true and were corrected in place, so `ADR-030` and
`ADR-031` are the only rows that differ from `68bd3de` at all — see (f).

**(d) The second file that was still describing the loss.**

The banner of `docs/bible/DOMAIN_MODEL.md` said DR-002 moved `ManifestAdapter` to
`architecture-application::ports` and that the move was still open, citing
`crates/architecture-domain/src/project/mod.rs`, line 242. That line no longer exists: DR-002 was executed
on 2026-12-08 (`164678f`, L37), the port is at
`crates/architecture-application/src/ports.rs:221@sha256:0beb7dcd38a86450`, the four adapters and their `ManifestRegistry`
at `crates/architecture-infrastructure/src/manifest.rs:436@sha256:eba2f7df071723bb`, and nothing of the dead reference
remains. The banner keeps its shape and its voice: only the fact changed.

**(e) The rule that prevents the third time.**

`docs/WAY-OF-WORKING.md` gains §7, «Un archivo de registro no se fusiona a ciegas», and a row in
the §5 table. A register-style file is worth its rows — a decision register, a series map, an
index, an ADR table — and the merge can resolve it from one side leaving no diff. Before opening
the PR the lines the branch deletes relative to `main` in those files are read and each one is
justified:

```bash
git diff origin/main -- docs/bible/DECISIONS.md docs/rfc/RFC-SERIES-MAP.md | grep '^-' | grep -v '^---'
```

Output in this restoration, where the five deleted lines are the deliberate substitution
(`Proposed` → `Accepted` rows), and where the series map prints nothing because the branch does
not touch it:

```text
$ git diff origin/main -- docs/bible/DECISIONS.md docs/rfc/RFC-SERIES-MAP.md \
    | grep '^-' | grep -v '^---' | cut -c1-68
-| ADR-030 | ArchitectureGraph is a domain value object and Architec
-| ADR-031 | Layered Cargo workspace with a domain that cannot depen
-| ADR-032 | gRPC over Protocol Buffers as the business transport, w
-| ADR-033 | gRPC-Web as the WebView transport, served by the same s
-| ADR-034 | Local gRPC server binds loopback only with an ephemeral
```

The lines are cut at 68 columns so they can be read here; the §7 command cuts nothing. Applied to
the incident, the same check names the five rows `main` lost (`git diff 68bd3de 8f19da9 …` in (b)).
A row another PR added shows up as `-` and cannot be justified: it is restored before opening.

**(f) The restored cells that had stopped being true.**

A row faithful to its source and false to the tree is the same defect this entry exists to fix, so
each restored consequence cell was checked. Two clauses failed, both in cells whose facts moved
between `68bd3de` and `8f19da9`:

| Cell | Clause as restored from `68bd3de` | Why it is false today | Corrected to |
| --- | --- | --- | --- |
| `ADR-030` | "DR-002 … is decided and still unexecuted — open item in the ADR's Follow-up" | DR-002 was executed in `164678f` (L37) | executed on 2026-12-08, naming `crates/architecture-application/src/ports.rs:221@sha256:0beb7dcd38a86450` and `crates/architecture-infrastructure/src/manifest.rs:436@sha256:eba2f7df071723bb` |
| `ADR-031` | "Open: the transport→domain edge and the unexecuted DR-002 port move, both tabulated in the ADR" | the transport→domain edge was ratified on 2026-12-08 (ADR-031 row 3, "Closed 2026-12-08"; `crates/architecture-transport-grpc/Cargo.toml` declares `architecture-domain`) and DR-002 was executed | the edge is declared and limited to domain public value types (2026-12-08), and DR-002 executed with the port and the registry named |

The other three were left byte-identical, because nothing they claim moved in the interval. What
moved in it is the whole story: `git diff --stat 68bd3de HEAD -- crates apps proto src Cargo.toml
package.json` is 11 files, all of them DR-002 — the port, the registry, its callers and
`crates/architecture-domain/src/project/mod.rs` — and no `.proto`, no transport file, no frontend
file.

| Cell | Clause checked | Evidence |
| --- | --- | --- |
| `ADR-032` | three services over `proto/`; `protoc` an external requirement; the transport depends on domain; `ConfigService` two scoped RPCs; business IPC stays F9 | `grep -n '^service ' proto/architecture/v1/*.proto` → `ConfigService`, `IndexingService`, `WorkspaceService`; `crates/architecture-transport-grpc/build.rs:7-14@sha256:f8f5cb43f850a85b`; the transport `Cargo.toml` lists `architecture-domain`; `service ConfigService` declares only `GetConfig` and `UpdateConfig`; `src/lib/tauri/commands.ts` still carries the business commands |
| `ADR-033` | the listener half is in `main`; the client layer under `src/lib/grpc/` is not built | `server/mod.rs:291` (`accept_http1(true)`), `:293` (`cors_layer` applied outside `GrpcWebLayer` at `:295`); `tauri.conf.json` `connect-src` ends `http://127.0.0.1:*`; `diff <(git ls-tree -r --name-only 68bd3de -- src/lib/grpc \| sort) <(find src/lib/grpc -type f \| sort)` → identical, and the tree is `generated/` plus `generated.test.ts` only |
| `ADR-034` | loopback `:0`; 32-byte CSPRNG token compared in constant time; explicit Origin/Host rejection; shutdown invalidates the credential; three items owed | `server/settings.rs:123,259` (`127.0.0.1:0`); `server/token.rs:29` (`TOKEN_BYTES = 32`) and `:159` (`constant_time_eq`); `middleware/security.rs:93,112`; `server/mod.rs:331`; the owed list is unchanged — `settings.rs:40` still calls the per-platform list unobserved, `grep -rn 'concurrency_limit\|max_connection\|max_stream' crates/architecture-transport-grpc/src` prints nothing, and ADR-034 row 4 records the drain as not built |

One clause deserves naming although it did not move: `ADR-032`'s "`ErrorDto` lives in the
transport" names a type that exists nowhere in the tree. ADR-032 row 6 already records it as an
amendment — "No such type; the sanitisation lives in the transport", at
`crates/architecture-transport-grpc/src/error_mapping.rs:1-31,225` — and it read the same way at
`68bd3de`, so it is a pre-existing shorthand and not a regression, and it was left alone.

**(g) Still open, said and not hidden.**

1. **The ADR pass this entry owed was done in the same change.** ADR-030's Follow-up (lines 119
   and 129) and ADR-031's row 4, row 5 and `## Follow-up` still called DR-002 unexecuted; each
   original sentence is kept and closed in place with a dated `**Closed 2026-12-08.**` correction
   naming the port, the registry and L37. ADR-031's row 5 port line numbers were corrected too,
   because DR-002 shifted them.
2. **Nothing prevents a third merge like this.** The §7 check is manual and does not run in CI; if
   nobody runs it before opening the PR, the hole stays open.
