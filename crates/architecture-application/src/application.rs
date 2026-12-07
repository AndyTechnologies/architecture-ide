//! Application layer - use cases and coordination.
//!
//! This layer contains the application services that orchestrate domain operations.
//! It does not contain parsing logic or direct filesystem access.
//! It coordinates between the domain and the adapters the host selects.
//!
//! Moved here verbatim from `src-tauri/src/application/mod.rs` in F1 slice 1.6:
//! item names, `AppState`, the four service modules and the module's tests all
//! travelled together. The `architecture_infrastructure` references below are the
//! TEMPORARY edge documented at the crate root; F4 replaces them with the ports.

#[allow(unused_imports)]
use architecture_domain::{
    AnalysisWarning, ArchitectureGraph, CancellationToken, DependencyKind, EdgeId, GraphProjection,
    IndexingConfig, IndexingProgress, IndexingSession, IndexingStatus, ManifestAdapter,
    ManifestRegistry, NodeId, Package, PackageDependency, PackageId, Project, ProjectId,
    ProjectRef, Projection, SessionId, SessionResult, Severity, SnapshotId, SourceSnapshot,
    ValidatedSnapshot, WarningCode, WarningCollection, Workspace, WorkspaceId,
};
#[allow(unused_imports)]
use std::collections::HashMap;
#[allow(unused_imports)]
use std::sync::{Arc, RwLock};

/// Application state shared across commands.
#[derive(Clone)]
pub struct AppState {
    /// Workspace registry.
    pub workspaces: Arc<RwLock<HashMap<WorkspaceId, Workspace>>>,
    /// Manifest adapter registry (one instance shared with the coordinator).
    pub manifest_registry: Arc<ManifestRegistry>,
    /// Session-owning indexing coordinator shared by every command.
    pub coordinator: Arc<architecture_infrastructure::indexing_coordinator::IndexingCoordinator>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let mut registry = ManifestRegistry::new();
        architecture_infrastructure::manifest::register_default_adapters(&mut registry);

        let manifest_registry = Arc::new(registry);
        let coordinator = Arc::new(
            architecture_infrastructure::indexing_coordinator::IndexingCoordinator::with_registry(
                manifest_registry.clone(),
            ),
        );

        Self {
            workspaces: Arc::new(RwLock::new(HashMap::new())),
            manifest_registry,
            coordinator,
        }
    }
}

/// Service for workspace operations.
pub mod workspace_service {
    use super::*;

    /// Open a workspace: validate and canonicalize the root, discover its
    /// projects, then register it. Re-opening an already open canonical root
    /// returns the existing workspace instead of duplicating it.
    pub fn open_workspace(
        state: &AppState,
        root_path: std::path::PathBuf,
    ) -> Result<Workspace, crate::error::AppError> {
        let discovery =
            architecture_infrastructure::workspace_discovery::WorkspaceDiscoveryService::new(
                architecture_infrastructure::config::GlobalConfig::default(),
            );

        // The discovery service owns root validation and canonicalization.
        let mut workspace = discovery.open_workspace(root_path)?;

        let already_open = state
            .workspaces
            .read()
            .unwrap()
            .values()
            .find(|candidate| candidate.root_path == workspace.root_path)
            .cloned();
        if let Some(existing) = already_open {
            return Ok(existing);
        }

        workspace.projects = discovery
            .discover_projects(&workspace, &state.manifest_registry)?
            .into_iter()
            .map(|project| ProjectRef {
                id: project.id,
                name: project.name,
                manifest_path: project.manifest_path,
            })
            .collect();

        let workspace_id = workspace.id.clone();
        state
            .workspaces
            .write()
            .unwrap()
            .insert(workspace_id, workspace.clone());
        Ok(workspace)
    }

    /// Get workspace by ID.
    pub fn get_workspace(state: &AppState, workspace_id: &WorkspaceId) -> Option<Workspace> {
        state.workspaces.read().unwrap().get(workspace_id).cloned()
    }

    /// List all open workspaces, ordered by canonical root path.
    pub fn list_workspaces(state: &AppState) -> Vec<Workspace> {
        let mut workspaces: Vec<Workspace> =
            state.workspaces.read().unwrap().values().cloned().collect();
        workspaces.sort_by(|left, right| left.root_path.cmp(&right.root_path));
        workspaces
    }

    /// Close a workspace.
    pub fn close_workspace(state: &AppState, workspace_id: &WorkspaceId) -> bool {
        state
            .workspaces
            .write()
            .unwrap()
            .remove(workspace_id)
            .is_some()
    }
}

/// Service for indexing operations. Sessions live in the shared coordinator so
/// the IPC status queries observe the same state the background run writes.
#[allow(dead_code)]
pub mod indexing_service {
    use super::*;

    /// Start a new indexing session for a workspace.
    pub fn start_indexing(
        state: &AppState,
        workspace_id: WorkspaceId,
        config: IndexingConfig,
    ) -> Result<SessionId, crate::error::AppError> {
        state.coordinator.start_session(workspace_id, config)
    }

    /// Get session status.
    pub fn get_session_status(state: &AppState, session_id: &SessionId) -> Option<IndexingSession> {
        state.coordinator.get_session(session_id)
    }

    /// Cancel an indexing session.
    pub fn cancel_session(
        state: &AppState,
        session_id: &SessionId,
    ) -> Result<(), crate::error::AppError> {
        state.coordinator.cancel_session(session_id)
    }

    /// Retry a cancelled/failed session (creates new session).
    pub fn retry_session(
        state: &AppState,
        session_id: &SessionId,
    ) -> Result<SessionId, crate::error::AppError> {
        state.coordinator.retry_session(session_id)
    }

    /// List all sessions.
    pub fn list_sessions(state: &AppState) -> Vec<IndexingSession> {
        state.coordinator.list_sessions()
    }

    /// Get active (non-terminal) sessions.
    #[allow(dead_code)]
    pub fn list_active_sessions(state: &AppState) -> Vec<IndexingSession> {
        state.coordinator.list_active_sessions()
    }
}

/// Service for graph operations.
#[allow(dead_code)]
pub mod graph_service {
    use super::*;

    /// Get a graph projection for a workspace.
    #[allow(dead_code)]
    pub fn get_graph_projection(
        _state: &AppState,
        _workspace_id: &WorkspaceId,
        _projection: Projection,
    ) -> Result<GraphProjection, crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented yet".into(),
        })
    }

    /// Get the full architecture graph for a workspace.
    #[allow(dead_code)]
    pub fn get_full_graph(
        _state: &AppState,
        _workspace_id: &WorkspaceId,
    ) -> Result<ArchitectureGraph, crate::error::AppError> {
        Err(crate::error::AppError::Internal {
            message: "not implemented yet".into(),
        })
    }

    /// Get analysis warnings for a workspace.
    #[allow(dead_code)]
    pub fn get_warnings(
        _state: &AppState,
        _workspace_id: &WorkspaceId,
    ) -> Result<WarningCollection, crate::error::AppError> {
        Ok(WarningCollection::new())
    }
}

/// Service for configuration management.
#[allow(dead_code)]
pub mod config_service {
    use super::*;

    /// Get global configuration.
    #[allow(dead_code)]
    pub fn get_global_config() -> architecture_domain::workspace::IgnoreConfig {
        architecture_domain::workspace::IgnoreConfig::default()
    }

    /// Resolve a workspace to its canonical root directory.
    fn workspace_root(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> Result<std::path::PathBuf, crate::error::AppError> {
        workspace_service::get_workspace(state, workspace_id)
            .map(|workspace| workspace.root_path)
            .ok_or_else(|| crate::error::AppError::Internal {
                message: format!("workspace not open: {}", workspace_id.0),
            })
    }

    /// Get project configuration from `<root>/.architecture-ide/config.ron`.
    /// A read or parse failure is an explicit error; a missing file means defaults.
    pub fn get_project_config(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> Result<architecture_domain::workspace::IgnoreConfig, crate::error::AppError> {
        let root = workspace_root(state, workspace_id)?;
        Ok(architecture_infrastructure::config::ProjectConfig::load(&root)?.ignore)
    }

    /// Save project configuration to `<root>/.architecture-ide/config.ron`,
    /// creating the directory when needed.
    pub fn save_project_config(
        state: &AppState,
        workspace_id: &WorkspaceId,
        config: architecture_domain::workspace::IgnoreConfig,
    ) -> Result<(), crate::error::AppError> {
        let root = workspace_root(state, workspace_id)?;

        // Preserve unrelated fields when the existing file is readable; a corrupt
        // file is replaced by the configuration the caller is saving.
        let language_overrides = architecture_infrastructure::config::ProjectConfig::load(&root)
            .map(|existing| existing.language_overrides)
            .unwrap_or_default();

        architecture_infrastructure::config::ProjectConfig {
            ignore: config,
            language_overrides,
        }
        .save(&root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use architecture_domain::IgnoreConfig;
    use std::fs;
    use std::path::Path;
    use tempfile::TempDir;

    fn write_cargo_package(root: &Path, package_name: &str) {
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            format!(
                "[package]\nname = \"{package_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"
            ),
        )
        .unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn fixture() {}\n").unwrap();
    }

    fn cargo_package_fixture() -> TempDir {
        let temp_dir = TempDir::new().unwrap();
        write_cargo_package(temp_dir.path(), "fixture-crate");
        temp_dir
    }

    #[test]
    fn test_app_state_registers_default_manifest_adapters() {
        let state = AppState::new();

        for manifest in [
            "Cargo.toml",
            "package.json",
            "pnpm-workspace.yaml",
            "tsconfig.json",
        ] {
            assert!(
                state
                    .manifest_registry
                    .find_for_file(Path::new(manifest))
                    .is_some(),
                "no manifest adapter registered for {manifest}"
            );
        }

        // Exactly one registry instance is shared between discovery and indexing.
        assert!(std::ptr::eq(
            state.manifest_registry.as_ref(),
            state.coordinator.manifest_registry()
        ));
    }

    #[test]
    fn test_open_workspace_rejects_missing_path() {
        let state = AppState::new();
        let temp_dir = TempDir::new().unwrap();
        let missing = temp_dir.path().join("does-not-exist");

        let error = workspace_service::open_workspace(&state, missing).unwrap_err();
        assert!(
            error.to_string().contains("does not exist"),
            "unexpected error: {error}"
        );
        assert!(workspace_service::list_workspaces(&state).is_empty());
    }

    #[test]
    fn test_open_workspace_rejects_file_path() {
        let state = AppState::new();
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("notes.txt");
        fs::write(&file_path, "not a workspace").unwrap();

        let error = workspace_service::open_workspace(&state, file_path).unwrap_err();
        assert!(
            error.to_string().contains("not a directory"),
            "unexpected error: {error}"
        );
        assert!(workspace_service::list_workspaces(&state).is_empty());
    }

    #[test]
    fn test_open_workspace_discovers_cargo_project() {
        let state = AppState::new();
        let temp_dir = cargo_package_fixture();

        let workspace =
            workspace_service::open_workspace(&state, temp_dir.path().to_path_buf()).unwrap();

        assert_eq!(
            workspace.root_path,
            temp_dir.path().canonicalize().unwrap(),
            "the workspace root must be canonicalized"
        );
        assert_eq!(workspace.projects.len(), 1);
        assert_eq!(workspace.projects[0].name, "fixture-crate");
        assert_eq!(workspace.projects[0].manifest_path, "Cargo.toml");
        assert_eq!(
            workspace.projects[0].id,
            architecture_domain::ProjectId::from_manifest_path(&workspace.id, "Cargo.toml")
        );
        assert_eq!(workspace_service::list_workspaces(&state).len(), 1);
    }

    #[test]
    fn test_open_workspace_reopen_returns_same_workspace() {
        let state = AppState::new();
        let temp_dir = cargo_package_fixture();
        let root = temp_dir.path().to_path_buf();

        let first = workspace_service::open_workspace(&state, root.clone()).unwrap();
        // A non-canonical spelling of the same directory must not duplicate it.
        let second = workspace_service::open_workspace(&state, root.join(".")).unwrap();

        assert_eq!(first.id, second.id);
        assert_eq!(first.root_path, second.root_path);
        assert_eq!(first.projects, second.projects);
        assert_eq!(workspace_service::list_workspaces(&state).len(), 1);
    }

    #[test]
    fn test_list_workspaces_is_deterministically_ordered() {
        let state = AppState::new();
        let temp_dir = TempDir::new().unwrap();
        let zulu = temp_dir.path().join("zulu");
        let alpha = temp_dir.path().join("alpha");
        write_cargo_package(&zulu, "zulu-crate");
        write_cargo_package(&alpha, "alpha-crate");

        let zulu_workspace = workspace_service::open_workspace(&state, zulu).unwrap();
        let alpha_workspace = workspace_service::open_workspace(&state, alpha).unwrap();

        let first = workspace_service::list_workspaces(&state);
        let second = workspace_service::list_workspaces(&state);
        let ids = |workspaces: &[Workspace]| -> Vec<WorkspaceId> {
            workspaces
                .iter()
                .map(|workspace| workspace.id.clone())
                .collect()
        };

        assert_eq!(ids(&first), ids(&second), "listing must be stable");
        assert_eq!(ids(&first), vec![alpha_workspace.id, zulu_workspace.id]);
        assert!(
            first
                .windows(2)
                .all(|pair| pair[0].root_path <= pair[1].root_path),
            "workspaces must be sorted by canonical root path"
        );
    }

    #[test]
    fn test_project_config_round_trip() {
        let state = AppState::new();
        let temp_dir = cargo_package_fixture();
        let workspace =
            workspace_service::open_workspace(&state, temp_dir.path().to_path_buf()).unwrap();

        let config = IgnoreConfig {
            use_gitignore: false,
            use_ignore: true,
            use_archide_ignore: false,
            custom_patterns: vec!["*.tmp".to_string(), "/generated".to_string()],
        };

        config_service::save_project_config(&state, &workspace.id, config.clone()).unwrap();

        let config_path = workspace
            .root_path
            .join(".architecture-ide")
            .join("config.ron");
        assert!(config_path.is_file(), "project config was not written");
        assert_eq!(
            config_service::get_project_config(&state, &workspace.id).unwrap(),
            config
        );
    }

    #[test]
    fn test_project_config_missing_file_returns_defaults() {
        let state = AppState::new();
        let temp_dir = cargo_package_fixture();
        let workspace =
            workspace_service::open_workspace(&state, temp_dir.path().to_path_buf()).unwrap();

        assert_eq!(
            config_service::get_project_config(&state, &workspace.id).unwrap(),
            IgnoreConfig::default()
        );
    }

    #[test]
    fn test_project_config_corrupt_ron_is_error() {
        let state = AppState::new();
        let temp_dir = cargo_package_fixture();
        let workspace =
            workspace_service::open_workspace(&state, temp_dir.path().to_path_buf()).unwrap();

        let config_dir = workspace.root_path.join(".architecture-ide");
        fs::create_dir_all(&config_dir).unwrap();
        fs::write(config_dir.join("config.ron"), "this is not ron").unwrap();

        let result = config_service::get_project_config(&state, &workspace.id);
        assert!(
            result.is_err(),
            "a corrupt project config must be an error, not a silent default"
        );
    }

    #[test]
    fn test_project_config_unknown_workspace_is_error() {
        let state = AppState::new();
        let unknown = WorkspaceId::new("/no/such/workspace".to_string());

        assert!(
            config_service::get_project_config(&state, &unknown).is_err(),
            "an unknown workspace must not resolve a project config"
        );
        assert!(
            config_service::save_project_config(&state, &unknown, IgnoreConfig::default()).is_err()
        );
    }

    #[test]
    fn test_start_indexing_twice_for_same_workspace_is_rejected() {
        let state = AppState::new();
        let temp_dir = cargo_package_fixture();
        let workspace =
            workspace_service::open_workspace(&state, temp_dir.path().to_path_buf()).unwrap();

        let session_id = indexing_service::start_indexing(
            &state,
            workspace.id.clone(),
            IndexingConfig::default(),
        )
        .unwrap();

        assert!(
            indexing_service::start_indexing(
                &state,
                workspace.id.clone(),
                IndexingConfig::default()
            )
            .is_err()
        );

        // The application service and the IPC status query share one coordinator.
        assert_eq!(
            indexing_service::get_session_status(&state, &session_id).map(|session| session.id),
            Some(session_id)
        );
    }
}
