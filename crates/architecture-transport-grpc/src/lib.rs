//! `architecture-transport-grpc` — the gRPC/gRPC-Web inbound adapter.
//!
//! Responsibility: the protobuf service implementations, the request/response
//! mapping between protobuf and the application layer, and the transport-level
//! error mapping to gRPC status codes.
//!
//! Permitted dependency direction: `architecture-application` and
//! `architecture-models` only. It must never depend on
//! `architecture-infrastructure` or `architecture-domain`, nor on `tauri`.
