//! `architecture-models` — the data-transfer and serialisation models that sit
//! above the domain.
//!
//! Responsibility: the DTOs and on-disk/JSON representations that carry domain
//! values across boundaries, including the JSON conversion of the typed domain
//! metadata in [`metadata`] (DR-005). It translates shapes at the frontier; it
//! holds no business rules, and it never becomes the internal model — the domain
//! types stay the source of truth and this crate only presents them.
//!
//! Permitted dependency direction: `architecture-domain` plus the serialisation
//! implementation, `serde_json`, which exists here because converting to and from
//! a JSON representation is this crate's job rather than the domain's, and `chrono`,
//! which renders a domain `Timestamp` as the RFC3339 string a DTO exposes —
//! formatting is a frontier concern, so the domain keeps neither a clock nor a
//! formatter. `architecture-ir` appears as a dev-dependency only, because a DTO test
//! derives a warning identity. It must never depend on `architecture-application`,
//! `architecture-infrastructure` or `architecture-transport-grpc`, nor on `tauri`.

pub mod metadata;
pub mod models;

#[allow(unused_imports, reason = "public API exports for downstream consumers")]
pub use models::{
    AnalysisWarningDTO, FileClassificationDTO, IgnoreConfigDTO, IndexingConfigDTO,
    IndexingProgressDTO, IndexingSessionDTO, IndexingStatusDTO, ManifestInputsDTO, ProjectKindDTO,
    ProjectRefDTO, SessionIdDTO, SeverityDTO, WarningCodeDTO, WorkspaceDTO, WorkspaceIdDTO,
};
