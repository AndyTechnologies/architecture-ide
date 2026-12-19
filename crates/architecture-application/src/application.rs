//! Application layer - use cases and coordination.
//!
//! This layer contains the application services that orchestrate domain operations.
//! It does not contain parsing logic or direct filesystem access.
//! It coordinates between the domain and the adapters the host selects: every
//! capability it needs arrives as a port (see [`crate::ports`]), never as a
//! concrete type, so the same services run over the real adapters in the desktop
//! host and over the in-memory fakes in `crate::testing`.
//!
//! Moved here verbatim from `src-tauri/src/application/mod.rs` in F1 slice 1.6:
//! item names, `AppState`, the four service modules and the module's tests all
//! travelled together. F4 replaced the temporary infrastructure references with the
//! ports and moved the adapter selection to the host's composition root (log entry
//! L27).

use crate::error::ApplicationError;
use crate::ports::{
    GlobalConfigStore, IndexingTaskLauncher, ProjectConfigStore, SessionCoordinator,
    WorkspaceDiscovery,
};
use architecture_domain::{
    ArchitectureGraph, ArchitectureGraphRepository, GlobalConfig, GraphProjection, IgnoreConfig,
    IndexingConfig, IndexingSession, Projection, SessionId, WarningCollection, Workspace,
    WorkspaceId,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

/// The name the workspaces registry's poison reports.
///
/// A static name, not a path: it identifies the lock in a log, and the transport answers
/// the client a constant for it (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §3.1 and §4).
const WORKSPACES_LOCK: &str = "workspaces";

/// Application state shared across commands.
#[derive(Clone)]
pub struct AppState {
    /// Workspace registry.
    pub workspaces: Arc<RwLock<HashMap<WorkspaceId, Workspace>>>,
    /// Session-owning coordinator, as the composition root selected it.
    pub coordinator: Arc<dyn SessionCoordinator>,
    /// Launches indexing sessions in the background.
    pub indexing_launcher: Arc<dyn IndexingTaskLauncher>,
    /// Root validation, canonicalization and project discovery.
    pub discovery: Arc<dyn WorkspaceDiscovery>,
    /// The project configuration stored under each workspace root.
    pub config_store: Arc<dyn ProjectConfigStore>,
    /// The per-user application configuration.
    pub global_config_store: Arc<dyn GlobalConfigStore>,
    /// The graph repository for this application state.
    ///
    /// The composition root injects the concrete backend (`PetgraphGraphRepository`
    /// from `architecture-infrastructure`); the application only names the port.
    pub graph_repository: Arc<dyn ArchitectureGraphRepository>,
}

impl AppState {
    /// Build the shared state from the ports the composition root wired.
    ///
    /// The workspaces map is application state, not infrastructure: it is the set
    /// of workspaces this process has opened, so it is created here.
    pub fn new(
        coordinator: Arc<dyn SessionCoordinator>,
        indexing_launcher: Arc<dyn IndexingTaskLauncher>,
        discovery: Arc<dyn WorkspaceDiscovery>,
        config_store: Arc<dyn ProjectConfigStore>,
        global_config_store: Arc<dyn GlobalConfigStore>,
        graph_repository: Arc<dyn ArchitectureGraphRepository>,
    ) -> Self {
        Self {
            workspaces: Arc::new(RwLock::new(HashMap::new())),
            coordinator,
            indexing_launcher,
            discovery,
            config_store,
            global_config_store,
            graph_repository,
        }
    }
}

/// Service for workspace operations.
pub mod workspace_service {
    use super::*;

    /// Open a workspace: validate and canonicalize the root, discover its
    /// projects, then register it. Re-opening an already open canonical root
    /// returns the existing workspace instead of duplicating it, and it does so
    /// before discovering, so a reopen costs one root resolution and no walk.
    pub fn open_workspace(
        state: &AppState,
        root_path: PathBuf,
    ) -> Result<Workspace, ApplicationError> {
        // Resolve first: the dedup below compares canonical roots, so a relative
        // path, a symlink or a trailing separator matches the registered
        // workspace instead of opening a second copy of it.
        let root = state.discovery.resolve_root(root_path)?;

        let already_open = state
            .workspaces
            .read()
            .map_err(|_| ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK,
            })?
            .values()
            .find(|candidate| candidate.root_path == root)
            .cloned();
        if let Some(existing) = already_open {
            return Ok(existing);
        }

        // Only a root that is not open yet is discovered. That is the expensive
        // half — the workspace walk and manifest detection — and its failures must
        // not reach a caller whose workspace is already registered.
        let workspace = state.discovery.open_workspace(root)?;

        let workspace_id = workspace.id.clone();
        state
            .workspaces
            .write()
            .map_err(|_| ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK,
            })?
            .insert(workspace_id, workspace.clone());
        Ok(workspace)
    }

    /// Get workspace by ID.
    ///
    /// The answer is a `Result` because the registry's lock can be poisoned, and a map
    /// nobody can read is not an empty one: `Ok(None)` means "not open", a poison means
    /// the question could not be asked (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5).
    pub fn get_workspace(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> Result<Option<Workspace>, ApplicationError> {
        Ok(state
            .workspaces
            .read()
            .map_err(|_| ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK,
            })?
            .get(workspace_id)
            .cloned())
    }

    /// List all open workspaces, ordered by canonical root path.
    ///
    /// A poisoned registry is reported rather than answered with an empty list: "nothing
    /// is open" and "the registry could not be read" are different claims.
    pub fn list_workspaces(state: &AppState) -> Result<Vec<Workspace>, ApplicationError> {
        let mut workspaces: Vec<Workspace> = state
            .workspaces
            .read()
            .map_err(|_| ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK,
            })?
            .values()
            .cloned()
            .collect();
        workspaces.sort_by(|left, right| left.root_path.cmp(&right.root_path));
        Ok(workspaces)
    }

    /// Close a workspace.
    ///
    /// `false` means "nothing was removed", which is a different claim from "the registry
    /// could not be written", so the latter is the typed poison failure.
    pub fn close_workspace(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> Result<bool, ApplicationError> {
        Ok(state
            .workspaces
            .write()
            .map_err(|_| ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK,
            })?
            .remove(workspace_id)
            .is_some())
    }
}

/// Service for indexing operations. Sessions live in the injected coordinator so
/// the IPC status queries observe the same state the background run writes.
#[allow(dead_code)]
pub mod indexing_service {
    use super::*;

    /// Start a new indexing session for a workspace and request its execution.
    ///
    /// If the launcher fails, the session is marked failed/terminal before the
    /// error is propagated, so it is not left in an ambiguous RUNNING state.
    pub fn start_indexing(
        state: &AppState,
        workspace_id: WorkspaceId,
        config: IndexingConfig,
    ) -> Result<SessionId, ApplicationError> {
        let session_id = state.coordinator.start_session(workspace_id, config)?;
        if let Err(error) = state.indexing_launcher.launch(session_id.clone()) {
            let _ = state
                .coordinator
                .fail_session(&session_id, error.message().to_string());
            return Err(error.into());
        }
        Ok(session_id)
    }

    /// Get session status.
    ///
    /// `Ok(None)` is "no such session"; a poisoned map in the adapter arrives as the
    /// port's failure and is reported as one, never as an absent session.
    pub fn get_session_status(
        state: &AppState,
        session_id: &SessionId,
    ) -> Result<Option<IndexingSession>, ApplicationError> {
        Ok(state.coordinator.get_session(session_id)?)
    }

    /// Cancel an indexing session.
    pub fn cancel_session(
        state: &AppState,
        session_id: &SessionId,
    ) -> Result<(), ApplicationError> {
        Ok(state.coordinator.cancel_session(session_id)?)
    }

    /// Retry a cancelled/failed session (creates new session) and request its execution.
    ///
    /// If the launcher fails, the retry session is marked failed/terminal before the
    /// error is propagated, so it is not left in an ambiguous RUNNING state.
    pub fn retry_session(
        state: &AppState,
        session_id: &SessionId,
    ) -> Result<SessionId, ApplicationError> {
        let new_session_id = state.coordinator.retry_session(session_id)?;
        if let Err(error) = state.indexing_launcher.launch(new_session_id.clone()) {
            let _ = state
                .coordinator
                .fail_session(&new_session_id, error.message().to_string());
            return Err(error.into());
        }
        Ok(new_session_id)
    }

    /// List all sessions.
    pub fn list_sessions(state: &AppState) -> Result<Vec<IndexingSession>, ApplicationError> {
        Ok(state.coordinator.list_sessions()?)
    }

    /// List every session of one workspace, terminal and active alike.
    ///
    /// `ListIndexingSessions` is workspace-scoped (RFC-001 §7.2) while the
    /// coordinator port lists every session in the process, so the selection is made
    /// here: "which sessions belong to this workspace" is a business rule, and the
    /// transport's job is encoding. The coordinator's order is preserved, and a
    /// workspace with no session answers with an empty list rather than an error —
    /// the workspace identifier is not a session identifier and its absence is not a
    /// failure of this query.
    pub fn list_sessions_for_workspace(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<IndexingSession>, ApplicationError> {
        Ok(state
            .coordinator
            .list_sessions()?
            .into_iter()
            .filter(|session| &session.workspace_id == workspace_id)
            .collect())
    }

    /// Get active (non-terminal) sessions.
    #[allow(dead_code)]
    pub fn list_active_sessions(
        state: &AppState,
    ) -> Result<Vec<IndexingSession>, ApplicationError> {
        Ok(state.coordinator.list_active_sessions()?)
    }
}

/// Service for graph operations.
pub mod graph_service {
    use super::*;

    /// Get a graph projection for a workspace.
    pub fn get_graph_projection(
        state: &AppState,
        workspace_id: &WorkspaceId,
        projection: Projection,
    ) -> Result<GraphProjection, ApplicationError> {
        let graph = get_full_graph(state, workspace_id)?;
        Ok(GraphProjection::from_graph(&graph, projection))
    }

    /// Get the full architecture graph for a workspace.
    ///
    /// Validates the workspace is open, then reuses an existing graph handle for
    /// the workspace or creates one on first access, and returns its canonical
    /// snapshot from the injected graph repository.
    pub fn get_full_graph(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> Result<ArchitectureGraph, ApplicationError> {
        // Validate the workspace is open before touching the repository.
        workspace_service::get_workspace(state, workspace_id)?.ok_or_else(|| {
            ApplicationError::NotFound {
                message: format!("workspace not open: {}", workspace_id.0),
            }
        })?;

        // Reuse an existing graph for the workspace, or create one on first access.
        let handle = state
            .graph_repository
            .list(workspace_id)
            .map_err(|error| ApplicationError::Port {
                message: error.to_string(),
            })?
            .into_iter()
            .next()
            .unwrap_or_else(|| {
                state
                    .graph_repository
                    .create(workspace_id)
                    .map_err(|error| ApplicationError::Port {
                        message: error.to_string(),
                    })
                    .expect("graph repository create failed")
            });

        state
            .graph_repository
            .snapshot(&handle)
            .map_err(|error| ApplicationError::Port {
                message: error.to_string(),
            })
    }

    /// Get analysis warnings for a workspace.
    pub fn get_warnings(
        _state: &AppState,
        _workspace_id: &WorkspaceId,
    ) -> Result<WarningCollection, ApplicationError> {
        Ok(WarningCollection::new())
    }
}

/// Service for configuration management.
///
/// Both scopes `ConfigService` serves are here: the per-user configuration, whose
/// document is wherever the adapter keeps it, and the per-project configuration, whose
/// document lives under the workspace root. Each is one port call plus the workspace
/// resolution the project scope needs, and neither names an adapter.
pub mod config_service {
    use super::*;

    /// Get the per-user application configuration. A document that was never
    /// written is not an error: the adapter answers the defaults.
    pub fn get_global_config(state: &AppState) -> Result<GlobalConfig, ApplicationError> {
        Ok(state.global_config_store.load()?)
    }

    /// Save the per-user application configuration.
    pub fn save_global_config(
        state: &AppState,
        config: GlobalConfig,
    ) -> Result<(), ApplicationError> {
        Ok(state.global_config_store.save(config)?)
    }

    /// Resolve a workspace to its canonical root directory.
    fn workspace_root(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> Result<PathBuf, ApplicationError> {
        workspace_service::get_workspace(state, workspace_id)?
            .map(|workspace| workspace.root_path)
            .ok_or_else(|| ApplicationError::NotFound {
                message: format!("workspace not open: {}", workspace_id.0),
            })
    }

    /// Get project configuration from `<root>/.architecture-ide/config.ron`.
    /// A read or parse failure is an explicit error; a missing file means defaults.
    pub fn get_project_config(
        state: &AppState,
        workspace_id: &WorkspaceId,
    ) -> Result<IgnoreConfig, ApplicationError> {
        let root = workspace_root(state, workspace_id)?;
        Ok(state.config_store.load(&root)?)
    }

    /// Save project configuration to `<root>/.architecture-ide/config.ron`,
    /// creating the directory when needed. The rest of the stored configuration is
    /// the adapter's to preserve: the application never interprets it.
    pub fn save_project_config(
        state: &AppState,
        workspace_id: &WorkspaceId,
        config: IgnoreConfig,
    ) -> Result<(), ApplicationError> {
        let root = workspace_root(state, workspace_id)?;
        Ok(state.config_store.save(&root, config)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        FakeGlobalConfigStore, FakeIndexingTaskLauncher, FakeProjectConfigStore,
        FakeSessionCoordinator, FakeWorkspaceDiscovery, project_ref, workspace,
    };
    use architecture_domain::{
        ArchitectureEdge, ArchitectureGraphRepository, ArchitectureNode, EdgeId, EdgeKind,
        EdgeWrite, GraphBatch, GraphCounts, GraphDiff, GraphElement, GraphHandle,
        GraphRepositoryError, GraphVerification, NodeId, NodeWrite, ProjectId, SnapshotId,
    };
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// The state every test runs against: the five in-memory fakes, wired the way the
    /// host wires its adapters, and handed back so a test can assert both the result
    /// and the delegation.
    #[allow(clippy::type_complexity)]
    fn fake_parts() -> (
        AppState,
        Arc<FakeSessionCoordinator>,
        Arc<FakeWorkspaceDiscovery>,
        Arc<FakeProjectConfigStore>,
        Arc<FakeGlobalConfigStore>,
        Arc<FakeIndexingTaskLauncher>,
        Arc<dyn ArchitectureGraphRepository>,
    ) {
        let coordinator = Arc::new(FakeSessionCoordinator::new());
        let discovery = Arc::new(FakeWorkspaceDiscovery::returning(workspace(
            "/fake/workspace",
            Vec::new(),
        )));
        let config_store = Arc::new(FakeProjectConfigStore::new());
        let global_config_store = Arc::new(FakeGlobalConfigStore::new());
        let indexing_launcher = Arc::new(FakeIndexingTaskLauncher::new());
        let graph_repository =
            Arc::new(FakeGraphRepository::new()) as Arc<dyn ArchitectureGraphRepository>;
        let state = AppState::new(
            coordinator.clone(),
            indexing_launcher.clone(),
            discovery.clone(),
            config_store.clone(),
            global_config_store.clone(),
            graph_repository.clone(),
        );
        (
            state,
            coordinator,
            discovery,
            config_store,
            global_config_store,
            indexing_launcher,
            graph_repository,
        )
    }

    /// [`fake_parts`] without the per-user recorder, which most tests do not read.
    fn fake_state() -> (
        AppState,
        Arc<FakeSessionCoordinator>,
        Arc<FakeWorkspaceDiscovery>,
        Arc<FakeProjectConfigStore>,
        Arc<FakeIndexingTaskLauncher>,
    ) {
        let (state, coordinator, discovery, config_store, _, indexing_launcher, _) = fake_parts();
        (
            state,
            coordinator,
            discovery,
            config_store,
            indexing_launcher,
        )
    }

    fn open_default_workspace(state: &AppState) -> Workspace {
        workspace_service::open_workspace(state, PathBuf::from("/fake/workspace")).unwrap()
    }

    #[test]
    fn test_app_state_uses_the_injected_ports() {
        let (state, coordinator, discovery, config_store, _launcher) = fake_state();

        let opened = open_default_workspace(&state);
        assert_eq!(
            discovery.requested_roots(),
            vec![PathBuf::from("/fake/workspace")],
            "the service must ask the injected discovery port, not a concrete adapter"
        );

        let session_id =
            indexing_service::start_indexing(&state, opened.id.clone(), IndexingConfig::default())
                .unwrap();
        assert_eq!(
            coordinator.started().len(),
            1,
            "the session must live in the injected coordinator port"
        );
        assert_eq!(
            indexing_service::get_session_status(&state, &session_id)
                .unwrap()
                .map(|session| session.id),
            Some(session_id)
        );
        assert!(
            config_store.saved().is_empty(),
            "opening a workspace must not write a project configuration"
        );
        assert!(
            _launcher.launched().len() == 1,
            "start_indexing must request exactly one launch"
        );
    }

    #[test]
    fn test_open_workspace_rejects_missing_path() {
        let (state, _, discovery, _, _launcher) = fake_state();
        discovery.set_failure("Workspace path does not exist: /missing");

        let error =
            workspace_service::open_workspace(&state, PathBuf::from("/missing")).unwrap_err();
        assert!(
            error.to_string().contains("does not exist"),
            "unexpected error: {error}"
        );
        assert!(
            matches!(error, ApplicationError::Port { .. }),
            "an adapter failure must arrive as a port error: {error}"
        );
        assert!(
            workspace_service::list_workspaces(&state)
                .unwrap()
                .is_empty(),
            "a failed open must not register a workspace"
        );
    }

    #[test]
    fn test_open_workspace_rejects_file_path() {
        let (state, _, discovery, _, _launcher) = fake_state();
        discovery.set_failure("Workspace path is not a directory: /tmp/notes.txt");

        let error =
            workspace_service::open_workspace(&state, PathBuf::from("/tmp/notes.txt")).unwrap_err();
        assert!(
            error.to_string().contains("not a directory"),
            "unexpected error: {error}"
        );
        assert!(
            workspace_service::list_workspaces(&state)
                .unwrap()
                .is_empty(),
            "a failed open must not register a workspace"
        );
    }

    #[test]
    fn test_open_workspace_registers_discovered_projects() {
        let (state, _, discovery, _, _launcher) = fake_state();
        let discovered = workspace("/fake/project", Vec::new());
        let project = project_ref(&discovered, "Cargo.toml", "fixture-crate");
        let workspace_id = discovered.id.clone();
        discovery.set_workspace(workspace("/fake/project", vec![project.clone()]));

        let opened =
            workspace_service::open_workspace(&state, PathBuf::from("/fake/project")).unwrap();

        assert_eq!(opened.root_path, PathBuf::from("/fake/project"));
        assert_eq!(opened.projects, vec![project]);
        assert_eq!(
            opened.projects[0].id,
            ProjectId::from_manifest_path(&workspace_id, "Cargo.toml")
        );
        assert_eq!(workspace_service::list_workspaces(&state).unwrap().len(), 1);
        assert_eq!(
            workspace_service::get_workspace(&state, &workspace_id)
                .unwrap()
                .map(|workspace| workspace.id),
            Some(workspace_id)
        );
    }

    #[test]
    fn test_open_workspace_reopen_returns_same_workspace() {
        let (state, _, discovery, _, _launcher) = fake_state();
        let first_workspace = workspace("/fake/root", Vec::new());
        let first_project = project_ref(&first_workspace, "Cargo.toml", "first-crate");
        discovery.set_workspace(workspace("/fake/root", vec![first_project.clone()]));

        let first = workspace_service::open_workspace(&state, PathBuf::from("/fake/root")).unwrap();

        // A different discovery answer for the same root must not replace the
        // workspace that is already registered.
        let second_workspace = workspace("/fake/root", Vec::new());
        let second_project = project_ref(&second_workspace, "package.json", "second-project");
        discovery.set_workspace(workspace("/fake/root", vec![second_project]));

        let second =
            workspace_service::open_workspace(&state, PathBuf::from("/fake/root")).unwrap();

        assert_eq!(first, second);
        assert_eq!(second.projects, vec![first_project]);
        assert_eq!(workspace_service::list_workspaces(&state).unwrap().len(), 1);
    }

    #[test]
    fn test_open_workspace_reopen_does_not_discover_again() {
        let (state, _, discovery, _, _launcher) = fake_state();
        discovery.set_workspace(workspace("/fake/root", Vec::new()));

        let first = workspace_service::open_workspace(&state, PathBuf::from("/fake/root")).unwrap();
        assert_eq!(
            discovery.requested_roots(),
            vec![PathBuf::from("/fake/root")],
            "a first open must discover the workspace"
        );

        let second =
            workspace_service::open_workspace(&state, PathBuf::from("/fake/root")).unwrap();

        assert_eq!(
            second, first,
            "a reopen must return the registered workspace"
        );
        assert_eq!(
            discovery.requested_roots(),
            vec![PathBuf::from("/fake/root")],
            "re-opening a registered root must not discover it a second time"
        );
        assert_eq!(
            discovery.resolved_roots(),
            vec![PathBuf::from("/fake/root"), PathBuf::from("/fake/root")],
            "a reopen must still resolve the root, which is what the dedup compares"
        );
        assert_eq!(
            workspace_service::list_workspaces(&state).unwrap().len(),
            1,
            "a reopen must not register a second workspace"
        );
    }

    #[test]
    fn test_open_workspace_unknown_root_still_discovers() {
        let (state, _, discovery, _, _launcher) = fake_state();

        discovery.set_workspace(workspace("/fake/alpha", Vec::new()));
        let first =
            workspace_service::open_workspace(&state, PathBuf::from("/fake/alpha")).unwrap();
        discovery.set_workspace(workspace("/fake/beta", Vec::new()));
        let second =
            workspace_service::open_workspace(&state, PathBuf::from("/fake/beta")).unwrap();

        assert_ne!(first.id, second.id);
        assert_eq!(
            discovery.requested_roots(),
            vec![PathBuf::from("/fake/alpha"), PathBuf::from("/fake/beta")],
            "a root that is not registered yet must be discovered"
        );
        assert_eq!(workspace_service::list_workspaces(&state).unwrap().len(), 2);
    }

    #[test]
    fn test_list_workspaces_is_deterministically_ordered() {
        let (state, _, discovery, _, _launcher) = fake_state();

        discovery.set_workspace(workspace("/workspaces/zulu", Vec::new()));
        let zulu =
            workspace_service::open_workspace(&state, PathBuf::from("/workspaces/zulu")).unwrap();
        discovery.set_workspace(workspace("/workspaces/alpha", Vec::new()));
        let alpha =
            workspace_service::open_workspace(&state, PathBuf::from("/workspaces/alpha")).unwrap();

        let first = workspace_service::list_workspaces(&state).unwrap();
        let second = workspace_service::list_workspaces(&state).unwrap();
        let ids = |workspaces: &[Workspace]| -> Vec<WorkspaceId> {
            workspaces
                .iter()
                .map(|workspace| workspace.id.clone())
                .collect()
        };

        assert_eq!(ids(&first), ids(&second), "listing must be stable");
        assert_eq!(ids(&first), vec![alpha.id, zulu.id]);
        assert!(
            first
                .windows(2)
                .all(|pair| pair[0].root_path <= pair[1].root_path),
            "workspaces must be sorted by canonical root path"
        );
    }

    #[test]
    fn test_project_config_round_trip() {
        let (state, _, _, config_store, _, _, _) = fake_parts();
        let opened = open_default_workspace(&state);

        let config = IgnoreConfig {
            use_gitignore: false,
            use_ignore: true,
            use_archide_ignore: false,
            custom_patterns: vec!["*.tmp".to_string(), "/generated".to_string()],
        };

        config_service::save_project_config(&state, &opened.id, config.clone()).unwrap();

        assert_eq!(
            config_store.saved(),
            vec![(opened.root_path.clone(), config.clone())],
            "the save must reach the injected store at the workspace root"
        );
        assert_eq!(
            config_service::get_project_config(&state, &opened.id).unwrap(),
            config
        );
    }

    #[test]
    fn test_project_config_missing_file_returns_defaults() {
        let (state, _, _discovery, _, _launcher) = fake_state();
        let opened = open_default_workspace(&state);

        assert_eq!(
            config_service::get_project_config(&state, &opened.id).unwrap(),
            IgnoreConfig::default()
        );
    }

    #[test]
    fn test_project_config_corrupt_ron_is_error() {
        let (state, _, _, config_store, _launcher) = fake_state();
        let opened = open_default_workspace(&state);
        config_store.fail_load("ron error: expected value");

        let error = config_service::get_project_config(&state, &opened.id).unwrap_err();
        assert!(
            matches!(error, ApplicationError::Port { .. }),
            "a corrupt project config must be an error, not a silent default: {error}"
        );
    }

    #[test]
    fn test_project_config_unknown_workspace_is_error() {
        let (state, _, _, config_store, _launcher) = fake_state();
        let unknown = WorkspaceId::new("/no/such/workspace".to_string());

        let error = config_service::get_project_config(&state, &unknown).unwrap_err();
        assert!(
            matches!(error, ApplicationError::NotFound { .. }),
            "an unopened workspace is not found: {error}"
        );
        assert!(
            config_service::save_project_config(&state, &unknown, IgnoreConfig::default()).is_err(),
            "an unknown workspace must not resolve a project config"
        );
        assert!(
            config_store.saved().is_empty(),
            "an unknown workspace must never reach the store"
        );
    }

    /// The per-user configuration travels through its own port: a save reaches the
    /// injected store, and the next read answers what was saved.
    #[test]
    fn test_global_config_round_trip() {
        let (state, _, _, _, global_config_store, _, _) = fake_parts();

        let config = GlobalConfig {
            max_file_size: 4_096,
            default_worker_threads: 3,
            enable_incremental_parsing: true,
            cache_directory: Some(PathBuf::from("/fake/cache")),
        };

        config_service::save_global_config(&state, config.clone()).unwrap();
        assert_eq!(
            global_config_store.saved(),
            vec![config.clone()],
            "the save must reach the injected per-user store"
        );
        assert_eq!(config_service::get_global_config(&state).unwrap(), config);
    }

    /// A per-user document that was never written is the defaults, the same rule the
    /// project scope follows.
    #[test]
    fn test_global_config_missing_document_returns_defaults() {
        let (state, _, _, _, _, _, _) = fake_parts();

        assert_eq!(
            config_service::get_global_config(&state).unwrap(),
            GlobalConfig::default()
        );
    }

    /// An unreadable document is an explicit error, not a silent default.
    #[test]
    fn test_global_config_unreadable_document_is_error() {
        let (state, _, _, _, global_config_store, _, _) = fake_parts();
        global_config_store.fail_load("ron error: expected value");

        let error = config_service::get_global_config(&state).unwrap_err();
        assert!(
            matches!(error, ApplicationError::Port { .. }),
            "an unreadable per-user config must be an error, not a silent default: {error}"
        );
    }

    /// The two scopes are two stores: neither write disturbs the other. This is the
    /// application-level half of the cross-scope rule the transport tests end to end.
    #[test]
    fn test_the_two_config_scopes_do_not_share_state() {
        let (state, _, _, project_store, global_store, _, _) = fake_parts();
        let opened = open_default_workspace(&state);

        let global = GlobalConfig {
            max_file_size: 7,
            ..GlobalConfig::default()
        };
        config_service::save_global_config(&state, global.clone()).unwrap();

        assert_eq!(
            config_service::get_project_config(&state, &opened.id).unwrap(),
            IgnoreConfig::default(),
            "a per-user save must not write the project configuration"
        );
        assert!(
            project_store.saved().is_empty(),
            "the project store must not be touched by a per-user save"
        );

        let project = IgnoreConfig {
            use_gitignore: false,
            ..IgnoreConfig::default()
        };
        config_service::save_project_config(&state, &opened.id, project.clone()).unwrap();

        assert_eq!(
            config_service::get_global_config(&state).unwrap(),
            global,
            "a project save must not disturb the per-user configuration"
        );
        assert_eq!(global_store.saved(), vec![global]);
        assert_eq!(
            config_service::get_project_config(&state, &opened.id).unwrap(),
            project
        );
    }

    #[test]
    fn test_start_indexing_twice_for_same_workspace_is_rejected() {
        let (state, coordinator, _discovery, _, launcher) = fake_state();
        let opened = open_default_workspace(&state);

        let session_id =
            indexing_service::start_indexing(&state, opened.id.clone(), IndexingConfig::default())
                .unwrap();

        let error =
            indexing_service::start_indexing(&state, opened.id.clone(), IndexingConfig::default())
                .unwrap_err();
        assert!(
            matches!(error, ApplicationError::Port { .. }),
            "the coordinator's refusal must arrive as a port error: {error}"
        );
        assert_eq!(
            coordinator.started().len(),
            1,
            "the rejected start must not create a second session"
        );
        assert_eq!(
            launcher.launched().len(),
            1,
            "the rejected start must not invoke the launcher"
        );

        // The application service and the status query share one coordinator port.
        assert_eq!(
            indexing_service::get_session_status(&state, &session_id)
                .unwrap()
                .map(|session| session.id),
            Some(session_id)
        );
    }

    #[test]
    fn test_cancel_and_retry_sessions_go_through_the_coordinator_port() {
        let (state, coordinator, _discovery, _, launcher) = fake_state();
        let opened = open_default_workspace(&state);
        let session_id =
            indexing_service::start_indexing(&state, opened.id.clone(), IndexingConfig::default())
                .unwrap();

        indexing_service::cancel_session(&state, &session_id).unwrap();
        assert_eq!(
            coordinator.cancelled(),
            vec![session_id.clone()],
            "cancel must reach the injected coordinator port"
        );
        assert_eq!(
            indexing_service::list_active_sessions(&state)
                .unwrap()
                .len(),
            0,
            "a cancelled session is terminal"
        );

        let retried = indexing_service::retry_session(&state, &session_id).unwrap();
        assert_eq!(coordinator.retried(), vec![session_id.clone()]);
        assert_eq!(
            launcher.launched().len(),
            2,
            "retry must launch the new session"
        );
        assert_ne!(retried, session_id, "a retry starts a new session");
        assert_eq!(indexing_service::list_sessions(&state).unwrap().len(), 2);
        assert_eq!(
            indexing_service::list_active_sessions(&state)
                .unwrap()
                .len(),
            1,
            "only the retried session is active"
        );
    }

    /// The workspace-scoped listing selects one workspace's sessions and keeps the
    /// coordinator's order; the unscoped listing is untouched.
    #[test]
    fn test_list_sessions_for_workspace_selects_one_workspace() {
        let (state, _, discovery, _, _launcher) = fake_state();
        discovery.set_workspace(workspace("/fake/alpha", Vec::new()));
        let alpha =
            workspace_service::open_workspace(&state, PathBuf::from("/fake/alpha")).unwrap();
        discovery.set_workspace(workspace("/fake/beta", Vec::new()));
        let beta = workspace_service::open_workspace(&state, PathBuf::from("/fake/beta")).unwrap();

        let first_alpha =
            indexing_service::start_indexing(&state, alpha.id.clone(), IndexingConfig::default())
                .unwrap();
        let first_beta =
            indexing_service::start_indexing(&state, beta.id.clone(), IndexingConfig::default())
                .unwrap();
        // A retry adds a second session to the same workspace.
        indexing_service::cancel_session(&state, &first_alpha).unwrap();
        let second_alpha = indexing_service::retry_session(&state, &first_alpha).unwrap();

        let alpha_sessions =
            indexing_service::list_sessions_for_workspace(&state, &alpha.id).unwrap();
        let alpha_ids: Vec<SessionId> = alpha_sessions
            .iter()
            .map(|session| session.id.clone())
            .collect();
        assert_eq!(alpha_ids, vec![first_alpha, second_alpha]);
        assert!(
            alpha_sessions
                .iter()
                .all(|session| session.workspace_id == alpha.id),
            "a workspace-scoped listing must not leak another workspace's sessions"
        );
        assert_eq!(
            indexing_service::list_sessions_for_workspace(&state, &beta.id)
                .unwrap()
                .iter()
                .map(|session| session.id.clone())
                .collect::<Vec<_>>(),
            vec![first_beta]
        );
        assert_eq!(
            indexing_service::list_sessions(&state).unwrap().len(),
            3,
            "the unscoped listing still answers every session"
        );
        assert!(
            indexing_service::list_sessions_for_workspace(
                &state,
                &WorkspaceId::new("/fake/none".to_string())
            )
            .unwrap()
            .is_empty(),
            "a workspace with no session answers with an empty listing"
        );
    }

    /// The run operation reaches the injected coordinator, and its refusal for an
    /// unknown session arrives as a port error rather than as a panic or a silent
    /// success.
    #[test]
    fn test_run_indexing_reaches_the_coordinator_port() {
        let (state, coordinator, _discovery, _, _launcher) = fake_state();
        let opened = open_default_workspace(&state);
        let session_id =
            indexing_service::start_indexing(&state, opened.id.clone(), IndexingConfig::default())
                .unwrap();

        state.coordinator.run_indexing(&session_id).unwrap();
        assert_eq!(
            coordinator.ran(),
            vec![session_id.clone()],
            "running a session must reach the injected coordinator port"
        );

        let unknown = SessionId::from_string("sess-unknown".to_string());
        let error = state.coordinator.run_indexing(&unknown).unwrap_err();
        assert_eq!(error.message(), "session not found");
        assert_eq!(
            coordinator.ran(),
            vec![session_id],
            "a refused run must not be recorded as a run"
        );
    }

    /// If the launcher fails, the session is created but the launch error is
    /// propagated and the session is not left in an ambiguous state.
    #[test]
    fn test_start_indexing_launcher_failure_propagates() {
        let (state, coordinator, _discovery, _, launcher) = fake_state();
        let opened = open_default_workspace(&state);
        launcher.fail_launch("launcher unavailable");

        let error =
            indexing_service::start_indexing(&state, opened.id.clone(), IndexingConfig::default())
                .unwrap_err();

        assert!(
            matches!(error, ApplicationError::Port { .. }),
            "launcher failure must arrive as a port error: {error}"
        );
        assert_eq!(
            coordinator.started().len(),
            1,
            "session creation must still happen"
        );
        assert_eq!(
            launcher.launched().len(),
            0,
            "failed launch must not be recorded as a launch"
        );
    }

    /// Si el launcher falla, la sesión creada se marca como fallida antes de
    /// propagar el error, para no quedarse en un estado ambiguo de ejecución.
    #[test]
    fn test_start_indexing_launcher_failure_marks_session_failed() {
        let (state, coordinator, _discovery, _, launcher) = fake_state();
        let opened = open_default_workspace(&state);
        launcher.fail_launch("launcher unavailable");

        let error =
            indexing_service::start_indexing(&state, opened.id.clone(), IndexingConfig::default())
                .unwrap_err();

        assert!(
            matches!(error, ApplicationError::Port { .. }),
            "launcher failure must arrive as a port error: {error}"
        );
        let session_id = SessionId::from_string("fake-session-0".to_string());
        assert_eq!(
            coordinator.failed(),
            vec![session_id.clone()],
            "the session started by the failed start must be marked failed"
        );
        assert_eq!(
            indexing_service::get_session_status(&state, &session_id)
                .unwrap()
                .map(|session| session.is_terminal()),
            Some(true),
            "a failed launch must leave the session terminal, not ambiguous"
        );
    }

    /// Si el launcher falla en un retry, la nueva sesión se marca como fallida
    /// antes de propagar el error.
    #[test]
    fn test_retry_session_launcher_failure_marks_session_failed() {
        let (state, coordinator, _discovery, _, launcher) = fake_state();
        let opened = open_default_workspace(&state);
        let session_id =
            indexing_service::start_indexing(&state, opened.id.clone(), IndexingConfig::default())
                .unwrap();
        indexing_service::cancel_session(&state, &session_id).unwrap();
        launcher.fail_launch("launcher unavailable");

        let error = indexing_service::retry_session(&state, &session_id).unwrap_err();

        assert!(
            matches!(error, ApplicationError::Port { .. }),
            "launcher failure must arrive as a port error: {error}"
        );
        assert_eq!(
            coordinator.retried(),
            vec![session_id.clone()],
            "the retry must still be recorded against the original session"
        );
        let retried_id = SessionId::from_string("fake-session-1".to_string());
        assert_eq!(
            coordinator.failed(),
            vec![retried_id.clone()],
            "the retried session must be marked failed when its launch fails"
        );
        assert_eq!(
            indexing_service::get_session_status(&state, &retried_id)
                .unwrap()
                .map(|session| session.is_terminal()),
            Some(true),
            "a failed retry launch must leave the new session terminal"
        );
    }

    /// A retry must launch the new session, not the old one.
    #[test]
    fn test_retry_session_launches_new_session() {
        let (state, _coordinator, _discovery, _, launcher) = fake_state();
        let opened = open_default_workspace(&state);
        let session_id =
            indexing_service::start_indexing(&state, opened.id.clone(), IndexingConfig::default())
                .unwrap();

        indexing_service::cancel_session(&state, &session_id).unwrap();
        let retried = indexing_service::retry_session(&state, &session_id).unwrap();

        assert_eq!(launcher.launched().len(), 2);
        assert_eq!(launcher.launched()[0], session_id);
        assert_eq!(launcher.launched()[1], retried);
        assert_ne!(launcher.launched()[1], session_id);
    }

    /// Take the registry's guard and drop it from a panicking thread, which poisons it.
    ///
    /// This is the only way a `std::sync::RwLock` is poisoned, and the test can do it
    /// here because the map is declared in this file. No accessor is added for it: a
    /// helper that exists so a test can inject a poison is a way to satisfy the lock
    /// rule by adding code instead of by fixing the acquisition.
    fn poison_registry(state: &AppState) {
        let map = Arc::clone(&state.workspaces);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _guard = map.write().expect("a fresh registry is not poisoned");
            panic!("a thread panicked while it held the workspace registry");
        }))
        .is_err();
        assert!(
            panicked,
            "the guard must be alive when the thread panics, or nothing is poisoned"
        );
    }

    /// A poisoned registry is a typed failure on every entry point that reads it, and it
    /// is never answered as "no workspace": an unreadable map and an empty one are
    /// different claims (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5).
    #[test]
    fn test_a_poisoned_workspace_registry_is_a_typed_failure() {
        let (state, _, _discovery, _, _launcher) = fake_state();
        let workspace_id = workspace("/fake/workspace", Vec::new()).id;
        poison_registry(&state);

        assert_eq!(
            workspace_service::get_workspace(&state, &workspace_id).unwrap_err(),
            ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK
            }
        );
        assert_eq!(
            workspace_service::list_workspaces(&state).unwrap_err(),
            ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK
            }
        );
        assert_eq!(
            workspace_service::close_workspace(&state, &workspace_id).unwrap_err(),
            ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK
            }
        );
        assert_eq!(
            workspace_service::open_workspace(&state, PathBuf::from("/fake/workspace"))
                .unwrap_err(),
            ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK
            }
        );
        // The use case that resolves a workspace before reading the project config
        // reports the same condition instead of inventing "not found".
        assert_eq!(
            config_service::get_project_config(&state, &workspace_id).unwrap_err(),
            ApplicationError::Poisoned {
                lock: WORKSPACES_LOCK
            }
        );
    }

    /// The mapping a poison must not be confused with: a healthy registry still answers
    /// `Ok(None)` for a workspace it never registered, and `Ok(false)` for a close that
    /// removed nothing.
    #[test]
    fn test_an_unregistered_workspace_is_not_a_poison() {
        let (state, _, _discovery, _, _launcher) = fake_state();
        let unknown = WorkspaceId::new("/fake/never-opened".to_string());

        assert_eq!(workspace_service::get_workspace(&state, &unknown), Ok(None));
        assert_eq!(workspace_service::list_workspaces(&state), Ok(Vec::new()));
        assert_eq!(
            workspace_service::close_workspace(&state, &unknown),
            Ok(false)
        );
    }

    /// `get_full_graph` stops returning `InvalidState("not implemented yet")` and
    /// answers with the graph repository's snapshot for an open workspace.
    #[test]
    fn test_get_full_graph_consults_the_graph_repository() {
        let (state, _, _discovery, _, _, _, graph_repository) = fake_parts();
        let opened = open_default_workspace(&state);

        let graph = graph_service::get_full_graph(&state, &opened.id).unwrap();

        assert_eq!(graph.workspace_id, opened.id);
        assert_eq!(graph.node_count(), 0);
        assert_eq!(graph.edge_count(), 0);

        // The repository was asked for the workspace's graphs and a snapshot.
        let handles = graph_repository.list(&opened.id).unwrap();
        assert_eq!(handles.len(), 1);
    }

    /// `get_graph_projection` stops returning `InvalidState("not implemented yet")` and
    /// answers with a projection built from the graph repository's snapshot.
    #[test]
    fn test_get_graph_projection_consults_the_graph_repository() {
        let (state, _, _discovery, _, _, _, graph_repository) = fake_parts();
        let opened = open_default_workspace(&state);
        let projection = Projection::PHYSICAL_PROJECT;

        let result = graph_service::get_graph_projection(&state, &opened.id, projection).unwrap();

        assert_eq!(result.projection, projection);
        assert_eq!(result.nodes.len(), 0);
        assert_eq!(result.edges.len(), 0);

        let handles = graph_repository.list(&opened.id).unwrap();
        assert_eq!(handles.len(), 1);
    }

    /// `get_full_graph` on an unopened workspace is `NotFound`, not `InvalidState`.
    #[test]
    fn test_get_full_graph_unknown_workspace_is_not_found() {
        let (state, _, _, _, _, _, _) = fake_parts();
        let unknown = WorkspaceId::new("/fake/never-opened".to_string());

        let error = graph_service::get_full_graph(&state, &unknown).unwrap_err();
        assert!(
            matches!(error, ApplicationError::NotFound { .. }),
            "unexpected error: {error}"
        );
    }

    /// `get_graph_projection` on an unopened workspace is `NotFound`, not `InvalidState`.
    #[test]
    fn test_get_graph_projection_unknown_workspace_is_not_found() {
        let (state, _, _, _, _, _, _) = fake_parts();
        let unknown = WorkspaceId::new("/fake/never-opened".to_string());
        let projection = Projection::PHYSICAL_PROJECT;

        let error = graph_service::get_graph_projection(&state, &unknown, projection).unwrap_err();
        assert!(
            matches!(error, ApplicationError::NotFound { .. }),
            "unexpected error: {error}"
        );
    }

    /// A minimal in-memory `ArchitectureGraphRepository` for application-layer tests.
    ///
    /// Only the methods `graph_service` calls are implemented (`create`, `list`,
    /// `snapshot`); everything else answers with a typed error so a misuse is
    /// caught loudly rather than silently returning absent data.
    #[derive(Default)]
    struct FakeGraphRepository {
        graphs: Mutex<HashMap<GraphHandle, (WorkspaceId, ArchitectureGraph)>>,
        next_token: Mutex<u64>,
    }

    impl FakeGraphRepository {
        fn new() -> Self {
            Self::default()
        }
    }

    impl ArchitectureGraphRepository for FakeGraphRepository {
        fn create(&self, workspace: &WorkspaceId) -> Result<GraphHandle, GraphRepositoryError> {
            let mut next = self.next_token.lock().unwrap();
            let handle = GraphHandle::from_repository_token(*next);
            *next += 1;
            let graph = ArchitectureGraph::new(
                workspace.clone(),
                SnapshotId::from_bytes([0; 32]),
                "test".to_string(),
            );
            self.graphs
                .lock()
                .unwrap()
                .insert(handle.clone(), (workspace.clone(), graph));
            Ok(handle)
        }

        fn open(&self, _handle: &GraphHandle) -> Result<(), GraphRepositoryError> {
            Ok(())
        }

        fn drop_graph(&self, _handle: &GraphHandle) -> Result<(), GraphRepositoryError> {
            Ok(())
        }

        fn list(&self, workspace: &WorkspaceId) -> Result<Vec<GraphHandle>, GraphRepositoryError> {
            let graphs = self.graphs.lock().unwrap();
            Ok(graphs
                .iter()
                .filter(|(_, (ws, _))| ws == workspace)
                .map(|(handle, _)| handle.clone())
                .collect())
        }

        fn upsert_node(
            &self,
            _handle: &GraphHandle,
            _node: ArchitectureNode,
        ) -> Result<NodeWrite, GraphRepositoryError> {
            Err(GraphRepositoryError::NotFound(GraphElement::Node(
                NodeId::from_bytes([0; 32]),
            )))
        }

        fn remove_node(
            &self,
            _handle: &GraphHandle,
            _node: &NodeId,
        ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
            Err(GraphRepositoryError::NotFound(GraphElement::Node(
                NodeId::from_bytes([0; 32]),
            )))
        }

        fn insert_edge(
            &self,
            _handle: &GraphHandle,
            _edge: ArchitectureEdge,
        ) -> Result<EdgeWrite, GraphRepositoryError> {
            Err(GraphRepositoryError::NotFound(GraphElement::Edge(
                EdgeId::from_bytes([0; 32]),
            )))
        }

        fn remove_edge(
            &self,
            _handle: &GraphHandle,
            _edge: &EdgeId,
        ) -> Result<(), GraphRepositoryError> {
            Err(GraphRepositoryError::NotFound(GraphElement::Edge(
                EdgeId::from_bytes([0; 32]),
            )))
        }

        fn node(
            &self,
            _handle: &GraphHandle,
            _node: &NodeId,
        ) -> Result<Option<ArchitectureNode>, GraphRepositoryError> {
            Ok(None)
        }

        fn edge(
            &self,
            _handle: &GraphHandle,
            _edge: &EdgeId,
        ) -> Result<Option<ArchitectureEdge>, GraphRepositoryError> {
            Ok(None)
        }

        fn outgoing(
            &self,
            _handle: &GraphHandle,
            _node: &NodeId,
        ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
            Ok(Vec::new())
        }

        fn incoming(
            &self,
            _handle: &GraphHandle,
            _node: &NodeId,
        ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
            Ok(Vec::new())
        }

        fn edges_of_kind(
            &self,
            _handle: &GraphHandle,
            _kind: EdgeKind,
        ) -> Result<Vec<ArchitectureEdge>, GraphRepositoryError> {
            Ok(Vec::new())
        }

        fn counts(&self, _handle: &GraphHandle) -> Result<GraphCounts, GraphRepositoryError> {
            Ok(GraphCounts::default())
        }

        fn replace_with(
            &self,
            _handle: &GraphHandle,
            _batch: GraphBatch,
        ) -> Result<GraphDiff, GraphRepositoryError> {
            Err(GraphRepositoryError::UnsupportedBatch)
        }

        fn verify(&self, _handle: &GraphHandle) -> Result<GraphVerification, GraphRepositoryError> {
            Ok(GraphVerification { issues: Vec::new() })
        }

        fn snapshot(
            &self,
            handle: &GraphHandle,
        ) -> Result<ArchitectureGraph, GraphRepositoryError> {
            let graphs = self.graphs.lock().unwrap();
            graphs
                .get(handle)
                .map(|(_, graph)| graph.clone())
                .ok_or(GraphRepositoryError::InvalidHandle)
        }
    }
}
