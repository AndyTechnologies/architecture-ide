//! `architecture-infrastructure` — the adapters that implement the ports.
//!
//! Responsibility: concrete persistence, filesystem, configuration and engine
//! adapters (manifest parsing, ignore handling, hashing, the file walker, the
//! indexing coordinator, workspace discovery, the session event bus and the layer
//! error type). It implements contracts defined above it and is selected by the
//! host.
//!
//! Permitted dependency direction: `architecture-domain`, `architecture-ir`,
//! `architecture-application` and the third-party crates the adapters genuinely need
//! (`ignore`, `blake3`, `petgraph`, `rayon`, `ron`, `toml`, `serde_json`,
//! `serde_yaml`, `directories`, `chrono`, `thiserror`). `petgraph` is the graph
//! backend the product decided on, not a convenience crate
//! (`docs/rfc/f0.2/PETGRAPH-EVALUATION.md` §6); it is named only by
//! `graph::petgraph`, so no `NodeIndex`/`EdgeIndex` reaches a public signature.
//! `architecture-models` is deliberately not declared: no module here names a DTO
//! type, so the edge was removed as unused (L20) instead of being carried as a
//! dependency-graph defect; it arrives transitively through application, which is
//! not a reason to name it. `architecture-application` is the port-inversion edge
//! (P1): this crate implements the technical ports application declares, and since
//! F6b-1 `IndexingCoordinator` implements `SessionCoordinator` directly and
//! publishes the `session_event` vocabulary into `session_bus` (log entry L33) —
//! before that, the desktop host carried the only adapter and the edge was absent.
//! Since DR-002 the same edge carries `ManifestAdapter`: the four parsers in `manifest`
//! implement the port application declares, and `manifest::ManifestRegistry` is this
//! crate's own runtime container for them (log entry L37).
//! It must never depend on `architecture-transport-grpc` nor on `tauri`, which is
//! confined to the desktop host. `architecture-ir` is here because the indexing
//! coordinator's session identity tests exercise the canonical derivation through
//! it.
//!
//! The layer was one 2215-line `mod.rs` in the host before F1 slice 1.4. Each
//! module is now a file of its own with explicit imports: no module relies on an
//! inherited `use super::*` any more. The four `*_tests` modules sit at this crate's
//! root so their `super::super::` paths still resolve to the crate root, which is
//! where the modules they test now live.
//!
//! `graph` is the first adapter of the `ArchitectureGraphRepository` business
//! contract that `architecture-domain` declares. `graph::legacy` and
//! `graph::petgraph` are crate-private storage (ordered `BTreeMap` content and
//! `StableGraph`); `graph::repositories` is the public adapter surface, exposing both
//! `LegacyGraphRepository` and `PetgraphGraphRepository` with no default, because
//! selecting a backend is the composition root's decision; and
//! `graph::contract_suite` is the reusable Level A suite every backend must satisfy,
//! which is why it names the trait and never a storage type.
//!
//! `language` holds the frontends RFC-003 puts behind `ports::LanguageFrontend`; it is
//! the only module in the workspace that names a parser or a grammar (RFC-002 §8.8).
//!
//! `session_bus` is the adapter behind `SessionCoordinator::watch_session`: it owns
//! the sequence counter, the 256-event replay ring and the subscriber registry that
//! `docs/rfc/f0.2/STREAMING-PROTOCOL.md` specifies, so the protocol's concurrency
//! contract lives here and not in the transport that projects it onto the wire.

pub mod config;
pub mod error;
pub mod filesystem;
pub mod graph;
pub mod hashing;
pub mod ignore;
pub mod indexing_coordinator;
pub mod language;
pub mod manifest;
pub mod persistence;
pub mod session_bus;
pub mod walker;
pub mod workspace_discovery;

#[cfg(test)]
mod indexing_coordinator_tests;
#[cfg(test)]
mod manifest_adapters_tests;
#[cfg(test)]
mod walker_tests;
#[cfg(test)]
mod workspace_discovery_tests;
