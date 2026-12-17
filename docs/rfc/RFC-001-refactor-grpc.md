# RFC-001 — Refactor the Tauri backend into layered crates with a gRPC transport

**Status: Accepted (2026-12-07) for the scope implemented in F1–F7. This document
does not authorize F8–F12.** It records the design of the system that now exists,
names the per-slice owner decisions that authorized the work before this acceptance,
and states that anything beyond the implemented scope needs its own authorization.

## 1. Metadata

| Field | Value |
| --- | --- |
| Document | RFC-001, revision 3 (accepted for the implemented scope) |
| Status | **Accepted 2026-12-07** for F1–F7, which are implemented and merged; F8–F12 are explicitly **not** authorized by this document (§13) |
| Refactor baseline (revision 2 audit) | `main` = `origin/main` = `33bb4eb`, **Phase 1 merged** |
| Reference commit | 2c3e1f2def2df53be9e89e68619d5da4fa7f2957, re-measured 2026-12-10; the row above read `33bb4eb`, and the `crates/` and `proto/` citations in this document name paths that do not exist in that tree |
| Refactor branch (revision 2) | `refactor/layered-grpc`, created from `33bb4eb`, in sync with `origin/main` |
| Merged to `main`? | **Yes, twice.** Phase 1 landed as `0490972`, `ce2dee7`, `b733367`, `7a0203f`, `33bb4eb` (the same five changes replayed from the old branch tip). The implementation landed as `0a9bd1b` (six-crate workspace), `07abb75` (application ports), `6c2803d` (Petgraph backend) and `13cfd6b` (PR #10, F1–F4), then `3e34cda` (protos), `8445aa4` (TypeScript codegen), `f778cbb` (server and security), `9e0701f` (session bus), `ca3b0c5` (indexing and streaming), `97e963a` (config service) and `bf892f0` (host bootstrap) for F5–F7; `6763ee6` then removed the application's unused `models` edge |
| Worktree state at audit (revision 2) | Tracked files clean; the only untracked paths are the F0.2 deliverables (`docs/rfc/`, `odd/tasks/refactor-grpc-and-layering.md`) |
| Code volume, audit baseline `33bb4eb` | 8 842 Rust lines, 119 real `#[test]` (120 textual `#[test]` occurrences, one inside a string literal at `walker_tests.rs:24`) |
| Code volume, pre-Phase-1 `main` `131bb81` (historical) | 3 295 Rust lines, 17 `#[test]` |
| Measurement identity | Rust content is byte-identical between old branch tip `59be556` and `33bb4eb`; `git diff 59be556..33bb4eb` touches only `.engram/*`, `README.md` and `docs/ENGRAM.md` |
| Code volume, frontend at the audit | exactly one `invoke` (`src/lib/tauri/commands.ts`), zero `listen` — **F9, 2026-12-11 (`9445c73`):** that file, and the only `invoke` in the frontend with it, was deleted together with `StatisticsDemo`; `src/lib/grpc/client.ts:2@sha256:42fe4ff51b3df17e` is now the only place in `src/` that dials the engine |
| Code volume, accepted implementation | 27 267 Rust lines under `crates/` and `apps/desktop/src-tauri/src` (`wc -l`, revision 3); 352 `#[test]`/`#[tokio::test]` attributes by grep, which is a source count and not a runner total — the runner totals per slice are in the task log (§13) |
| Decision owner | architecture-ide maintainers; the owner accepted this document on 2026-12-07 (§13.5) |
| Related documents | `docs/rfc/f0.2/*` (ten documents: the eight F0.2 studies, the CodeGraph spike and the F7 host bootstrap contract), ADR-030 … ADR-034 (the five F0.2 ADR files), `proto/README.md`, `odd/tasks/refactor-grpc-and-layering.md` |

### 1.1 Revision history

| Revision | What it was |
| --- | --- |
| 1 | design review of `main` at `131bb81` while the Phase 1 worktree was dirty; described a tree that existed in no commit (§2.3) |
| 2 | reconciled audit of the old branch tip `59be556` and current `main` `33bb4eb`; `Proposed`, design only |
| 3 | caught up with the implementation and accepted for it: the four contradictions corrected against the code (§6.1, §6.2, §7.1, §7.2, §7.4), the streaming protocol and the bootstrap contract written as they exist (§7.5, §9), the values and ports added after revision 2 recorded (§6.5), the findings given a status column (§4), and the governance section replaced by an authorization record ending in the acceptance (§13) |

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

**Revision 3 note.** §2 and §3 are the audit record of the baseline at `33bb4eb` and
are kept as they were written; they describe the tree before implementation, not the
tree today. The scope paragraph above is revision 2's, written while this document was
`Proposed` and forbade code changes. What was built under the per-slice
authorizations recorded in §13 — and what the acceptance covers — is described in §4
(the status column), §6.5, §7.5, §8, §9 and §13.

## 3. Current state per layer

This is the audit record of the baseline, not a description of the tree today: it is
what revision 2 measured and what the findings in §4 were derived from. The status
column in §4 records which of them still hold, and §6.5 and §7.5 describe what was
added after this table was written.

| Layer | What it is today (current `main` `33bb4eb`) | Evidence |
| --- | --- | --- |
| domain | 2 855 lines. Identities, snapshot, warnings, node/edge/session models, one concrete `ArchitectureGraph` with `BTreeMap` stores and rebuilt adjacency, one trait (`ManifestAdapter`). | `domain/architecture/graph.rs:11-29` (nodes 22, edges 24, adjacency 25/28, rebuild 198); `domain/project/mod.rs:242` |
| models | 604 lines of DTOs derived from domain types, including `StatisticsSummaryDTO`. | `models/mod.rs` |
| application | 523 lines. `AppState` at 22–30, `new()` at 38–56, five lock unwraps (77, 99, 107, 113, 122), graph service stub at 179 whose calls return "not implemented yet" at 190 and 201. Eight infrastructure call sites. | `application/mod.rs` |
| infrastructure | 2 116 lines in one file partitioned by eight inline `pub mod` blocks, each opened with `use super::*` (20, 60, 198, 217, 324, 408, 863, 1824). Submodules: filesystem 19, ignore 59, hashing 197, config 216, persistence 323, manifest 407, walker 862, indexing_coordinator 1162, workspace_discovery 1823. Test modules declared at 2109–2116. | `infrastructure/mod.rs` |
| transport | **Does not exist.** Business operations are reachable only as 13 Tauri commands; `generate_handler!` registers all 13. | `commands/mod.rs`, `lib.rs:31` |
| desktop host | `lib.rs` installs `AppState` with `.manage()` and registers the handler list. Capabilities: windows `[main]`, permissions `core:default`. | `lib.rs`, `src-tauri/capabilities/*.json` |
| error | One `AppError` enum mixing IPC concerns with `io` and RON, plus `AppErrorIpc` for serialisation. | `error.rs:1-2, 21, 23, 83-84` |
| frontend | One typed wrapper around one `invoke`; no streaming consumer at all. | `src/lib/tauri/commands.ts` — a record of the audit tree, not a pointer: F9 deleted the file on 2026-12-11 (`9445c73`) and the frontend now dials the engine through `src/lib/grpc/client.ts:2@sha256:42fe4ff51b3df17e` |

## 4. Findings

Severity: **Critical** (blocks the target architecture), **High** (must be fixed
in the named phase), **Medium** (creates debt or hides defects), **Low**
(hygiene). Evidence cites the code location; the measured tree is the Rust
content of current `main` `33bb4eb`, byte-identical to the old branch tip
`59be556`.

| ID | Severity | Finding | Evidence | Status at revision 3 |
| --- | --- | --- | --- | --- |
| H1 | High | Application hard-wires infrastructure at eight call sites, so "application over contracts" is not true today and cannot be tested against a second backend. | `application/mod.rs:28, 40, 44, 68, 69, 245, 259, 263` | **Resolved** in F4 (log entry L27): the crate declares domain alone (`crates/architecture-application/Cargo.toml:7-12@sha256:2dc3137a85929aa7`) and holds `Arc<dyn Trait>` ports (`application.rs:28-39`). |
| H2 | High | Infrastructure imports Tauri, so the core depends on the desktop shell. | `infrastructure/mod.rs:1753, 1772`; `commands/mod.rs:8` | **Resolved** in slice 1.5 (log entry L21): no Tauri type exists under `crates/`, and the only mention in the transport is an allowlist string (`server/settings.rs:332`). |
| H3 | Critical | One 2 116-line infrastructure file with eight `use super::*` glob imports; modules cannot be compiled or reviewed in isolation. | `infrastructure/mod.rs:20, 60, 198, 217, 324, 408, 863, 1824` | **Resolved** in slice 1.4 (log entry L19): nine module files plus `error.rs`, explicit imports, no module-level glob. |
| H4 | High | 22 lock unwraps: 17 in infrastructure (1379, 1398, 1406, 1413, 1420, 1436, 1437, 1443, 1453, 1463, 1479, 1493, 1682, 1699, 1715, 1778, 1792) and 5 in application (77, 99, 107, 113, 122). Poisoning panics with `panic = "abort"`. | as listed | **Resolved** in H4/T1: all production lock unwraps were eliminated and poisoning is a typed value (AppError::PoisonedLock, ApplicationError::Poisoned, WatchError::Poisoned/WatchPoll::Poisoned) mapped to INTERNAL (ERROR-BOUNDARIES.md §5.1). check-locks.py reports 0 findings over 77 files, 8 acquisitions and 1 condvar wait. |
| H5 | Medium | One process-global Rayon pool (`static GLOBAL_THREAD_POOL`, 1180–1186) referenced through a static at 1342 and asserted by identity in a test; it cannot be injected or scoped per session. | `infrastructure/mod.rs:1180-1186, 1342`; `indexing_coordinator_tests.rs:189` | **Open**: `GLOBAL_THREAD_POOL` is still a static (`indexing_coordinator.rs:25`) used at `:289`. P1 predicted the pool would be removed with the ports; it was not, because no port owns the executor. |
| H6 | Medium | A dead Tauri-typed `SessionManager` (field 1753, parameter 1772) plus a `std::thread::spawn` at 1787 survives only because tests inspect it. | `infrastructure/mod.rs:1750-1795` | **Resolved** in slice 1.5 (log entry L21): item, test and module deleted; `grep -rn SessionManager --include=*.rs` is empty. |
| H7 | Medium | Four `pub(crate)` functions exist for sibling tests reached through `super::super`, so visibility was widened for testability rather than designed. | `infrastructure/mod.rs:1214, 1251, 1300, 1676`; `indexing_coordinator_tests.rs:770, 791, 845` | **Resolved as designed**: the four are still `pub(crate)` (`indexing_coordinator.rs:111, 148, 208, 652`) and their callers are in the same crate, so nothing was widened. |
| H8 | High | No transport crate and no in-process service boundary: every business operation is bound to Tauri's IPC, so no non-Tauri consumer can exist and no end-to-end transport test is possible. | 13 commands in `commands/mod.rs`, `lib.rs:31` | **Resolved** in F5/F6: `crates/architecture-transport-grpc` serves three services on a real listener. The 13 commands stay as the deprecated channel until F9 (D11; `commands/mod.rs` still has 13 `#[tauri::command]`). **F9, 2026-12-11 (`94b27a8`):** the channel is retired — `grep -rn "#\[tauri::command\]" apps/desktop/src-tauri/src` prints nothing, and the host says so at `apps/desktop/src-tauri/src/lib.rs:7-11@sha256:9cd65047a5adf20f`. |
| H9 | Medium | The frontend has no streaming consumer (`0` `listen`) while the backend declares Tauri channel fields, so progress reporting is unexercised end to end. | `commands.ts:31-34`; `infrastructure/mod.rs:1753` | **Resolved** in F8: the frontend consumes the engine through `src/lib/grpc/client.ts`, including the contract's only server stream (`src/lib/grpc/client.ts:26-30@sha256:d03f8e52f32b1cda`), and the last `invoke` went with the demo F9 deleted (`9445c73`, 2026-12-11). The generated client under `src/lib/grpc/generated/` is called by that module. |
| H10 | Medium | One error enum carries `io` and RON into the IPC boundary; there is no per-layer error type and no sanitisation point. | `error.rs:1-2, 21, 23, 83-84` | **Partly resolved**: the application has its own type (`crates/architecture-application/src/error.rs:24@sha256:acb6e64739fecf8d`) and the transport has one conversion point that never formats an adapter message (`error_mapping.rs`). The 13 commands still return infrastructure's `AppErrorIpc` until F9. **F9, 2026-12-11 (`94b27a8`):** the commands are gone, so no host adapter returns `AppErrorIpc` any more. |
| H11 | High | `graph_service` is a stub: three functions that return "not implemented yet", with no consumer and no behaviour to migrate. | `application/mod.rs:179-207`, errors at 190 and 201 | **Open** by design: the stubs are still there (`application.rs:210, 221`) because `GraphService` is deferred beyond F6 (RFC-002 owns the projection shape). |
| H12 | Medium | `ArchitectureGraph` is the only graph representation and is materialised for every read; nothing can operate on a graph without building the value object. | `graph.rs:11-29`, rebuild at 198 | **Partly resolved**: both repositories mutate and read through domain identifiers, and `snapshot` (`graph_repository.rs:331`) is the only method that materialises the value object. |
| H13 | Medium | Single crate, no root `Cargo.toml`, no `crates/`, no `rust-toolchain.toml`: the desktop dependency set is compiled for every test, and no dependency direction can be enforced. | repository root; `src-tauri/Cargo.toml` | **Resolved** in F1: root manifest with six crates plus the host, `rust-toolchain.toml` pinned. |
| H14 | Low | **RESOLVED.** Dead dependencies (`walkdir`, `num_cpus`, `once_cell`) were pruned in Phase 1; every remaining dependency in `src-tauri/Cargo.toml` has at least one use site. | `src-tauri/Cargo.toml` | **Resolved**, and re-applied to the host manifest in slice 1.7 (log entry L23). |
| H15 | Medium | No CI: no workflow file exists, so no gate in this RFC is enforced automatically. | repository root | **Open**: `.github/` holds CODEOWNERS, an issue template and a pull-request template, and no workflow. Every gate in this document was run by hand. |
| H16 | Low | 11 fixture trees under `tests/fixtures/` (from commit `3917004`) have no Rust consumer. | `tests/fixtures/` | **Open**: no Rust test names that directory, including the equivalence suite (`tests/petgraph_equivalence.rs` builds its corpus in code). |
| H17 | Low | CSP `connect-src` covers only `ipc:` and `http://ipc.localhost`; a loopback transport would be blocked by the WebView. `csp` and `devCsp` are separate objects. | `tauri.conf.json:21-30`, `31-41` | **Resolved** in F7: both strings carry `http://127.0.0.1:*` (`apps/desktop/src-tauri/tauri.conf.json:25@sha256:090215ea3932f9a9` and `:35`). |
| H18 | Medium | `panic = "abort"` in the release profile plus 22 unwrap sites means a poisoned lock terminates the process; any panic-recovery policy is deferred. | `src-tauri/Cargo.toml`; H4 | **Decided** (`ADR-035`): `panic = "abort"` stays in the root release profile (`Cargo.toml:92`), H4's unwraps are 0 production sites (`ERROR-BOUNDARIES.md` §5.1), and the measured case is `docs/bible/decisions/ADR-035-panic-and-poison-policy.md` |
| H19 | Low | The only trait in the crate is `ManifestAdapter`; there is no graph repository contract, so storage choice is not polymorphic. | `domain/project/mod.rs:242` | **Resolved** in F2/F4: `ArchitectureGraphRepository` (`graph_repository.rs:226`) with two backends, and four application ports (`ports.rs:78, 177, 207, 229`). |
| H20 | Medium | Tests live in sibling modules welded to private internals (test modules at 2109–2116) and no suite runs one contract against two backends. | `infrastructure/mod.rs:2109-2116` | **Resolved**: `graph/contract_suite.rs` (18 functions) is invoked by both repositories, 18 times each (`legacy_repository.rs`, `petgraph_repository.rs`), and `tests/petgraph_equivalence.rs` compares them directly. The test modules are still siblings declared at the crate root — that shape was kept. |
| H21 | Low | Documentation drift: the Phase 1 document still names `main` as the feature branch although the work was done on a branch whose content was later replayed onto `main`, and two RFC revisions audited different trees. | `odd/tasks/phase-01-workspace-discovery.md`; §2.3 | **Open outside this document**: README, `docs/bible/DOMAIN_MODEL.md`, `DETERMINISM_AND_SNAPSHOTS.md` and the `SessionManager` prose still describe pre-refactor shapes (carried by log entries L21–L24 and L35). F10 owns that pass; this revision fixes RFC-001 itself. |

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
not `catch_unwind`. The panic-recovery policy is decided: `panic = "abort"` stays
in the release profile, poisoning is a typed value, and the evidence is recorded
in `docs/bible/decisions/ADR-035-panic-and-poison-policy.md` (ADR-035).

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

**Amended 2026-12-07 (F6, log entry L32).** The premise of the last sentence does not
hold in the code: the transport depends on `architecture-domain` as well (§6.2), so
application's boundary returns *domain* types and the transport converts proto ↔ domain
directly (`conversion/workspace.rs`, `conversion/indexing.rs`). What stands unchanged is
the boundary itself and its sanitisation: `ApplicationError` names what a use case could
not do (`NotFound`, `InvalidState`, `Port`), never a mechanism; the transport maps those
three exhaustively to a status plus an `error-code` entry and never formats an adapter's
message (`error_mapping.rs`). The `models`-typed boundary this paragraph predicted was
not needed and was not built; `architecture-models` owns DTOs and the JSON rendering of
domain metadata, not the transport's request and response values.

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

**Corrected 2026-12-07 against the code: C6 was recorded but not carried out.**
`ManifestAdapter` and `ManifestRegistry` are still in the domain —
`crates/architecture-domain/src/project/mod.rs`, lines 242 and 267 — the four manifest
adapters in `architecture-infrastructure` implement that domain trait
(`manifest.rs:6, 11`), and no manifest port exists in
`architecture-application::ports`. What F4 did instead was give discovery a single
application port, `WorkspaceDiscovery`, which resolves a root and produces a
`Workspace` with its projects already discovered. So the supersession above describes
the decision, not the tree: the manifest contract never left Domain, and the promised
four-way split does not exist. Nothing is broken by that — one trait with four
implementations and one caller is a working arrangement — but a reader must not take
the paragraph above as a description of the code. Closing it (moving the trait and
splitting it) is F10-or-later work and is not authorized here.

**Amended 2026-12-10: the paragraph above measured 2026-12-07 and stopped describing
the tree on 2026-12-08, when DR-002 was executed in issue #37 (commit `164678f`, log
entry L37).** The closure was recorded where the placement was decided, not here: the
banner of `docs/bible/DOMAIN_MODEL.md:12-18@sha256:8ba20035289ee1ad` states it — "§11 also describes
`ManifestAdapter` as a domain trait; DR-002 moved it out of the domain on 2026-12-08"
— and the ADR-030 row of `docs/bible/DECISIONS.md:36@sha256:0d3ab71ff596846f` and
`docs/rfc/RFC-002-canonical-ir.md:746@sha256:1960270c28b4b5b7` carry the same date. What `2c3e1f2` shows: the
port is `architecture_application::ports::ManifestAdapter`
(`crates/architecture-application/src/ports.rs:238@sha256:b72b157833b05f75`), the registry is
`crates/architecture-infrastructure/src/manifest.rs:436@sha256:eba2f7df071723bb`, the four adapters implement
the trait at `:28`, `:171`, `:288` and `:372`, and `grep -rn
'ManifestAdapter\|ManifestRegistry' crates/architecture-domain/src/` returns nothing.
The paragraph's own citations are dead pointers and stay as the record of that
measurement: `crates/architecture-domain/src/project/mod.rs` is 237 lines and has
neither name at line 242 or 267, and `manifest.rs:6, 11` is a `use
architecture_application::ports::ManifestAdapter` line and a doc comment, not an
implementation.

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
| `architecture-transport-grpc` | new | 0 today | Depends on application, models and **domain** — the domain edge was added in F6 and is recorded in §6.2; the absolute prohibitions are infrastructure and `tauri` |
| `apps/desktop` | `commands/` 275 + `error.rs` 97 + `core/` 146 + `lib.rs` 71 + `main.rs` 6 | 595 | Only place `tauri` appears; depends on five of the six crates — `models`, `domain`, `infrastructure`, `application`, `transport-grpc` — and does not name `architecture-ir` (removed in slice 1.7, log entry L23) |

These are the F1 budgets, measured before the crates were filled; F1 created them, and
§6.2 is the edge table the code satisfies today. The `architecture-transport-grpc` row
originally read "Depends on application + models only"; it was corrected on 2026-12-07
against the delivered crate (§6.2, amendment of log entry L32). **Amended
2026-12-10 — the `models` half of the same row is closed here, in this annotation and
not in a second one:** the sentence above records the correction that *added* `domain`
and says nothing about `models`, so the row above still reads as a dependency set that
includes it. That half was removed on 2026-12-09 in issue #40 (PR #49), because no file
under `crates/architecture-transport-grpc/src/` named it; the manifest declares
`architecture-application` and `architecture-domain` only, and the transport row of
§6.2, amended the same day, states the edge set the code satisfies today (the line
numbers are in the amendment under §6.2). The row keeps its wording as the record of
the F1 budget: one row has one provenance trail, and a second date does not get a
second paragraph beside it.

### 6.2 Compilation edge table (authoritative)

| Crate | Depends on | Forbidden |
| --- | --- | --- |
| `architecture-ir` **NEW** | *(no workspace crate; `serde`, `blake3`, `hex`, `thiserror`)* — added 2026-12-06 by DR-004: `blake3` and `hex` arrive from `architecture-domain`, no crate is added to the workspace | domain, models, application, infrastructure, transport, desktop, `tauri`, `petgraph`, `tonic`, `prost`, `rayon`, `ron`, any parser or rule engine |
| `architecture-domain` | — (no workspace crate) | infrastructure, application, models, transport, desktop, `tauri`, `petgraph`, `prost`, `tonic`, `rayon`, `ron`. **Amended 2026-12-06 (DR-004, log entry L8):** the only third-party crate permitted is `serde` with `derive`; `blake3`, `hex`, `chrono` and `serde_json` are not. **Amended 2026-12-06 (DR-005, log entry L9):** `serde_json` is not merely forbidden but **absent** — its four Domain sites (`node.rs:221` `NodeAttributes.extra`, `session.rs:104` `language_config`, `warnings.rs:142` `AnalysisWarning.context`, `warnings.rs:237` `with_context`) are replaced by `MetadataMap` over `BTreeMap<String, MetadataValue>` with a `METADATA_SCHEMA_VERSION` (RFC-002 §8.12), so this row is reached by removing uses rather than by leaving broken imports; JSON conversion belongs to `architecture-models` |
| `architecture-models` | domain; `serde_json` for the domain-metadata conversion boundary (DR-005, log entry L9); `chrono` for the RFC3339 rendering of `Timestamp` at the DTO boundary, which moved with the DTOs in slice 1.3 | infrastructure, application; `architecture-ir` only as a dev-dependency (a DTO test derives a warning identity) |
| `architecture-application` | domain alone — the `models` edge was removed in `6763ee6` because nothing in the crate named it | infrastructure, transport, `tauri`, `petgraph`, `tonic`, `prost`, `rayon` |
| `architecture-infrastructure` | domain, application, **`architecture-ir`** (the coordinator's identity calls); models is deliberately absent | transport, `tauri` |
| `architecture-transport-grpc` | application, models, **domain** (amended 2026-12-07, log entry L32; see below) — the `models` half was removed on 2026-12-09 in issue #40 (PR #49) because nothing in the crate named it, so the manifest declares `application` and `domain` only | infrastructure, `tauri` |
| `apps/desktop` | five of the six: models, domain, infrastructure, application, transport-grpc | — (this is the only place `tauri` may appear) |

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

**Measured 2026-12-07: the IR's consumers are two, and application is not one of
them.** DR-004's paragraph above says the IR has two real consumers, application and
infrastructure. The code disagrees in one direction: `architecture-infrastructure`
declares it (`crates/architecture-infrastructure/Cargo.toml`) because the coordinator
derives warning and snapshot identities, `architecture-models` declares it as a
**dev-dependency** because a DTO test derives a warning identity, and
`architecture-application` does not name it at all — its manifest declares domain alone.
Nothing is broken by that: identity derivation happens at the boundary that builds a
snapshot, and the application services pass finished values. The leaf property and the
absence of a domain→IR edge are exactly as DR-004 states.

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

**Amended 2026-12-07 (F6a, log entry L32): the transport's forbidden list loses
`domain`.** The `architecture-transport-grpc` row above originally listed
"application, models" and forbade domain. The delivered crate depends on domain
(`crates/architecture-transport-grpc/Cargo.toml:17@sha256:404ee980785d9963`) because application's public
surface is domain typed — `workspace_service::open_workspace` returns
`architecture_domain::Workspace` and takes a `PathBuf`, `close_workspace` takes a
`&WorkspaceId` — so a proto request cannot become a use-case argument without naming
`Workspace`, `WorkspaceId`, `ProjectId`, `IgnoreConfig` and `Timestamp`. The
alternative, re-exporting domain types through `architecture-models`, was rejected:
it would have kept the import path clean while the dependency stayed real, which is
the opposite of what a compilation gate is for. What does **not** change: no
`architecture-infrastructure`, no `tauri`, and no repository, file or clock access
from this crate. `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3 carries the same amendment,
and S8's "application and models only" is superseded in the same way.

Verification:

```text
cargo tree -p architecture-application --depth 1 -e normal     # no architecture-infrastructure
cargo tree -p architecture-transport-grpc --depth 1 -e normal  # no infrastructure; domain by the L32 amendment
grep -rn architecture_infrastructure crates/architecture-application  # empty
cargo tree -p architecture-domain -i tauri                      # empty
cargo tree -p architecture-domain --depth 1 -e normal           # only serde (DR-004, 2026-12-06)
cargo tree -p architecture-ir --depth 1 -e normal               # only serde, blake3, hex, thiserror
```

The `cargo tree` comments in this block are the gate as it must read today. The
manifest evidence behind the corrected rows, read for this revision, is:
`crates/architecture-application/Cargo.toml` declares domain alone;
`crates/architecture-infrastructure/Cargo.toml` declares application, domain and ir;
`crates/architecture-transport-grpc/Cargo.toml:17@sha256:404ee980785d9963` declares domain beside application
and models; `apps/desktop/src-tauri/Cargo.toml` declares five path dependencies. The
edge from transport to `architecture-models` is declared and has no code consumer: the
only occurrence of `architecture_models` in that crate is a doc comment
(`conversion/indexing.rs:238`), and its conversions are proto ↔ domain. It is recorded
as a declared-but-unused edge, the same class of item the application's removed
`models` edge belonged to.

**Amended 2026-12-10: the manifest evidence in the paragraph above is the
2026-12-07 measurement, and the transport half of it no longer holds.** The edge
that paragraph recorded as declared-but-unused was removed on 2026-12-09 in issue
#40 (PR #49), because no file under `crates/architecture-transport-grpc/src/` ever
named it and the conversion goes protobuf → domain directly. So
`crates/architecture-transport-grpc/Cargo.toml` declares
`architecture-application` at `:7` and `architecture-domain` at `:20`, and carries
no `architecture-models` entry at all. **The citation above is a dead pointer of the
kind an existence check cannot catch:** line 17 of that manifest still exists, so
C3 passes, but it now falls inside the comment block at `:15-19` that records the
removal, not on a dependency line; the edge the sentence was reading is the
`architecture-domain` declaration at `:20`. The closing sentence is false in both
halves today — the edge is not declared, and every remaining occurrence of the name
in the crate is prose that says the crate does not depend on it: the manifest
comment, `crates/architecture-transport-grpc/src/lib.rs:11,13@sha256:6c285c1b23d249ed`,
`crates/architecture-transport-grpc/src/conversion/mod.rs:16@sha256:c4bba150d3f661ce`, and
`crates/architecture-transport-grpc/src/conversion/indexing.rs:239@sha256:4e12d98a1d452e6d` (the doc comment
the paragraph above cites as `:238`; it moved down one line with its wording). What
the paragraph states about the other four manifests still holds, re-read for this
note: application declares domain alone, infrastructure declares application, domain
and ir at `crates/architecture-infrastructure/Cargo.toml:17-19@sha256:f77f9c21d5f2fac9`, and the desktop host
declares five path dependencies. The live statement of the transport's edge set is
the `architecture-transport-grpc` row of §6.2 above, which carries its own
2026-12-09 clause; this paragraph is kept as the record of what the 2026-12-07
measurement read.

### 6.3 Graph contract

`ArchitectureGraphRepository: Send + Sync`
(`crates/architecture-domain/src/architecture/graph_repository.rs:226@sha256:6f77ea6e6f965c25`) with
lifecycle `create(ws)`, `open(handle)`, `drop_graph(handle)`, `list(ws)` returning an
opaque `GraphHandle`; mutation by domain ID `upsert_node`, `remove_node` (returning
the removed `EdgeId`s), `insert_edge`, `remove_edge`; owned-value reads `node`,
`edge`, `outgoing`, `incoming`, `edges_of_kind`, `counts`; bulk
`replace_with(handle, GraphBatch) -> GraphDiff` (`:313`); and integrity/encoding
`verify -> GraphVerification` (`:320`) and `snapshot -> ArchitectureGraph` (`:331`).
Every method returns a `GraphRepositoryError`; the domain has no `DomainError` type
and inventing one in F2 would have pre-empted S5.

Both backends implement it: `LegacyGraphRepository` over ordered `BTreeMap` storage
(`graph/repositories/legacy_repository.rs:52, 116`) and `PetgraphGraphRepository` over
`StableGraph` (`graph/repositories/petgraph_repository.rs:60, 124`), with the index
mapping crate-private (`graph/petgraph/`). Both are proved by the same 18-function
Level A suite (`graph/contract_suite.rs`, invoked 18 times by each repository), and
`tests/petgraph_equivalence.rs` compares the two directly: identical content encodes
byte-identically, insertion-order permutations collapse to one snapshot, churn
produces the same trace, and a handle from one backend is refused by the other.

**Corrected 2026-12-07.** Revision 2 listed `projection` as a third integrity method.
No such method exists, and none should: RFC-002 defers projection APIs and RFC-005 owns
their shape, so a repository method now would freeze an API with no consumer. The
domain does carry projection *value* types (`GraphProjection` in `graph.rs`) and
`graph_service::get_graph_projection` is still the stub H11 records. The full contract,
the seven resolved questions and the equivalence strategy are in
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
registry      = ManifestRegistry::new()              // domain trait; DR-002 intended this to be an application port (§5)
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

#### As built

The composition root exists as `apps/desktop/src-tauri/src/composition.rs` and differs
from the sketch in three recorded ways, each traceable to a decision above:

- `composition::build()` (`:55`) registers the manifest adapters, builds one
  `IndexingCoordinator` over one registry, and injects four ports into `AppState`:
  `SessionCoordinator`, `WorkspaceDiscovery`, `ProjectConfigStore` and
  `GlobalConfigStore`. The sketch's `Application::new(backend, registry, walker, hasher,
  config_store)` never existed: application is a set of service functions over
  `AppState`, not a struct, and the walker/hasher/pool are infrastructure's own.
- `composition::transport_settings()` (`:101`) returns
  `ServerSettings::for_desktop()`; the host never hand-builds settings.
  `AppComposition::grpc_server(settings)` (`:114`) registers the three services over the
  same `AppState`, which is the "server takes the services, host takes the server" step
  §9 describes.
- No backend selector is wired: both repositories exist and the composition root does
  not choose between them yet, because no application use case consumes a graph
  repository (H11). The sketch's `match config.graph_backend` is therefore still a
  sketch. The static Rayon pool was likewise not replaced by an injected executor
  (H5).

One stale sentence was found while checking this section and is recorded rather than
edited: the doc comment on `AppComposition::coordinator` (`composition.rs:45`) still says
`run_indexing` "stays on the concrete instead of widening the port", while
`SessionCoordinator::run_indexing` is on the port (`ports.rs:166`) with the transport and
the host as its two callers. The sentence describes the state before F6b-2.

### 6.5 Values and ports added after revision 2

Revision 2 named a target but no code. Three of the things the implementation added
were not in it at all, and one of its port lists was not the one built.

**`GlobalConfig` is a domain value.** The per-user configuration moved from
`architecture-infrastructure` into `crates/architecture-domain/src/workspace/mod.rs:91@sha256:4fd661f071ca3d3d`,
beside `IgnoreConfig`, and is re-exported from the crate root. Four fields, unchanged:
`max_file_size: usize`, `default_worker_threads: usize`,
`enable_incremental_parsing: bool`, `cache_directory: Option<PathBuf>`. `Default` is
part of the contract, not a convenience — a missing document and a default document
mean the same fact — and its four values (`10 * 1024 * 1024`, `0`, `false`, `None`) are
pinned by a domain test (`workspace/mod.rs:220`). The move cost the crate nothing: the
type carries `serde` derives and nothing else, so domain purity (DR-004) held.

**The default configuration hash is pinned as a literal.** `hash_global_config`
(`crates/architecture-infrastructure/src/config.rs:140@sha256:e26238aa057cbe70`) hashes the canonical RON
encoding, and the digest of the default configuration —
`2e6911b24385271e9bbff954c9c877344d149f98599e67e8dbcd80f60808899f` — is a literal in a
test (`config.rs:206`), captured from the pre-move implementation before the type
moved. The reason is identity, not tidiness: that digest feeds the snapshot manifest
(ADR-029), so a change to it would have moved every snapshot id in silence. The stored
RON bytes are pinned beside it. Note the method is a free function now, not
`GlobalConfig::hash()`: the domain owns the value and infrastructure owns the encoding,
which is what keeps `blake3` and `ron` out of the domain.

**The `GlobalConfigStore` port, and the write that now fails.**
`architecture_application::ports::GlobalConfigStore` (`ports.rs:229`) mirrors
`ProjectConfigStore` with `load`/`save`, and carries the domain value whole because
nothing in it is the adapter's to preserve. Two callers, both real:
`config_service::get_global_config` and `save_global_config`
(`crates/architecture-application/src/application.rs:296, 301@sha256:5a330218c85e0749`). The adapter
(`config.rs:58`) re-exports the domain type rather than defining a second one, has a
real `platform()` constructor (`:64`) and an `at(path)` one for tests (`:75`), and — the
behaviour that changed — **a platform that reports no configuration directory answers
defaults on read and refuses the write** (`config.rs:107-113`). Before F6c that adapter
returned `Ok` for a save that stored nothing, which would have made the wire contract's
"update then read returns what was saved" false. The refusal is pinned by a test that
reaches the state through a `#[cfg(test)]`-only constructor (`config.rs:90, 303`), so
in a shipped build the state is reachable but not exercised.

**The ports that were actually declared, and the ones revision 2 predicted.** P1 named
`FileWalker`, `Hasher`, `ConfigStore`, `TaskExecutor` and `SessionStore`. What exists in
`architecture-application::ports` is a different and narrower set — four traits, each
with callers named in its documentation:

| Port | Methods | Added |
| --- | --- | --- |
| `SessionCoordinator` (`ports.rs:78`) | `start_session`, `cancel_session`, `retry_session`, `get_session`, `list_sessions`, `list_active_sessions`, plus `watch_session` (`:137`) and `run_indexing` (`:166`) whose caller is the transport | F4; `watch_session` in F6b-1, `run_indexing` in F6b-2 |
| `WorkspaceDiscovery` (`ports.rs:177`) | `resolve_root` then `open_workspace` — split so a reopen deduplicates before it discovers | F4, extended in F4b |
| `ProjectConfigStore` (`ports.rs:207`) | `load`, `save`, over `IgnoreConfig` | F4 |
| `GlobalConfigStore` (`ports.rs:229`) | `load`, `save`, over `GlobalConfig` | F6c |

The walker, the hasher, the Rayon pool and the manifest adapters stayed inside
`architecture-infrastructure` and are reached through `WorkspaceDiscovery` and
`SessionCoordinator` rather than through ports of their own. Two consequences, stated
rather than implied: the pool is still the process-global static H5 records, so P1's
"removes the static Rayon pool" did not happen; and DR-002's promised four-way split of
the manifest port was not realised at all — the trait stayed in Domain (§5, P1
correction) and there are no application manifest ports. Neither is an argument to add
ports now — S12 forbids abstractions without a consumer — so both are recorded as the
shape that exists.

**The manifest contract never left Domain.** DR-002 recorded C6 as adopted; the code
kept `ManifestAdapter` (`crates/architecture-domain/src/project/mod.rs`, line 242) and
`ManifestRegistry` (`:267`) in the domain, with the four adapters implementing the trait
from `architecture-infrastructure/src/manifest.rs`. That is the one place where §5's P1
supersession and §6.2's rows disagree with the tree, and it is recorded here rather than
smoothed over: a manifest port in `architecture-application` does not exist, and no
slice was authorized to create one.

**Amended 2026-12-10: this paragraph asserts the opposite of P1's 2026-12-06
supersession, and the supersession is the half that holds.** It measured 2026-12-07
and stopped describing the tree on 2026-12-08, when DR-002 was executed in issue #37
(commit `164678f`, log entry L37), which the banner of
`docs/bible/DOMAIN_MODEL.md:12-18@sha256:8ba20035289ee1ad` and the ADR-030 row of
`docs/bible/DECISIONS.md:36@sha256:0d3ab71ff596846f` record. At `2c3e1f2` a manifest port in
`architecture-application` **does** exist
(`crates/architecture-application/src/ports.rs:238@sha256:b72b157833b05f75`), the registry is
`crates/architecture-infrastructure/src/manifest.rs:436@sha256:eba2f7df071723bb`, and the two citations above
name lines that are gone: `crates/architecture-domain/src/project/mod.rs` is 237
lines. Domain does still keep the values the adapters return — `Project` (`:75`),
`Package` (`:151`) and `PackageDependency` (`:214`) in that same file — which is what
DR-002 preserved and what P1 already states.

## 7. Protobuf contract

### 7.1 File layout

```text
proto/
  architecture/v1/
    common.proto        # ErrorCode, ErrorDetail, IgnoreConfiguration, metadata value types
    workspace.proto     # WorkspaceService
    config.proto        # ConfigService, ConfigScope
    indexing.proto      # IndexingService, WatchIndexingSession, session and warning types
```

Rules: one package (`architecture.v1`), proto3, one service per file, and no file that
does not correspond to a service or to the shared vocabulary. Rust is generated at
build time from these files (`build.rs` → `tonic-prost-build` → `src/generated.rs`) and
is **not committed**, so the staleness gate is the clean build itself. TypeScript is
generated from the same four files into `src/lib/grpc/generated/` and **is** committed,
because the frontend must build and test on a machine without `protoc`; its gate is
`bun run proto:gen` twice and a clean diff. `protoc` is an external build requirement in
both cases, not a vendored one. `proto/README.md` is the contract's own README and the
place where the message and numbering rules live.

**Corrected 2026-12-07 against the delivered files.** Revision 2 listed
`PageRequest`/`PageResponse` in `common.proto` and a fifth file, `graph.proto`. Neither
`PageRequest` nor `PageResponse` exists, and no operation paginates: `ListWorkspaces`
documents the omission as deliberate — "a `PageRequest`/`PageResponse` pair is added, not
pre-declared, when a list operation needs one" (`proto/architecture/v1/workspace.proto:44-45@sha256:67e1b69ae81914f1`)
— and S12 forbids an abstraction without a consumer. `graph.proto` does not exist either:
`GraphService` is deferred beyond F6, the application graph service is a stub, and
RFC-002 owns the projection shape. `proto/README.md` ("Why `graph.proto` is absent") states
the reason where a reader of the directory will find it.

### 7.2 Services and RPCs

| Service | RPC | Request → Response | Notes |
| --- | --- | --- | --- |
| `WorkspaceService` | `OpenWorkspace` | `OpenWorkspaceRequest` → `OpenWorkspaceResponse` | canonicalises and de-duplicates |
| | `CloseWorkspace` | `CloseWorkspaceRequest` → empty | idempotent |
| | `ListWorkspaces` | empty → repeated `Workspace` | deterministic order, not paginated |
| `ConfigService` | `GetConfig` | `ConfigTarget` → `GetConfigResponse` | scope-dispatched; an absent document returns the defaults in both scopes |
| | `UpdateConfig` | `ConfigTarget` + `Configuration` → empty | a rejected value leaves the stored configuration unchanged |
| `IndexingService` | `StartIndexing` | `StartIndexingRequest` → `StartIndexingResponse` | rejects a second non-terminal session; the response carries the created session |
| | `GetIndexingSession` | `GetIndexingSessionRequest` → `GetIndexingSessionResponse` | `NOT_FOUND` when unknown |
| | `ListIndexingSessions` | `ListIndexingSessionsRequest` → `ListIndexingSessionsResponse` | workspace-scoped; terminal and active |
| | `CancelIndexing` | session id → empty | only path that fires the cancellation token; an unknown id is `INTERNAL` (§7.4) |
| | `RetryIndexing` | `RetryIndexingRequest` → `RetryIndexingResponse` | new session, never continuation |
| | `WatchIndexingSession` | `WatchIndexingSessionRequest` → stream of `IndexingEvent` | server streaming only (§7.5) |
| `GraphService` | *(deferred)* | — | not in F6; gated on F2/F3 + F4 |

**Corrected 2026-12-07: `ConfigService` is two RPCs, not four.** Revision 2 listed
`GetGlobalConfig`, `SaveGlobalConfig`, `GetProjectConfig` and `SaveProjectConfig`. The
delivered service has `GetConfig` and `UpdateConfig`
(`proto/architecture/v1/config.proto:100, 104@sha256:7f430c8b87f7c15a`), each taking a `ConfigTarget` whose
`ConfigScope` selects the global configuration or a project one (`config.proto:21-29`),
because two operations times two scopes is one distinction, not four operations. Adding
a scope is a new enum value, not a new RPC. The dispatch is decided in the conversion
layer before any use case runs, and the table of accepted and rejected targets is
implemented in `crates/architecture-transport-grpc/src/conversion/config.rs` and
consumed by `services/config.rs:74-83, 100-108`. Two rules are worth naming because
they are behaviour, not translation: `CONFIG_SCOPE_GLOBAL` **ignores** `workspace_id`
(any value, empty included, is accepted), and a `Configuration` whose oneof does not
match the target is `INVALID_ARGUMENT` before either store is reached. The proto's
comment on `ConfigTarget.workspace_id` was corrected to state exactly that rule in
F6c-b (log entry L35(j)); the earlier "must be empty when GLOBAL" sentence described a
rejection the server never performs.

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

**Superseded 2026-12-07 by §7.5.** This sketch is the two-member envelope revision 2
wrote before a `.proto` existed; the implemented envelope has four payload members and
an `emitted_at`, and §7.5 describes it as built. The sketch is kept because the change
is part of this document's record: the delta's `warnings_added`/`warnings_removed`/
`terminal` fields became a `WarningBatch`, a `SessionTerminal` and two fewer ways for a
client to be wrong. `STREAMING-PROTOCOL.md` §2 carries the same supersession with the
three reasons the four-member shape was adopted (terminal is a lifecycle event that ends
the stream; warnings arrive in per-step batches; a per-event instant makes replay and
resync easier to reason about). No invariant depended on the sketch.

### 7.4 Error mapping

| Application or transport failure | gRPC status | ASCII error-code metadata |
| --- | --- | --- |
| validation failure (bad root, blank/NUL field, empty id, bad range, unspecified scope) | `INVALID_ARGUMENT` | `invalid_argument` |
| `ApplicationError::NotFound` — unknown workspace, or a session the adapter no longer holds | `NOT_FOUND` | `not_found` |
| `ApplicationError::InvalidState` — duplicate open, terminal state overwrite, second active session, deferred operation | `FAILED_PRECONDITION` | `failed_precondition` |
| deadline exceeded | `DEADLINE_EXCEEDED` | `deadline_exceeded` |
| decoded message above the cap; lagged subscriber that still does not drain | `RESOURCE_EXHAUSTED` | `resource_exhausted` |
| auth token missing/invalid | `UNAUTHENTICATED` | `unauthenticated` |
| disallowed Origin/Host | `PERMISSION_DENIED` | `permission_denied` |
| `ApplicationError::Port` (an adapter failed), and any unmapped failure | `INTERNAL` | `internal` |

The status is the coarse channel; the metadata code is the stable machine-readable
discriminator the frontend switches on. Detail messages are sanitised
(`ERROR-BOUNDARIES.md`) and never carry filesystem paths, RON text or backtraces: the
conversion point never formats an adapter's message, so an adapter text naming
`/secret/workspace/config.ron` reaches the client as `internal error`. The match over
`ApplicationError` is exhaustive, so a new variant cannot compile without a mapping
decision, and there is no "unknown becomes `INTERNAL`" fallback to hide one. The proto
`ErrorCode` enum still carries `CANCELLED` and `UNAVAILABLE`; the transport's Rust enum
does not emit them yet because no operation produces them, and a code is added with its
producer rather than in advance (`error_mapping.rs`, log entry L32(c)).

**Corrected 2026-12-07: an unknown session is not always `NOT_FOUND`.** Revision 2
mapped "unknown workspace/session/handle" wholesale to `NOT_FOUND`. That is true for
`GetIndexingSession` (`services/indexing.rs:139-140`) and for a watch
(`services/indexing.rs:197-201`), and false for `CancelIndexing`: cancelling an unknown
identifier answers **`INTERNAL`** with `error-code: internal` and the constant message
`internal error`. It is deliberate. The application's cancel forwards the coordinator's
failure through the port as a `PortError`
(`crates/architecture-infrastructure/src/indexing_coordinator.rs:353-359@sha256:51fd0a611a25317e` →
`ApplicationError::Port`), and the transport may not parse an adapter message to recover
a `NOT_FOUND`. The alternative — pre-checking that the session exists and then
cancelling — would introduce a read-then-cancel race in which a session removed between
the two calls turns a valid request into a spurious failure, for a status the proto does
not specify for this RPC. What a client sees: the call fails with `INTERNAL`, the
machine-readable code `internal`, and a sanitised message; the session was not found and
nothing changed. The contract's own `NOT_FOUND` promise is scoped to
`GetIndexingSession`, and `proto/architecture/v1/indexing.proto` says so. Recorded in
log entry L34(h.2); the tighter rule (a typed not-found on the port, which would let the
transport answer `NOT_FOUND` without parsing) is a contract change that has not been
taken.

### 7.5 Streaming protocol (as implemented)

`WatchIndexingSession` is the only stream in the contract and it is server streaming
only. Revision 2 sketched two payload members in §7.3; the implemented envelope has
four, and the protocol that carries them lives in three places, deliberately:

| Layer | Code | What it owns |
| --- | --- | --- |
| application | `crates/architecture-application/src/session_event.rs` | the event vocabulary and the pull-based watch port: `SessionSnapshot` (`:49`), `SessionDelta` (`:93`), `WarningBatch` (`:108`), `SessionTerminal` (`:121`), the oneof-equivalent `SessionEventPayload` (`:140`), the sequenced envelope `SessionEvent` (`:170`, `emitted_at` at `:174`), `WatchPoll`/`WatchEnd` (`:216`, `:198`), `SessionWatch::pull` (`:233`) and the two typed rejections (`WatchError`, `:251`) |
| infrastructure | `crates/architecture-infrastructure/src/session_bus.rs` | sequencing, replay ring, subscriber registry, lagged path and terminal retention — the concurrency contract, not the serialisation |
| transport | `crates/architecture-transport-grpc/src/services/indexing.rs` | the adapter: open a watch, pull it on a blocking thread, map each poll to `IndexingEvent`, and map the two ends and the two rejections |

The wire shape is `proto/architecture/v1/indexing.proto:273-303`: `sequence`, an
`emitted_at` on the envelope, and exactly one of `snapshot`, `delta`, `warnings`,
`terminal`. Each payload message repeats `sequence`, and the adapter copies it from the
envelope, so the number on the wire and the number the bus assigned cannot disagree.
`emitted_at` is informative: `sequence` is the only ordering fact, because the domain
holds no clock and the server supplies the instant.

**Sequence rules, as implemented.** Sequences start at 1 per session, strictly increase
and are gap-free; 0 is reserved for "no sequence" and never appears on an event. The
counter and the state it describes sit under the same lock, so they agree by
construction (`session_bus.rs:269-330`). Registration publishes the creation snapshot as
sequence 1, a publish that changes nothing emits nothing, and a terminal event consumes
the next sequence like any other. `publish` **diffs** the state against the newest event
recorded and emits only what changed: a `WarningBatch` by warning identity, a
`SessionDelta` for status/progress/new snapshot id, and a `SessionTerminal` on the
transition into a terminal status — with the final progress delta *before* the terminal,
so a live watcher and a late one agree on the final state. A retry is a new session with
its own identity and its own sequence starting at 1 (`session_event.rs`, `SessionId`).

**Atomicity.** Reading the state, labelling the snapshot, validating `from_sequence` and
registering the subscriber all happen in one critical section (`session_bus.rs:360-420`).
There is therefore no read/subscribe window for an event to fall into, and the ring
buffer is explicitly not part of that argument — it exists only for reconnect replay
(module doc, `session_bus.rs:13-24`).

**Replay, as the bus serves it.** `last` is the newest assigned sequence; the ring holds
`[max(1, last - 255), last]` (`REPLAY_CAPACITY = 256`, `session_bus.rs:64`).

| `from_sequence` | Server response |
| --- | --- |
| `0` | the current snapshot only |
| inside the ring and contiguous | a base snapshot labelled `from_sequence - 1` (never 0), then the retained events from `from_sequence` |
| inside the range but past the ring | the current snapshot at the newest sequence |
| `last + 1` | attach with no snapshot and no replay |
| above `last + 1` | `INVALID_ARGUMENT` (`WatchError::SequenceOutOfRange`) |

The base label is the one place the implementation had to choose a reading: §6 of the
F0.2 document says "snapshot, then deltas for `from ..= last`", while §5 fixes the
snapshot at the captured sequence and §10 forbids sending one subscriber a sequence
twice. Labelling the base `from - 1` keeps the stream duplicate-free and contiguous, and
because a delta carries the complete progress value and a warning batch is relative, the
replayed suffix ends exactly at the state the newest event describes (log entry L33(h)1).

**Buffers, backpressure and the lagged path.** Two bounds that meet: the replay ring
holds 256 events and a subscriber's queue holds 128 (`SUBSCRIBER_CAPACITY`, `:67`). A
reconnect that replays a full ring therefore queues up to 257 events *at subscription
time*; the ring bound wins there, and the 128 limit governs live delivery from the moment
the watch is open. On overflow the subscriber's queue is cleared, the subscriber is
marked lagged and receives **one resync snapshot** — the newest state and sequence — so
no delta can arrive twice or be skipped; the flag clears when the queue drains, so a
watcher that catches up earns a fresh resync instead of being closed (`:190-206`,
`next_poll` at `:514-542`). A subscriber still full on the next event is closed as
`WatchEnd::Lagged` and keeps the resync snapshot it was promised. Publishing never waits
for a subscriber: it locks, pushes and notifies, so one slow observer cannot stall the
pipeline (§7 rule 5, pinned by `test_the_producer_never_waits_for_a_watcher_that_does_not_pull`).

**Terminal retention.** The session record — its sequence, ring, subscribers and terminal
event — lives while the record lives, and the terminal state latches: a publish after it
is ignored (`session_bus.rs:292-294`). A watcher that arrives after the end receives the
terminal snapshot and then the stream closes; connecting again never reopens, restarts
or extends the session. A cancelled session is terminal, and a retry is a new session,
not a continuation. Eviction is out of scope, exactly as the F0.2 document says: the
contract constrains what happens *while* the record exists.

**Disconnection is not cancellation.** Dropping the watch removes the subscriber and
nothing else — no token, no status change, no effect on the run (`Drop` for
`SessionWatchHandle`, `session_bus.rs:544-560`). Only `CancelIndexing` fires the
cancellation token, and it publishes the cancelled terminal even with zero observers
(`indexing_coordinator.rs:353-372`). A lagged close is a transport-level close and does
not cancel either.

**Adapter semantics.** `WatchIndexingSession` is five steps and no state
(`services/indexing.rs:191-208`): validate the identifier; ask the port for a watch — the
two rejections are answered **here**, so the RPC fails before any message exists; create
a one-slot channel; pull in `spawn_blocking`; hand the channel to the response stream.
The one-slot channel is deliberate: a client that stops reading must fall behind in the
bus's bounded subscriber queue, where the documented resync lives, not in a second queue
the transport invented (`STREAM_BUFFER`, `:63`). The ends map as follows: `Terminal` →
clean close; `Lagged` → `RESOURCE_EXHAUSTED` with `error-code: resource_exhausted`;
client disconnect → the task returns, the watch drops and the subscription goes with it.
Neither end touches the cancellation token.

**Invariants, assembled from `STREAMING-PROTOCOL.md` §3–§10** (that document is the
specification; this list is what a reviewer should check the code against):

1. Sequences start at 1, strictly increase, are gap-free, are never 0, and are never
   continued across sessions.
2. A snapshot replaces client state and is idempotent; a delta and a warning batch
   mutate it; a terminal ends it and is always the last payload a live watcher receives.
3. Capture and registration are one critical section, and the ring is not part of that
   argument.
4. Replay is served from the ring for a contiguous window, as a snapshot otherwise, and
   `last + 1` attaches with nothing; anything beyond is a client error.
5. The per-subscriber bound is 128; overflow drops deltas for that subscriber, sends one
   resync, and closes a still-stalled watcher with `RESOURCE_EXHAUSTED`; the pipeline
   never blocks on an observer.
6. The terminal event is retained while the record lives and never reopened.
7. Disconnection is not cancellation; only `CancelIndexing` fires the token.
8. A client keeps `last_seen_sequence`, discards anything at or below it, reconnects with
   `last_seen_sequence + 1`, and treats a snapshot as authoritative.

**What pins it.** `session_bus::tests` holds 12 protocol tests (sequence gap-freeness, the
no-lost-event race with 2 000 concurrent watch opens, every replay row, the 256 ring, the
lagged path, producer non-blocking, lag isolation, terminal-is-last, watch-after-terminal,
drop semantics, per-session independence); `indexing_coordinator_tests::session_stream_tests`
(`:1018`) holds four end-to-end coordinator cases (the whole run is published, disconnect
keeps indexing, cancel with zero observers, a stalled watcher does not stop the run); and
`crates/architecture-transport-grpc/tests/indexing_stream.rs` holds the wire tests
(snapshot/deltas/terminal, first watch, reconnect, two watchers, disconnect, the two
rejections before any message, lagged close). Counts and their observed RED/GREEN are in
log entries L33(g) and L34(f).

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

**As implemented (F6).** Each row above has a home in
`crates/architecture-transport-grpc`: `server/settings.rs` validates the bind address,
the origin allowlist, the decode cap and the request timeout and refuses a public
address, a fixed port, a wildcard origin, zero timeout or a value above the measured
cap; `server/token.rs` generates 32 CSPRNG bytes as 64 lower-case hex characters,
compares without early exit, redacts `Debug` and lets one clone's invalidation
invalidate every clone; `middleware/security.rs` checks Host (or the HTTP/2 authority)
and Origin explicitly **before** dispatch, because the spike measured that CORS does not
reject server-side; `middleware/cors.rs` is the browser-facing allowlist and nothing
more; `middleware/status_mapping.rs` rewrites the observed `OutOfRange` (11) to
`RESOURCE_EXHAUSTED`; `middleware/timeout.rs` answers `DEADLINE_EXCEEDED`; and the
server's lifecycle guard invalidates the credential however `serve` ends. The measured
values, the three mutation checks that proved each control load-bearing and the
threat-model rows (S-1…S-14) are in log entry L32(b) and
`LOCAL-SERVER-SECURITY.md`.

## 9. Bootstrap and lifecycle

This section is the contract revision 2 sketched in seven steps. The authoritative
statement is now `docs/rfc/f0.2/HOST-BOOTSTRAP-CONTRACT.md` (F7): it states what the host
owns, what is published, the two guards, the navigation policy, the CSP trade-off, the
shutdown sequence, the failure-mode table and what is proved versus not. What follows is
the shape of it, with the code that carries it; the detail lives there, not here.

### 9.1 What the host owns, and in what order

Four owners, once per process. `composition::build()` builds one `AppState`;
`AppComposition::grpc_server(settings)` registers the three services over it (the server
takes the services, the host takes the server); `PreparedServer::prepare()` **binds
first** on `127.0.0.1:0` and reads back the OS-assigned port, so the endpoint exists
before any page does; `serve` is spawned on `tauri::async_runtime`, the one runtime this
process uses — the transport crate owns none; the window is created by the host, from
its `tauri.conf.json` entry with `"create": false` and `"label": "main"`, because an
initialization script cannot be attached to a window Tauri already made
(`bootstrap.rs:481`, `lib.rs:65-66`). On exit the host requests shutdown and waits.

### 9.2 What is published

`window.__ARCHITECTURE_IDE_BOOTSTRAP__`, a frozen object with exactly three fields —
`schemaVersion: 1`, `endpoint: "http://127.0.0.1:<port>"`, `token: "<64 hex>"` — defined
`writable: false`, `enumerable: false`, `configurable: false`
(`bootstrap.rs:299-330`). It is a **main-frame initialization script**: it runs on every
top-level document before the document is parsed, so the values are fixed for the
process lifetime and a navigation republishes the same payload rather than rotating it.
The endpoint never contains the token, the payload appears exactly once in the script,
nothing is written to `localStorage`, `sessionStorage` or `document.cookie`, and
`Debug` on the payload is redacted. The object is **absent** — not `null` — when the
server could not be prepared, when the credential is already invalidated, in a subframe,
or on a non-allowlisted origin; there is no event, promise or retry.

### 9.3 The two guards, in order

The script publishes nothing unless both hold, checked in this order with publication as
the only side effect:

1. **Frame.** `window.top !== window.self` returns immediately. The script is registered
   for the main frame only; the guard is the independent second check, and it stays
   because a platform that runs the script in subframes anyway must still publish
   nothing there.
2. **Origin.** The page origin — `location.origin`, or `protocol + "//" + host` when the
   engine reports `"null"`/empty for the custom `tauri:` scheme — must be in the
   allowlist. That allowlist is the **transport's own** (`tauri://localhost`,
   `http://tauri.localhost`, `http://localhost:1420`), read through
   `BootstrapPolicy::from_settings` (`bootstrap.rs:239`), so the script cannot check a
   different list from the server.

The Rust mirror of the same rule is `BootstrapPolicy::decide_publication`
(`bootstrap.rs:279`), and the tests pin the truth table and the script's guard order so
the two cannot drift. This is defence in depth, not authentication: a compromised
renderer or a same-user memory reader still gets the token.

### 9.4 Navigation is refused outside the allowlist

`on_navigation` allows only a URL whose origin — scheme, host and explicit port — is
allowlisted, and refuses everything else: foreign hosts, suffix tricks, another scheme or
port, URLs carrying credentials, `file:`, `about:blank`, and the server's own loopback
origin. The decision is the pure function `BootstrapPolicy::decide_navigation`
(`bootstrap.rs:259`); the handler is a one-line adaptor. A refused navigation does not
load, so the script never runs on that URL either.

### 9.5 CSP

Both strings carry the port wildcard: `csp` and `devCsp` each gained
`http://127.0.0.1:*` (`apps/desktop/src-tauri/tauri.conf.json:25@sha256:090215ea3932f9a9` and `:35`), and nothing
else moved — no `unsafe-eval`, no `default-src` widening. The consequence is stated in
the contract rather than hidden: the app's own page may now *attempt* a connection to any
loopback listener, and what stops an actual conversation is the token plus the explicit
Origin/Host checks. CSP is a WebView restriction, not authentication.

### 9.6 Shutdown

Shutdown is a request and an observation, not a scope end. The `ShutdownHandle` and the
serving task handle live in Tauri's managed state so they survive the setup closure
(`HostServer`, `bootstrap.rs:378`); on `RunEvent::Exit` (`lib.rs:91`) the host requests
shutdown and waits up to two seconds for `serve` to return (`shutdown_and_drain`,
`bootstrap.rs:442`); the transport then invalidates the credential and releases the port,
and a deadline expiry aborts the task and logs it. A second request, or an exit with no server, is a no-op. Order matters:
the spike measured that a shutdown without a drain expires its grace period and breaks
the live stream.

### 9.7 Failure modes

Bind or credential failure logs one sanitised line and the window still opens with the
object absent, because during F7–F8 the deprecated IPC channel is what the frontend uses.
**After F9 that must become a startup failure**, and the contract says so; the code does
not yet. A server crash after the window opened logs the transport's sanitised error and
invalidates the token: the object stays but no longer authenticates, and recovery is an
app restart — no republish, no restart, no reload. An unusable allowlist or a missing
window entry fails setup, because a window without the guard is the hole the guard
exists for. No configuration directory is not a startup failure (§6.5).

### 9.8 What is not verified

Three things are named as unverified rather than claimed: that a real WebView executed
the guards and published the object (the dev run does not read the JavaScript context,
and the frontend does not consume the object until F8); which `Origin` the production
asset scheme sends on Linux, where WebKit reports an opaque origin for the custom scheme
so a `fetch` may send `Origin: null`, which the transport refuses; and whether WKWebView
and WebView2 honour the port wildcard — only Linux/WebKitGTK was observed. F8 owns the
first two observations.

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

**Status at revision 3.** This layout does not exist. What exists is one half of its
first layer: the TypeScript messages and gRPC-Web service definitions generated from the
same four `.proto` files into `src/lib/grpc/generated/` (F5b, log entry L31) and the test
that pins them. No client, no connection state machine, no stream consumer and no
bootstrap reader was written, and the frontend still has exactly one `invoke`
(`src/lib/tauri/commands.ts`). F8 owns this section, and F8 is not authorized by this
document.

**Corrected 2026-12-11.** The paragraph above is the status at revision 3 and stays as
written; three of its sentences no longer describe the tree. F8 landed the client, the bootstrap
reader and the stream consumer (`src/lib/grpc/client.ts`, `src/lib/grpc/bootstrap.ts`,
`src/lib/grpc/stream.ts`; `0a46a1a` and `a06eda1`), and F9 deleted the one `invoke` and the demo
behind it (`9445c73`), which also expired the rule stated above — `StatisticsDemo` stayed on Tauri
IPC until F9 removed it, and F9 removed it. What §10 described as a layout with a gap is now a
shape whose first half exists.

## 11. Phase plan and gates

| Phase | Content | Gate | Status at revision 3 |
| --- | --- | --- | --- |
| F0.2 | Nine documents plus ADR-030…034 (the five F0.2 ADR files); no code | documents internally consistent; no repository change beyond `odd/`, `docs/rfc/`, `docs/bible/decisions/` | **Done** (2026-12-06, log entries L1–L9). The directory now also holds the CodeGraph compilation spike and the F7 host bootstrap contract, which were written later. |
| F1 | Workspace, seven slices (1.1 root manifest + toolchain + five empty crates; 1.2 domain 2 855 + `DomainError`; 1.3 models 604; 1.4 infrastructure eight files, zero `use super::*`; 1.5 remove dead `SessionManager`, resolve four test-welded `pub(crate)`; 1.6 application 523; 1.7 `apps/desktop`) | workspace `cargo check`; `cargo test` 119 green; `clippy --all-targets -D warnings`; `fmt --check`; zero `use super::*`; empty `cargo tree -p architecture-domain -i tauri`; explicit review of any widened `pub` | **Done and merged** (`0a9bd1b`, `13cfd6b`); six crates, eight slices on the owner's slicing decision (log entry L10), gates green per slice 1.1–1.7 |
| F2 | Domain contracts + Legacy repository | level A contract suite green on Legacy | **Done** (log entry L25): `ArchitectureGraphRepository` plus the Legacy backend and the reusable suite |
| F3 | Petgraph repository + shared suite + equivalence | level A green on both; permutation test byte-identical | **Done** (log entry L26; `6c2803d`): both backends green on the same 18-function suite and the equivalence test |
| F4 | Application over contracts with DI | no infrastructure reference; both repositories injectable | **Done** (log entries L27, L28; `07abb75`): the temporary edge is closed and four ports are declared |
| F5 | Protobuf + codegen | generated code compiles; no version without a matrix entry | **Done** (log entries L29, L31; `3e34cda`, `8445aa4`): four protos, Rust generated at build time, TypeScript committed, versions pinned with a source per row |
| F6 | gRPC server + security for Workspace, Config, Indexing (`WatchIndexingSession` included; **no** GraphService) | level B green; mandatory streaming tests pass; the single-listener proof is **already available** (`GRPC-WEB-COMPATIBILITY.md` §5), so F6 does **not** re-derive it — F6 must still prove auth, limits and ordered shutdown inside the product | **Done** (log entries L32–L35; `f778cbb`, `9e0701f`, `ca3b0c5`, `97e963a`): three services on a real listener, the streaming bus and its adapter, and the security controls proven load-bearing |
| F7 | Tauri host + bootstrap | app boots, publishes endpoint, no business command needed | **Done** (log entry L36; `bf892f0`): the window opens, the server binds loopback before the page, the endpoint is published behind two guards, and exit drains |
| F8 | Frontend gRPC-Web client | unary + streaming from the real UI layer | **Not started. Not authorized by this document.** **Measured 2026-12-11:** the client exists and the UI consumes it, unary and streaming both (`src/lib/grpc/client.ts:26-30@sha256:d03f8e52f32b1cda`), mounted by `src/features/IndexingFlow` through `src/hooks/useIndexingFlow.ts:57-60@sha256:dde8a21d71b3d630`; landed as `0a46a1a` and `a06eda1`. The status cell is left as written because F8's authorization is the owner's record, not this document's. |
| F9 | Retire business IPC | static gate: no business `#[tauri::command]`, no business `invoke`; `StatisticsDemo` deleted with its 26 tests | **Not started. Not authorized by this document.** The 13 commands and the one `invoke` are still the business channel. **Measured 2026-12-11 (`9445c73`, `94b27a8`):** the first three units landed — `StatisticsDemo` and its 26 tests are gone, `grep -rn "#\[tauri::command\]" apps/desktop/src-tauri/src` prints nothing, and no statement under `src/` imports `@tauri-apps/api/core` — so the gate cell is satisfied by hand; T4, the build-failing static gate itself, has not landed, so it holds by deletion today and not yet by a gate, and the status cell is left as written because F9's authorization is the owner's record. |
| F10 | Docs, ADRs, report | docs match code | **Not started. Not authorized by this document.** This revision reconciles RFC-001 only; the README and the bible documents H21 names are F10's. |
| F11 | Hardening (panic policy, limits) | poison errors covered; panic policy decided with evidence | **Not started. Not authorized by this document.** D5 and H4 are still open. |
| F12 | Final verification | all level C gates fail the build when violated | **Not started. Not authorized by this document.** H15 is still open, so no gate fails a build automatically. |

**What the acceptance covers.** F1–F7 are implemented and merged, and the acceptance in
§13 authorizes them in the past. F8–F12 are not authorized: this document describes
what they would require, as it described F1–F7 before they existed, and each still needs
its own authorization. The per-slice runner totals and the observed RED/GREEN for each
phase are in the task log, which is the evidence of record for these rows; revision 3
re-read the code rather than re-running the suites.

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

**Correction measured 2026-12-07.** Item 1's "two real consumers today —
`architecture-application` and `architecture-infrastructure`" is half right. The IR
is consumed by `architecture-infrastructure` (normal dependency) and by
`architecture-models` (dev-dependency, one DTO test); `architecture-application` does
not name it. The leaf property, the crate set and the gate are unchanged; see §6.2.

**Superseded 2026-12-06 by the owner's F1 slicing decision (log entry L10): F1 is eight
slices, not seven.** The old 1.2 split into **1.2a** (create `architecture-domain` and
move the domain exactly as it was, `blake3`/`hex`/`chrono`/`serde_json` still inside) and
**1.2b** (the purity refactor: identity derivation to `architecture-ir`, `Timestamp`,
`MetadataMap`, `serde_json` removed). The split is additive — no `S#` and no other slice
renumbered — and it is the slicing the work followed. The seven-slice wording in the F1
row and in item 1 above is kept as the record of the DR-004 amendment.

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
| R9 | `panic = "abort"` plus poisoned locks can terminate the app before F11. | D5: eliminate the unwraps with typed poison errors first. **Executed**: all production lock unwraps eliminated (check-locks.py: 0 findings), poisoning is a typed value mapped to INTERNAL, and `panic = "abort"` stays per ADR-035 (`docs/bible/decisions/ADR-035-panic-and-poison-policy.md`). |
| R10 | Documentation drift (H21) could invalidate this RFC again. | Every document states SHA, ref, merged yes/no, worktree state. |
| R11 | `protoc` is an external build requirement, not a vendored dependency: the build fails when it is missing, so CI, packaging and a fresh clone can break even though every crate resolves. | Install `protobuf-compiler` (or set `PROTOC`) in CI and packaging; record the version in the matrix; a vendored-`protoc` path is NOT VERIFIED (`GRPC-WEB-COMPATIBILITY.md` §6). |
| R12 | CORS is mistaken for a server-side rejection control. A foreign `Origin` is still served (`200`, only the allow header missing), so relying on the CORS layer would leave the loopback API open to any local client and to pages that ignore CORS. | Origin and Host must be an explicit server check returning `PERMISSION_DENIED` before dispatch (S7, ADR-034, local server lifecycle and security, checklist S-4/S-5); the CORS layer is only a browser-facing allowlist (`GRPC-WEB-COMPATIBILITY.md` §6). **Implemented in F6 and proven load-bearing** by removing the check and watching both origin tests fail. |
| R13 | Documentation outside this RFC still describes pre-refactor shapes: the README's crate table, `docs/bible/DOMAIN_MODEL.md`, `DETERMINISM_AND_SNAPSHOTS.md` and the present-tense `SessionManager` prose in `docs/ARCHITECTURE.md` and `DATA_PERSISTENCE_AND_IPC.md`. A reader can be misled by a document the code contradicts. | H21 records it, this revision fixes RFC-001 only, and F10 owns the rest. Nothing in F8–F12 should start from those documents until they are reconciled. |
| R14 | The port set is narrower than P1 predicted: `FileWalker`, `Hasher`, `TaskExecutor` and `SessionStore` were not declared, the Rayon pool is still a process-global static, and DR-002's manifest port never left Domain. A later slice can assume injection — or a moved contract — that does not exist. | §5 (P1 correction) and §6.5 record the four ports that exist, the manifest trait that stayed, and why the others were not added; S12 still forbids a port with no consumer, so any addition needs a caller first. H5 stays open. |
| R15 | The transport now depends on `architecture-domain`, which is a permitted edge with a recorded amendment. A permitted edge is the kind that grows. | The absolute prohibitions stay enforceable: no `architecture-infrastructure`, no `tauri`, no repository/file/clock access from the transport (§6.2). Any further widening needs its own recorded amendment and a reason the existing types cannot carry. |
| R16 | The transport declares `architecture-models` and no code in it names a model type; a declared edge with no consumer invites the assumption that DTOs cross the wire. | Measured in §6.2. Either give it a consumer when a DTO surface is actually used, or remove it with a recorded reason — the same treatment `architecture-application`'s unused `models` edge received in `6763ee6`. **Closed 2026-12-09 (issue #40, Q1; PR #49) — resolved by removing the edge, not by correcting this row:** no file under `crates/architecture-transport-grpc/src/` ever named a model type, the conversion goes protobuf → domain directly, and `crates/architecture-transport-grpc/Cargo.toml` declares `architecture-application` and `architecture-domain` only. The risk as stated no longer exists; the verdict above is left exactly as it was recorded, because a risk row is closed in place and never rewritten. |

## 13. Governance and authorization record

### 13.1 What this document said, and what exists

Revision 2 closed this section with one sentence: *any future implementation must be
separately authorised and must cite the `S#`/`D#` it implements.* The code exists and
**that authorization was never written**. No document in this repository authorizes F1
through F7, and no entry in the task log cites an `S#` or a `D#` as its authority. What
exists instead is a per-slice decision in `odd/tasks/refactor-grpc-and-layering.md`,
recorded entry by entry before the work it covers and reporting that work in the same
entry. This subsection states that plainly rather than reconstructing an authorization
that never happened, and §13.3 lists every entry so a reader can follow the chain and
see where it is thin.

### 13.2 The standing rules, and which still hold

- **No commits, no pushes, no rebase, no merge under F0.2.** Held: F0.2 produced
documents only. The implementation that followed was committed and merged by the owner,
as the metadata table records; those commits are not F0.2's.
- **RDD (review-driven development) is not enabled.** Held.
- **The four user decisions stand:** Phase 1 on `main`; hybrid B (D2b); technical ports
in Application (P1, partly superseded by DR-002); full F0.2 authorization. All four were
satisfied before F1 began.
- **No crate, manifest, `.proto`, dependency or version is created by *this document*.**
Still true of the document: it records what exists, and every creation is attributed to
the log entry that authorized it.
- **Any implementation must be separately authorized and cite the `S#`/`D#` it
implements.** This is the rule that was not followed (§13.1). The acceptance in §13.5
closes it for F1–F7 retrospectively; F8–F12 remain under it.

### 13.3 The authorization record, entry by entry

Two kinds of entry appear here. Some record an explicit owner decision — the F1 slicing
(L10), the temporary application→infrastructure edge (L22), and the five decision
requests DR-001…DR-005 recorded across L7, L8 and L9, which amended this RFC's own
content. The rest record the slice brief the parent (the orchestrator acting for the
owner) issued before the work was delegated, and the work that brief produced. None of
them names an `S#` or a `D#`.

| Entry | Authorization recorded before the work | What it produced |
| --- | --- | --- |
| L7 | Owner answered the three RFC-002 decision requests: DR-001 → O2 (no domain→IR edge), DR-002 → C6 (manifest port leaves Domain), DR-003 → the IR is canonical, the graph is an encoding | RFC-001 D2b, P1, S4 and §6.2 amended in place; ADR-030/031 amended |
| L8 | Owner answered the third-party crate question in the strict direction (DR-004): domain keeps `serde` with `derive` only | Identity derivation moves to `architecture-ir`; F1 becomes six crates; §6.1/§6.2/§11 amended |
| L9 | Owner answered the last open question (DR-005): typed `MetadataMap`, not `serde_json` | `MetadataMap`/`MetadataValue` specified; §6.1/§6.2 and the F1 slice 1.2 amended |
| L10 | Owner took the F1 slicing decision: F1 is eight slices, old 1.2 splits into 1.2a/1.2b | Slice 1.1: root virtual manifest, `rust-toolchain.toml`, five empty crates, one lockfile, release profile at the root |
| L11 | Slice 1.2a brief: move the domain exactly as it is | `architecture-domain` (2 855 lines), 113 path rewrites, 119 tests still green |
| L12 | Parent split 1.2b-1 into 1.2b-1a (invert identity ownership) and 1.2b-1b (relocate the derivation) | Domain constructors take finished ids; derivation becomes free functions; the options rejected in review are recorded |
| L13 | Slice 1.2b-1b brief: move the derivation to `architecture-ir` | `architecture-ir` created; `blake3`/`hex` leave the domain; `EdgeKind`/`NodeKind` gain canonical tokens; captured digests pinned |
| L14 | Slice 1.2b-2 brief: remove `chrono` | `Timestamp(u64)`; `Workspace::new` takes the instant; the clock moves to the boundary |
| L15 | Slice 1.2b-3 brief: remove `serde_json` | `MetadataMap` in the domain; JSON conversion in `architecture-models`; domain down to `serde` |
| L16 | Slice 1.2b-4 brief: remove the domain's clock and its session id generator | Instants and session ids are injected; `SessionId::new` deleted |
| L17 | Slice 1.2b-5 brief: close the two carried-forward items | `SnapshotFileEntry.modified` becomes `Timestamp`; three `PartialEq` derives |
| L18 | Slice 1.3 brief: move the DTO layer | `architecture-models` holds `models.rs` and `metadata.rs`; `legacy_statistics.rs` stays in the host (D3) |
| L19 | Slice 1.4 brief: split infrastructure, zero `use super::*` | Nine module files plus `error.rs`; the Tauri-typed `SessionManager` stays behind deliberately |
| L20 | Slice 1.4 loose ends: delete the dead error copy, remove the unused models edge | One error module; infrastructure depends on domain, ir and third-party adapters only |
| L21 | Slice 1.5 brief: delete `SessionManager`, resolve the four `pub(crate)` functions | Item and test deleted; the four functions stay `pub(crate)` because their callers are in the crate |
| L22 | Owner decision: the move stays mechanical and accepts a **temporary, documented** application→infrastructure edge | `architecture-application` with the edge, the `error` shim and the sentence naming F4 as its owner |
| L23 | Slice 1.7 brief: move the host to `apps/desktop/src-tauri`, prune the manifest | Host moved, twelve unused dependencies removed, a real `tauri dev` run under Xvfb, debug build proved `frontendDist` |
| L24 | Slices 1.7b/1.7c: repoint the stale references and correct two false claims | eslint/vite/types comments repointed; README commands and the purity sentence corrected; F1 complete |
| L25 | F2 brief: the graph contract in the domain, Legacy in infrastructure, one reusable suite | `ArchitectureGraphRepository`, `GraphHandle`, `GraphBatch`/`GraphDiff`, Legacy backend, `contract_suite` |
| L26 | F3 brief: Petgraph backend, shared suite, equivalence | `StableGraph` backend, 18-function suite run against both, equivalence and permutation tests |
| L27 | F4 brief: application over ports, close the temporary edge | Four ports, `Arc<dyn Trait>` state, composition root in the host, application→infrastructure gone |
| L28 | F4b brief: a reopen deduplicates before it discovers | `WorkspaceDiscovery::resolve_root`, the open path reordered, a host-level test |
| L29 | F5 brief: the protobuf contract and Rust codegen | Four `.proto` files, `build.rs`, `generated.rs`, four generated-surface tests, versions pinned with a source per row |
| L30 | F5a: reconcile the streaming document with the envelope that was built | `STREAMING-PROTOCOL.md` §2 rewritten to the four-member envelope; no invariant weakened |
| L31 | F5b brief: generate the TypeScript from the same files | `src/lib/grpc/generated/` committed, `bun run proto:gen`, reproducibility proved by re-running |
| L32 | F6a brief: the reusable server, the security model, `WorkspaceService` | Server API, token, Origin/Host/token guard, CORS, limits, timeout, sanitised error table, WorkspaceService over a real listener; the domain edge amendment |
| L33 | F6b-1 brief: the session event vocabulary, the watch port and the bus | `session_event.rs`, `SessionCoordinator::watch_session`, the bus with 12 protocol tests, four coordinator stream tests |
| L34 | F6b-2 brief: `IndexingService` and the streaming adapter | Five unary RPCs, the watch adapter, the end-condition table, 20 new tests; `CancelIndexing`-on-unknown recorded as `INTERNAL` |
| L35 | F6c brief: `ConfigService` over both scopes; the per-user configuration into the domain | `GlobalConfig` in the domain, the `GlobalConfigStore` port, the write refusal, 27 new tests; the proto comment corrected in F6c-b |
| L36 | F7 brief: the host starts the server, publishes behind two guards, drains on exit | `bootstrap.rs`, `composition.rs` wiring, window created with `create: false`, navigation guard, CSP in both strings, drain on exit, nine host tests |

### 13.4 Where the chain is thin

Five things a reader should notice, in order of importance:

1. **No entry cites an `S#` or a `D#`.** The rule in §13.1 existed during the whole
implementation and was not applied. The slice briefs are specific — a reader can check
each one against the specs — but specificity is not the same as citation, and the RFC was
not the document the work obeyed.
2. **The decision and its execution share one entry.** Each authorization is recorded at
the top of the entry that reports the finished work, not in a separate approval before
it. That is why this record can say "recorded before the work" and still cannot show a
prior approval as its own document.
3. **The RFC's own content was amended from the log, not the other way round.** L7–L9
rewrote D2b, P1, S4 and §6.2 in place; L29 and L32 changed behaviour the RFC described
(`ConfigService` collapsing four RPCs into two; the transport gaining the domain edge)
and recorded it in the log and in the F0.2 documents first. This revision is the first
one that makes the RFC agree with the code.
4. **Two of the corrections in this revision are corrections of the RFC, not of the
code.** The four contradictions were resolved in the code before this document said so,
and the code is the source of truth for all four: §6.1/§6.2, §7.1, §7.2 and §7.4 now
describe what runs.
5. **One adopted decision was never carried out.** DR-002/C6 (L7) recorded that the
manifest contract leaves Domain; it did not, and no application manifest port exists
(§5, P1 correction; §6.5). It is the only adopted decision the code does not follow,
and it is recorded as an open item rather than absorbed into a claim of consistency.

### 13.5 The acceptance (2026-12-07)

The owner accepted RFC-001 on **2026-12-07**, for this scope and no other:

- **Covered, and authorized in the past:** F1–F7 — the six-crate workspace and the
  `apps/desktop` host; the pure domain; the canonical IR; the graph repository with its
  two backends; the four `.proto` files with their generated Rust and TypeScript; the
  gRPC server with its security model; the session event bus; the three services
  including server streaming; the configuration store with both scopes; and the host
  that starts the server and bootstraps its WebView.
- **Explicitly not authorized:** F8–F12 — the frontend client over the wire, retiring
  business IPC from the host, the documentation reconciliation, hardening, and final
  verification. Each still needs its own authorization; this acceptance does not carry
  them.

Consequence: RFC-001 is now an accepted design record whose authority stops at F7. A
change inside F1–F7's scope can cite it; a change that belongs to F8–F12 cannot, and
must cite the authorization it obtains instead.

**The alternative that was not taken, and why it was available.** The other way to close
the gap was to leave RFC-001 `Proposed` and record the authorization for F1–F7 in a
separate ADR — the same facts, owned by a document whose whole purpose would have been
the authorization rather than the design. That option keeps one document per question
and would have left this RFC's status honest without touching it. It was not taken
because it splits one architecture across two documents and makes the RFC a proposal
that the code has outgrown, which is the state this revision exists to end. The
alternative is recorded here as the decision that was not taken, so a later reader does
not have to reconstruct it.

## 14. Closing statement

Revision 2 closed with: *"Nothing in this RFC has been executed. No crate, manifest,
protocol file, dependency, version or source file was created, moved or modified while
producing it; the only repository changes are documents under `odd/tasks/`, `docs/rfc/`
and `docs/bible/decisions/`."* That was true of revision 2 and is kept here as the record
of what that revision was.

It is not true of the tree this revision describes. The six crates and the host exist
(`Cargo.toml`, `crates/*`, `apps/desktop/src-tauri`); the domain is pure and holds no
clock (`crates/architecture-domain/Cargo.toml`, `time.rs`); the IR owns identity
(`crates/architecture-ir/src/identity.rs`); the graph contract has two backends and one
shared suite (`graph/`, `tests/petgraph_equivalence.rs`); the four `.proto` files are the
contract and both languages are generated from them (`proto/architecture/v1/`,
`src/lib/grpc/generated/`); the server serves three services with its security model
(`crates/architecture-transport-grpc/`); the session bus and its adapter carry the
streaming protocol (`session_bus.rs`, `services/indexing.rs`); the configuration store
serves both scopes (`config.rs`, `ports.rs`); and the host starts the server, publishes
its endpoint behind two guards and drains on exit (`bootstrap.rs`).

What this document authorizes is exactly that: F1–F7, in the past, for the scope §13.5
states. F8 (the frontend client), F9 (retiring business IPC), F10 (the documentation
reconciliation), F11 (hardening) and F12 (final verification) have not been executed,
are not authorized here, and each still needs its own authorization. The findings §4
still marks open — H4, H5, H9, H10, H11, H15, H16 and H21 — are the work those
phases inherit.
