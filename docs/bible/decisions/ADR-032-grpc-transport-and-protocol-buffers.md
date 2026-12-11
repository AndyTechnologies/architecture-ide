# ADR-032 — gRPC transport and Protocol Buffers

- **Status:** Accepted with amendments (2026-12-08)
- **Date:** 2026-12-06
- **Accepted:** 2026-12-08 — implemented in `main` across F5 (the `.proto` contract and
  both code generations), F6 (the server, its security and the three services) and F7
  (the host that starts it). Measured: `grep -n "^service " proto/architecture/v1/*.proto`
  prints exactly `ConfigService`, `IndexingService` and `WorkspaceService`, so no
  `GraphService` and no statistics service exist; the error discriminator is
  `ERROR_CODE_METADATA_KEY = "error-code"`
  (`crates/architecture-transport-grpc/src/error_mapping.rs:29@sha256:eb5bcf2a5e9f6fff`). The amendments are the
  rows of "Amendments measured on 2026-12-08" below.
- **Decision owners:** architecture-ide maintainers
- **Related docs:** `docs/rfc/RFC-001-refactor-grpc.md`,
  `docs/rfc/f0.2/STREAMING-PROTOCOL.md`, `docs/rfc/f0.2/ERROR-BOUNDARIES.md`,
  `docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md`,
  `docs/bible/decisions/ADR-033-grpc-web-for-the-tauri-webview.md`

## Context

Business operations are reachable only through Tauri commands: 13 commands,
registered in `lib.rs:31`, with `tauri::ipc::Channel` used for progress (import at
`commands/mod.rs:8`, fields at `infrastructure/mod.rs:1753` and `:1772`). The
frontend has exactly one `invoke` (`src/lib/tauri/commands.ts`) and zero
`listen`, so streaming is unexercised end to end. This binds every use case to the
desktop shell: no non-Tauri consumer can exist, no end-to-end transport test is
possible, and the business surface cannot be versioned independently.

**Corrected 2026-12-11.** This paragraph records the tree as it stood on 2026-12-06, not the
tree of today, and the file it cites is gone: F9 deleted `src/lib/tauri/commands.ts` with the
statistics demo (`9445c73`) and the thirteen command adapters with the host's registration
(`94b27a8`). What exists now is one gRPC-Web client, the only place in `src/` that dials the
engine (`src/lib/grpc/client.ts:2@sha256:42fe4ff51b3df17e`), and a host that declares no business command
(`apps/desktop/src-tauri/src/lib.rs:7-11@sha256:9cd65047a5adf20f`). The sentence is left as written because an accepted
ADR is not rewritten; the measurement it carried is preserved beside it.

## Decision

1. gRPC over Protocol Buffers is the business transport. Tauri IPC is reduced to
   host plumbing during a deprecation window and business IPC is retired in F9.
2. `architecture-transport-grpc` depends on **application and models only**, never
   on infrastructure or domain. Application therefore returns `models` types at its
   boundary, and models exposes a sanitised `ErrorDto`.

   **Amendment 2026-12-08.** The transport may also name `architecture-domain`
   **public value types**. Application's public surface is domain typed — its ports
   take and return `Workspace`, `WorkspaceId`, `ProjectRef` and `Timestamp` — so a
   transport that converts protobuf into that surface must name those types, which is
   what `crates/architecture-transport-grpc/src/conversion/mod.rs:12-14,36@sha256:a2c1613110e5277b` does. The
   edge was forbidden to stop the transport reaching into domain **internals**;
   naming the domain's public value types is not reaching into its internals, it is
   consuming the contract those types are made of. The only alternative was to
   re-export them through `architecture-models`, which would make the crate graph
   claim `models` owns a vocabulary it merely forwards and would hide a dependency
   instead of declaring it; a declared edge that the gate can check is better than a
   forwarded type that it cannot. Decision 2 is kept as written above and the
   infrastructure prohibition stands unchanged.

   **Amendment 2026-12-10.** The `models` half of decision 2 is withdrawn, and
   decision 2 is kept as written above. `architecture-transport-grpc` no longer
   depends on `architecture-models`: the edge was removed on 2026-12-09 (issue #40,
   Q1, `e9f7408`) because no file under `crates/architecture-transport-grpc/src/`
   ever named it and the conversion goes protobuf → domain directly, so the DTOs are
   the vocabulary of the consumer the host serves rather than this crate's. The
   manifest declares `architecture-application` and `architecture-domain`
   (`crates/architecture-transport-grpc/Cargo.toml:7,20@sha256:50752173763a3692`), and
   `cargo tree -p architecture-transport-grpc --depth 1 -e normal` lists those two
   only. The same removal reached the sentence that follows the edge list:
   "Application therefore returns `models` types at its boundary" is no longer how
   that boundary works — F4's `models` edge was dropped on 2026-12-07 in `6763ee6`,
   so `crates/architecture-application/Cargo.toml:7@sha256:2993baf3a6d385fe` declares `architecture-domain`
   alone and application returns domain value types, which ADR-031's Consequences
   records since 2026-12-08
   (`docs/bible/decisions/ADR-031-layered-architecture-and-core-isolation.md`).
   `architecture-models` stays the host's DTO vocabulary and the `ErrorDto`
   correction in the table below stands unchanged; the infrastructure and `tauri`
   prohibitions stand unchanged too.
3. Services: `WorkspaceService` (`OpenWorkspace`, `CloseWorkspace`,
   `ListWorkspaces`), `ConfigService` (`GetGlobalConfig`, `SaveGlobalConfig`,
   `GetProjectConfig`, `SaveProjectConfig`), `IndexingService` (`StartIndexing`,
   `GetIndexingSession`, `ListIndexingSessions`, `CancelIndexing`, `RetryIndexing`,
   `WatchIndexingSession`).
4. `WatchIndexingSession` is **server streaming only**. Client-streaming and
   bidirectional streaming are not a requirement.
5. `GraphService` is **not** part of F6. It is gated on a stable F2/F3 contract and
   real F4 use cases, because `application/mod.rs:179-207` is a stub with no
   behaviour to migrate.
6. `calculate_statistics` gets **no** service. It is scaffolding, it stays a Tauri
   command until F9, then is deleted with `StatisticsDemo` and its 26 frontend
   tests.
7. Errors map to `tonic::Status` plus an ASCII `error-code` metadata entry; the
   metadata code is the stable discriminator.
8. No crate version is chosen in this ADR. A verified compatibility matrix
   (`tonic`, `tonic-prost`, `tonic-prost-build`, `tonic-web`, `prost`, `protoc`,
   the TypeScript gRPC-Web generator, MSRV) with a source per row is required first.

### Versions observed in the F0.2 spike — observations, not decisions

The version matrix is authoritative in `docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md`
§4, which records a source per row. This ADR only records **what the spike
executed**, so that the numbers are traceable without making them a choice:

| Component | Observed in spike | Marked |
| --- | --- | --- |
| `tonic`, `tonic-prost`, `tonic-prost-build`, `tonic-web` | 0.14.9 | observed-in-spike |
| `prost`, `prost-build` | 0.14.6 | observed-in-spike |
| `protoc` | libprotoc 36.1 (system `protoc` on `PATH`) | observed-in-spike |
| TypeScript generator / runtime client | `ts-proto` 2.23.13 / `nice-grpc-web` 3.3.13 | observed-in-spike |
| MSRV of the observed set / toolchain used | 1.88 / rustc 1.98.0 | observed-in-spike |
| WebKitGTK engine used for the real-WebView run | 2.54.4 (standalone GTK window under `Xvfb`) | observed-in-spike |

These are the versions selected outside this repository by the spike's own
`Cargo.lock` and `npm ls`; **none of them is pinned in the product manifest**, and
`src-tauri/Cargo.toml` still declares no transport dependency. The spike also
showed that one listener needs no version-specific workaround, so nothing here
constrains the later choice beyond the `accept_http1` + CORS flags in ADR-033.

## Amendments measured on 2026-12-08

Each row states what this ADR decided, what was built, and what is owed. The decision
text above is left exactly as written; a row marked **open discrepancy** is not resolved
here.

| # | Decision in this ADR | Built | Evidence | Owed |
| --- | --- | --- | --- | --- |
| 1 | Decision 2: the transport depends on **application and models only**, never on infrastructure or domain | The crate names `architecture-domain` | `crates/architecture-transport-grpc/Cargo.toml:16@sha256:2df2cdbfcd4af2b7`; `cargo tree -p architecture-transport-grpc --depth 1 -e normal` lists `architecture-domain` and neither `architecture-infrastructure` nor `tauri` | **Closed 2026-12-08.** Decision 2 is amended above rather than rewritten: the transport may also name `architecture-domain` public value types because application's public surface is domain typed, so conversion must name `Workspace`, `WorkspaceId`, `ProjectRef` and `Timestamp` (`crates/architecture-transport-grpc/src/conversion/mod.rs:12-14,36@sha256:a2c1613110e5277b`); the prohibition was aimed at domain internals, a declared edge the gate can check beats a type forwarded through `architecture-models`, and the infrastructure and `tauri` prohibitions stand. **Amended 2026-12-10:** the `models` half of the same sentence is a target that changed, not a prohibition that moved — `architecture-models` was removed from this crate's manifest on 2026-12-09 (issue #40, Q1, `e9f7408`) because no file under `src/` named it, and `crates/architecture-transport-grpc/Cargo.toml:7,20@sha256:50752173763a3692` now declares `architecture-application` and `architecture-domain`. This row's "Decision in this ADR" cell keeps decision 2's original wording; decision 2 itself is amended above |
| 2 | Decision 2: "models exposes a sanitised `ErrorDto`" | No such type; the sanitisation lives in the transport | `grep -rn "ErrorDto" crates/architecture-models/src` prints nothing; `crates/architecture-transport-grpc/src/error_mapping.rs:12-17,38-47` (constant messages, allowlisted codes) and `:225` (the table test) | Amendment: sanitisation is implemented at the transport boundary, not as a models DTO |
| 3 | Decision 3: `ConfigService` with four RPCs — `GetGlobalConfig`, `SaveGlobalConfig`, `GetProjectConfig`, `SaveProjectConfig` | Two RPCs, `GetConfig` and `UpdateConfig`, with the scope in the request | `proto/architecture/v1/config.proto:100,104@sha256:7f430c8b87f7c15a` and its header (`:3-9`): `ConfigScope` selects global or project, so a new scope is an enum value, not an RPC | Amendment (F6c): the four operations collapse to two plus a `ConfigTarget`; `WorkspaceService` and `IndexingService` match decision 3 method for method (`workspace.proto:29,38,46`; `indexing.proto:29,34,37,44,50,56`) |
| 4 | Decision 4: `WatchIndexingSession` is **server streaming only** | Server streaming only | `proto/architecture/v1/indexing.proto:56@sha256:aa17599c94fda663` `returns (stream IndexingEvent)`; no client-streaming or bidirectional RPC exists anywhere in `proto/` | Confirmed, no action |
| 5 | Decisions 5 and 6: `GraphService` is not in F6 and `calculate_statistics` gets no service | Both hold | `grep -n "^service " proto/architecture/v1/*.proto` names three services; `calculate_statistics` was still a Tauri command at `apps/desktop/src-tauri/src/commands/mod.rs` when this row was measured | Confirmed, no action — **re-measured 2026-12-11:** no statistics service was ever published and none exists, so the first half stands; the second half describes 2026-12-08, because F9 deleted `calculate_statistics` with the whole command layer (`94b27a8`) and `grep -rn "#\[tauri::command\]" apps/desktop/src-tauri/src` now prints nothing |
| 6 | Decision 1: "business IPC is retired in F9", and decision 6: `calculate_statistics` "stays a Tauri command until F9, then is deleted" | Still before F9: thirteen commands remain registered | `grep -c "#\[tauri::command\]" apps/desktop/src-tauri/src/commands/mod.rs` → 13 when this row was measured; `generate_handler!` was in `apps/desktop/src-tauri/src/lib.rs`, and F9's deletion took that line with it | Scheduled, not contradicted: F8/F9 are explicitly not authorized by RFC-001 (`docs/rfc/RFC-001-refactor-grpc.md` §1, §13) — **closed 2026-12-11:** F9 ran (`9445c73`, `94b27a8`), the host declares no business command and says so at `apps/desktop/src-tauri/src/lib.rs:7-11@sha256:9cd65047a5adf20f`, and the build-failing gate decision 1 promised is `odd/tasks/retire-business-ipc.md` T4, which has not landed, so the retirement holds by deletion today and not yet by a gate |
| 7 | Decision 8 and the spike note: "No crate version is chosen in this ADR" and "`src-tauri/Cargo.toml` still declares no transport dependency" | The versions are chosen and pinned in the workspace manifest, and the host depends on the transport | Root `Cargo.toml` `[workspace.dependencies]`: `tonic = "0.14.9"`, `tonic-prost = "0.14.9"`, `tonic-web = "0.14.9"`, `prost = "0.14.6"`; `apps/desktop/src-tauri/Cargo.toml` names `architecture-transport-grpc` | Amendment: F5 made the choice and the pin lives in the manifest, so this ADR still records no version — as decision 8 requires. The "still declares no transport dependency" sentence described the F0.2 baseline and is now false |

## Alternatives considered

- **Keep Tauri IPC as the only transport.** Rejected: it cannot serve a second
  consumer, cannot be tested without a Tauri runtime, cannot version the business
  API, and forces every layer to live beside the shell.
- **JSON-RPC or REST over HTTP/1.1.** Rejected: both would still require a
  hand-written streaming protocol, error-code convention and codegen pipeline,
  i.e. the same work with fewer guarantees; Protocol Buffers also gives a
  schema-checked contract and generated clients.
- **GraphQL.** Rejected: subscriptions add a second streaming model, the schema
  would not express the graph batch/mutation semantics naturally, and it is heavier
  than the contract needs.
- **A `StatisticsService` RPC.** Rejected (D3): it would migrate a demo, not a use
  case, and would put scaffolding on the product surface.
- **Include `GraphService` in F6.** Rejected: there is nothing behind it.
- **Client-streaming ingestion.** Rejected as a requirement: bulk ingestion is a
  server-side concern (`replace_with`), and requiring client streams would
  constrain the WebView path unnecessarily.
- **Keep Tauri channels as the streaming API.** Rejected: it is the mechanism that
  cannot be exercised today (zero `listen` call sites) and it is not available to
  any non-Tauri consumer.

## Consequences

- A dual-channel window exists: the 13 Tauri commands are deprecated during F5–F8;
  F9 adds a build-failing gate. Two business RPC channels never ship together.
  **Corrected 2026-12-11:** the window is closed, so the present tense above is history. F9
  deleted the thirteen commands (`94b27a8`) and the frontend's only `invoke` went with the demo
  (`9445c73`); the build-failing gate F9 promised is `odd/tasks/retire-business-ipc.md` T4 and has
  not landed, so the second channel is gone by deletion today and the invariant is not yet
  enforced by a gate.
- Protobuf generation becomes a build step with a staleness gate in CI.
- **`protoc` is an external build requirement of that step.** `prost-build` shells
  out to `protoc` from `PROTOC` or `PATH` and the build fails when it is absent
  (`Could not find protoc`); packaging and CI must install `protobuf-compiler`
  (or set `PROTOC`). No vendored-`protoc` path was evaluated, so that route is
  NOT VERIFIED (`GRPC-WEB-COMPATIBILITY.md` §6).
- Application must be refactored (F4) before transport can be thin, because it
  currently returns domain types and calls infrastructure directly.
- Version selection becomes a blocking prerequisite with recorded evidence.
- The streaming semantics are fixed by `STREAMING-PROTOCOL.md`, so transport
  correctness is testable without Tauri.

## Verification

- Level B: transport against the real application for every RPC; error mapping
  table test; streaming tests ST-1…ST-10 of `STREAMING-PROTOCOL.md`.
- Level C: no transport→infrastructure edge and no `tauri` in the transport, and no
  transport→domain edge beyond the public value types decision 2's amendment permits;
  generated protobuf up to date; no business Tauri command or `invoke` after F9.
- The compatibility matrix must show a recorded source for each version before F5
  starts; `GRPC-WEB-COMPATIBILITY.md` §4 is that matrix, and the versions quoted
  above are its observed rows, not a pin.

## Follow-up

- F5 added `proto/architecture/v1/*.proto` and codegen, F6 implemented the server for
  Workspace, Config and Indexing plus security, and F7 started it from the host. F9 —
  retiring business IPC — has not run.
- `GraphService` is revisited after F4; F4 has landed and no `GraphService` exists, so it
  is still deferred rather than merely unbuilt.
