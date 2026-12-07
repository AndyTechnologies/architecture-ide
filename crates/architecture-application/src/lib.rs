//! `architecture-application` — the use-case layer over the domain contracts.
//!
//! Responsibility: the application services and their technical ports. It
//! orchestrates domain values and models through injected ports and owns no
//! concrete adapter, no framework and no transport encoding.
//!
//! Target dependency direction (S1): `architecture-domain` and
//! `architecture-models` only. It must never depend on
//! `architecture-transport-grpc`, nor on `tauri`, `petgraph`, `tonic`, `prost` or
//! `rayon`.
//!
//! ## TEMPORARY dependency on `architecture-infrastructure` (F1.6)
//!
//! The dependency on `architecture-infrastructure` in this crate is TEMPORARY:
//! F1.6 introduced it so the move of the application layer could stay mechanical,
//! and F4 removes it when it introduces the ports.
//!
//! The reasons, recorded so the debt cannot be mistaken for the target: F1.6 is a
//! relocation whose test counts are unchanged and therefore attributable, whereas a
//! move plus a redesign is not, and the inversion needs `FileWalker`, `Hasher`,
//! `ConfigStore`, `TaskExecutor` and `SessionStore` in
//! `architecture_application::ports` — ports that do not exist yet. Until F4,
//! `AppState` keeps its concrete `IndexingCoordinator` and the services keep
//! `&AppState`, exactly as they were in the host at
//! `src-tauri/src/application/mod.rs` before this slice (log entry L22). The S1 gate
//! `cargo tree -p architecture-application --depth 1 -e normal` therefore lists
//! `architecture-infrastructure` for now; the same gate must be re-run and come back
//! clean at the end of F4.
//!
//! The layer was one 523-line `src-tauri/src/application/mod.rs` in the host before
//! this slice. It moved here with its item names unchanged, and the crate root
//! re-exports them so the host and the command layer name
//! `architecture_application::X`.

pub mod application;

pub use application::{
    AppState, config_service, graph_service, indexing_service, workspace_service,
};

/// The layer error type, re-exported from `architecture-infrastructure`.
///
/// The moved code returns `AppError` at every service boundary and names it
/// `crate::error::AppError`, so the path it used in the host is kept intact instead
/// of editing thirteen call sites during a mechanical move. This mirrors the host
/// shim that F1 slice 1.4 introduced (`src-tauri/src/lib.rs`, `mod error`). It is
/// crate-private: `AppError` is infrastructure's type, not this crate's public
/// contract, and F4 replaces it with an application-level error.
pub(crate) mod error {
    pub use architecture_infrastructure::error::AppError;
}
