//! `architecture-transport-grpc` — the gRPC/gRPC-Web inbound adapter.
//!
//! Responsibility: the reusable server (bind, security, limits, shutdown), the
//! protobuf service implementations, the request/response mapping between protobuf
//! and the application layer, and the transport-level error mapping to gRPC status
//! codes.
//!
//! Permitted dependency direction: `architecture-application`,
//! `architecture-models` and — since F6, as a recorded amendment — the domain
//! vocabulary the application's public surface is typed with (log entry L32,
//! `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3). It must never depend on
//! `architecture-infrastructure` or on `tauri`, nor on `petgraph` or a parser.
//!
//! # What F6a delivers
//!
//! | Module | Contents |
//! | --- | --- |
//! | [`server`] | [`server::ServerSettings`], [`server::GrpcServer::prepare`], [`server::PreparedServer::serve`], [`server::ShutdownHandle`], [`server::ServerToken`] |
//! | [`generated`] | the messages and service stubs compiled from `proto/architecture/v1/` |
//! | [`services`] | [`services::workspace`], the `WorkspaceService` implementation |
//! | [`conversion`] | protobuf ↔ application values, and the transport-level validators |
//! | [`error_mapping`] | the one place a `tonic::Status` is built, with its `error-code` metadata |
//!
//! # The whole path, proved on a real listener
//!
//! The integration tests start the server on an ephemeral loopback port and connect
//! a real tonic client. They cover the three `WorkspaceService` RPCs round-tripping
//! against in-process fakes, a missing and a wrong token (`UNAUTHENTICATED`), a
//! foreign `Origin` and a foreign `Host` (`PERMISSION_DENIED`), gRPC-Web over
//! HTTP/1.1 including its preflight on the same listener as native HTTP/2, the
//! message-size cap mapped to `RESOURCE_EXHAUSTED`, and a shutdown that releases the
//! port, invalidates the token and leaves no task behind.
//!
//! # What it does not deliver, on purpose
//!
//! * No `IndexingService`, no `WatchIndexingSession` and no `ConfigService`: F6b and
//!   F6c. The proto already declares them; a server that answers `UNIMPLEMENTED` for
//!   them is honest, and their registration is one call away.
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

mod middleware;
