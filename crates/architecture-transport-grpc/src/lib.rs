//! `architecture-transport-grpc` — the gRPC/gRPC-Web inbound adapter.
//!
//! Responsibility: the reusable server (bind, security, limits, shutdown), the
//! protobuf service implementations, the request/response mapping between protobuf
//! and the application layer, and the transport-level error mapping to gRPC status
//! codes.
//!
//! Permitted dependency direction: `architecture-application` and — since F6, as a
//! recorded amendment — the domain vocabulary the application's public surface is
//! typed with (log entry L32, `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3). The
//! `architecture-models` edge this crate declared from F6 was **removed on
//! 2026-12-09** (issue #40, Q1): no code under `src/` ever *used* the crate, which is
//! narrower than naming it — this same comment named `architecture-models` before the
//! removal, and prose is not a use. What proves the use claim is the decisive anchor:
//! `grep -rnE "use +architecture[-_]models|architecture[-_]models *::"` over this
//! crate returns nothing. The DTOs are the vocabulary of the host that consumes the
//! wire, not of this crate. It must never depend on `architecture-infrastructure` or
//! on `tauri`, nor on `petgraph` or a parser.
//!
//! # What F6 delivers
//!
//! | Module | Contents |
//! | --- | --- |
//! | [`server`] | [`server::ServerSettings`], [`server::GrpcServer::prepare`], [`server::PreparedServer::serve`], [`server::ShutdownHandle`], [`server::ServerToken`] |
//! | [`generated`] | the messages and service stubs compiled from `proto/architecture/v1/` |
//! | [`services`] | [`services::workspace`] (`WorkspaceService`), [`services::indexing`] (`IndexingService`, including the one server stream) and [`services::config`] (`ConfigService`, one RPC pair over two scopes) |
//! | [`conversion`] | protobuf ↔ application values, the configuration scope dispatch, the streaming envelope projection, and the transport-level validators |
//! | [`error_mapping`] | the one place a `tonic::Status` is built, with its `error-code` metadata |
//!
//! # The whole path, proved on a real listener
//!
//! The integration tests start the server on an ephemeral loopback port and connect
//! a real tonic client. They cover the three `WorkspaceService` RPCs, the five
//! unary `IndexingService` RPCs and the two `ConfigService` RPCs over both scopes
//! round-tripping against in-process fakes (including the cross-scope rule that one
//! scope's update leaves the other untouched), a
//! `WatchIndexingSession` stream carrying an opening snapshot, its deltas and its
//! terminal, its two rejections arriving before any message, a reconnect resuming
//! without duplicating, two concurrent watchers, a client that disconnects without
//! cancelling the run, a lagged close ending in `RESOURCE_EXHAUSTED`, a missing and a
//! wrong token (`UNAUTHENTICATED`), a foreign `Origin` and a foreign `Host`
//! (`PERMISSION_DENIED`), gRPC-Web over HTTP/1.1 including its preflight on the same
//! listener as native HTTP/2, the message-size cap mapped to `RESOURCE_EXHAUSTED`, and
//! a shutdown that releases the port, invalidates the token and leaves no task behind.
//!
//! # What it does not deliver, on purpose
//!
//! * No configuration logic of its own: `ConfigService` validates the scope and the
//!   oneof, then calls one of two use cases. Where a document is stored, and what a
//!   missing one means, is the adapter's and the domain's.
//! * No streaming protocol of its own: `WatchIndexingSession` adapts the application's
//!   watch port onto the wire and owns no sequence, no replay, no buffer and no lag
//!   policy. Those live behind the port, where the state is.
//! * No health service: nothing in this workspace consumes one, and an unused
//!   endpoint is the abstraction the project forbids (`S12`, RFC-001 §2).
//! * No runtime and no signal handling: the host supplies both, which is what lets a
//!   future web host run this crate without a desktop shell.

// The generated code is included verbatim and is not reviewed by hand.
#[allow(
    clippy::all,
    clippy::pedantic,
    reason = "generated code is not reviewed by hand; it is regenerated from the .proto files"
)]
pub mod generated;

pub mod conversion;
pub mod error_mapping;
pub mod server;
pub mod services;

pub use services::graph::GraphService;

mod middleware;
