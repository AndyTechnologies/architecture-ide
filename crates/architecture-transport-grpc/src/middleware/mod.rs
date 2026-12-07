//! The transport's HTTP middleware layers.
//!
//! Four layers, each with a measurement behind it (see `server/mod.rs` for the
//! table). They are crate-internal: nothing outside `server::PreparedServer::serve`
//! composes them, and a public layer would be an extension point nobody asked for.
//!
//! `cors` is mandatory rather than optional. The F0.2 spike removed it and every
//! WebView fetch failed (`GRPC-WEB-COMPATIBILITY.md` §2 G-6), so it is not a
//! configurable feature here.

mod cors;
mod security;
mod status_mapping;
mod timeout;

pub(crate) use cors::cors_layer;
pub(crate) use security::SecurityLayer;
pub(crate) use status_mapping::StatusMappingLayer;
pub(crate) use timeout::RequestTimeoutLayer;
