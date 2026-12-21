//! The protobuf service implementations.
//!
//! One module per `.proto` service: [`workspace`] (F6a), [`indexing`] (F6b, the five
//! lifecycle/observation RPCs plus the one server stream) and [`config`] (F6c, the two
//! RPCs that serve both configuration scopes).
//!
//! Each implementation is a thin adapter: receive the generated message, validate the
//! transport-level fields, convert to what `architecture-application` names, call the
//! use case, convert the answer back and map the failure. No service here touches a
//! repository, a file or an adapter.

pub mod config;
pub mod graph;
pub mod indexing;
pub mod workspace;
