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

use crate::ports::{
    GlobalConfigStore, IndexingTaskLauncher, PortError, ProjectConfigStore, SessionCoordinator,
    WorkspaceDiscovery,
};
use crate::session_event::{
    SessionEvent, SessionEventPayload, SessionSnapshot, SessionWatch, WatchEnd, WatchError,
    WatchPoll,
};
use architecture_domain::{
    GlobalConfig, IgnoreConfig, IndexingConfig, IndexingSession, ProjectRef, SessionId, Timestamp,
    Workspace, WorkspaceId,
};
use std::collections::{HashMap, VecDeque};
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
    /// Session IDs that have been marked as failed (via fail_session).
    pub failed_sessions: Mutex<Vec<SessionId>>,
}

#[derive(Default)]
struct CoordinatorState {
    sessions: Vec<IndexingSession>,
    started: Vec<(WorkspaceId, IndexingConfig)>,
    cancelled: Vec<SessionId>,
    retried: Vec<SessionId>,
    watched: Vec<(SessionId, u64)>,
    ran: Vec<SessionId>,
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

    /// Every `watch_session` call that opened a watch, in call order, with the
    /// position it asked for.
    pub fn watched(&self) -> Vec<(SessionId, u64)> {
        self.inner.lock().unwrap().watched.clone()
    }

    /// Every `run_indexing` call that was accepted, in call order.
    pub fn ran(&self) -> Vec<SessionId> {
        self.inner.lock().unwrap().ran.clone()
    }

    /// Every `fail_session` call that succeeded, in call order.
    pub fn failed(&self) -> Vec<SessionId> {
        self.failed_sessions.lock().unwrap().clone()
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

    fn get_session(&self, session_id: &SessionId) -> Result<Option<IndexingSession>, PortError> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .sessions
            .iter()
            .find(|session| &session.id == session_id)
            .cloned())
    }

    fn list_sessions(&self) -> Result<Vec<IndexingSession>, PortError> {
        Ok(self.inner.lock().unwrap().sessions.clone())
    }

    fn list_active_sessions(&self) -> Result<Vec<IndexingSession>, PortError> {
        Ok(self
            .inner
            .lock()
            .unwrap()
            .sessions
            .iter()
            .filter(|session| !session.is_terminal())
            .cloned()
            .collect())
    }

    /// Record that the run was started. The fake has no pipeline, so running is a
    /// recorded fact and the session state is left as it is: a test asserts that the
    /// work was started, not how a run that does not exist progressed. An unknown
    /// session is refused with the same message the real coordinator uses.
    fn run_indexing(&self, session_id: &SessionId) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        let known = state
            .sessions
            .iter()
            .any(|session| &session.id == session_id);
        if !known {
            return Err(PortError::new("session not found"));
        }
        state.ran.push(session_id.clone());
        Ok(())
    }

    /// Mark a session as failed/terminal in the fake. An unknown session is
    /// refused; an already-terminal session is left as-is.
    fn fail_session(&self, session_id: &SessionId, error: String) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        let session = state
            .sessions
            .iter_mut()
            .find(|session| &session.id == session_id)
            .ok_or_else(|| PortError::new("session not found"))?;
        if !session.is_terminal() {
            session.fail(error, Timestamp::from_millis(1));
        }
        self.failed_sessions
            .lock()
            .unwrap()
            .push(session_id.clone());
        Ok(())
    }

    fn watch_session(
        &self,
        session_id: &SessionId,
        from_sequence: u64,
    ) -> Result<Box<dyn SessionWatch>, WatchError> {
        let mut state = self.inner.lock().unwrap();
        let session = state
            .sessions
            .iter()
            .find(|session| &session.id == session_id)
            .cloned()
            .ok_or_else(|| WatchError::SessionNotFound {
                session_id: session_id.clone(),
            })?;

        // A fake holds no event log, so the session's stream is one event long: the
        // snapshot at sequence 1. `last + 1` is therefore 2, and anything above it
        // is the same out-of-range rejection the real bus reports.
        const LAST_SEQUENCE: u64 = 1;
        if from_sequence > LAST_SEQUENCE + 1 {
            return Err(WatchError::SequenceOutOfRange {
                requested: from_sequence,
                last_sequence: LAST_SEQUENCE,
            });
        }
        state.watched.push((session_id.clone(), from_sequence));

        let mut queue = VecDeque::new();
        if from_sequence <= LAST_SEQUENCE {
            queue.push_back(WatchPoll::Event(SessionEvent::new(
                LAST_SEQUENCE,
                Timestamp::from_millis(0),
                SessionEventPayload::Snapshot(SessionSnapshot::capture(&session)),
            )));
        }
        Ok(Box::new(FakeWatch { queue }))
    }
}

/// The watch a fake coordinator hands out.
///
/// The fake has no producer, so its stream ends after whatever it was opened with:
/// a test that pulls again gets [`WatchEnd::Terminal`] instead of blocking forever,
/// which is the only honest end this fake can report.
struct FakeWatch {
    queue: VecDeque<WatchPoll>,
}

impl SessionWatch for FakeWatch {
    fn pull(&mut self) -> WatchPoll {
        self.queue
            .pop_front()
            .unwrap_or(WatchPoll::Finished(WatchEnd::Terminal))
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

/// A `GlobalConfigStore` backed by an `Option`, the way the real adapter is backed by a
/// document that may not exist yet.
///
/// `None` means "no configuration document", which is what the real adapter reports as
/// defaults; `fail_load` scripts the unreadable-document case, and `saved` records every
/// write so a test can assert the delegation and not only the value that came back.
#[derive(Default)]
pub struct FakeGlobalConfigStore {
    inner: Mutex<GlobalConfigStoreState>,
}

#[derive(Default)]
struct GlobalConfigStoreState {
    stored: Option<GlobalConfig>,
    load_error: Option<String>,
    saved: Vec<GlobalConfig>,
}

impl FakeGlobalConfigStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Make every `load` fail with `message`, the way an unreadable document does.
    pub fn fail_load(&self, message: &str) {
        self.inner.lock().unwrap().load_error = Some(message.to_string());
    }

    /// Every `save` call that succeeded, in call order.
    pub fn saved(&self) -> Vec<GlobalConfig> {
        self.inner.lock().unwrap().saved.clone()
    }
}

impl GlobalConfigStore for FakeGlobalConfigStore {
    fn load(&self) -> Result<GlobalConfig, PortError> {
        let state = self.inner.lock().unwrap();
        if let Some(message) = &state.load_error {
            return Err(PortError::new(message.clone()));
        }
        Ok(state.stored.clone().unwrap_or_default())
    }

    fn save(&self, config: GlobalConfig) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        state.stored = Some(config.clone());
        state.saved.push(config);
        Ok(())
    }
}

/// A fake `IndexingTaskLauncher` that records what it was asked to launch.
#[derive(Default)]
pub struct FakeIndexingTaskLauncher {
    inner: Mutex<LauncherState>,
}

#[derive(Default)]
struct LauncherState {
    launched: Vec<SessionId>,
    fail_launch: Option<String>,
}

impl FakeIndexingTaskLauncher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Make every `launch` fail with `message`.
    pub fn fail_launch(&self, message: &str) {
        self.inner.lock().unwrap().fail_launch = Some(message.to_string());
    }

    /// Every `launch` call that succeeded, in call order.
    pub fn launched(&self) -> Vec<SessionId> {
        self.inner.lock().unwrap().launched.clone()
    }
}

impl IndexingTaskLauncher for FakeIndexingTaskLauncher {
    fn launch(&self, session_id: SessionId) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        if let Some(message) = &state.fail_launch {
            return Err(PortError::new(message.clone()));
        }
        state.launched.push(session_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_event::{SessionEventPayload, WatchEnd, WatchError, WatchPoll};

    /// A global store that has never been written answers the defaults, and a write is
    /// both stored and recorded.
    #[test]
    fn test_fake_global_config_store_behaves_like_the_adapter() {
        let store = FakeGlobalConfigStore::new();
        assert_eq!(store.load().unwrap(), GlobalConfig::default());

        let config = GlobalConfig {
            max_file_size: 2_048,
            ..GlobalConfig::default()
        };
        store.save(config.clone()).unwrap();

        assert_eq!(store.load().unwrap(), config);
        assert_eq!(store.saved(), vec![config]);
    }

    /// The fake honours the port's contract: a watch opens with the session's full
    /// state, at sequence 1, and the stream of a fake that owns no producer ends
    /// after what it was opened with instead of blocking a test forever.
    #[test]
    fn test_fake_watch_opens_with_the_session_snapshot() {
        let coordinator = FakeSessionCoordinator::new();
        let session_id = coordinator
            .start_session(
                WorkspaceId::new("/fake/workspace".to_string()),
                IndexingConfig::default(),
            )
            .unwrap();

        let mut watch = coordinator.watch_session(&session_id, 0).unwrap();
        match watch.pull() {
            WatchPoll::Event(event) => {
                assert_eq!(event.sequence, 1);
                match event.payload {
                    SessionEventPayload::Snapshot(snapshot) => {
                        assert_eq!(snapshot.session_id, session_id);
                        assert!(!snapshot.terminal);
                    }
                    other => panic!("a watch opens with a snapshot, got {other:?}"),
                }
            }
            other => panic!("a watch opens with an event, got {other:?}"),
        }
        assert_eq!(watch.pull(), WatchPoll::Finished(WatchEnd::Terminal));
        assert_eq!(coordinator.watched(), vec![(session_id, 0)]);
    }

    /// The fake rejects the two conditions the port reports before any message: an
    /// unknown session and a position the session cannot satisfy.
    #[test]
    fn test_fake_watch_rejects_an_unknown_session_and_a_position_beyond_the_stream() {
        let coordinator = FakeSessionCoordinator::new();
        let missing = SessionId::from_string("sess-missing".to_string());
        match coordinator.watch_session(&missing, 0) {
            Err(error) => assert_eq!(
                error,
                WatchError::SessionNotFound {
                    session_id: missing.clone()
                }
            ),
            Ok(_) => panic!("an unknown session must not be watchable"),
        }

        let session_id = coordinator
            .start_session(
                WorkspaceId::new("/fake/workspace".to_string()),
                IndexingConfig::default(),
            )
            .unwrap();
        assert_eq!(
            coordinator.watch_session(&session_id, 3).err(),
            Some(WatchError::SequenceOutOfRange {
                requested: 3,
                last_sequence: 1,
            })
        );
    }

    /// The launcher records every session it was asked to launch.
    #[test]
    fn test_fake_indexing_task_launcher_records_launches() {
        let launcher = FakeIndexingTaskLauncher::new();
        let session_id = SessionId::from_string("sess-1".to_string());
        let session_id2 = SessionId::from_string("sess-2".to_string());

        launcher.launch(session_id.clone()).unwrap();
        launcher.launch(session_id2.clone()).unwrap();

        assert_eq!(launcher.launched(), vec![session_id, session_id2]);
    }

    /// A launch failure is reported and does not record a launch.
    #[test]
    fn test_fake_indexing_task_launcher_failure_is_reported() {
        let launcher = FakeIndexingTaskLauncher::new();
        launcher.fail_launch("launcher failed");

        let session_id = SessionId::from_string("sess-1".to_string());
        let error = launcher.launch(session_id.clone()).unwrap_err();

        assert_eq!(error.message(), "launcher failed");
        assert!(launcher.launched().is_empty());
    }
}
