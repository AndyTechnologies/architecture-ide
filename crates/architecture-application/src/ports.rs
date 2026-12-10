//! The capabilities `architecture-application` needs from its adapters.
//!
//! A port here is a capability the application services actually call, declared
//! in the layer that uses it so the adapters can be selected by the composition
//! root instead of being named by a service. Nothing else is declared: every
//! method below has its caller named in its documentation, and a capability
//! without a caller would be a port nobody implements for a reason (RFC-001 S12,
//! "No crees abstracciones que no tengan consumidores reales").
//!
//! Two methods have a caller outside this crate: [`SessionCoordinator::watch_session`]
//! is consumed by the streaming transport, which adapts its pull-based handle onto
//! the server stream, and [`SessionCoordinator::run_indexing`] is consumed by the
//! same transport, which starts the work a `StartIndexing` or `RetryIndexing` call
//! created. Both are declared here rather than there because the values they speak
//! are this crate's — [`crate::session_event`] events and domain sessions — and
//! because the state that produces them belongs to the coordinator. Declaring them
//! in the transport would put a second session model in the workspace and would
//! give the transport an adapter it may not name (S1).
//!
//! Three properties are part of the contract, not of an implementation:
//!
//! 1. **Object safe and thread safe.** The host stores `Arc<dyn Trait>` inside the
//!    shared `AppState`, which Tauri clones across commands, so every port is
//!    `Send + Sync` and has no generic method.
//! 2. **Every returned value is owned.** A port hands back domain values, never a
//!    borrow of adapter-private state, so no lock is held past the call and the
//!    application never observes an adapter's interior.
//! 3. **Failures arrive as [`PortError`].** The port cannot name an adapter's own
//!    error type — that would invert the dependency it exists to prevent — so an
//!    adapter reports the human message and [`crate::error::ApplicationError`]
//!    wraps it as a use-case failure.

use crate::session_event::{SessionWatch, WatchError};
use architecture_domain::{
    GlobalConfig, IgnoreConfig, IndexingConfig, IndexingSession, Package, PackageDependency,
    Project, SessionId, Workspace, WorkspaceId,
};
use std::fmt;
use std::path::{Path, PathBuf};

/// A failure reported by an adapter, as a message.
///
/// The message is what the adapter would have shown before the inversion, kept
/// verbatim so behaviour does not drift. It carries no typed mechanism — no
/// `io::Error`, no parser error, no path field — which is what lets the
/// application report it without depending on the crate that produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortError {
    message: String,
}

impl PortError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// The adapter's message, unchanged.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for PortError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for PortError {}

/// The indexing sessions a workspace run lives in.
///
/// The six session methods are exactly what the indexing use cases call today;
/// they mirror the coordinator's own signatures so the behaviour and the argument
/// types are unchanged. [`Self::watch_session`] and [`Self::run_indexing`] are the
/// two whose caller is the streaming transport rather than an application service.
pub trait SessionCoordinator: Send + Sync {
    /// Start a session for `workspace_id`. Called by
    /// [`crate::application::indexing_service::start_indexing`].
    ///
    /// At most one non-terminal session may exist per workspace; the adapter owns
    /// that rule, as it did before the inversion.
    fn start_session(
        &self,
        workspace_id: WorkspaceId,
        config: IndexingConfig,
    ) -> Result<SessionId, PortError>;

    /// Cancel a session. Called by
    /// [`crate::application::indexing_service::cancel_session`].
    fn cancel_session(&self, session_id: &SessionId) -> Result<(), PortError>;

    /// Retry a cancelled or failed session, which starts a new one. Called by
    /// [`crate::application::indexing_service::retry_session`].
    fn retry_session(&self, session_id: &SessionId) -> Result<SessionId, PortError>;

    /// Read one session. Called by
    /// [`crate::application::indexing_service::get_session_status`].
    fn get_session(&self, session_id: &SessionId) -> Option<IndexingSession>;

    /// Read every session. Called by
    /// [`crate::application::indexing_service::list_sessions`].
    fn list_sessions(&self) -> Vec<IndexingSession>;

    /// Read the non-terminal sessions. Called by
    /// [`crate::application::indexing_service::list_active_sessions`].
    fn list_active_sessions(&self) -> Vec<IndexingSession>;

    /// Open a watch on one session, starting at `from_sequence`.
    ///
    /// **Caller:** the streaming transport, `architecture-transport-grpc`, which
    /// serves `WatchIndexingSession` from the returned handle in the slice after
    /// this one. It is the only method of this port with no caller inside
    /// `architecture-application`, and that is deliberate: the protocol's hard part
    /// is the concurrency contract, which lives behind this call, not the
    /// serialisation, which is the transport's. No application service starts a
    /// watch, so the absence of an internal caller is not an unused abstraction.
    ///
    /// Replay follows `docs/rfc/f0.2/STREAMING-PROTOCOL.md` §6:
    ///
    /// - `0` asks for the current snapshot only, which is also what a first-time
    ///   watcher sends;
    /// - a position inside the retained window and contiguous with it is served as
    ///   a snapshot followed by the events from that position;
    /// - a position inside the session's range but past the retained window is
    ///   served as a snapshot only;
    /// - `last + 1` attaches without replay and without a snapshot, because the
    ///   watcher already has the state;
    /// - anything beyond `last + 1` is [`WatchError::SequenceOutOfRange`], because
    ///   it could only be served by inventing state.
    ///
    /// The first event delivered is a full [`crate::session_event::SessionSnapshot`]
    /// in every case except the `last + 1` attach, and capturing that snapshot and
    /// registering the subscriber happen inside one critical section, so no event
    /// can be published into the gap between them (§5).
    ///
    /// A session whose state sits behind a poisoned lock is [`WatchError::Poisoned`]
    /// and not [`WatchError::SessionNotFound`]: the session may exist and still be
    /// unreadable, and a store nobody can read is not an absent resource
    /// (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5). The type carries the condition so a
    /// transport answers with the status the document fixes instead of guessing from a
    /// message string.
    fn watch_session(
        &self,
        session_id: &SessionId,
        from_sequence: u64,
    ) -> Result<Box<dyn SessionWatch>, WatchError>;

    /// Drive the indexing work of an existing session to its end, blocking the
    /// calling thread until it finishes.
    ///
    /// **Callers:** two, and neither is an application service.
    ///
    /// 1. The streaming transport, from `StartIndexing` and `RetryIndexing`: the
    ///    RPC creates the session, and somebody has to run it. The transport calls
    ///    this on a blocking task so the async runtime is never blocked, which is
    ///    why the method is blocking rather than an `async fn` — this crate owns no
    ///    runtime (`S12`).
    /// 2. The desktop host's background command, which calls the concrete
    ///    coordinator's own method exactly as it did before this port method
    ///    existed; the implementation here delegates to that one, so there is one
    ///    engine and one behaviour, not two.
    ///
    /// It is on the port and not only on the concrete adapter because the
    /// transport may not depend on `architecture-infrastructure` (S1), and before
    /// this method existed only the host could start a run.
    ///
    /// A failure is the run's own failure, already reflected in the session state
    /// the coordinator publishes: an unknown session is a [`PortError`], and a run
    /// that fails marks its session terminal. Callers that only need the outcome do
    /// not have to read the error.
    fn run_indexing(&self, session_id: &SessionId) -> Result<(), PortError>;
}

/// Resolves a workspace root and turns it into an opened workspace.
///
/// Two methods, and the split is behavioural rather than cosmetic: the
/// application must know the canonical root *before* it discovers anything, so
/// re-opening an already open workspace returns the registered one without
/// re-running the filesystem walk and manifest detection that opening it the
/// first time performed. Resolving and opening were one call for the old
/// application, which is why its dedup used to run after the discovery.
pub trait WorkspaceDiscovery: Send + Sync {
    /// Resolve `root_path` to the canonical root of the workspace that would be
    /// opened for it, without discovering anything. Called by
    /// [`crate::application::workspace_service::open_workspace`], which compares
    /// the result against the registered roots.
    ///
    /// Validation belongs here: a root that cannot be opened fails here with the
    /// same message the open reports, so a caller never gets a canonical root for
    /// a path [`Self::open_workspace`] would reject. Canonical, not raw, is the
    /// point — a relative path, a symlink or a trailing separator must resolve to
    /// the root the registry already holds.
    fn resolve_root(&self, root_path: PathBuf) -> Result<PathBuf, PortError>;

    /// Open the canonical `root_path` as a workspace with its projects
    /// discovered. Called by
    /// [`crate::application::workspace_service::open_workspace`] only when the
    /// root is not registered yet.
    ///
    /// The returned workspace owns its projects: the application stores it as-is
    /// and never asks the adapter about it again.
    fn open_workspace(&self, root_path: PathBuf) -> Result<Workspace, PortError>;
}

/// Discovers and interprets the manifests a workspace declares.
///
/// One trait with four capabilities — manifest patterns, project detection, package
/// reading and dependency reading — because the unit of selection is the manifest
/// format: a file belongs to exactly one adapter, and the adapter that declared the
/// pattern is the object the discovery service then asks for projects and packages.
/// A per-capability split would hand one consumer four trait objects for one adapter,
/// and no consumer here owns an object that needs only one capability. RFC-002 §14.3
/// records four ports; the code does not justify that split today, so it stays
/// available for the day a consumer needs it.
///
/// **Callers:** none inside `architecture-application`. The consumer is the
/// infrastructure discovery adapter that implements [`WorkspaceDiscovery`]: it selects
/// an adapter with [`Self::manifest_patterns`] (through the registry that holds these
/// objects) and then calls [`Self::detect_projects`] and [`Self::extract_packages`];
/// [`Self::extract_dependencies`] is the fourth capability of that same selected
/// object. Declaring the trait here and not below is DR-002: a registry of
/// `Box<dyn ManifestAdapter>` is a runtime container that can never be encoded,
/// compared or snapshotted, so it cannot live in the layer of pure values even though
/// every value the adapters return is a domain value.
pub trait ManifestAdapter: Send + Sync {
    /// Unique identifier for this adapter.
    fn id(&self) -> &str;

    /// File patterns this adapter recognizes.
    fn manifest_patterns(&self) -> &[&str];

    /// Detect projects from a manifest file.
    fn detect_projects(&self, manifest_path: &Path, workspace_root: &Path) -> Vec<Project>;

    /// Extract packages from a project.
    fn extract_packages(&self, project: &Project) -> Vec<Package>;

    /// Extract dependencies from a package.
    fn extract_dependencies(&self, package: &Package) -> Vec<PackageDependency>;
}

/// Reads and writes the project configuration stored under a workspace root.
///
/// The two methods cover everything the application reads today: the ignore rules
/// it returns to the caller and writes back. The `language_overrides` that sit
/// beside them in the same file are never interpreted here — the application read
/// them only to hand them back — so the adapter preserves them and this port does
/// not expose a type the application would have to depend on to name them.
pub trait ProjectConfigStore: Send + Sync {
    /// Load the ignore rules of the project configuration; a missing file means
    /// defaults. Called by
    /// [`crate::application::config_service::get_project_config`].
    fn load(&self, workspace_root: &Path) -> Result<IgnoreConfig, PortError>;

    /// Write the ignore rules, preserving the rest of the stored configuration.
    /// Called by [`crate::application::config_service::save_project_config`].
    fn save(&self, workspace_root: &Path, config: IgnoreConfig) -> Result<(), PortError>;
}

/// Reads and writes the per-user application configuration.
///
/// The other half of the same contract [`ProjectConfigStore`] provides for a project:
/// `config_service` serves two scopes and both go through a port, so neither the
/// service nor the transport names where a document is stored. The two methods carry
/// the [domain value](architecture_domain::GlobalConfig) whole — all four fields —
/// because the application reads and writes all four; unlike the project document,
/// nothing here is the adapter's to preserve.
///
/// A missing document is not an error: it means the defaults, the same rule the
/// project scope follows.
pub trait GlobalConfigStore: Send + Sync {
    /// Load the per-user configuration; a missing document means defaults. Called by
    /// [`crate::application::config_service::get_global_config`].
    fn load(&self) -> Result<GlobalConfig, PortError>;

    /// Write the per-user configuration. Called by
    /// [`crate::application::config_service::save_global_config`].
    fn save(&self, config: GlobalConfig) -> Result<(), PortError>;
}
