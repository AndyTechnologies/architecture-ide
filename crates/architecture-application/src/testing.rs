//! In-memory fakes for the ports this crate declares.
//!
//! The payoff of the port inversion is that the application services can be
//! exercised without the real indexer, the real filesystem walk or the real
//! configuration file, so every fake here is pure memory: no temporary
//! directory, no adapter from `architecture-infrastructure` and no I/O at all.
//! Each fake implements exactly the capabilities the services call, and it
//! records what it was asked for, so a test can assert the delegation itself and
//! not only the value that came back.
//!
//! This module is compiled for tests only. It is not a product surface: nothing
//! outside `#[cfg(test)]` may name it, because a fake in a release build would be
//! a second implementation of a port with no consumer.

use crate::ports::{PortError, ProjectConfigStore, SessionCoordinator, WorkspaceDiscovery};
use architecture_domain::{
    IgnoreConfig, IndexingConfig, IndexingSession, ProjectRef, SessionId, Timestamp, Workspace,
    WorkspaceId,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Build the workspace value a discovery fake hands back.
///
/// `Workspace` is a domain value with no constructor that takes every field, so
/// the fake spells it out here once: identity and display name derive from the
/// root, the ignore configuration is the default and the instants are the epoch,
/// which keeps every fake fixture comparable by value.
pub fn workspace(root: &str, projects: Vec<ProjectRef>) -> Workspace {
    let root_path = PathBuf::from(root);
    Workspace {
        id: WorkspaceId::new(root.to_string()),
        name: root_path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| root.to_string()),
        root_path,
        is_active: false,
        projects,
        ignore_config: IgnoreConfig::default(),
        created_at: Timestamp::from_millis(0),
        last_indexed_at: None,
    }
}

/// Build the project reference a discovered workspace carries.
pub fn project_ref(workspace: &Workspace, manifest_path: &str, name: &str) -> ProjectRef {
    ProjectRef {
        id: architecture_domain::ProjectId::from_manifest_path(&workspace.id, manifest_path),
        name: name.to_string(),
        manifest_path: manifest_path.to_string(),
    }
}

/// A `SessionCoordinator` that keeps its sessions in a `Vec`.
///
/// It enforces the contract the real coordinator enforces and the services rely
/// on — at most one non-terminal session per workspace — so a test that rejects a
/// second start is testing application behaviour instead of a stub that never
/// fails.
#[derive(Default)]
pub struct FakeSessionCoordinator {
    inner: Mutex<CoordinatorState>,
}

#[derive(Default)]
struct CoordinatorState {
    sessions: Vec<IndexingSession>,
    started: Vec<(WorkspaceId, IndexingConfig)>,
    cancelled: Vec<SessionId>,
    retried: Vec<SessionId>,
}

impl FakeSessionCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every `start_session` call that succeeded, in call order.
    pub fn started(&self) -> Vec<(WorkspaceId, IndexingConfig)> {
        self.inner.lock().unwrap().started.clone()
    }

    /// Every `cancel_session` call that succeeded, in call order.
    pub fn cancelled(&self) -> Vec<SessionId> {
        self.inner.lock().unwrap().cancelled.clone()
    }

    /// Every `retry_session` call that succeeded, in call order.
    pub fn retried(&self) -> Vec<SessionId> {
        self.inner.lock().unwrap().retried.clone()
    }
}

impl SessionCoordinator for FakeSessionCoordinator {
    fn start_session(
        &self,
        workspace_id: WorkspaceId,
        config: IndexingConfig,
    ) -> Result<SessionId, PortError> {
        let mut state = self.inner.lock().unwrap();

        if state
            .sessions
            .iter()
            .any(|session| session.workspace_id == workspace_id && !session.is_terminal())
        {
            return Err(PortError::new(format!(
                "indexing session already active for workspace: {}",
                workspace_id.0
            )));
        }

        let session_id = SessionId::from_string(format!("fake-session-{}", state.sessions.len()));
        state.sessions.push(IndexingSession::new(
            session_id.clone(),
            workspace_id.clone(),
            config.clone(),
            Timestamp::from_millis(0),
        ));
        state.started.push((workspace_id, config));
        Ok(session_id)
    }

    fn cancel_session(&self, session_id: &SessionId) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        let cancelled = {
            let session = state
                .sessions
                .iter_mut()
                .find(|session| &session.id == session_id)
                .ok_or_else(|| PortError::new("session not found"))?;
            if session.is_terminal() {
                false
            } else {
                session.cancel(Timestamp::from_millis(1));
                true
            }
        };
        if cancelled {
            state.cancelled.push(session_id.clone());
        }
        Ok(())
    }

    fn retry_session(&self, session_id: &SessionId) -> Result<SessionId, PortError> {
        let (workspace_id, config) = {
            let state = self.inner.lock().unwrap();
            let session = state
                .sessions
                .iter()
                .find(|session| &session.id == session_id)
                .ok_or_else(|| PortError::new("session not found"))?;
            (session.workspace_id.clone(), session.config.clone())
        };

        let new_session_id = self.start_session(workspace_id, config)?;
        self.inner.lock().unwrap().retried.push(session_id.clone());
        Ok(new_session_id)
    }

    fn get_session(&self, session_id: &SessionId) -> Option<IndexingSession> {
        self.inner
            .lock()
            .unwrap()
            .sessions
            .iter()
            .find(|session| &session.id == session_id)
            .cloned()
    }

    fn list_sessions(&self) -> Vec<IndexingSession> {
        self.inner.lock().unwrap().sessions.clone()
    }

    fn list_active_sessions(&self) -> Vec<IndexingSession> {
        self.inner
            .lock()
            .unwrap()
            .sessions
            .iter()
            .filter(|session| !session.is_terminal())
            .cloned()
            .collect()
    }
}

/// A `WorkspaceDiscovery` that answers from memory and records its inputs.
pub struct FakeWorkspaceDiscovery {
    outcome: Mutex<Result<Workspace, String>>,
    resolved: Mutex<Vec<PathBuf>>,
    requested: Mutex<Vec<PathBuf>>,
}

impl FakeWorkspaceDiscovery {
    /// A discovery that answers `workspace` until it is changed.
    pub fn returning(workspace: Workspace) -> Self {
        Self {
            outcome: Mutex::new(Ok(workspace)),
            resolved: Mutex::new(Vec::new()),
            requested: Mutex::new(Vec::new()),
        }
    }

    /// Change the answer a later call returns, without touching what was already
    /// recorded.
    pub fn set_workspace(&self, workspace: Workspace) {
        *self.outcome.lock().unwrap() = Ok(workspace);
    }

    /// Make later calls fail with `message`.
    pub fn set_failure(&self, message: &str) {
        *self.outcome.lock().unwrap() = Err(message.to_string());
    }

    /// Every root path the application resolved, in call order.
    pub fn resolved_roots(&self) -> Vec<PathBuf> {
        self.resolved.lock().unwrap().clone()
    }

    /// Every root path the application asked this port to open, in call order.
    pub fn requested_roots(&self) -> Vec<PathBuf> {
        self.requested.lock().unwrap().clone()
    }
}

impl WorkspaceDiscovery for FakeWorkspaceDiscovery {
    fn resolve_root(&self, root_path: PathBuf) -> Result<PathBuf, PortError> {
        self.resolved.lock().unwrap().push(root_path.clone());
        // The real adapter resolves through the same service call that opens the
        // workspace, so a scripted failure fails here too. The fake cannot
        // canonicalize without I/O, so it answers with the path it was given;
        // canonicalization itself is the adapter's, covered in the host.
        self.outcome
            .lock()
            .unwrap()
            .as_ref()
            .map(|_| root_path)
            .map_err(|message| PortError::new(message.clone()))
    }

    fn open_workspace(&self, root_path: PathBuf) -> Result<Workspace, PortError> {
        self.requested.lock().unwrap().push(root_path);
        self.outcome.lock().unwrap().clone().map_err(PortError::new)
    }
}

/// A `ProjectConfigStore` backed by a `HashMap` keyed by workspace root.
///
/// An absent key means "no configuration file yet", which is what the real
/// adapter reports as defaults; `fail_load` scripts the corrupt-file case.
#[derive(Default)]
pub struct FakeProjectConfigStore {
    inner: Mutex<ConfigStoreState>,
}

#[derive(Default)]
struct ConfigStoreState {
    stored: HashMap<PathBuf, IgnoreConfig>,
    load_error: Option<String>,
    saved: Vec<(PathBuf, IgnoreConfig)>,
}

impl FakeProjectConfigStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Make every `load` fail with `message`, the way a corrupt file does.
    pub fn fail_load(&self, message: &str) {
        self.inner.lock().unwrap().load_error = Some(message.to_string());
    }

    /// Every `save` call that succeeded, in call order.
    pub fn saved(&self) -> Vec<(PathBuf, IgnoreConfig)> {
        self.inner.lock().unwrap().saved.clone()
    }
}

impl ProjectConfigStore for FakeProjectConfigStore {
    fn load(&self, workspace_root: &Path) -> Result<IgnoreConfig, PortError> {
        let state = self.inner.lock().unwrap();
        if let Some(message) = &state.load_error {
            return Err(PortError::new(message.clone()));
        }
        Ok(state
            .stored
            .get(workspace_root)
            .cloned()
            .unwrap_or_default())
    }

    fn save(&self, workspace_root: &Path, config: IgnoreConfig) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        state
            .stored
            .insert(workspace_root.to_path_buf(), config.clone());
        state.saved.push((workspace_root.to_path_buf(), config));
        Ok(())
    }
}
