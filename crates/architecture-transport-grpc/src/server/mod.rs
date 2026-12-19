//! The reusable gRPC server: settings, prepare, serve and shutdown.
//!
//! # Shape
//!
//! The crate owns the listener and the transport policy; it does **not** own the
//! runtime, the shutdown trigger or the services' business logic. Three steps:
//!
//! 1. [`ServerSettings`] describes what may be bound, allowed and capped. It has one
//!    infallible constructor for the desktop host ([`ServerSettings::for_desktop`])
//!    and every other setter validates its input ([`settings`]).
//! 2. [`GrpcServer::prepare`] binds the listener **first** and returns a
//!    [`PreparedServer`] carrying the actual address and the per-instance
//!    [`ServerToken`], so a caller can hand the endpoint to a frontend before
//!    serving.
//! 3. [`PreparedServer::serve`] runs until a [`ShutdownHandle`] fires. The caller
//!    provides the runtime (no nested `tokio::Runtime` here) and the shutdown
//!    trigger (`server::shutdown`).
//!
//! This is what lets a future web host run the same crate without a desktop shell,
//! and what lets the tests start a real listener instead of a mock.
//!
//! # Security controls, and the measurement behind each
//!
//! | Control | Where | Measurement that justifies it |
//! | --- | --- | --- |
//! | loopback + ephemeral port | [`ServerSettings::for_desktop`] | `S-1`, threat `T1`/`T2`; a fixed port is scannable and squattable |
//! | bearer token, constant time | [`ServerToken`] | `S-2`/`S-3`; the spike's wrong-token run answered `16` |
//! | explicit Origin check → `PERMISSION_DENIED` | [`SecurityLayer`] | the spike served a foreign origin with `200` and no allow header: CORS withholds, it does not refuse |
//! | explicit Host check → `PERMISSION_DENIED` | [`SecurityLayer`] | `S-4`, threat `T3`/`T6` (rebinding) |
//! | CORS layer, explicit origin list, no wildcard, no credentials | [`cors_layer`] | without the layer preflight returned `400` and every WebView fetch failed |
//! | `accept_http1(true)` | `serve` | removing it broke HTTP/1.1 gRPC-Web while HTTP/2 kept working |
//! | decoded message cap + request timeout | [`ServerSettings`], the middleware | `S-10`; the spike's 4 MiB decode failure reported `OutOfRange` |
//! | sanitised errors | [`crate::error_mapping`] | `S-11`; `ERROR-BOUNDARIES.md` §4 |
//! | token invalidation on stop | `serve` | `S-12`/`S-13`; a captured endpoint must expire |
//!
//! # What is deliberately absent
//!
//! There is no health service. Nothing in this workspace consumes one yet, and an
//! endpoint nobody calls is the abstraction the project forbids. When F7's host
//! has a real readiness consumer, it is added then — with the consumer.

pub mod settings;
pub mod shutdown;
pub mod token;

pub use settings::{ServerSettings, SettingsError};
pub use shutdown::ShutdownHandle;
pub use token::{ServerToken, TokenError};

use std::fmt;
use std::net::SocketAddr;

use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;

use architecture_application::AppState;

use crate::middleware::{RequestTimeoutLayer, SecurityLayer, StatusMappingLayer, cors_layer};
use crate::services::config::server as config_server;
use crate::services::graph::server as graph_server;
use crate::services::indexing::server as indexing_server;
use crate::services::workspace::server as workspace_server;

/// A server that could not be prepared or that stopped with an error.
#[derive(Debug)]
pub enum ServerError {
    /// No service was registered. A server with an empty service set would accept
    /// connections and answer every RPC with `UNIMPLEMENTED`, which is not a useful
    /// server.
    NoServiceRegistered,
    /// The listener could not bind or report its address.
    Bind(std::io::Error),
    /// The OS CSPRNG did not produce a bearer token.
    Token(TokenError),
    /// The transport failed while serving.
    Transport(tonic::transport::Error),
}

impl fmt::Display for ServerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ServerError::NoServiceRegistered => {
                formatter.write_str("no gRPC service was registered")
            }
            ServerError::Bind(error) => {
                write!(formatter, "cannot bind the loopback listener: {error}")
            }
            ServerError::Token(error) => write!(formatter, "{error}"),
            ServerError::Transport(error) => write!(formatter, "the server stopped: {error}"),
        }
    }
}

impl std::error::Error for ServerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ServerError::NoServiceRegistered => None,
            ServerError::Bind(error) => Some(error),
            ServerError::Token(error) => Some(error),
            ServerError::Transport(error) => Some(error),
        }
    }
}

/// The server the host composes: settings plus the service set.
///
/// The runtime is the caller's: [`GrpcServer::prepare`] and
/// [`PreparedServer::serve`] are plain futures, so the host decides where they run.
pub struct GrpcServer {
    settings: ServerSettings,
    workspace_state: Option<AppState>,
    indexing_state: Option<AppState>,
    config_state: Option<AppState>,
    graph_state: Option<AppState>,
}

impl GrpcServer {
    /// Begin composing a server with validated settings.
    pub fn new(settings: ServerSettings) -> Self {
        Self {
            settings,
            workspace_state: None,
            indexing_state: None,
            config_state: None,
            graph_state: None,
        }
    }

    /// Register `WorkspaceService` over the application state the host built.
    pub fn with_workspace_service(mut self, state: AppState) -> Self {
        self.workspace_state = Some(state);
        self
    }

    /// Register `IndexingService` over the application state the host built.
    ///
    /// The same call shape as [`Self::with_workspace_service`], and in the host the
    /// same state: one process has one workspace registry and one coordinator, so two
    /// `AppState`s would be two of each. A server with neither service registered is
    /// still refused at [`Self::prepare`].
    pub fn with_indexing_service(mut self, state: AppState) -> Self {
        self.indexing_state = Some(state);
        self
    }

    /// Register `ConfigService` over the application state the host built.
    ///
    /// The third registration with the same call shape, and in the host the same state
    /// as the other two: one process has one workspace registry and one pair of
    /// configuration stores, so a second `AppState` would be a second of each — and the
    /// cross-scope rule (`UpdateConfig` for one scope must not disturb the other) is
    /// proved over exactly this single state.
    pub fn with_config_service(mut self, state: AppState) -> Self {
        self.config_state = Some(state);
        self
    }

    /// Register `GraphService` over the application state the host built.
    ///
    /// The same call shape as the other registrations, and in the host the same state
    /// as them: one process has one graph repository, so a second `AppState` would be a
    /// second of each. A server with no service registered is still refused at
    /// [`Self::prepare`].
    pub fn with_graph_service(mut self, state: AppState) -> Self {
        self.graph_state = Some(state);
        self
    }

    /// Bind the listener and produce the endpoint a frontend can be handed.
    ///
    /// The listener is bound here, before any serving, and the actual address is read
    /// back from it — that is the whole point of the ephemeral port (`S-1`). The
    /// token is generated here too, so a caller that never serves never publishes a
    /// credential.
    pub async fn prepare(self) -> Result<PreparedServer, ServerError> {
        if self.workspace_state.is_none()
            && self.indexing_state.is_none()
            && self.config_state.is_none()
            && self.graph_state.is_none()
        {
            return Err(ServerError::NoServiceRegistered);
        }

        let listener = TcpListener::bind(self.settings.bind_address())
            .await
            .map_err(ServerError::Bind)?;
        let address = listener.local_addr().map_err(ServerError::Bind)?;
        let token = ServerToken::generate().map_err(ServerError::Token)?;
        let (shutdown, shutdown_receiver) = shutdown::channel();

        Ok(PreparedServer {
            listener,
            address,
            settings: self.settings,
            token: token.clone(),
            lifecycle: TokenLifecycle { token },
            shutdown,
            shutdown_receiver,
            workspace_state: self.workspace_state,
            indexing_state: self.indexing_state,
            config_state: self.config_state,
            graph_state: self.graph_state,
        })
    }
}

/// The address and credential of a prepared server.
///
/// This is what the host hands to its frontend: one loopback URI and one bearer
/// credential, for one process lifetime.
#[derive(Debug, Clone)]
pub struct ServerEndpoint {
    address: SocketAddr,
    token: ServerToken,
}

impl ServerEndpoint {
    /// The bound loopback address, with the port the OS assigned.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The `http://<address>` URI a client connects to.
    pub fn uri(&self) -> String {
        format!("http://{}", self.address)
    }

    /// The per-instance credential.
    pub fn token(&self) -> &ServerToken {
        &self.token
    }
}

/// A bound listener with its credential, ready to serve.
///
/// Dropping it without serving releases the port and invalidates the token, so a
/// prepare that is never served leaves no usable credential behind.
pub struct PreparedServer {
    listener: TcpListener,
    address: SocketAddr,
    settings: ServerSettings,
    token: ServerToken,
    lifecycle: TokenLifecycle,
    shutdown: ShutdownHandle,
    shutdown_receiver: tokio::sync::watch::Receiver<bool>,
    workspace_state: Option<AppState>,
    indexing_state: Option<AppState>,
    config_state: Option<AppState>,
    graph_state: Option<AppState>,
}

impl PreparedServer {
    /// The endpoint a frontend may be told about before serving starts.
    pub fn endpoint(&self) -> ServerEndpoint {
        ServerEndpoint {
            address: self.address,
            token: self.token.clone(),
        }
    }

    /// A handle that ends [`PreparedServer::serve`].
    pub fn shutdown_handle(&self) -> ShutdownHandle {
        self.shutdown.clone()
    }

    /// Serve until the shutdown handle fires.
    ///
    /// The layer order is the one the spike measured, outermost first:
    ///
    /// 1. the request timeout (so every answer, including a rejection, is bounded);
    /// 2. CORS, which answers the preflight — mandatory, or the WebView cannot call
    ///    at all, and deliberately **not** the origin rejection control;
    /// 3. the explicit Host/Origin/token guard, which refuses with
    ///    `PERMISSION_DENIED`/`UNAUTHENTICATED` before dispatch;
    /// 4. `GrpcWebLayer`, which translates gRPC-Web on the same listener;
    /// 5. the status mapper, which rewrites the transport's own `OutOfRange` to the
    ///    documented `RESOURCE_EXHAUSTED`;
    /// 6. the registered services.
    pub async fn serve(self) -> Result<(), ServerError> {
        let Self {
            listener,
            address,
            settings,
            token,
            lifecycle: _lifecycle,
            shutdown: _shutdown,
            shutdown_receiver,
            workspace_state,
            indexing_state,
            config_state,
            graph_state,
        } = self;

        if workspace_state.is_none()
            && indexing_state.is_none()
            && config_state.is_none()
            && graph_state.is_none()
        {
            return Err(ServerError::NoServiceRegistered);
        }

        let security = SecurityLayer::new(
            address.to_string(),
            settings.allowed_origins().to_vec(),
            token,
        );
        let decode_limit = settings.max_decoding_message_size();

        let mut builder = tonic::transport::Server::builder()
            // Required: without it the HTTP/1.1 gRPC-Web path fails at the protocol
            // level while HTTP/2 keeps working (measured, `GRPC-WEB-COMPATIBILITY.md`
            // §5 caveat 1).
            .accept_http1(true)
            .layer(RequestTimeoutLayer::new(settings.request_timeout()))
            .layer(cors_layer(settings.allowed_origins()))
            .layer(security)
            .layer(tonic_web::GrpcWebLayer::new())
            .layer(StatusMappingLayer::new());

        // Each registered service gets the same decode cap: the limit is a property of
        // the listener's policy, not of one service. The services are collected in a
        // `Routes` builder, so the number of registered services stays a runtime fact
        // and registering one more does not re-shape a tuple match.
        let mut routes = tonic::service::Routes::builder();
        if let Some(workspace) = workspace_state {
            routes.add_service(workspace_server(workspace).max_decoding_message_size(decode_limit));
        }
        if let Some(indexing) = indexing_state {
            routes.add_service(indexing_server(indexing).max_decoding_message_size(decode_limit));
        }
        if let Some(config) = config_state {
            routes.add_service(config_server(config).max_decoding_message_size(decode_limit));
        }
        if let Some(graph) = graph_state {
            routes.add_service(graph_server(graph).max_decoding_message_size(decode_limit));
        }

        builder
            .add_routes(routes.routes())
            .serve_with_incoming_shutdown(
                TcpListenerStream::new(listener),
                shutdown::requested(shutdown_receiver),
            )
            .await
            .map_err(ServerError::Transport)
    }
}

/// Invalidates the token when the prepared server goes away, however it goes away.
struct TokenLifecycle {
    token: ServerToken,
}

impl Drop for TokenLifecycle {
    fn drop(&mut self) {
        self.token.invalidate();
    }
}
