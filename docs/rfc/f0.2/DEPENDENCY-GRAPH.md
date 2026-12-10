# F0.2 — Dependency graph: current edges versus target edges

- **Phase:** F0.2 (design review; documentation only)
- **Refactor baseline:** `main` = `origin/main` = `33bb4eb`, Phase 1 **merged**
- **Refactor branch:** `refactor/layered-grpc` (created from `33bb4eb`, in sync
  with `origin/main`)
- **Measurement identity:** Rust content is byte-identical to the old branch tip
  `59be556`, so every count and line number below applies to `33bb4eb` unchanged
- **Worktree:** tracked files clean; only the F0.2 documents are untracked
- **Related:** RFC-001 §3 and §6, `BASELINE-AUDIT.md`, ADR-031 (layered architecture)
- **Rule (D1):** compilation edges are a table. Request flow is a different
  document and is never drawn as an inverted arrow chain.

## 1. Current edges — measured, not assumed

Counts below are occurrences of `crate::<module>` in each file, measured on the
Rust content that is identical across old branch tip `59be556` and current `main`
`33bb4eb`.

| From | To | Occurrences | Notes |
| --- | --- | --- | --- |
| `application` | `domain` | 7 | `use crate::domain::{…}` at line 8 plus inline paths at 222, 223, 243, 253 |
| `application` | `error` | 13 | `AppError` used as the return type of every service |
| `application` | `infrastructure` | **8** | 28 (coordinator field type), 40 (`register_default_adapters`), 44 (`IndexingCoordinator::with_registry`), 68–69 (`WorkspaceDiscoveryService` + `GlobalConfig`), 245 / 259 / 263 (`ProjectConfig`) |
| `application` | `models` | 0 | application returns domain types today |
| `infrastructure` | `domain` | 11 | coordinator, sessions, snapshot, warnings |
| `infrastructure` | `error` | 32 | `AppError` used as the error type of every fallible helper |
| `infrastructure` | `tauri` | 2 | `tauri::ipc::Channel` in the dead `SessionManager` (field 1 753, parameter 1 772) |
| `infrastructure` | `infrastructure` | 7 | intra-crate sibling paths |
| `models` | `core` | 2 | `StatisticsSummaryDTO` derived from `core::Statistics` |
| `models` | `domain` | 8 | DTO conversions |
| `commands` | `application` | 14 | service calls |
| `commands` | `infrastructure` | 3 | global config commands at 120, 121, 128 bypass application |
| `commands` | `domain`, `models`, `error`, `core` | 3 / 4 / 1 / 2 | DTOs and ids |
| `commands` | `tauri` | 2 | `tauri::async_runtime`, `tauri::ipc::Channel` (import at line 8) |
| `domain` | any sibling module | **0** | verified by `grep -rn "use crate::\(infrastructure\|application\|models\|commands\|core\)" src/domain` → empty |
| `core` | `error` | 1 | |
| transport | — | **does not exist** | no `tonic`, no `.proto`, no server |

Two edges are worth naming explicitly because they contradict the layer story:

1. **`application → infrastructure` in eight places** makes application a
   concrete orchestrator over one storage/implementation set. It cannot be tested
   against a second backend, and `AppState::new()` (38–56) constructs
   infrastructure inside the application layer.
2. **`infrastructure → tauri` in two places** puts the desktop shell inside the
   core. Today it is only the dead `SessionManager`, but a dead edge still
   compiles and still pins the dependency.

A third edge is a smaller boundary break: `commands → infrastructure` in three
places means the IPC layer can reach past application to configuration.

## 2. Current request flow (separate concern, listed only for clarity)

Tauri command → `application::*_service` → `infrastructure::*` → domain types.
This is the *runtime* path. It is not the compilation table, and the refactor
changes both independently: the compilation table is fixed by crate manifests,
the runtime path by dependency injection.

## 3. Target edges

| Crate | May depend on | Must never depend on |
| --- | --- | --- |
| `architecture-ir` (`NEW`, 2026-12-06) | — (no workspace crate); third-party: `serde`, `blake3`, `hex`, `thiserror` | domain, models, application, infrastructure, transport, desktop, `tauri`, `petgraph`, `tonic`, `prost`, `rayon`, `ron`, any parser or rule engine |
| `architecture-domain` | — (no workspace crate). Third-party: `serde` with `derive` **only** (2026-12-06, DR-004) | infrastructure, application, models, transport, desktop, `tauri`, `petgraph`, `prost`, `tonic`, `rayon`, `ron`, and any third-party crate other than `serde` — `blake3`, `hex`, `chrono` and `serde_json` included |
| `architecture-models` | domain; third-party `serde_json` for the domain metadata conversion boundary (2026-12-06, DR-005) | infrastructure, application |
| `architecture-application` | domain, models (**the `models` half was removed on 2026-12-07, in F4 (`6763ee6`) — removal recorded below**) | infrastructure, transport, `tauri`, `petgraph`, `tonic`, `prost`, `rayon` |
| `architecture-infrastructure` | domain, application, **`architecture-ir`** (**added to this row on 2026-12-10; the permission is DR-004's, of 2026-12-06, and the edge was already declared and exercised when this note was written** — the row omitted it, and a row that omits a permission the code exercises misleads the reader who consults only this row: nothing in it says infrastructure may name the IR at all. Declared at `crates/architecture-infrastructure/Cargo.toml:19@sha256:a5197e85e5db00d4` and exercised by the coordinator's identity calls (`crates/architecture-infrastructure/src/indexing_coordinator.rs:17,93,180,575@sha256:f29e614b7340e40b`); the same permission is stated in RFC-002 §7.2 (`docs/rfc/RFC-002-canonical-ir.md:172@sha256:73493438c2d14783`) and the same edge in RFC-001 §6.2 (`docs/rfc/RFC-001-refactor-grpc.md:341@sha256:b1a919c0e671ccb1`). What infrastructure may do with the IR beyond deriving warning and snapshot identities is a different decision, RFC-002 §7.2's and not this row's, and it is left open here) | transport, `tauri` |
| `architecture-transport-grpc` | application, domain (**amended 2026-12-07, F6a; log entry L32; ratified 2026-12-08 by ADR-031 and ADR-032**; the row also carried `models` from F6 until 2026-12-09 — removal recorded below) | infrastructure, `tauri` |
| `apps/desktop` (host) | all five above, plus `architecture-ir` (six crates, 2026-12-06) | — (only crate allowed to depend on `tauri`) |

One crate this table does not carry, by decision of 2026-12-06: `architecture-ir`
(RFC-002 §7.2) is a leaf consumed by `architecture-models`,
`architecture-application` and `architecture-infrastructure`. `architecture-domain`
gains **no** edge to it (DR-001, option O2, answered NO), so the domain row above
stands verbatim: domain depends on no workspace crate. The manifest discovery and
interpretation port is `architecture-application::ports`, not a domain trait
(DR-002, option (a), superseding RFC-001 P1/S4 and ADR-031; log entry L7) — which
only reinforces the `application → infrastructure` row below, because
infrastructure implements those ports.

**Superseded in part on 2026-12-06 by DR-004** (RFC-002 §7.2 / §14.3; log entry
L8). The paragraph above is kept so the change is auditable: `architecture-ir`
**is** now a row of this table, and its permitted crates are the four the RFC-002
dependency budget already carried. The strict third-party rule for Domain was
decided the same day: `architecture-domain` may depend on no crate outside
itself, and the single exception is `serde` with `derive`, recorded because the
value objects need a stable canonical encoding and removing it would force every
consumer to reimplement that encoding. `blake3` (4 uses) and `hex` (22
occurrences, 12 `hex::` call sites) **migrate** from `architecture-domain` to
`architecture-ir` together with the identity module and its four derivation
functions; `chrono` (3 uses) is removed and replaced by `Timestamp(u64)` epoch
milliseconds supplied by the caller. Nothing is added to the workspace, so the
rule above that domain depends on no workspace crate is unchanged and now has a
third-party clause beside it.

**Superseded in part again on 2026-12-06 by DR-005** (RFC-002 §8.12 / §14.3; log
entry L9). The domain row keeps its wording and gains a consequence it could not
state before: `serde_json` is **0** uses inside `architecture-domain`, not a
forbidden crate it still imports at four places. Those four sites —
`node.rs:221` (`NodeAttributes.extra`), `session.rs:104` (`language_config`),
`warnings.rs:142` (`AnalysisWarning.context`) and `warnings.rs:237`
(`with_context`) — become the domain-owned `MetadataMap`: a
`BTreeMap<String, MetadataValue>` over a closed enum (`String`, `Int`, `Float`,
`Bool`, `List`, `Nested`, explicit `Null`), finite floats only, stamped with a
`METADATA_SCHEMA_VERSION`. The models row above therefore gains `serde_json`
explicitly: that row is the **conversion boundary** — `architecture-models`
translates `MetadataValue` to and from `serde_json::Value`, so the crate stays
in the graph exactly where a transfer vocabulary belongs and transport never
sees domain metadata directly. Consequences for the gates: command 9 now means
"`serde` is the only third-party entry, `serde_json` is not reachable from
domain at all", and `BTreeMap` is not an incidental choice — it is what makes
iteration order deterministic, which is the second half of the problem the
previous rule left open.

Why each forbidden edge is forbidden:

- **domain → anything in the workspace:** domain is the only crate that can be
  compiled without the desktop stack; every dependency added here is paid by every
  consumer, including the domain tests.
- **models → application/infrastructure:** models is a transfer vocabulary. If it
  depended on application, transport (which needs models) would inherit
  application's transitive graph, defeating D12.
- **application → infrastructure:** the whole point of P1 and F4; application sees
  ports and contracts only.
- **transport → infrastructure:** transport is an adapter; infrastructure is the
  engine behind the application ports, and reaching it would let the adapter select
  the implementation the application was supposed to abstract. This edge stays
  absolutely forbidden.
- **transport → domain:** **superseded on 2026-12-07** (F6a, log entry L32) and
  **ratified on 2026-12-08** by ADR-031 and ADR-032. The original wording is kept in
  the table above and the amendment below records why the edge is now permitted:
  application's public surface is domain typed, so a conversion from a protobuf
  message must name the domain value it produces. It is permitted for the public
  value types only; the prohibition on infrastructure stands.
- **any crate except `apps/desktop` → `tauri`:** the core must be usable without
  Tauri (F7 is a host, not a dependency).
- **infrastructure → transport:** dependency inversion is deliberate; the server
  calls application, never the reverse.

**Amendment of 2026-12-07 (F6a; log entry L32), ratified on 2026-12-08: the
transport → domain edge.**
The F6 slice implemented `WorkspaceService` end to end, and the conversion module
that turns a proto request into an application call had to name domain types:
`workspace_service::open_workspace` returns `architecture_domain::Workspace`, and
a `root_path` field becomes a `PathBuf` before it is passed. There is no way to
write that conversion without the domain vocabulary, and the alternative the RFC
considered — re-exporting domain types through `architecture-models` — was
rejected on purpose: it would hide a real dependency behind an import path, which
is the opposite of what these gates are for. The edge is therefore recorded rather
than hidden:

| From | To | Why | Verified |
| --- | --- | --- | --- |
| `architecture-transport-grpc` | `architecture-domain` | the application boundary is domain typed; conversion names `Workspace`, `WorkspaceId`, `ProjectId`, `IgnoreConfig`, `Timestamp` | `cargo tree -p architecture-transport-grpc --depth 1 -e normal` lists `architecture-domain` (command 2) |

**Ratified on 2026-12-08** by `docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md`
(the crate table row and the closed row 3 of its measured amendments, dated
2026-12-08) and
`docs/bible/decisions/ADR-032-grpc-transport-and-protocol-buffers.md` (the dated
Amendment after decision 2 and the closed row 1 of its measured amendments): the
owner decided that **the row changes and the edge stays**. The reason recorded there
is the one above — application's public surface is domain typed, so a transport that
converts protobuf into `Workspace`, `WorkspaceId`, `ProjectRef` and `Timestamp` must
name them (`crates/architecture-transport-grpc/src/conversion/mod.rs:12-14,36@sha256:a2c1613110e5277b`). The
edge was forbidden to stop the transport reaching into domain **internals**; naming
the domain's public value types is not reaching into its internals, it is consuming
the contract those types are made of. The only alternative, re-exporting them
through `architecture-models`, would make the crate graph claim `models` owns a
vocabulary it merely forwards and would hide a dependency instead of declaring it: a
declared edge the gate can check is better than a forwarded type that it cannot. The
measurements above are unchanged; the edge no longer awaits ratification.

The prohibition that does **not** change: `architecture-transport-grpc` must never
depend on `architecture-infrastructure`, on `tauri`, on `petgraph`, on a parser or
on `ron`, and it must not read a repository, a file or a clock. A transport that
can reach the engine is a transport that can bypass the use case it is supposed to
call.

**Amendment of 2026-12-09 (issue #40, Q1): the `transport → models` edge is
removed.** The row above carried `architecture-models` from F6 onwards; the
2026-12-07 measurement is kept as the record of what the manifest then declared.
The edge was never exercised: `grep -rn 'architecture_models'
crates/architecture-transport-grpc/src/` finds no `use`, and the wider
`grep -rnE 'architecture[-_]models' crates/architecture-transport-grpc/` finds only
prose — the underscore spelling is the only one Rust code can use, and the hyphen
spelling is what a document writes when it names the package. The conversion goes
protobuf → domain directly, and the DTOs are the vocabulary of the consumer the host
serves, so the crate graph now says what the code does instead of carrying a footnote
about an edge nothing uses:

| From | To | Why | Verified |
| --- | --- | --- | --- |
| `architecture-transport-grpc` | `architecture-models` | **Removed 2026-12-09 (issue #40, Q1).** Declared since F6 with no code consumer; the DTOs belong to the consumer-facing layer, not to this crate | `crates/architecture-transport-grpc/Cargo.toml` names `architecture-application` and `architecture-domain` only, and command 2 no longer lists `architecture-models` |

The `application` and `domain` edges are unchanged, and so is every prohibition in
the paragraph above.

**Amendment of 2026-12-10 (F4, `6763ee6`): the `application → models` edge is
removed.** The row above carried `architecture-models`; the dependency list it
states is kept as the record of what this table declared. The edge never had a
consumer, and the commit that removed it records the measurement: no
`architecture_models` and no `models::` anywhere in the crate, tests included, and
the crate has no `tests` directory — so the declaration was F4 residue. The manifest
is the authority — `crates/architecture-application/Cargo.toml` declares
`architecture-domain` alone — and the removal is recorded here rather than by
rewriting the row:

| From | To | Why | Verified |
| --- | --- | --- | --- |
| `architecture-application` | `architecture-models` | **Removed 2026-12-07 (F4, `6763ee6`).** Declared with no code consumer; the DTOs are the vocabulary of the consumer-facing layer, not of the use cases | `crates/architecture-application/Cargo.toml` declares `architecture-domain` alone, and `cargo tree -p architecture-application --depth 1 -e normal` lists no `architecture-models` |

The `domain` edge on this row is unchanged, and so is every prohibition in it.

## 4. Verification commands

Run in the order below; each has an expected empty/absence result.

| # | Command | Expected |
| --- | --- | --- |
| 1 | `cargo tree -p architecture-application --depth 1 -e normal` | does **not** list `architecture-infrastructure` |
| 2 | `cargo tree -p architecture-transport-grpc --depth 1 -e normal` | lists `architecture-application` and `architecture-domain` (the 2026-12-07 amendment, L32, ratified on 2026-12-08 by ADR-031 and ADR-032); does **not** list `architecture-models` (edge removed 2026-12-09, issue #40/Q1), `architecture-infrastructure`, `tauri`, `petgraph` or `ron` |
| 3 | `cargo tree -p architecture-domain -i tauri` | empty output |
| 4 | `grep -rn architecture_infrastructure crates/architecture-application` | no matches |
| 5 | `grep -rn "use super::\*" crates/architecture-infrastructure/src` | no matches (F1 gate) |
| 6 | `grep -rn "NodeIndex\|EdgeIndex" crates --include=*.rs` | matches only under `architecture-infrastructure` |
| 7 | `grep -rn "#\[tauri::command\]" crates apps` | no business command after F9 (only host plumbing) |
| 8 | `git diff --exit-code -- proto` after codegen | generated protobuf up to date |
| 9 | `cargo tree -p architecture-domain --depth 1 -e normal` | lists `serde` and no other third-party crate and no workspace crate (DR-004, 2026-12-06) |
| 10 | `cargo tree -p architecture-ir --depth 1 -e normal` | lists no more than `serde`, `blake3`, `hex`, `thiserror`; no workspace crate |

Command 1 is the single most important gate: it is the edge that is broken today
(eight call sites) and it can only pass when application owns ports and receives
implementations by injection.

## 5. Where each current edge lands in the target

| Current edge | Target destination | Phase |
| --- | --- | --- |
| `application → infrastructure` (8) | application depends on ports it defines; infrastructure implements them | F4 |
| `infrastructure → tauri` (2) | deleted with the dead `SessionManager` | F1.5 |
| `commands → infrastructure` (3) | config calls routed through application | F6/F9 |
| `commands → application` (14) | gRPC services calling application; the command layer shrinks to host plumbing | F6→F9 |
| `application → error` (13) | `ApplicationError` in application; `AppError` disappears | F1/F2 |
| `infrastructure → error` (32) | `InfrastructureError` in infrastructure | F1 |
| `models → core` (2) | `core` and `StatisticsSummaryDTO` stay in `apps/desktop` until F9 deletes them with `StatisticsDemo` (consequence of D3) | F1 / F9 — **done 2026-12-11 (`9445c73`, `94b27a8`, PR #105):** both are deleted, together with the host's `commands/mod.rs`, `core/mod.rs` and `legacy_statistics.rs`, so this edge has no target destination to land in |
| `models → domain` (8) | unchanged: the one allowed models edge | — |
| `infrastructure → domain` (11) | unchanged: infrastructure implements domain contracts | — |
| `core → error` (1) | moves with `core` to `apps/desktop` | F1 |

The `models → core` row is the only current edge the target table cannot express,
because `core` is a 146-line statistics scaffold with no home in the target
architecture. It is not re-homed by invention: D3 already deletes
`StatisticsDemo` and the command in F9, so `core` and its DTO live in the host
crate until they are removed.

**Corrected 2026-12-11 (`9445c73`, `94b27a8`, PR #105):** `StatisticsDemo` is deleted,
and `src/lib/tauri/commands.ts` — the frontend's only `invoke` — with it, together with the
host's `commands/mod.rs`, `core/mod.rs` and `legacy_statistics.rs`; on `8013ccf`,
`grep -rn "calculate_statistics" src/ apps/` prints nothing, so "until they are removed"
above is now "removed". The row and the paragraph above are kept as the plan that was
executed, not rewritten as though the edge had been re-homed.

## 6. What is deliberately not enforced yet

- No root `Cargo.toml`, no `crates/`, no `apps/`, no `proto/`, no
  `rust-toolchain.toml` and no CI exist at the refactor baseline `33bb4eb`, so
  **none** of the commands in §4 can pass today. They are gates for F1 and later,
  not claims about the present.
- `petgraph` is forbidden in domain and application but allowed in infrastructure.
  The Graph-versus-StableGraph choice is decided in F0.2
  (`PETGRAPH-EVALUATION.md`) and implemented in F3; no dependency is added now.
- `rayon` is forbidden in application even though application owns `TaskExecutor`:
  the port is an application abstraction, the pooled implementation is
  infrastructure. That is what removes the static global pool (H5).

## 7. Discrepancy note

The user constraint says "Infrastructure implements Domain contracts and therefore
depends on Domain". P1 adds that infrastructure also implements application-owned
technical ports and therefore depends on application. Both are recorded; the
target table shows `infrastructure → {domain, application}` and domain's "no
workspace dependency" row keeps the constraint satisfiable. No number from the
brief is contradicted.
