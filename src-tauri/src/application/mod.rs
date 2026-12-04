//! Application layer - use cases and coordination.
//!
//! This layer contains the application services that orchestrate domain operations.
//! It does not contain parsing logic or direct filesystem access.
//! It coordinates between domain, infrastructure, and IPC commands.

pub mod workspace_service;
pub mod indexing_service;
pub mod graph_service;
pub mod config_service;

use crate::domain::{
    Workspace, WorkspaceId, ProjectId, PackageId, NodeId, EdgeId,
    SessionId, SnapshotId, ArchitectureGraph, GraphProjection, Projection,
    AnalysisWarning, WarningCode, Severity, WarningCollection,
    IndexingSession, IndexingStatus, IndexingProgress, IndexingConfig,
    CancellationToken, SessionResult,
    SourceSnapshot, ValidatedSnapshot,
    Project, Package, PackageDependency, DependencyKind,
    ManifestAdapter, ManifestRegistry,
};
use std::sync::Arc;
use std::collections::HashMap;

/// Application state shared across commands.
#[derive(Default)]
pub struct AppState {
    /// Active indexing sessions.
    pub sessions: Arc<tokio::sync::RwLock<HashMap<SessionId, IndexingSession>>>,
    /// Workspace registry.
    pub workspaces: Arc<tokio::sync::RwLock<HashMap<WorkspaceId, Workspace>>>,
    /// Manifest adapter registry.
    pub manifest_registry: Arc<ManifestRegistry>,
}

impl AppState {
    pub fn new() -> Self {
        let mut registry = ManifestRegistry::new();
        // Adapters will be registered in Phase 1
        Self {
            sessions: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
            workspaces: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
            manifest_registry: Arc::new(registry),
        }
    }
}

/// Service for workspace operations.
pub mod workspace_service {
    use super::*;

    /// Open a workspace and validate its structure.
    pub async fn open_workspace(
        state: &AppState,
        root_path: std::path::PathBuf,
    ) -> Result<Workspace, crate::error::AppError> {
        let workspace = Workspace::new(root_path);
        let workspace_id = workspace.id.clone();
        
        state.workspaces.write().await.insert(workspace_id, workspace.clone());
        Ok(workspace)
    }

    /// Get workspace by ID.
    pub async fn get_workspace(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> Option<Workspace> {
        state.workspaces.read().await.get(workspace_id).cloned()
    }

    /// List all open workspaces.
    pub async fn list_workspaces(state: &AppState) -> Vec<Workspace> {
        state.workspaces.read().await.values().cloned().collect()
    }

    /// Close a workspace.
    pub async fn close_workspace(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> bool {
        state.workspaces.write().await.remove(workspace_id).is_some()
    }
}

/// Service for indexing operations.
pub mod indexing_service {
    use super::*;

    /// Start a new indexing session for a workspace.
    pub async fn start_indexing(
        state: &AppState,
        workspace_id: WorkspaceId,
        config: IndexingConfig,
    ) -> Result<SessionId, crate::error::AppError> {
        let session = IndexingSession::new(workspace_id.clone(), config);
        let session_id = session.id.clone();
        
        state.sessions.write().await.insert(session_id.clone(), session);
        
        // In Phase 1, this would spawn the actual indexing work
        // For now, return the session ID
        Ok(session_id)
    }

    /// Get session status.
    pub async fn get_session_status(
        state: &AppState,
        session_id: &SessionId,
    ) -> Option<IndexingSession> {
        state.sessions.read().await.get(session_id).cloned()
    }

    /// Cancel an indexing session.
    pub async fn cancel_session(
        state: &AppState,
        session_id: &SessionId,
    ) -> Result<(), crate::error::AppError> {
        let mut sessions = state.sessions.write().await;
        if let Some(session) = sessions.get_mut(session_id) {
            session.cancel();
            Ok(())
        } else {
            Err(crate::error::AppError::Internal {
                message: "session not found".into(),
            })
        }
    }

    /// Retry a cancelled/failed session (creates new session).
    pub async fn retry_session(
        state: &AppState,
        session_id: &SessionId,
    ) -> Result<SessionId, crate::error::AppError> {
        let sessions = state.sessions.read().await;
        let old_session = sessions.get(session_id)
            .ok_or_else(|| crate::error::AppError::Internal {
                message: "session not found".into(),
            })?;
        
        let workspace_id = old_session.workspace_id.clone();
        let config = old_session.config.clone();
        drop(sessions);
        
        start_indexing(state, workspace_id, config).await
    }

    /// List all sessions.
    pub async fn list_sessions(state: &AppState) -> Vec<IndexingSession> {
        state.sessions.read().await.values().cloned().collect()
    }

    /// Get active (non-terminal) sessions.
    pub async fn list_active_sessions(state: &AppState) -> Vec<IndexingSession> {
        state.sessions
            .read()
            .await
            .values()
            .filter(|s| !s.is_terminal())
            .cloned()
            .collect()
    }
}

/// Service for graph operations.
pub mod graph_service {
    use super::*;

    /// Get a graph projection for a workspace.
    pub async fn get_graph_projection(
        _state: &AppState,
        _workspace_id: &WorkspaceId,
        _projection: Projection,
    ) -> Result<GraphProjection, crate::error::AppError> {
        // Phase 1: will load from snapshot
        Err(crate::error::AppError::Internal {
            message: "not implemented yet".into(),
        })
    }

    /// Get the full architecture graph for a workspace.
    pub async fn get_full_graph(
        _state: &AppState,
        _workspace_id: &WorkspaceId,
    ) -> Result<ArchitectureGraph, crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented yet".into(),
        })
    }

    /// Get analysis warnings for a workspace.
    pub async fn get_warnings(
        _state: &AppState,
        _workspace_id: &WorkspaceId,
    ) -> Result<WarningCollection, crate::error::AppError> {
        Ok(WarningCollection::new())
    }
}

/// Service for configuration management.
pub mod config_service {
    use super::*;

    /// Get global configuration.
    pub fn get_global_config() -> crate::domain::workspace::IgnoreConfig {
        crate::domain::workspace::IgnoreConfig::default()
    }

    /// Get project configuration.
    pub async fn get_project_config(
        _state: &AppState,
        _workspace_id: &WorkspaceId,
    ) -> Result<crate::domain::workspace::IgnoreConfig, crate::error::AppError> {
        Ok(crate::domain::workspace::IgnoreConfig::default())
    }

    /// Save project configuration.
    pub async fn save_project_config(
        _state: &AppState,
        _workspace_id: &WorkspaceId,
        _config: crate::domain::workspace::IgnoreConfig,
    ) -> Result<(), crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented yet".into(),
        })
    }
}