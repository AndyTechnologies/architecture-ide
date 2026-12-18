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
    ///
    /// `Ok(None)` is "no such session". A store the adapter cannot read is a
    /// [`PortError`] and not `Ok(None)`: the two use cases that consume this answer map
    /// `None` onto their own `NotFound`, so answering `None` for a poisoned map would
    /// report a session that may exist as absent — `docs/rfc/f0.2/ERROR-BOUNDARIES.md`
    /// §5 forbids exactly that.
    fn get_session(&self, session_id: &SessionId) -> Result<Option<IndexingSession>, PortError>;

    /// Read every session. Called by
    /// [`crate::application::indexing_service::list_sessions`] and its
    /// workspace-scoped sibling.
    ///
    /// A [`PortError`] and never an empty list when the store cannot be read: "nobody
    /// indexed anything" and "the record is unreadable" are different claims.
    fn list_sessions(&self) -> Result<Vec<IndexingSession>, PortError>;

    /// Read the non-terminal sessions. Called by
    /// [`crate::application::indexing_service::list_active_sessions`].
    fn list_active_sessions(&self) -> Result<Vec<IndexingSession>, PortError>;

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

    /// Mark a session as failed/terminal with the given error message.
    ///
    /// Used by the launcher when `run_indexing` fails or panics in a detached
    /// `spawn_blocking` task, so the session does not stay in an ambiguous RUNNING state.
    fn fail_session(&self, session_id: &SessionId, error: String) -> Result<(), PortError>;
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

// ---------------------------------------------------------------------------
// Language frontends (RFC-003 §7.2)
// ---------------------------------------------------------------------------

// Kept beside the section that names them so the five ports above keep their line
// numbers, which `docs/LAYERS.md` and RFC-002 §7.3 cite.
use architecture_ir::evidence::Producer;
use architecture_ir::fact::Fact;
use architecture_ir::relation::RelationKind;
use std::sync::Arc;

/// One source file handed to a frontend, and nothing else.
///
/// `path` is the canonical workspace-relative path and `content` the text analysed.
/// The frontend hashes the content itself, so neither a digest nor a parser type
/// crosses this boundary (RFC-003 §7.2 property 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceInput<'a> {
    /// Canonical workspace-relative path of the file.
    pub path: &'a str,
    /// The file's content, exactly as read.
    pub content: &'a str,
}

/// Everything a frontend is allowed to know about a file's place in the workspace.
///
/// No frontend reads the filesystem or keeps state between files: every decision
/// arrives in these keys (RFC-003 §7.2 property 3, §8.8, NFR-LF-001).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScopeKeys {
    /// Canonical scope key every emitted fact carries: the workspace-relative path.
    pub scope_key: String,
    /// Module path the pipeline assigns to the file; the root of the module tree the
    /// frontend walks (RFC-003 §8.3).
    pub module_path: String,
    /// Dependency package names the manifest side declared for the owning package,
    /// which is what lets a `use` be an `Imports` instead of an unresolved attribute
    /// (RFC-003 §8.2, §8.3).
    pub packages: Vec<String>,
}

/// What a frontend reads, for the pipeline that selects it (RFC-003 §7.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageDescriptor {
    /// File extensions, without the leading dot.
    pub extensions: Vec<String>,
    /// Language name. A name, never a grammar handle (RFC-003 §7.2 property 2).
    pub language: String,
    /// The relation kinds this frontend can prove (RFC-003 §8.2, where `Calls` and
    /// `Creates` stay gated on RFC-004).
    pub capabilities: Vec<RelationKind>,
}

/// A zero-based, half-open byte range of the analysed content (RFC-003 §8.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ByteRange {
    /// First byte of the range.
    pub start: u32,
    /// Byte after the last one in the range.
    pub end: u32,
}

impl ByteRange {
    /// Build a range, or `None` when it ends before it starts.
    #[must_use]
    pub const fn new(start: u32, end: u32) -> Option<Self> {
        if end < start {
            return None;
        }
        Some(Self { start, end })
    }
}

/// How much of one file a frontend could read (RFC-003 §8.7).
///
/// Three states and not two: "no facts because the file is empty" and "no facts
/// because the parser refused" are different answers to the same question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseStatus {
    /// Every construct was read.
    Complete,
    /// Facts were emitted for what parsed; these ranges were not understood.
    Partial {
        /// Byte ranges the frontend could not read, sorted by start.
        ranges: Vec<ByteRange>,
    },
    /// The file yielded no fact at all.
    Failed {
        /// Byte ranges of the damage, sorted by start.
        ranges: Vec<ByteRange>,
    },
}

/// The outcome of one extraction, for the document's parse section (RFC-003 §8.7).
///
/// It is declared at the port and not in the IR: `DR-LF-02` requests the parse section
/// on `FactSet` and RFC-002 has not carried it yet (issue #63, T3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseRecord {
    /// How much of the file was read.
    pub status: ParseStatus,
    /// The frontend that read it, by id and version (RFC-003 §7.2's `frontend`).
    pub producer: Producer,
}

/// What one extraction yields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    /// The facts: class, scope key, subject key, mode and attributes, and no id and no
    /// scope. That is exactly [`Fact`], so no parallel fragment type exists; the
    /// pipeline derives the ids and owns the document (RFC-003 §7.2 property 1).
    pub facts: Vec<Fact>,
    /// How much of the file was read.
    pub parse: ParseRecord,
}

/// Reads one source file's syntax into IR facts (RFC-003 §7.2, §8.2).
///
/// A frontend asserts only what the file's own syntax and the handed package keys can
/// prove. It never resolves a name, never emits a `Component`, never emits a `Derived`
/// fact and never sets the scope, the snapshot or a fact id (RFC-003 §8.8).
pub trait LanguageFrontend: Send + Sync {
    /// The producer id: what the evidence records carry and what the snapshot's
    /// adapter axis stores (RFC-002 §8.4, RFC-003 §8.6).
    fn id(&self) -> &str;

    /// The producer version. It enters `SnapshotIdentity.adapters`, so changing it
    /// changes the `SnapshotId` and no fact id (RFC-003 §8.6).
    fn version(&self) -> &str;

    /// The languages and extensions this frontend reads.
    fn descriptors(&self) -> &[LanguageDescriptor];

    /// Extract the facts of one file.
    ///
    /// A parse that only partly succeeds still returns facts: refusal is expressed by
    /// [`ParseStatus`], never by an error (RFC-003 §8.7).
    fn extract(&self, source: SourceInput<'_>, keys: &ScopeKeys) -> Extracted;
}

/// Asks for an existing indexing session to be executed in the background.
///
/// This port is the boundary between the application's lifecycle management
/// (creating, cancelling, retrying sessions) and the host's execution strategy.
/// The application decides *when* a session runs; the host decides *how* the
/// work is scheduled — blocking thread, async task pool, Rayon job, etc.
///
/// Implementations must not create sessions, must not implement the indexing
/// pipeline, and must not depend on Tauri, GPUI, Tokio, gRPC or any UI
/// framework. The only dependency is the domain's [`SessionId`].
///
/// **Callers:**
/// - [`crate::application::indexing_service::start_indexing`], after creating a session.
/// - [`crate::application::indexing_service::retry_session`], after creating the retry session.
///
/// The launcher receives a session that already exists in the coordinator.
/// A launch failure must be reported so the application can decide whether the
/// session stays active or becomes terminal; it must not leave a session in an
/// ambiguous state.
pub trait IndexingTaskLauncher: Send + Sync {
    /// Request background execution of `session_id`.
    ///
    /// The session must already exist in the [`SessionCoordinator`]. The
    /// implementation schedules `run_indexing(session_id)` on whatever executor
    /// the host provides, detached from the caller's thread and the RPC thread
    /// when called from a transport.
    ///
    /// ## Contract
    ///
    /// - No automatic retry: `launch` runs the session once and reports the
    ///   outcome; the caller decides whether to retry.
    /// - A failed launch leaves the session in a terminal (failed) state, not an
    ///   ambiguous one: when `run_indexing` fails or panics, the launcher marks
    ///   the session failed through [`SessionCoordinator::fail_session`].
    /// - Idempotent: calling `launch` twice with the same `session_id` does not
    ///   create duplicated work; the coordinator owns session deduplication.
    fn launch(&self, session_id: SessionId) -> Result<(), PortError>;
}

/// The frontends a run may read a file with, and the versions it registers for them
/// (RFC-003 §7.2, §7.3).
///
/// The pipeline asks this port which frontend reads a file instead of knowing an
/// extension list or a frontend: the answer comes from the extensions the registered
/// frontends' [`LanguageFrontend::descriptors`] claim, so adding a language is
/// registering a frontend and nothing in `architecture-application` learns about it.
/// The registry object is built once by the composition root
/// (`apps/desktop/src-tauri/src/composition.rs`) and injected; nothing here names a
/// grammar, a parser or a concrete frontend (RFC-003 §7.3).
///
/// **Caller:** the indexing coordinator's second pass, in `architecture-infrastructure`,
/// which selects one frontend per admitted source file and accumulates what each returns
/// into one run-scoped document.
pub trait FrontendRegistry: Send + Sync {
    /// The frontend that reads `workspace_relative_path`, or `None` when no registered
    /// frontend claims its extension.
    ///
    /// A claim is made by [`LanguageDescriptor::extensions`], never by a list kept here:
    /// the pipeline's language detection is the descriptors' answer. `None` is an
    /// ordinary outcome — the file is skipped without a warning — and not a failure.
    fn select(&self, workspace_relative_path: &str) -> Option<Arc<dyn LanguageFrontend>>;

    /// Every registered frontend's `(id, version)`, in registration order.
    ///
    /// These are the pairs the snapshot identity's adapter axis stores, beside the four
    /// manifest adapters (RFC-003 §8.6): registering a frontend, or bumping its version,
    /// changes the `SnapshotId` of every run and no fact id.
    fn adapter_versions(&self) -> Vec<(String, String)>;
}

#[cfg(test)]
mod language_frontend_tests {
    use super::*;
    use architecture_ir::attribute::AttributeMap;
    use architecture_ir::evidence::{Evidence, EvidenceKind, EvidenceLocation};
    use architecture_ir::fact::{FactClass, FactMode};
    use architecture_ir::identity::Digest;
    use std::collections::BTreeSet;

    /// A frontend written where no parser dependency exists. This test is the check
    /// RFC-003 §7.2 property 2 asks for: if a grammar handle, a node or a query capture
    /// appeared in a port signature, this crate could not compile it, because
    /// `architecture-infrastructure` is not a dependency here.
    struct FakeFrontend {
        descriptors: Vec<LanguageDescriptor>,
    }

    impl LanguageFrontend for FakeFrontend {
        fn id(&self) -> &str {
            "fake-frontend"
        }

        fn version(&self) -> &str {
            "1.0.0"
        }

        fn descriptors(&self) -> &[LanguageDescriptor] {
            &self.descriptors
        }

        fn extract(&self, source: SourceInput<'_>, keys: &ScopeKeys) -> Extracted {
            let location = EvidenceLocation::new(source.path, 0, 0, 0, 1).expect("valid location");
            let evidence = BTreeSet::from([Evidence::new(
                EvidenceKind::Syntax,
                location,
                Producer::new(self.id(), self.version()).expect("attributed producer"),
                FactMode::Extracted,
                Digest::from_bytes([0x11; 32]),
                None,
                BTreeSet::new(),
            )
            .expect("extracted evidence")]);
            let fact = Fact::new(
                FactClass::Entity,
                keys.scope_key.clone(),
                keys.module_path.clone(),
                FactMode::Extracted,
                AttributeMap::new(),
                evidence,
            )
            .expect("a fact with evidence");
            Extracted {
                facts: vec![fact],
                parse: ParseRecord {
                    status: ParseStatus::Complete,
                    producer: Producer::new(self.id(), self.version())
                        .expect("attributed producer"),
                },
            }
        }
    }

    fn frontend() -> Box<dyn LanguageFrontend> {
        Box::new(FakeFrontend {
            descriptors: vec![LanguageDescriptor {
                extensions: vec!["fake".to_string()],
                language: "fake".to_string(),
                capabilities: vec![RelationKind::Declares],
            }],
        })
    }

    /// The port is a trait object the composition root injects, and its `Extracted` is
    /// IR vocabulary: a fact with no id and no scope, plus the parse record.
    #[test]
    fn the_port_is_object_safe_and_speaks_ir_facts() {
        let frontend = frontend();
        let extracted = frontend.extract(
            SourceInput {
                path: "src/fake.fake",
                content: "fake",
            },
            &ScopeKeys {
                scope_key: "src/fake.fake".to_string(),
                module_path: "fake".to_string(),
                packages: vec!["serde".to_string()],
            },
        );

        assert_eq!(frontend.descriptors()[0].language, "fake");
        assert_eq!(extracted.facts.len(), 1);
        assert_eq!(extracted.facts[0].class, FactClass::Entity);
        assert_eq!(extracted.facts[0].scope_key, "src/fake.fake");
        assert_eq!(extracted.facts[0].subject_key, "fake");
        assert_eq!(extracted.parse.status, ParseStatus::Complete);
        assert_eq!(extracted.parse.producer.id(), "fake-frontend");
    }

    /// A range that ends before it starts is not a range, and the three parse states
    /// stay distinguishable.
    #[test]
    fn byte_ranges_and_parse_states_are_explicit() {
        assert_eq!(ByteRange::new(4, 3), None);
        assert_eq!(ByteRange::new(3, 4), Some(ByteRange { start: 3, end: 4 }));

        let ranges = vec![ByteRange::new(0, 2).expect("ordered")];
        assert_ne!(
            ParseStatus::Complete,
            ParseStatus::Partial {
                ranges: ranges.clone()
            }
        );
        assert_ne!(
            ParseStatus::Partial {
                ranges: ranges.clone()
            },
            ParseStatus::Failed { ranges }
        );
    }
}

#[cfg(test)]
mod frontend_registry_tests {
    use super::*;

    struct StubFrontend;

    impl LanguageFrontend for StubFrontend {
        fn id(&self) -> &str {
            "stub-frontend"
        }

        fn version(&self) -> &str {
            "2.3.4"
        }

        fn descriptors(&self) -> &[LanguageDescriptor] {
            static DESCRIPTORS: &[LanguageDescriptor] = &[];
            DESCRIPTORS
        }

        fn extract(&self, _source: SourceInput<'_>, _keys: &ScopeKeys) -> Extracted {
            unreachable!("the port test never extracts")
        }
    }

    /// A registry written where no parser dependency exists, holding one frontend it was
    /// handed: the port is object safe, it hands back an owned trait object, and its pairs
    /// are the frontend's own id and version (RFC-003 §7.2 property 2, §8.6).
    struct StubRegistry {
        frontends: Vec<Arc<dyn LanguageFrontend>>,
    }

    impl FrontendRegistry for StubRegistry {
        fn select(&self, workspace_relative_path: &str) -> Option<Arc<dyn LanguageFrontend>> {
            let extension = workspace_relative_path
                .rsplit('/')
                .next()
                .and_then(|name| name.rsplit_once('.'))
                .map(|(_, extension)| extension)?;
            self.frontends
                .iter()
                .find(|frontend| {
                    frontend.descriptors().iter().any(|descriptor| {
                        descriptor
                            .extensions
                            .iter()
                            .any(|claimed| claimed == extension)
                    })
                })
                .cloned()
        }

        fn adapter_versions(&self) -> Vec<(String, String)> {
            self.frontends
                .iter()
                .map(|frontend| (frontend.id().to_string(), frontend.version().to_string()))
                .collect()
        }
    }

    #[test]
    fn the_registry_port_is_object_safe_and_registers_the_frontend_versions() {
        let registry: Arc<dyn FrontendRegistry> = Arc::new(StubRegistry {
            frontends: vec![Arc::new(StubFrontend)],
        });

        assert_eq!(
            registry.adapter_versions(),
            vec![("stub-frontend".to_string(), "2.3.4".to_string())]
        );
        // No descriptor claims anything, so no path is answered for: selection is the
        // descriptors' decision, and an unclaimed file is not an error.
        assert!(registry.select("src/lib.rs").is_none());
    }
}
