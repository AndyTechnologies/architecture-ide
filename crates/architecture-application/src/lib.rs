//! `architecture-application` — the use-case layer over the domain contracts.
//!
//! Responsibility: the application services and their technical ports. It
//! orchestrates domain values through injected ports and owns no concrete
//! adapter, no framework and no transport encoding.
//!
//! Dependency direction (S1): `architecture-domain`, plus the IR edge RFC-002 §7.2
//! grants this crate for the IR → `ArchitectureGraph` assembler and, since RFC-003
//! §7.2, for the fact vocabulary the `ports::LanguageFrontend` seam returns. It must
//! never depend on `architecture-transport-grpc`, nor on `tauri`, `petgraph`, `tonic`,
//! `prost`, `rayon` or any parser, and since F4 it no longer depends on
//! `architecture-infrastructure` either: the temporary edge F1.6 introduced so the
//! move of the old `src-tauri/src/application/mod.rs` could stay mechanical is
//! gone (log entry L27).
//!
//! ## Ports instead of adapters
//!
//! [`AppState`] holds four trait objects — [`ports::SessionCoordinator`],
//! [`ports::WorkspaceDiscovery`], [`ports::ProjectConfigStore`] and
//! [`ports::GlobalConfigStore`] — and no concrete type. The host's composition root
//! builds the adapters and passes them in, which is what makes these services
//! testable over in-memory fakes instead of the real indexer: the test-only
//! `testing` module holds them, so application tests construct no infrastructure at
//! all.
//!
//! Most ports declare only what [`application`] calls. A capability that nothing
//! calls and no layer needs through a port — the shared thread pool — stays with the
//! concrete the composition root wires, because declaring it here would create an
//! abstraction with no real consumer. [`ports::ManifestAdapter`] is the one port whose
//! caller sits below rather than above: DR-002 places manifest discovery and
//! interpretation in this layer, so the infrastructure discovery adapter implements
//! this crate's trait over the concrete parsers and owns the registry that holds them,
//! which is a runtime container rather than a domain value. [`ports::LanguageFrontend`]
//! is the second: RFC-003 §7.2 puts the parser behind a port in layer 1, its consumer is
//! the indexer pass that extracts per file, and the implementation is Infrastructure.
//! Two methods have a
//! consumer outside this crate.
//! [`ports::SessionCoordinator::run_indexing`] is a blocking operation: the transport
//! calls it inside `spawn_blocking`, so the async runtime is never blocked, and the
//! desktop host calls it on the same engine, so there is one behaviour and two
//! callers. [`ports::SessionCoordinator::watch_session`] is the other: the streaming
//! transport serves `WatchIndexingSession` from it, and [`session_event`] exists to
//! give that method a vocabulary the layers below can speak without a runtime and a
//! wire format.
//!
//! The layer was one 523-line `src-tauri/src/application/mod.rs` in the host before
//! F1 slice 1.6. It moved here with its item names unchanged, and the crate root
//! re-exports them so the host and the command layer name
//! `architecture_application::X`.

#[cfg(test)]
mod testing;

pub mod application;
pub mod error;
pub mod ports;
pub mod session_event;

pub use application::{
    AppState, config_service, graph_service, indexing_service, workspace_service,
};
pub use error::ApplicationError;
pub use session_event::{
    SessionDelta, SessionEvent, SessionEventPayload, SessionSnapshot, SessionTerminal,
    SessionWatch, WarningBatch, WatchEnd, WatchError, WatchPoll,
};
