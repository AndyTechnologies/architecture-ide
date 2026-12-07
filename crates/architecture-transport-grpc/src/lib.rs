//! `architecture-transport-grpc` — the gRPC/gRPC-Web inbound adapter.
//!
//! Responsibility: the protobuf service implementations, the request/response
//! mapping between protobuf and the application layer, and the transport-level
//! error mapping to gRPC status codes.
//!
//! Permitted dependency direction: `architecture-application` and
//! `architecture-models` only. It must never depend on
//! `architecture-infrastructure` or `architecture-domain`, nor on `tauri`, on
//! `petgraph` or on a parser.
//!
//! F5 gave the crate its contract: the Protocol Buffers files under
//! `proto/architecture/v1/` are the single source of truth and [`generated`] is the
//! Rust compiled from them by `build.rs`. No service is implemented yet — the
//! message types and the service stubs are the whole surface F6 builds on.

#[allow(
    clippy::all,
    clippy::pedantic,
    reason = "generated code is not reviewed by hand; it is regenerated from the .proto files"
)]
pub mod generated;
