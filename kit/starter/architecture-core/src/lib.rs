//! Modelo de referencia independiente de GPUI, CodeGraph y gRPC.
pub mod graph;
pub mod identity;
pub mod layout;
pub mod snapshot;

pub use graph::{GraphError, GraphNode, GraphRelation, GraphSnapshot, NodeKind, RelationKind, SourceEvidence};
pub use identity::{IdentityError, StableId};
pub use layout::{layout_grid, NodePlacement};
pub use snapshot::SnapshotStore;
