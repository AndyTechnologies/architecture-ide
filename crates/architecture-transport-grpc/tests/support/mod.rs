//! Support for the transport crate's integration tests.
//!
//! Three things live here, and each exists because the slice's tests must talk to a
//! real listener rather than a mock:
//!
//! 1. [`Fixture`] — a tiny in-process application fixture: the three ports an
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

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use architecture_application::AppState;
use architecture_application::ports::{
    PortError, ProjectConfigStore, SessionCoordinator, WorkspaceDiscovery,
};
use architecture_application::session_event::{SessionWatch, WatchError};
use architecture_domain::{
    IgnoreConfig, IndexingConfig, IndexingSession, ProjectId, ProjectRef, SessionId, Timestamp,
    Workspace, WorkspaceId,
};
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

/// The in-memory application fixture: three ports and no adapter.
pub struct Fixture {
    pub discovery: Arc<FakeDiscovery>,
    pub config_store: Arc<FakeConfigStore>,
    pub coordinator: Arc<FakeCoordinator>,
}

impl Fixture {
    /// A fixture whose discovery answers with `workspaces`, keyed by their root.
    pub fn new(workspaces: Vec<Workspace>) -> Self {
        Self {
            discovery: Arc::new(FakeDiscovery::new(workspaces)),
            config_store: Arc::new(FakeConfigStore::default()),
            coordinator: Arc::new(FakeCoordinator),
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
            self.coordinator.clone(),
            self.discovery.clone(),
            self.config_store.clone(),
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

/// A `ProjectConfigStore` backed by memory. `WorkspaceService` never calls it, but
/// `AppState` requires one.
#[derive(Default)]
pub struct FakeConfigStore {
    stored: Mutex<HashMap<PathBuf, IgnoreConfig>>,
}

impl ProjectConfigStore for FakeConfigStore {
    fn load(&self, workspace_root: &Path) -> Result<IgnoreConfig, PortError> {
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
            .insert(workspace_root.to_path_buf(), config);
        Ok(())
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

    fn get_session(&self, _session_id: &SessionId) -> Option<IndexingSession> {
        None
    }

    fn list_sessions(&self) -> Vec<IndexingSession> {
        Vec::new()
    }

    fn list_active_sessions(&self) -> Vec<IndexingSession> {
        Vec::new()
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
}

/// A server on an ephemeral loopback port plus a real client connected to it.
pub struct Harness {
    pub address: SocketAddr,
    /// The raw hex credential (64 characters), for the invalidation assertions.
    pub credential: String,
    /// The `authorization` metadata value, `Bearer <credential>`.
    pub authorization: String,
    pub client: WorkspaceServiceClient<Channel>,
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
    pub async fn start_with(settings: ServerSettings, fixture: Fixture) -> Self {
        let prepared = GrpcServer::new(settings)
            .with_workspace_service(fixture.state())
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
            client: WorkspaceServiceClient::new(channel),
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
