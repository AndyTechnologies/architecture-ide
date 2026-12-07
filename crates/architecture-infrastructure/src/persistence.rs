#![allow(
    dead_code,
    reason = "Phase 7 persistence scaffolding, not wired in Phase 1"
)]

use std::path::Path;

use architecture_domain::{ArchitectureGraph, SourceSnapshot, WorkspaceId};

/// Graph database operations.
pub struct GraphDatabase {
    // Connection pool will be added in Phase 7
}

// Public API of this crate now, so `new` needs `Default` (clippy's
// `new_without_default`). Both are the empty scaffolding value.
impl Default for GraphDatabase {
    fn default() -> Self {
        Self::new()
    }
}

impl GraphDatabase {
    pub fn new() -> Self {
        Self {}
    }

    pub async fn save_snapshot(
        &self,
        _snapshot: &SourceSnapshot,
        _graph: &ArchitectureGraph,
    ) -> Result<(), crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented - Phase 7".into(),
        })
    }

    pub async fn load_snapshot(
        &self,
        _workspace_id: &WorkspaceId,
        _snapshot_id: &architecture_domain::architecture::identifiers::SnapshotId,
    ) -> Result<architecture_domain::ValidatedSnapshot, crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented - Phase 7".into(),
        })
    }

    pub async fn list_snapshots(
        &self,
        _workspace_id: &WorkspaceId,
    ) -> Result<Vec<SourceSnapshot>, crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented - Phase 7".into(),
        })
    }

    pub async fn delete_snapshot(
        &self,
        _snapshot_id: &architecture_domain::architecture::identifiers::SnapshotId,
    ) -> Result<(), crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented - Phase 7".into(),
        })
    }
}

/// Cache database for incremental indexing.
pub struct CacheDatabase {
    // Will be implemented in Phase 7
}

impl Default for CacheDatabase {
    fn default() -> Self {
        Self::new()
    }
}

impl CacheDatabase {
    pub fn new() -> Self {
        Self {}
    }

    pub async fn get_file_hash(
        &self,
        _path: &Path,
    ) -> Result<Option<[u8; 32]>, crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented - Phase 7".into(),
        })
    }

    pub async fn set_file_hash(
        &self,
        _path: &Path,
        _hash: [u8; 32],
    ) -> Result<(), crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented - Phase 7".into(),
        })
    }
}
