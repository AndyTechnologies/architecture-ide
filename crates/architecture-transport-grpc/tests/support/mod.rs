//! Support for the transport crate's integration tests.
//!
//! Three things live here, and each exists because the slice's tests must talk to a
//! real listener rather than a mock:
//!
//! 1. [`Fixture`] — a tiny in-process application fixture: the four ports an
//!    [`AppState`] needs, implemented in memory. The transport crate must not start
//!    the desktop host, and `architecture-application`'s own fakes are
//!    `#[cfg(test)]`-private, so the fixture is built here from the ports the
//!    application declares.
//! 2. [`Harness`] — a prepared server on an ephemeral loopback port, a real tonic
//!    client connected to it, and the shutdown handle. Every test that needs a
//!    listener starts one of these.
//! 3. The raw HTTP/1.1 helpers: gRPC-Web framing and preflight over a plain
//!    `TcpStream`, because "the WebView path works" is a claim about HTTP/1.1 and
//!    only a real HTTP/1.1 request can support it.

#![allow(
    dead_code,
    reason = "each integration test binary uses a subset of these helpers"
)]

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use architecture_application::AppState;
use architecture_application::ports::{
    GlobalConfigStore, IndexingTaskLauncher, PortError, ProjectConfigStore, SessionCoordinator,
    WorkspaceDiscovery,
};
use architecture_application::session_event::{
    SessionDelta, SessionEvent, SessionEventPayload, SessionSnapshot, SessionTerminal,
    SessionWatch, WatchEnd, WatchError, WatchPoll,
};
use architecture_domain::{
    ArchitectureEdge, ArchitectureGraph, ArchitectureGraphRepository, ArchitectureNode, EdgeId,
    EdgeKind, EdgeWrite, GlobalConfig, GraphBatch, GraphCounts, GraphDiff, GraphElement,
    GraphHandle, GraphRepositoryError, GraphVerification, IgnoreConfig, IndexingConfig,
    IndexingProgress, IndexingSession, IndexingStatus, NodeId, NodeWrite, ProjectId, ProjectRef,
    SessionId, SnapshotId, Timestamp, Workspace, WorkspaceId,
};
use architecture_transport_grpc::generated::config_service_client::ConfigServiceClient;
use architecture_transport_grpc::generated::indexing_service_client::IndexingServiceClient;
use architecture_transport_grpc::generated::workspace_service_client::WorkspaceServiceClient;
use architecture_transport_grpc::server::{GrpcServer, ServerError, ServerSettings, ServerToken};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tonic::transport::{Channel, Endpoint};

/// Build a domain workspace the way the fakes hand it to the application.
pub fn workspace(root: &str, projects: Vec<ProjectRef>) -> Workspace {
    let root_path = PathBuf::from(root);
    Workspace {
        id: WorkspaceId::new(root.to_string()),
        name: root_path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| root.to_string()),
        root_path,
        is_active: true,
        projects,
        ignore_config: IgnoreConfig {
            use_gitignore: true,
            use_ignore: false,
            use_archide_ignore: true,
            custom_patterns: vec!["*.tmp".to_string(), "/generated".to_string()],
        },
        created_at: Timestamp::from_millis(1_700_000_000_123),
        last_indexed_at: Some(Timestamp::from_millis(1_700_000_060_000)),
    }
}

/// Build a project reference scoped to its workspace.
pub fn project(workspace: &Workspace, manifest_path: &str, name: &str) -> ProjectRef {
    ProjectRef {
        id: ProjectId::from_manifest_path(&workspace.id, manifest_path),
        name: name.to_string(),
        manifest_path: manifest_path.to_string(),
    }
}

/// The in-memory application fixture: five ports and no adapter.
pub struct Fixture {
    pub discovery: Arc<FakeDiscovery>,
    pub config_store: Arc<FakeConfigStore>,
    pub global_config_store: Arc<FakeGlobalConfigStore>,
    pub indexing_launcher: Arc<FakeIndexingTaskLauncher>,
    pub coordinator: Arc<dyn SessionCoordinator>,
    pub graph_repository: Arc<dyn ArchitectureGraphRepository>,
}

impl Fixture {
    /// A fixture whose discovery answers with `workspaces`, keyed by their root, and
    /// whose session port is the rejecting [`FakeCoordinator`].
    pub fn new(workspaces: Vec<Workspace>) -> Self {
        Self::with_coordinator(Arc::new(FakeCoordinator), workspaces)
    }

    /// A fixture over a scripted session port, so the indexing RPCs have sessions
    /// to read and a stream to serve.
    pub fn scripted(coordinator: Arc<ScriptedCoordinator>) -> Self {
        Self::with_coordinator(coordinator, Vec::new())
    }

    fn with_coordinator(
        coordinator: Arc<dyn SessionCoordinator>,
        workspaces: Vec<Workspace>,
    ) -> Self {
        Self {
            discovery: Arc::new(FakeDiscovery::new(workspaces)),
            config_store: Arc::new(FakeConfigStore::default()),
            global_config_store: Arc::new(FakeGlobalConfigStore::default()),
            indexing_launcher: Arc::new(FakeIndexingTaskLauncher::new()),
            coordinator,
            graph_repository: Arc::new(FakeGraphRepository::default()),
        }
    }

    /// A fixture whose first port call fails with `message`, the way a discovery
    /// adapter reports an unreadable directory.
    pub fn failing(message: &str) -> Self {
        let fixture = Self::new(Vec::new());
        fixture.discovery.fail(message);
        fixture
    }

    pub fn state(&self) -> AppState {
        AppState::new(
            Arc::clone(&self.coordinator),
            self.indexing_launcher.clone(),
            self.discovery.clone(),
            self.config_store.clone(),
            self.global_config_store.clone(),
            self.graph_repository.clone(),
        )
    }
}

/// A `WorkspaceDiscovery` that answers from memory and records what it was asked.
pub struct FakeDiscovery {
    workspaces: Mutex<HashMap<PathBuf, Workspace>>,
    failure: Mutex<Option<String>>,
    resolved: Mutex<Vec<PathBuf>>,
    opened: Mutex<Vec<PathBuf>>,
}

impl FakeDiscovery {
    fn new(workspaces: Vec<Workspace>) -> Self {
        Self {
            workspaces: Mutex::new(
                workspaces
                    .into_iter()
                    .map(|workspace| (workspace.root_path.clone(), workspace))
                    .collect(),
            ),
            failure: Mutex::new(None),
            resolved: Mutex::new(Vec::new()),
            opened: Mutex::new(Vec::new()),
        }
    }

    fn fail(&self, message: &str) {
        *self.failure.lock().unwrap() = Some(message.to_string());
    }

    /// Every root the application resolved, in call order. Empty proves the
    /// transport rejected a request before any use case ran.
    pub fn resolved_roots(&self) -> Vec<PathBuf> {
        self.resolved.lock().unwrap().clone()
    }

    /// Every root the application opened, in call order.
    pub fn opened_roots(&self) -> Vec<PathBuf> {
        self.opened.lock().unwrap().clone()
    }
}

impl WorkspaceDiscovery for FakeDiscovery {
    fn resolve_root(&self, root_path: PathBuf) -> Result<PathBuf, PortError> {
        self.resolved.lock().unwrap().push(root_path.clone());
        match self.failure.lock().unwrap().clone() {
            Some(message) => Err(PortError::new(message)),
            None => Ok(root_path),
        }
    }

    fn open_workspace(&self, root_path: PathBuf) -> Result<Workspace, PortError> {
        self.opened.lock().unwrap().push(root_path.clone());
        if let Some(message) = self.failure.lock().unwrap().clone() {
            return Err(PortError::new(message));
        }
        self.workspaces
            .lock()
            .unwrap()
            .get(&root_path)
            .cloned()
            .ok_or_else(|| PortError::new("workspace not found"))
    }
}

/// A `ProjectConfigStore` backed by memory, keyed by workspace root.
///
/// It records every call as well as every value, so a test can prove that a request the
/// transport rejected never reached a store — the "before any use case runs" claim is an
/// assertion about this list, not about a status code alone.
#[derive(Default)]
pub struct FakeConfigStore {
    stored: Mutex<HashMap<PathBuf, IgnoreConfig>>,
    loads: Mutex<Vec<PathBuf>>,
    saves: Mutex<Vec<(PathBuf, IgnoreConfig)>>,
}

impl FakeConfigStore {
    /// Every root a load was asked for, in call order.
    pub fn loads(&self) -> Vec<PathBuf> {
        self.loads.lock().unwrap().clone()
    }

    /// Every save that succeeded, in call order.
    pub fn saves(&self) -> Vec<(PathBuf, IgnoreConfig)> {
        self.saves.lock().unwrap().clone()
    }
}

impl ProjectConfigStore for FakeConfigStore {
    fn load(&self, workspace_root: &Path) -> Result<IgnoreConfig, PortError> {
        self.loads
            .lock()
            .unwrap()
            .push(workspace_root.to_path_buf());
        Ok(self
            .stored
            .lock()
            .unwrap()
            .get(workspace_root)
            .cloned()
            .unwrap_or_default())
    }

    fn save(&self, workspace_root: &Path, config: IgnoreConfig) -> Result<(), PortError> {
        self.stored
            .lock()
            .unwrap()
            .insert(workspace_root.to_path_buf(), config.clone());
        self.saves
            .lock()
            .unwrap()
            .push((workspace_root.to_path_buf(), config));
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
}

impl FakeIndexingTaskLauncher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every `launch` call that succeeded, in call order.
    pub fn launched(&self) -> Vec<SessionId> {
        self.inner.lock().unwrap().launched.clone()
    }
}

impl IndexingTaskLauncher for FakeIndexingTaskLauncher {
    fn launch(&self, session_id: SessionId) -> Result<(), PortError> {
        self.inner.lock().unwrap().launched.push(session_id);
        Ok(())
    }
}

/// A `GlobalConfigStore` backed by memory, with the recorders the cross-scope test needs.
///
/// `None` means "no document yet", which is what the real adapter reports as defaults, so
/// the defaults test runs against the same state a first launch has.
#[derive(Default)]
pub struct FakeGlobalConfigStore {
    inner: Mutex<GlobalConfigState>,
}

#[derive(Default)]
struct GlobalConfigState {
    stored: Option<GlobalConfig>,
    loads: usize,
    saves: Vec<GlobalConfig>,
}

impl FakeGlobalConfigStore {
    /// Store `config` as if it had been written before the server started.
    pub fn seed(&self, config: GlobalConfig) {
        self.inner.lock().unwrap().stored = Some(config);
    }

    /// How many loads this store answered.
    pub fn loads(&self) -> usize {
        self.inner.lock().unwrap().loads
    }

    /// Every save that succeeded, in call order.
    pub fn saves(&self) -> Vec<GlobalConfig> {
        self.inner.lock().unwrap().saves.clone()
    }
}

impl GlobalConfigStore for FakeGlobalConfigStore {
    fn load(&self) -> Result<GlobalConfig, PortError> {
        let mut state = self.inner.lock().unwrap();
        state.loads += 1;
        Ok(state.stored.clone().unwrap_or_default())
    }

    fn save(&self, config: GlobalConfig) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        state.stored = Some(config.clone());
        state.saves.push(config);
        Ok(())
    }
}

/// A fake `ArchitectureGraphRepository` kept in memory.
///
/// The transport tests only need an [`AppState`] that carries a graph repository;
/// they do not exercise graph storage. This fake implements every contract method
/// with empty or typed answers so the fixture builds without the desktop host's
/// concrete backend, and a graph RPC against it answers with an empty graph.
#[derive(Default)]
pub struct FakeGraphRepository {
    graphs: Arc<Mutex<BTreeMap<GraphHandle, GraphSlot>>>,
    next_token: Arc<Mutex<u64>>,
}

/// One open graph inside the fake repository.
struct GraphSlot {
    workspace: WorkspaceId,
    nodes: BTreeMap<NodeId, ArchitectureNode>,
    edges: BTreeMap<EdgeId, ArchitectureEdge>,
}

impl ArchitectureGraphRepository for FakeGraphRepository {
    fn create(&self, workspace: &WorkspaceId) -> Result<GraphHandle, GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let mut token = self.next_token.lock().unwrap();
        *token += 1;
        let handle = GraphHandle::from_repository_token(*token);
        graphs.insert(
            handle.clone(),
            GraphSlot {
                workspace: workspace.clone(),
                nodes: BTreeMap::new(),
                edges: BTreeMap::new(),
            },
        );
        Ok(handle)
    }

    fn open(&self, handle: &GraphHandle) -> Result<(), GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        if graphs.contains_key(handle) {
            Ok(())
        } else {
            Err(GraphRepositoryError::InvalidHandle)
        }
    }

    fn drop_graph(&self, handle: &GraphHandle) -> Result<(), GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        graphs
            .remove(handle)
            .map(|_| ())
            .ok_or(GraphRepositoryError::InvalidHandle)
    }

    fn list(&self, workspace: &WorkspaceId) -> Result<Vec<GraphHandle>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        Ok(graphs
            .iter()
            .filter(|(_, slot)| &slot.workspace == workspace)
            .map(|(handle, _)| handle.clone())
            .collect())
    }

    fn upsert_node(
        &self,
        handle: &GraphHandle,
        node: ArchitectureNode,
    ) -> Result<NodeWrite, GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        let is_new = slot.nodes.insert(node.id, node).is_none();
        Ok(if is_new {
            NodeWrite::Inserted
        } else {
            NodeWrite::Updated
        })
    }

    fn remove_node(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        let removed_edges: Vec<EdgeId> = slot
            .edges
            .iter()
            .filter(|(_, edge)| edge.source == *node || edge.target == *node)
            .map(|(id, _)| *id)
            .collect();
        for id in &removed_edges {
            slot.edges.remove(id);
        }
        slot.nodes.remove(node);
        Ok(removed_edges)
    }

    fn insert_edge(
        &self,
        handle: &GraphHandle,
        edge: ArchitectureEdge,
    ) -> Result<EdgeWrite, GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        if !slot.nodes.contains_key(&edge.source) {
            return Err(GraphRepositoryError::OrphanEndpoint {
                edge_id: edge.id,
                missing: edge.source,
            });
        }
        if !slot.nodes.contains_key(&edge.target) {
            return Err(GraphRepositoryError::OrphanEndpoint {
                edge_id: edge.id,
                missing: edge.target,
            });
        }
        let is_new = slot.edges.insert(edge.id, edge).is_none();
        Ok(if is_new {
            EdgeWrite::Inserted
        } else {
            EdgeWrite::Updated
        })
    }

    fn remove_edge(&self, handle: &GraphHandle, edge: &EdgeId) -> Result<(), GraphRepositoryError> {
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        slot.edges
            .remove(edge)
            .map(|_| ())
            .ok_or(GraphRepositoryError::NotFound(GraphElement::Edge(*edge)))
    }

    fn node(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Option<ArchitectureNode>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot.nodes.get(node).cloned())
    }

    fn edge(
        &self,
        handle: &GraphHandle,
        edge: &EdgeId,
    ) -> Result<Option<ArchitectureEdge>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot.edges.get(edge).cloned())
    }

    fn outgoing(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot
            .edges
            .iter()
            .filter(|(_, edge)| edge.source == *node)
            .map(|(id, _)| *id)
            .collect())
    }

    fn incoming(
        &self,
        handle: &GraphHandle,
        node: &NodeId,
    ) -> Result<Vec<EdgeId>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot
            .edges
            .iter()
            .filter(|(_, edge)| edge.target == *node)
            .map(|(id, _)| *id)
            .collect())
    }

    fn edges_of_kind(
        &self,
        handle: &GraphHandle,
        kind: EdgeKind,
    ) -> Result<Vec<ArchitectureEdge>, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(slot
            .edges
            .values()
            .filter(|edge| edge.kind == kind)
            .cloned()
            .collect())
    }

    fn counts(&self, handle: &GraphHandle) -> Result<GraphCounts, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(GraphCounts {
            nodes: slot.nodes.len(),
            edges: slot.edges.len(),
        })
    }

    fn replace_with(
        &self,
        handle: &GraphHandle,
        batch: GraphBatch,
    ) -> Result<GraphDiff, GraphRepositoryError> {
        if !batch.replace {
            return Err(GraphRepositoryError::UnsupportedBatch);
        }
        let mut graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get_mut(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        let removed_nodes: Vec<NodeId> = slot.nodes.keys().cloned().collect();
        let removed_edges: Vec<EdgeId> = slot.edges.keys().cloned().collect();
        let mut added_nodes: Vec<NodeId> = Vec::new();
        let mut added_edges: Vec<EdgeId> = Vec::new();
        let mut nodes_changed: Vec<NodeId> = Vec::new();
        for node in batch.nodes {
            if slot.nodes.contains_key(&node.id) {
                nodes_changed.push(node.id);
            } else {
                added_nodes.push(node.id);
            }
            slot.nodes.insert(node.id, node);
        }
        for edge in batch.edges {
            if !slot.edges.contains_key(&edge.id) {
                added_edges.push(edge.id);
            }
            slot.edges.insert(edge.id, edge);
        }
        added_nodes.sort();
        added_edges.sort();
        nodes_changed.sort();
        Ok(GraphDiff {
            added_nodes,
            removed_nodes,
            added_edges,
            removed_edges,
            nodes_changed,
        })
    }

    fn verify(&self, handle: &GraphHandle) -> Result<GraphVerification, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        Ok(GraphVerification { issues: Vec::new() })
    }

    fn snapshot(&self, handle: &GraphHandle) -> Result<ArchitectureGraph, GraphRepositoryError> {
        let graphs = self.graphs.lock().unwrap();
        let slot = graphs
            .get(handle)
            .ok_or(GraphRepositoryError::InvalidHandle)?;
        let mut graph =
            ArchitectureGraph::new(slot.workspace.clone(), SnapshotId([0u8; 32]), String::new());
        for node in slot.nodes.values() {
            graph.add_node(node.clone());
        }
        for edge in slot.edges.values() {
            graph.add_edge(edge.clone());
        }
        Ok(graph)
    }
}

/// A `SessionCoordinator` that owns no session. `WorkspaceService` never calls it,
/// but `AppState` requires one.
pub struct FakeCoordinator;

impl SessionCoordinator for FakeCoordinator {
    fn start_session(
        &self,
        _workspace_id: WorkspaceId,
        _config: IndexingConfig,
    ) -> Result<SessionId, PortError> {
        Err(PortError::new("indexing is not part of F6a"))
    }

    fn cancel_session(&self, _session_id: &SessionId) -> Result<(), PortError> {
        Err(PortError::new("indexing is not part of F6a"))
    }

    fn retry_session(&self, _session_id: &SessionId) -> Result<SessionId, PortError> {
        Err(PortError::new("indexing is not part of F6a"))
    }

    fn get_session(&self, _session_id: &SessionId) -> Result<Option<IndexingSession>, PortError> {
        Ok(None)
    }

    fn list_sessions(&self) -> Result<Vec<IndexingSession>, PortError> {
        Ok(Vec::new())
    }

    fn list_active_sessions(&self) -> Result<Vec<IndexingSession>, PortError> {
        Ok(Vec::new())
    }

    /// Every session this fake knows about is missing, because it owns none — the
    /// same reason `get_session` answers `None`. A watch fake that yielded an
    /// opening snapshot would be asserting a session state the fake never holds, so
    /// the honest answer here is the rejection the real bus reports for an unknown
    /// id; the bus itself is tested in `architecture-infrastructure`.
    fn watch_session(
        &self,
        session_id: &SessionId,
        _from_sequence: u64,
    ) -> Result<Box<dyn SessionWatch>, WatchError> {
        Err(WatchError::SessionNotFound {
            session_id: session_id.clone(),
        })
    }

    /// This fake owns no session, so it has nothing to run: the same reason
    /// `start_session` refuses. The indexing tests use [`ScriptedCoordinator`] when
    /// they need a session that exists.
    fn run_indexing(&self, _session_id: &SessionId) -> Result<(), PortError> {
        Err(PortError::new("indexing is not part of F6a"))
    }

    fn fail_session(&self, _session_id: &SessionId, _error: String) -> Result<(), PortError> {
        Err(PortError::new("indexing is not part of F6a"))
    }
}

/// A `SessionCoordinator` with sessions and a scripted event stream per session.
///
/// It exists because the transport's streaming tests need a live stream and
/// [`FakeCoordinator`] deliberately rejects every watch. The scripted fixture is
/// added beside it rather than in place of it: the rejecting fake is what the F6a
/// tests assert against, and making it permissive would weaken them.
///
/// The fixture holds **no producer and no per-sequence state**: a script is the
/// session's whole stream, written by the test, and a watch replays it. The
/// protocol's own contract — sequence assignment, replay windows, lagged resync,
/// terminal retention — is tested against the real bus in
/// `architecture-infrastructure`; what these tests exercise is the adapter that
/// projects the port's values onto the wire.
pub struct ScriptedCoordinator {
    inner: Mutex<ScriptedState>,
}

#[derive(Default)]
struct ScriptedState {
    sessions: Vec<IndexingSession>,
    scripts: HashMap<SessionId, Vec<SessionEvent>>,
    lagged: HashSet<SessionId>,
    poisoned: HashSet<SessionId>,
    started: Vec<WorkspaceId>,
    runs: Vec<SessionId>,
    cancelled: Vec<SessionId>,
    failed: Vec<SessionId>,
    watched: Vec<(SessionId, u64)>,
}

impl Default for ScriptedCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedCoordinator {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(ScriptedState::default()),
        }
    }

    /// Register a session with the stream a watch on it replays.
    ///
    /// `script` is the session's event log in order: normally the creation snapshot
    /// first, then deltas, and a terminal last for a finished run.
    pub fn with_session(self, session: IndexingSession, script: Vec<SessionEvent>) -> Self {
        {
            let mut state = self.inner.lock().unwrap();
            state.scripts.insert(session.id.clone(), script);
            state.sessions.push(session);
        }
        self
    }

    /// Mark a session as lagged: its watch delivers the resync snapshot and then
    /// ends with [`WatchEnd::Lagged`], the way the bus closes a stalled subscriber.
    pub fn lag(&self, session_id: &SessionId) {
        self.inner.lock().unwrap().lagged.insert(session_id.clone());
    }

    /// Mark a session as poisoned: its watch has no state it can read, so it reports
    /// [`WatchPoll::Poisoned`] instead of replaying anything, the way the bus does when
    /// a thread panicked while it held the bus lock (issue #30, H4).
    ///
    /// The lock name is the fixture's own; nothing in the adapter may put it on the
    /// wire, and the test asserts the message is the constant the mapping chooses.
    pub fn poison(&self, session_id: &SessionId) {
        self.inner
            .lock()
            .unwrap()
            .poisoned
            .insert(session_id.clone());
    }

    /// Every `start_session` call that succeeded, in call order.
    pub fn started(&self) -> Vec<WorkspaceId> {
        self.inner.lock().unwrap().started.clone()
    }

    /// Every `run_indexing` call that was accepted, in call order.
    pub fn runs(&self) -> Vec<SessionId> {
        self.inner.lock().unwrap().runs.clone()
    }

    /// Every `cancel_session` call that succeeded, in call order.
    pub fn cancelled(&self) -> Vec<SessionId> {
        self.inner.lock().unwrap().cancelled.clone()
    }

    /// Every `watch_session` call that opened a watch, with its position.
    pub fn watched(&self) -> Vec<(SessionId, u64)> {
        self.inner.lock().unwrap().watched.clone()
    }
}

impl SessionCoordinator for ScriptedCoordinator {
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

        let session_id =
            SessionId::from_string(format!("scripted-session-{}", state.sessions.len()));
        let created = IndexingSession::new(
            session_id.clone(),
            workspace_id.clone(),
            config,
            Timestamp::from_millis(1_700_000_000_000),
        );
        // A session the RPC creates gets a two-event stream — its creation snapshot and
        // the first progress delta — so a watch opened after `StartIndexing` has
        // something to deliver and can be disconnected mid-stream.
        let script = vec![
            snapshot_event(1, &created),
            delta_event(2, Some(IndexingStatus::Hashing), 1, 1),
        ];
        state.scripts.insert(session_id.clone(), script);
        state.sessions.push(created);
        state.started.push(workspace_id);
        Ok(session_id)
    }

    fn cancel_session(&self, session_id: &SessionId) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        let session = state
            .sessions
            .iter_mut()
            .find(|session| &session.id == session_id)
            .ok_or_else(|| PortError::new("session not found"))?;
        session.cancel(Timestamp::from_millis(1_700_000_001_000));
        state.cancelled.push(session_id.clone());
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
        self.start_session(workspace_id, config)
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

    /// Record the run and leave the session non-terminal: the fake has no pipeline,
    /// so "the work is running" is represented by the session's status, which is what
    /// the disconnect test observes after the client goes away.
    fn run_indexing(&self, session_id: &SessionId) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        let session = state
            .sessions
            .iter_mut()
            .find(|session| &session.id == session_id)
            .ok_or_else(|| PortError::new("session not found"))?;
        session.progress.status = IndexingStatus::Hashing;
        state.runs.push(session_id.clone());
        Ok(())
    }

    fn fail_session(&self, session_id: &SessionId, error: String) -> Result<(), PortError> {
        let mut state = self.inner.lock().unwrap();
        let session = state
            .sessions
            .iter_mut()
            .find(|session| &session.id == session_id)
            .ok_or_else(|| PortError::new("session not found"))?;
        session.fail(error, Timestamp::from_millis(1_700_000_001_000));
        state.failed.push(session_id.clone());
        Ok(())
    }

    /// Open a watch over the scripted log.
    ///
    /// The replay follows the contract the port documents, in the shape the bus
    /// implements it (log entry L33 (h)1): `0` answers with the current snapshot and
    /// no replay, a position in range answers with the snapshot labelled
    /// `from_sequence - 1` followed by the contiguous events, `last + 1` attaches with
    /// no snapshot, and anything beyond is [`WatchError::SequenceOutOfRange`].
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
        let script = state.scripts.get(session_id).cloned().unwrap_or_default();
        let last_sequence = script.last().map(|event| event.sequence).unwrap_or(0);
        if from_sequence > last_sequence + 1 {
            return Err(WatchError::SequenceOutOfRange {
                requested: from_sequence,
                last_sequence,
            });
        }
        state.watched.push((session_id.clone(), from_sequence));

        let lagged = state.lagged.contains(session_id);
        let mut queue = VecDeque::new();
        if last_sequence > 0 && from_sequence <= last_sequence {
            // The base snapshot is the fixture's session state relabelled with the
            // replay base: the fake keeps no per-sequence state.
            let base = if from_sequence == 0 {
                last_sequence
            } else {
                from_sequence.saturating_sub(1).max(1)
            };
            queue.push_back(WatchPoll::Event(SessionEvent::new(
                base,
                Timestamp::from_millis(1_700_000_000_000),
                SessionEventPayload::Snapshot(SessionSnapshot::capture(&session)),
            )));
            if from_sequence > 0 {
                for event in script
                    .iter()
                    .filter(|event| event.sequence > base && event.sequence <= last_sequence)
                {
                    queue.push_back(WatchPoll::Event(event.clone()));
                }
            }
        }

        // A poisoned session has no state the adapter can serve, so the poison replaces
        // the queue it just built: nothing is delivered, and the pull reports why
        // (issue #30, H4).
        if state.poisoned.contains(session_id) {
            queue = VecDeque::from([WatchPoll::Poisoned {
                lock: "scripted bus state",
            }]);
        }

        Ok(Box::new(ScriptedWatch {
            queue,
            end: if lagged {
                WatchEnd::Lagged
            } else {
                WatchEnd::Terminal
            },
        }))
    }
}

/// The watch a [`ScriptedCoordinator`] hands out: its script, then its end.
struct ScriptedWatch {
    queue: VecDeque<WatchPoll>,
    end: WatchEnd,
}

impl SessionWatch for ScriptedWatch {
    fn pull(&mut self) -> WatchPoll {
        self.queue
            .pop_front()
            .unwrap_or(WatchPoll::Finished(self.end))
    }
}

/// Build a session for a scripted fixture, with an identity, a workspace and a
/// status; a terminal status also records a completion instant.
pub fn session(id: &str, workspace: &str, status: IndexingStatus) -> IndexingSession {
    let mut session = IndexingSession::new(
        SessionId::from_string(id.to_string()),
        WorkspaceId::new(workspace.to_string()),
        IndexingConfig::default(),
        Timestamp::from_millis(1_700_000_000_000),
    );
    session.progress = IndexingProgress {
        status,
        ..IndexingProgress::default()
    };
    if status.is_terminal() {
        session.completed_at = Some(Timestamp::from_millis(1_700_000_001_000));
    }
    session
}

/// Set the file counts of a fixture session's progress.
pub fn with_progress(
    mut session: IndexingSession,
    processed_files: usize,
    total_files: usize,
) -> IndexingSession {
    session.progress.processed_files = processed_files;
    session.progress.total_files = total_files;
    session
}

/// A creation snapshot event for a scripted stream.
pub fn snapshot_event(sequence: u64, session: &IndexingSession) -> SessionEvent {
    SessionEvent::new(
        sequence,
        Timestamp::from_millis(1_700_000_000_000 + sequence),
        SessionEventPayload::Snapshot(SessionSnapshot::capture(session)),
    )
}

/// A progress delta event for a scripted stream.
pub fn delta_event(
    sequence: u64,
    status: Option<IndexingStatus>,
    processed_files: usize,
    total_files: usize,
) -> SessionEvent {
    let progress = IndexingProgress {
        status: status.unwrap_or(IndexingStatus::Hashing),
        processed_files,
        total_files,
        ..IndexingProgress::default()
    };
    SessionEvent::new(
        sequence,
        Timestamp::from_millis(1_700_000_000_000 + sequence),
        SessionEventPayload::Delta(SessionDelta {
            status,
            progress,
            snapshot_id: None,
        }),
    )
}

/// A terminal event for a scripted stream.
pub fn terminal_event(
    sequence: u64,
    status: IndexingStatus,
    snapshot_id: Option<SnapshotId>,
) -> SessionEvent {
    SessionEvent::new(
        sequence,
        Timestamp::from_millis(1_700_000_000_000 + sequence),
        SessionEventPayload::Terminal(SessionTerminal {
            status,
            snapshot_id,
        }),
    )
}

/// Wait, with a bounded deadline, until `probe` answers.
///
/// The transport starts a run on a detached blocking task, so a test that asserts the
/// work started must not race it — and must not hang if it never starts.
pub async fn wait_for<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(value) = probe() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "timed out after five seconds waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// A server on an ephemeral loopback port plus a real client connected to it.
pub struct Harness {
    pub address: SocketAddr,
    /// The raw hex credential (64 characters), for the invalidation assertions.
    pub credential: String,
    /// The `authorization` metadata value, `Bearer <credential>`.
    pub authorization: String,
    pub client: WorkspaceServiceClient<Channel>,
    /// The `IndexingService` client on the same channel: one listener, one token.
    pub indexing: IndexingServiceClient<Channel>,
    /// The `ConfigService` client on the same channel, over the same state.
    pub config: ConfigServiceClient<Channel>,
    pub token: ServerToken,
    pub fixture: Fixture,
    shutdown: architecture_transport_grpc::server::ShutdownHandle,
    task: tokio::task::JoinHandle<Result<(), ServerError>>,
}

impl Harness {
    /// Start with the desktop settings.
    pub async fn start(fixture: Fixture) -> Self {
        Self::start_with(ServerSettings::for_desktop(), fixture).await
    }

    /// Start with `settings`. The listener binds first; the client is connected
    /// after `prepare` returns the actual address and the credential.
    ///
    /// All three services are registered over **one** `AppState`, the way the host
    /// composes them: two states would be two workspace registries and two pairs of
    /// configuration stores in one process, and the cross-scope test would then prove
    /// nothing.
    pub async fn start_with(settings: ServerSettings, fixture: Fixture) -> Self {
        let state = fixture.state();
        let prepared = GrpcServer::new(settings)
            .with_workspace_service(state.clone())
            .with_indexing_service(state.clone())
            .with_config_service(state)
            .prepare()
            .await
            .expect("the loopback listener binds");

        let endpoint = prepared.endpoint();
        let address = endpoint.address();
        let token = endpoint.token().clone();
        let credential = endpoint
            .token()
            .credential()
            .expect("a valid token has a credential")
            .to_string();
        let authorization = format!("Bearer {credential}");
        let shutdown = prepared.shutdown_handle();
        let task = tokio::spawn(prepared.serve());

        let channel = Endpoint::from_shared(format!("http://{address}"))
            .expect("a loopback endpoint")
            .connect()
            .await
            .expect("the server accepts a connection");

        Self {
            address,
            credential,
            authorization,
            client: WorkspaceServiceClient::new(channel.clone()),
            indexing: IndexingServiceClient::new(channel.clone()),
            config: ConfigServiceClient::new(channel),
            token,
            fixture,
            shutdown,
            task,
        }
    }

    /// Stop the server and wait until `serve` returns. Dropping the client first is
    /// what a host does on window close: no connection is left to drain.
    pub async fn shutdown(self) -> Result<(), ServerError> {
        drop(self.client);
        drop(self.indexing);
        drop(self.config);
        self.shutdown.shutdown();
        let joined = tokio::time::timeout(Duration::from_secs(5), self.task)
            .await
            .expect("the server stops within five seconds");
        joined.expect("the serve task does not panic")
    }

    /// The `grpc-status` metadata a failing call must carry.
    pub fn expected_host(&self) -> String {
        self.address.to_string()
    }
}

/// The allowlisted `error-code` metadata the transport attaches to every failure.
pub fn error_code(status: &tonic::Status) -> Option<&str> {
    status
        .metadata()
        .get("error-code")
        .and_then(|value| value.to_str().ok())
}

/// Attach the bearer credential to a request.
pub fn authorized<T>(message: T, authorization: &str) -> tonic::Request<T> {
    let mut request = tonic::Request::new(message);
    request.metadata_mut().insert(
        "authorization",
        authorization.parse().expect("an ASCII metadata value"),
    );
    request
}

/// Attach the bearer credential and an `Origin` header.
pub fn authorized_from<T>(message: T, authorization: &str, origin: &str) -> tonic::Request<T> {
    let mut request = authorized(message, authorization);
    request
        .metadata_mut()
        .insert("origin", origin.parse().expect("an ASCII metadata value"));
    request
}

/// Send raw bytes over a fresh loopback connection and read the response until the
/// server closes it. `connection: close` is always set by the request builders.
pub async fn raw_exchange(address: SocketAddr, request: Vec<u8>) -> Vec<u8> {
    let mut stream = TcpStream::connect(address)
        .await
        .expect("the listener accepts the raw connection");
    stream
        .write_all(&request)
        .await
        .expect("the request is written");
    stream.flush().await.expect("the request is flushed");

    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut response))
        .await
        .expect("the server answers within five seconds")
        .expect("the response is read");
    response
}

/// The status line of an HTTP response, as text.
pub fn status_line(response: &[u8]) -> String {
    let end = response
        .windows(2)
        .position(|window| window == b"\r\n")
        .unwrap_or(response.len());
    String::from_utf8_lossy(&response[..end]).to_string()
}

/// One header value, matched case-insensitively by name.
pub fn header_value(response: &[u8], name: &str) -> Option<String> {
    let head_end = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or(response.len());
    let head = String::from_utf8_lossy(&response[..head_end]);
    head.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then(|| value.trim().to_string())
    })
}

/// Whether the raw response body contains `needle` as text. Used for the in-band
/// trailer frame an HTTP/1.1 gRPC-Web response carries.
pub fn body_contains(response: &[u8], needle: &str) -> bool {
    let body_start = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| index + 4)
        .unwrap_or(response.len());
    String::from_utf8_lossy(&response[body_start..]).contains(needle)
}

/// Build a gRPC-Web unary POST over HTTP/1.1.
///
/// `message` is the encoded protobuf request; it is framed the way the WebView
/// client frames it (compression flag, big-endian length, payload).
pub fn grpc_web_post(
    path: &str,
    host: &str,
    authorization: Option<&str>,
    origin: Option<&str>,
    message: &[u8],
) -> Vec<u8> {
    let mut body = Vec::with_capacity(message.len() + 5);
    body.push(0);
    body.extend_from_slice(&(message.len() as u32).to_be_bytes());
    body.extend_from_slice(message);

    let mut head = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\n\
         content-type: application/grpc-web+proto\r\nx-grpc-web: 1\r\n\
         accept: application/grpc-web+proto\r\nconnection: close\r\n"
    );
    if let Some(authorization) = authorization {
        head.push_str(&format!("authorization: {authorization}\r\n"));
    }
    if let Some(origin) = origin {
        head.push_str(&format!("origin: {origin}\r\n"));
    }
    head.push_str(&format!("content-length: {}\r\n\r\n", body.len()));

    let mut request = head.into_bytes();
    request.extend_from_slice(&body);
    request
}

/// Build a CORS preflight for a gRPC-Web unary call.
pub fn grpc_web_preflight(path: &str, host: &str, origin: &str) -> Vec<u8> {
    format!(
        "OPTIONS {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\n\
         Access-Control-Request-Method: POST\r\n\
         Access-Control-Request-Headers: content-type,authorization,x-grpc-web\r\n\
         connection: close\r\n\r\n"
    )
    .into_bytes()
}

/// The unary `ListWorkspaces` path, used by the raw HTTP/1.1 helpers.
pub const LIST_WORKSPACES_PATH: &str = "/architecture.v1.WorkspaceService/ListWorkspaces";
