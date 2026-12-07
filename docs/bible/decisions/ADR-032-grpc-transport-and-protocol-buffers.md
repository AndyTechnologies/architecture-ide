# ADR-032 — gRPC transport and Protocol Buffers

- **Status:** Proposed
- **Date:** 2026-12-06
- **Decision owners:** architecture-ide maintainers
- **Related docs:** `docs/rfc/RFC-001-refactor-grpc.md`,
  `docs/rfc/f0.2/STREAMING-PROTOCOL.md`, `docs/rfc/f0.2/ERROR-BOUNDARIES.md`,
  `docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md`,
  `docs/bible/decisions/ADR-033-grpc-web-for-the-tauri-webview.md`

## Context

Business operations are reachable only through Tauri commands: 13 commands,
registered in `lib.rs:31`, with `tauri::ipc::Channel` used for progress (import at
`commands/mod.rs:8`, fields at `infrastructure/mod.rs:1753` and `:1772`). The
frontend has exactly one `invoke` (`src/lib/tauri/commands.ts:31-34`) and zero
`listen`, so streaming is unexercised end to end. This binds every use case to the
desktop shell: no non-Tauri consumer can exist, no end-to-end transport test is
possible, and the business surface cannot be versioned independently.

## Decision

1. gRPC over Protocol Buffers is the business transport. Tauri IPC is reduced to
   host plumbing during a deprecation window and business IPC is retired in F9.
2. `architecture-transport-grpc` depends on **application and models only**, never
   on infrastructure or domain. Application therefore returns `models` types at its
   boundary, and models exposes a sanitised `ErrorDto`.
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
- Level C: no transport→infrastructure/domain edge; generated protobuf up to date;
  no business Tauri command or `invoke` after F9.
- The compatibility matrix must show a recorded source for each version before F5
  starts; `GRPC-WEB-COMPATIBILITY.md` §4 is that matrix, and the versions quoted
  above are its observed rows, not a pin.

## Follow-up

- F5 adds `proto/architecture/v1/*.proto` and codegen; F6 implements the server for
  Workspace, Config and Indexing plus security; F9 retires business IPC and deletes
  `StatisticsDemo`.
- `GraphService` is revisited after F4.
