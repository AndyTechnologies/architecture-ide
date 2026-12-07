//! The protobuf service implementations.
//!
//! One module per `.proto` service. F6a implements [`workspace`]; F6b adds
//! [`indexing`], which is the five lifecycle/observation RPCs plus the one server
//! stream. `ConfigService` is F6c and is deliberately absent rather than stubbed — a
//! stub service would be a wire contract with no behaviour behind it.
//!
//! Each implementation is a thin adapter: receive the generated message, validate the
//! transport-level fields, convert to what `architecture-application` names, call the
//! use case, convert the answer back and map the failure. No service here touches a
//! repository, a file or an adapter.

pub mod indexing;
pub mod workspace;
