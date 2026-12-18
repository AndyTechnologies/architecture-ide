//! Indexing coordinator with shared Rayon pool and session management.

use crate::error::AppError;
use crate::filesystem;
use crate::hashing;
use crate::ignore::WorkspaceIgnore;
use crate::language::registry::FrontendRegistry;
use crate::manifest::ManifestRegistry;
use crate::session_bus::SessionBus;
use crate::walker::{self, ClassifiedFile, DiscoveryDiagnostic};
use architecture_application::ports::{
    FrontendRegistry as FrontendRegistryPort, ParseRecord, ParseStatus, PortError, ScopeKeys,
    SessionCoordinator, SourceInput,
};
use architecture_application::session_event::{SessionWatch, WatchError};
use architecture_domain::{
    AnalysisWarning, CancellationToken, IndexingConfig, IndexingProgress, IndexingSession,
    IndexingStatus, SessionId, Severity, SnapshotId, SourceSnapshot, Timestamp, WarningCode,
    WarningId, WorkspaceId, workspace::FileClassification,
};
use architecture_ir::fact::{FactScope, FactSet};
use architecture_ir::identity::{Digest, SnapshotFileIdentity, SnapshotIdentity, WarningIdentity};
use rayon::ThreadPoolBuilder;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};
use std::time::SystemTime;

/// Global Rayon thread pool shared across all indexing sessions.
static GLOBAL_THREAD_POOL: LazyLock<rayon::ThreadPool> = LazyLock::new(|| {
    ThreadPoolBuilder::new()
        .num_threads(available_parallelism())
        .build()
        .expect("Failed to create global thread pool")
});

/// Worker count for the shared pool, taken from the standard library.
fn available_parallelism() -> usize {
    std::thread::available_parallelism()
        .map(|parallelism| parallelism.get())
        .unwrap_or(1)
}

/// Convert a standard-library instant into the domain's instant type.
///
/// The domain speaks one time type, `architecture_domain::Timestamp`, so every
/// standard-library instant the boundary meets — the wall clock and a file's
/// last-modified attribute alike — is converted here, at millisecond precision.
/// A time before the epoch has no representation and becomes the epoch, the
/// same fallback the clock read uses.
fn timestamp_from_system_time(time: SystemTime) -> Timestamp {
    let millis = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| u64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0);
    Timestamp::from_millis(millis)
}

/// Read the wall clock, the boundary's single time source.
///
/// The domain holds no clock (`architecture_domain::Timestamp` is a plain
/// millisecond count), so every instant a domain value carries is read here and
/// injected. Call it once per event and pass that result everywhere the event
/// needs a time.
pub fn current_timestamp() -> Timestamp {
    timestamp_from_system_time(SystemTime::now())
}

/// Generate a process-unique session identifier at the boundary.
///
/// Session identity is deliberately not content-derived: two sessions over the
/// same workspace must stay distinguishable, and a session is an event rather
/// than a structural fact. It is therefore not the domain's job either, and the
/// domain stopped inventing it in this slice. The unique part is the injected
/// start instant plus a process-local counter, which keeps the historical
/// `sess-<hex millis>-<hex counter>` shape; the format is not part of identity,
/// only its uniqueness is.
pub fn new_session_id(started_at: Timestamp) -> SessionId {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    SessionId::from_string(format!("sess-{:x}-{:x}", started_at.as_millis(), count))
}

/// Build one file-scoped warning with a deterministic identity.
fn file_warning(
    workspace_id: &WorkspaceId,
    code: WarningCode,
    severity: Severity,
    file_path: &str,
    subject: &str,
    message: String,
) -> AnalysisWarning {
    // Identity includes the path, so it is derived before construction: the
    // mutation helpers keep the id they are given and never re-derive it. The
    // derivation lives in `architecture-ir`, which takes primitives only.
    let id = WarningId(architecture_ir::identity::warning_id(&WarningIdentity {
        code: code.as_str(),
        file_path: Some(file_path),
        location: None,
        subject,
        message: &message,
    }));
    AnalysisWarning::new(
        id,
        code,
        severity,
        workspace_id.clone(),
        subject.to_string(),
        message,
    )
    .with_file_path(file_path.to_string())
}

/// Warnings for the files discovery classified as not analyzable.
pub(crate) fn classification_warnings(
    workspace_id: &WorkspaceId,
    files: &[ClassifiedFile],
) -> Vec<AnalysisWarning> {
    files
        .iter()
        .filter_map(|file| {
            let (code, subject) = match file.classification {
                FileClassification::Oversized => {
                    (WarningCode::FileTooLarge, "File exceeds the size limit")
                }
                FileClassification::Binary => {
                    (WarningCode::BinaryFileSkipped, "Binary file excluded")
                }
                FileClassification::Unreadable => {
                    (WarningCode::FileUnreadable, "File could not be read")
                }
                _ => return None,
            };
            let message = file.reason.clone().unwrap_or_else(|| subject.to_string());
            Some(file_warning(
                workspace_id,
                code,
                Severity::Warning,
                &file.relative_path,
                subject,
                message,
            ))
        })
        .collect()
}

/// Warnings for the entries the walker could not turn into classified files.
///
/// Exclusions and unfollowed symlinks are expected policy outcomes, so they
/// are `Info`; a walk error means part of the workspace could not be inspected
/// and is reported as an `Error`.
pub(crate) fn diagnostic_warnings(
    workspace_id: &WorkspaceId,
    diagnostics: &[DiscoveryDiagnostic],
) -> Vec<AnalysisWarning> {
    diagnostics
        .iter()
        .map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::Excluded { path, is_dir } => file_warning(
                workspace_id,
                WarningCode::ExcludedByIgnoreRule,
                Severity::Info,
                path,
                if *is_dir {
                    "Directory excluded by ignore rule"
                } else {
                    "File excluded by ignore rule"
                },
                "the path matches a declared ignore rule and was not analyzed".to_string(),
            ),
            DiscoveryDiagnostic::SymlinkNotFollowed { path } => file_warning(
                workspace_id,
                WarningCode::SymlinkNotFollowed,
                Severity::Info,
                path,
                "Symlink not followed",
                "symlink following is disabled by configuration".to_string(),
            ),
            DiscoveryDiagnostic::WalkError { path, message } => {
                let subject = "Directory walk error";
                // The path participates in identity when it is known, so the id is
                // derived here, before construction, and not refreshed afterwards.
                let id = WarningId(architecture_ir::identity::warning_id(&WarningIdentity {
                    code: WarningCode::InternalError.as_str(),
                    file_path: path.as_deref(),
                    location: None,
                    subject,
                    message,
                }));
                let warning = AnalysisWarning::new(
                    id,
                    WarningCode::InternalError,
                    Severity::Error,
                    workspace_id.clone(),
                    subject.to_string(),
                    message.clone(),
                );
                match path {
                    Some(path) => warning.with_file_path(path.clone()),
                    None => warning,
                }
            }
        })
        .collect()
}

/// The `(id, version)` pairs the snapshot identity carries (RFC-003 §8.6): the four
/// manifest adapters plus one pair per registered language frontend, registered where
/// adapters are registered.
///
/// The frontend pairs come from the injected registry and not from a list here: the
/// registry is what knows which fronts run, so a frontend that is not registered is not an
/// identity input either. A pair is an identity input, so adding it — or bumping its
/// version — changes the `SnapshotId` of every run and no fact id.
pub(crate) fn snapshot_adapter_versions(
    frontends: &dyn FrontendRegistryPort,
) -> Vec<(String, String)> {
    let mut versions = vec![
        ("cargo".to_string(), "0.1.0".to_string()),
        ("npm".to_string(), "0.1.0".to_string()),
        ("pnpm".to_string(), "0.1.0".to_string()),
        ("typescript".to_string(), "0.1.0".to_string()),
    ];
    versions.extend(frontends.adapter_versions());
    versions
}

/// How many files ended in each parse state, for the run's own report (RFC-003 §8.7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParseCounts {
    /// Files a frontend read in full.
    pub complete: usize,
    /// Files that yielded facts and had ranges the frontend could not read.
    pub partial: usize,
    /// Files that yielded no fact at all.
    pub failed: usize,
}

/// What pass 2 produced for one run: the facts, one parse record per file a frontend read,
/// and how many admitted source files no frontend claimed.
///
/// Held by the coordinator per session and **never persisted**. RFC-003 §8.7's parse
/// section has no field on `FactSet` yet — `DR-LF-02` only requests the amendment and
/// RFC-002 has not carried it — and no assembler exists (IR-9), so writing a document here
/// would invent both. The step that does persist reads this value: `facts` is the
/// document's fact map already scoped to the run, and `parses` is what moves into the parse
/// section once the IR has one.
#[derive(Debug, Clone)]
pub struct SourceExtraction {
    /// The run-scoped document: one scope (workspace and snapshot) and every fact the run's
    /// frontends extracted, keyed by the id each fact derives from its own content.
    pub facts: FactSet,
    /// One record per file a frontend read, keyed by canonical workspace-relative path.
    pub parses: BTreeMap<String, ParseRecord>,
    /// Admitted source files no registered frontend claimed: not read, not warned about.
    pub unclaimed: usize,
}

impl SourceExtraction {
    /// Count the files per parse state.
    #[must_use]
    pub fn parse_counts(&self) -> ParseCounts {
        let mut counts = ParseCounts::default();
        for record in self.parses.values() {
            match record.status {
                ParseStatus::Complete => counts.complete += 1,
                ParseStatus::Partial { .. } => counts.partial += 1,
                ParseStatus::Failed { .. } => counts.failed += 1,
            }
        }
        counts
    }
}

/// The module path the run assigns to one file (RFC-003 §8.3): its canonical
/// workspace-relative path without the extension, with `::` between segments.
///
/// The run has no crate-root, package or re-export resolution yet — that is pass 3 — so the
/// path is the whole answer: `src/lib.rs` is `src::lib`. Deterministic, and it is only the
/// root of the module tree a frontend walks.
pub(crate) fn module_path_of(relative_path: &str) -> String {
    let without_extension = match relative_path.rsplit_once('.') {
        Some((stem, extension)) if !extension.contains('/') => stem,
        _ => relative_path,
    };
    without_extension.split('/').collect::<Vec<_>>().join("::")
}

/// Build the snapshot entry for one classified file and its hash attempt.
///
/// A file that was admitted but could not be read is recorded as `Unreadable`
/// with `admitted: false` and its reason, so a failed read is never stored as
/// a zero hash presented as verified content.
pub(crate) fn snapshot_entry(
    file: &ClassifiedFile,
    hash_result: &Result<[u8; 32], AppError>,
) -> architecture_domain::architecture::snapshot::SnapshotFileEntry {
    let admitted = file.is_admitted() && hash_result.is_ok();
    let (classification, content_hash, reason) = match hash_result {
        Ok(hash) if admitted => (file.classification, *hash, file.reason.clone()),
        Ok(_) => (file.classification, [0u8; 32], file.reason.clone()),
        Err(error) if file.is_admitted() => (
            FileClassification::Unreadable,
            [0u8; 32],
            Some(error.to_string()),
        ),
        Err(_) => (file.classification, [0u8; 32], file.reason.clone()),
    };
    let modified = filesystem::file_metadata(&file.path)
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .map(timestamp_from_system_time)
        .unwrap_or(Timestamp::EPOCH);
    let skip_reason =
        reason.or_else(|| (!admitted).then(|| format!("not analyzed: {:?}", classification)));

    architecture_domain::architecture::snapshot::SnapshotFileEntry {
        path: file.relative_path.clone(),
        content_hash,
        size: file.size,
        modified,
        language: None,
        parsed: admitted,
        classification,
        admitted,
        skip_reason,
    }
}

/// Why pass 2 could not read a source file.
enum SourceReadError {
    /// The bytes could not be read at all.
    Unreadable(AppError),
    /// The bytes are not UTF-8, so no frontend could read them: a frontend's input is text
    /// (RFC-003 §7.2's `SourceInput`).
    NotText,
}

/// Read one admitted source file for pass 2.
fn read_extraction_source(path: &Path, max_file_size: usize) -> Result<String, SourceReadError> {
    let bytes =
        filesystem::read_file_bounded(path, max_file_size).map_err(SourceReadError::Unreadable)?;
    String::from_utf8(bytes).map_err(|_| SourceReadError::NotText)
}

/// The warning that says why pass 2 could not read `file`.
fn source_read_warning(
    workspace_id: &WorkspaceId,
    file: &ClassifiedFile,
    error: &SourceReadError,
) -> AnalysisWarning {
    let (code, subject, message) = match error {
        SourceReadError::Unreadable(error) => (
            WarningCode::FileUnreadable,
            "File could not be read",
            error.to_string(),
        ),
        SourceReadError::NotText => (
            WarningCode::ParserError,
            "Source file is not text",
            format!(
                "{} is not valid UTF-8, so no frontend could read it",
                file.relative_path
            ),
        ),
    };
    file_warning(
        workspace_id,
        code,
        Severity::Warning,
        &file.relative_path,
        subject,
        message,
    )
}

/// The name every poison failure reports for the session map.
///
/// A static name, not a path and not a value: it identifies the lock in a log, and the
/// IPC projection prints it under `AppErrorIpc::Internal`, which keeps it off a wire that
/// tells a client only that the failure was internal (`docs/rfc/f0.2/ERROR-BOUNDARIES.md`
/// §3.1 and §4).
const SESSIONS_LOCK: &str = "sessions";

/// The name every poison failure reports for the cancellation-token map.
const TOKENS_LOCK: &str = "tokens";

/// The name every poison failure reports for the extraction map.
const EXTRACTIONS_LOCK: &str = "extractions";

/// Indexing coordinator managing sessions and shared resources.
pub struct IndexingCoordinator {
    /// Active sessions
    sessions: Arc<RwLock<HashMap<SessionId, IndexingSession>>>,
    /// Per-session cooperative cancellation tokens
    tokens: Arc<RwLock<HashMap<SessionId, CancellationToken>>>,
    /// The event bus every session transition is published into, so a watcher sees
    /// the run as it happens instead of only its final snapshot. It is deliberately
    /// separate from `sessions`: the bus owns sequencing, replay and fan-out, and
    /// holds its own copy of the state every event describes, so a watch never has
    /// to read the session map to build a snapshot.
    bus: SessionBus,
    /// Shared Rayon thread pool
    thread_pool: &'static rayon::ThreadPool,
    /// Manifest registry shared with workspace discovery
    #[allow(
        dead_code,
        reason = "held so discovery and indexing share one registry instance"
    )]
    manifest_registry: Arc<ManifestRegistry>,
    /// The frontends pass 2 selects a file's frontend from (RFC-003 §7.2, §7.3).
    frontends: Arc<dyn FrontendRegistryPort>,
    /// What pass 2 produced, per session: held by the run and never persisted.
    extractions: Arc<RwLock<HashMap<SessionId, SourceExtraction>>>,
}

// `new` is public API of this crate now, so it needs `Default` (clippy's
// `new_without_default`): the same coordinator over the default adapters.
impl Default for IndexingCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl IndexingCoordinator {
    /// Build a coordinator with the default manifest adapters and the shipped frontends.
    #[must_use]
    pub fn new() -> Self {
        let mut registry = ManifestRegistry::new();
        crate::manifest::register_default_adapters(&mut registry);
        Self::with_adapters(
            Arc::new(registry),
            Arc::new(FrontendRegistry::with_defaults()),
        )
    }

    /// Build a coordinator over an existing registry so the application can
    /// share exactly one registry instance between discovery and indexing.
    ///
    /// The frontends default to the shipped ones; a composition root that wants to inject
    /// its own registry calls [`Self::with_adapters`], which is what RFC-003 §7.3 asks of
    /// it.
    #[must_use]
    pub fn with_registry(manifest_registry: Arc<ManifestRegistry>) -> Self {
        Self::with_adapters(
            manifest_registry,
            Arc::new(FrontendRegistry::with_defaults()),
        )
    }

    /// Build a coordinator over an existing manifest registry and the given frontends.
    ///
    /// This is the constructor the composition root uses: RFC-003 §7.3 says nothing
    /// constructs its own frontend, so the registry is built once in `apps/desktop` and
    /// injected here. It is held, never downcast, and the run only ever calls the port.
    #[must_use]
    pub fn with_adapters(
        manifest_registry: Arc<ManifestRegistry>,
        frontends: Arc<dyn FrontendRegistryPort>,
    ) -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
            tokens: Arc::new(RwLock::new(HashMap::new())),
            bus: SessionBus::new(),
            thread_pool: &GLOBAL_THREAD_POOL,
            manifest_registry,
            frontends,
            extractions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// The event bus this coordinator publishes into.
    ///
    /// Exposed so a watcher can be opened against the same bus the run writes to,
    /// and so a composition root can hand the bus to the transport without going
    /// through the coordinator's own API.
    pub fn session_bus(&self) -> &SessionBus {
        &self.bus
    }

    /// Start a new indexing session for a workspace.
    ///
    /// Only one non-terminal session may exist per workspace, so two runs can
    /// never publish conflicting snapshots.
    pub fn start_session(
        &self,
        workspace_id: WorkspaceId,
        config: IndexingConfig,
    ) -> Result<SessionId, AppError> {
        let mut sessions = self.sessions.write().map_err(|_| AppError::PoisonedLock {
            lock: SESSIONS_LOCK,
        })?;

        if sessions
            .values()
            .any(|session| session.workspace_id == workspace_id && !session.is_terminal())
        {
            return Err(AppError::Internal {
                message: format!(
                    "indexing session already active for workspace: {}",
                    workspace_id.0
                ),
            });
        }

        // One clock read per session creation, reused for both the identity and
        // the start instant instead of reading it again per field.
        let started_at = current_timestamp();
        let session =
            IndexingSession::new(new_session_id(started_at), workspace_id, config, started_at);
        let session_id = session.id.clone();

        // Register before the map insertion is observable to anyone else: the bus's
        // creation snapshot is the session's sequence 1, so a watch opened as soon
        // as this call returns already has a complete state and a position.
        self.bus.register(&session, started_at)?;
        sessions.insert(session_id.clone(), session);
        self.tokens
            .write()
            .map_err(|_| AppError::PoisonedLock { lock: TOKENS_LOCK })?
            .insert(session_id.clone(), CancellationToken::new());
        Ok(session_id)
    }

    /// Get a session by ID.
    ///
    /// The answer is a `Result` because the map's lock can be poisoned, and an unreadable
    /// map is not an empty one: `Ok(None)` means "no such session", while a poison means
    /// the question could not be asked at all. Answering `None` for a poisoned map would
    /// report a session that may well exist as absent — the one confusion
    /// `docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5 forbids.
    pub fn get_session(&self, session_id: &SessionId) -> Result<Option<IndexingSession>, AppError> {
        Ok(self
            .sessions
            .read()
            .map_err(|_| AppError::PoisonedLock {
                lock: SESSIONS_LOCK,
            })?
            .get(session_id)
            .cloned())
    }

    /// Cancel a session: flips its cancellation token so running work stops
    /// and marks the session cancelled unless it already reached a terminal
    /// state.
    pub fn cancel_session(&self, session_id: &SessionId) -> Result<(), AppError> {
        let mut sessions = self.sessions.write().map_err(|_| AppError::PoisonedLock {
            lock: SESSIONS_LOCK,
        })?;
        let Some(session) = sessions.get_mut(session_id) else {
            return Err(AppError::Internal {
                message: "session not found".into(),
            });
        };

        if let Some(token) = self
            .tokens
            .read()
            .map_err(|_| AppError::PoisonedLock { lock: TOKENS_LOCK })?
            .get(session_id)
        {
            token.cancel();
        }
        if !session.is_terminal() {
            session.cancel(current_timestamp());
            // The cancellation is a state transition like any other, so it is
            // published: a watcher must be able to observe the cancelled terminal
            // even when nobody is watching (§9).
            let published = session.clone();
            self.bus.publish(&published, current_timestamp())?;
        }

        Ok(())
    }

    /// Mark a session as failed/terminal with the given error message.
    ///
    /// Used by the launcher when `run_indexing` fails or panics in a detached
    /// `spawn_blocking` task, so the session does not stay in an ambiguous RUNNING state.
    pub fn fail_session(&self, session_id: &SessionId, error: String) -> Result<(), AppError> {
        let mut sessions = self.sessions.write().map_err(|_| AppError::PoisonedLock {
            lock: SESSIONS_LOCK,
        })?;
        let Some(session) = sessions.get_mut(session_id) else {
            return Err(AppError::Internal {
                message: format!("session not found: {}", session_id.0),
            });
        };
        if session.is_terminal() {
            return Ok(()); // already terminal, idempotent
        }
        session.fail(error, current_timestamp());
        let published = session.clone();
        // `update_session` re-acquires the sessions lock itself, so the guard must be
        // released first: a `std::sync::RwLock` is not reentrant and holding both
        // would deadlock.
        drop(sessions);
        self.update_session(session_id, published)?;
        Ok(())
    }

    /// Remove a session and its cancellation token.
    ///
    /// A poisoned bus is reported instead of answered with `false`: `false` means "the
    /// session was not there", which is a different claim from "the record could not be
    /// removed" (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5). The two maps are updated
    /// before the bus is asked — the order this function already had — so a poison
    /// leaves the event record orphaned and the removal reported, rather than a
    /// removal that silently did not happen.
    #[allow(
        dead_code,
        reason = "session teardown keeps the token map in sync with the session map"
    )]
    pub fn remove_session(&self, session_id: &SessionId) -> Result<bool, AppError> {
        let removed = self
            .sessions
            .write()
            .map_err(|_| AppError::PoisonedLock {
                lock: SESSIONS_LOCK,
            })?
            .remove(session_id)
            .is_some();
        self.tokens
            .write()
            .map_err(|_| AppError::PoisonedLock { lock: TOKENS_LOCK })?
            .remove(session_id);
        // The event record goes with the session, and any watch on it ends. The
        // cancellation token is untouched: removing a record is bookkeeping, not
        // cancellation (§9).
        self.bus.remove(session_id)?;
        // The facts the run held go with the session: nothing else reads them, and a
        // removed session must not leave a document reachable by its id.
        self.extractions
            .write()
            .map_err(|_| AppError::PoisonedLock {
                lock: EXTRACTIONS_LOCK,
            })?
            .remove(session_id);
        Ok(removed)
    }

    /// List all sessions.
    ///
    /// A poisoned map is reported rather than answered with an empty listing: "nobody
    /// indexed anything" and "the record could not be read" are different claims.
    pub fn list_sessions(&self) -> Result<Vec<IndexingSession>, AppError> {
        Ok(self
            .sessions
            .read()
            .map_err(|_| AppError::PoisonedLock {
                lock: SESSIONS_LOCK,
            })?
            .values()
            .cloned()
            .collect())
    }

    /// Get active (non-terminal) sessions.
    #[allow(
        dead_code,
        reason = "session lifecycle API used by the Tauri session layer and tests"
    )]
    pub fn list_active_sessions(&self) -> Result<Vec<IndexingSession>, AppError> {
        Ok(self
            .sessions
            .read()
            .map_err(|_| AppError::PoisonedLock {
                lock: SESSIONS_LOCK,
            })?
            .values()
            .filter(|s| !s.is_terminal())
            .cloned()
            .collect())
    }

    /// Retry a cancelled/failed session (creates new session).
    pub fn retry_session(&self, session_id: &SessionId) -> Result<SessionId, AppError> {
        let sessions = self.sessions.read().map_err(|_| AppError::PoisonedLock {
            lock: SESSIONS_LOCK,
        })?;
        let old_session = sessions.get(session_id).ok_or_else(|| AppError::Internal {
            message: "session not found".into(),
        })?;

        let workspace_id = old_session.workspace_id.clone();
        let config = old_session.config.clone();
        drop(sessions);

        self.start_session(workspace_id, config)
    }

    /// Run the indexing process for a session.
    /// This executes the full indexing pipeline in the background.
    pub fn run_indexing(&self, session_id: &SessionId) -> Result<(), AppError> {
        let session = {
            let sessions = self.sessions.read().map_err(|_| AppError::PoisonedLock {
                lock: SESSIONS_LOCK,
            })?;
            sessions.get(session_id).cloned()
        };

        let Some(mut session) = session else {
            return Err(AppError::Internal {
                message: "session not found".into(),
            });
        };

        let workspace_root = Path::new(&session.workspace_id.0).to_path_buf();
        let config = session.config.clone();
        let cancellation_token = self
            .tokens
            .read()
            .map_err(|_| AppError::PoisonedLock { lock: TOKENS_LOCK })?
            .get(session_id)
            .cloned()
            .ok_or_else(|| AppError::Internal {
                message: format!("cancellation token missing for session: {}", session_id.0),
            })?;

        // Update status to discovering
        self.advance(
            &mut session,
            IndexingStatus::Discovering,
            "Discovering workspace structure".into(),
        )?;

        // Step 1: Create workspace ignore matcher
        let mut ignore = WorkspaceIgnore::new(&workspace_root)?;

        // Step 2: Discover and classify files
        self.advance(
            &mut session,
            IndexingStatus::Discovering,
            "Discovering and classifying files".into(),
        )?;
        let classified_files =
            walker::discover_and_classify(&workspace_root, &config, &mut ignore)?;

        session.progress.total_files = classified_files.files.len();

        // Classifications and walker diagnostics become structured warnings, so
        // nothing the pipeline skips is invisible: oversized, binary, unreadable,
        // ignored, symlinked and unreadable-by-the-walker entries all report why.
        let mut warnings = classification_warnings(&session.workspace_id, &classified_files.files);
        warnings.extend(diagnostic_warnings(
            &session.workspace_id,
            &classified_files.diagnostics,
        ));
        for warning in warnings {
            session.add_warning(warning);
        }
        session.progress.error_count = session.warnings.by_severity(Severity::Error).len();
        // Store the session now so a cancelled or failed run still carries the
        // diagnostics collected before it stopped.
        self.update_session(session_id, session.clone())?;
        self.update_session_progress(session_id, session.progress.clone())?;

        // Step 3: Read and hash files in parallel
        self.advance(
            &mut session,
            IndexingStatus::Hashing,
            "Reading and hashing files".into(),
        )?;

        // Process in batches to maintain progress updates
        let batch_size = 100;
        let mut processed = 0;
        let mut file_entries = std::collections::BTreeMap::new();
        // Admitted files whose read failed during hashing: they were warned about there,
        // so pass 2 does not try them again and does not report them twice.
        let mut read_failures: BTreeSet<String> = BTreeSet::new();

        for chunk in classified_files.files.chunks(batch_size) {
            if cancellation_token.is_cancelled() {
                self.cancel_session(session_id)?;
                return Ok(());
            }

            let results = self
                .thread_pool
                .install(|| walker::read_and_hash_parallel(chunk.to_vec(), config.max_file_size));

            for (file, hash_result) in results {
                processed += 1;
                session.progress.processed_files = processed;
                session.progress.current_file = Some(file.relative_path.clone());

                // An admitted file that could not be read is a warning at the
                // point it fails; files the walker already excluded were
                // reported during discovery and are not reported twice.
                if file.is_admitted() && hash_result.is_err() {
                    let warning = file_warning(
                        &session.workspace_id,
                        WarningCode::FileUnreadable,
                        Severity::Warning,
                        &file.relative_path,
                        "File could not be read",
                        hash_result
                            .as_ref()
                            .err()
                            .map(|error| error.to_string())
                            .unwrap_or_default(),
                    );
                    session.add_warning(warning);
                    session.progress.error_count =
                        session.warnings.by_severity(Severity::Error).len();
                    read_failures.insert(file.relative_path.clone());
                    self.update_session(session_id, session.clone())?;
                }

                file_entries.insert(
                    file.relative_path.clone(),
                    snapshot_entry(&file, &hash_result),
                );

                self.update_session_progress(session_id, session.progress.clone())?;
            }
        }

        // Step 4: Identify the snapshot this run belongs to, so the facts pass 2 extracts
        // are scoped to it. Facts are not among the identity's inputs, so deriving it
        // before they exist cannot change it (RFC-002 §8.7; RFC-003 §8.7 property 4).
        let config_hash =
            crate::config::hash_global_config(&crate::config::GlobalConfig::default());
        let adapter_versions = snapshot_adapter_versions(self.frontends.as_ref());

        // The domain exposes canonical material as primitives only; the caller
        // maps it field by field into the IR's own input struct, so no domain
        // type ever appears in an IR signature.
        let file_identities: Vec<SnapshotFileIdentity> =
            SourceSnapshot::identity_entries(&file_entries)
                .into_iter()
                .map(|(path, content_hash, classification, admitted)| {
                    SnapshotFileIdentity::new(path, content_hash, classification, admitted)
                })
                .collect();
        let snapshot_id = SnapshotId::from_bytes(
            architecture_ir::identity::snapshot_id(&SnapshotIdentity {
                workspace: &session.workspace_id.0,
                files: &file_identities,
                config_hash,
                analyzer_version: env!("CARGO_PKG_VERSION"),
                adapters: &adapter_versions,
                schema_version: SourceSnapshot::CURRENT_VERSION,
            })
            .into(),
        );

        // Step 5: pass 2, one frontend per admitted source file that a frontend claims.
        //
        // Which frontend reads a file is the registry's answer, taken from the extensions
        // the registered frontends' descriptors claim, so no extension list is kept here.
        // The walker's classification stays a different question: a file it admitted as
        // source that no frontend claims is skipped without being read and without a
        // warning. Classification still gates the pass, so a file pass 1 decided is not
        // source is never handed over (§7.2).
        //
        // The facts are held by the run and reported, never persisted: RFC-002 has not
        // carried RFC-003 §8.7's parse section (`DR-LF-02`) and no assembler exists
        // (IR-9), so this pass builds the document in memory and stops there.
        // The phase is reported through the progress message and not through a new status:
        // the wire contract omits `Parsing`, `Extracting`, `Resolving` and `BuildingGraph`
        // (`architecture-transport-grpc`, `conversion/indexing.rs` maps them to
        // `ProtoStatus::Unspecified`), so publishing one would replace an expressible
        // status with one the snapshot stream cannot say. The sequence therefore stays
        // within the statuses the contract has, and monotonic.
        session.progress.message = Some("Extracting facts from source files".into());
        self.update_session_progress(session_id, session.progress.clone())?;

        let workspace_key = session.workspace_id.0.clone();
        let mut candidates = Vec::new();
        let mut unclaimed = 0usize;
        for file in &classified_files.files {
            if !file.is_admitted() || file.classification != FileClassification::SourceCode {
                continue;
            }
            if read_failures.contains(&file.relative_path) {
                continue;
            }
            match self.frontends.select(&file.relative_path) {
                Some(frontend) => candidates.push((file, frontend)),
                None => unclaimed += 1,
            }
        }

        let mut facts = FactSet::new(FactScope {
            workspace: workspace_key.clone(),
            snapshot: Digest::from_bytes(snapshot_id.0),
        });
        let mut parses: BTreeMap<String, ParseRecord> = BTreeMap::new();
        let candidate_total = candidates.len();

        for (index, (file, frontend)) in candidates.into_iter().enumerate() {
            if cancellation_token.is_cancelled() {
                self.cancel_session(session_id)?;
                return Ok(());
            }

            let content = match read_extraction_source(&file.path, config.max_file_size) {
                Ok(content) => content,
                Err(error) => {
                    session.add_warning(source_read_warning(&session.workspace_id, file, &error));
                    self.update_session(session_id, session.clone())?;
                    continue;
                }
            };

            // The scope keys are the run's: the file's canonical path, the module path the
            // pipeline assigns it, and the package coordinates it has. Manifest discovery
            // is the workspace service's, not this pipeline's, so there are none yet and a
            // package import stays an unresolved reference instead of an `Imports` fact.
            let keys = ScopeKeys {
                scope_key: file.relative_path.clone(),
                module_path: module_path_of(&file.relative_path),
                packages: Vec::new(),
            };
            let extracted = frontend.extract(
                SourceInput {
                    path: &file.relative_path,
                    content: &content,
                },
                &keys,
            );

            let mut rejected: Option<String> = None;
            for fact in extracted.facts {
                let id = fact.id(&workspace_key);
                if let Err(error) = facts.insert(id, fact) {
                    rejected.get_or_insert_with(|| error.to_string());
                }
            }
            if let Some(error) = rejected {
                session.add_warning(file_warning(
                    &session.workspace_id,
                    WarningCode::InternalError,
                    Severity::Warning,
                    &file.relative_path,
                    "Extracted fact rejected",
                    format!("{}: {error}", file.relative_path),
                ));
            }

            // A failed parse is the one parse state that reaches the warnings: it means
            // the frontend could not read enough of the file to assert anything, while a
            // partial one asserted what it did read and is only counted (§8.7).
            if let ParseStatus::Failed { ranges } = &extracted.parse.status {
                session.add_warning(file_warning(
                    &session.workspace_id,
                    WarningCode::ParserError,
                    Severity::Warning,
                    &file.relative_path,
                    "Source file could not be parsed",
                    format!(
                        "{} yielded no fact: {} could not read {} range(s)",
                        file.relative_path,
                        frontend.id(),
                        ranges.len()
                    ),
                ));
            }
            parses.insert(file.relative_path.clone(), extracted.parse);

            session.progress.current_file = Some(file.relative_path.clone());
            session.progress.message = Some(format!(
                "Extracting facts ({}/{candidate_total})",
                index + 1
            ));
            session.progress.error_count = session.warnings.by_severity(Severity::Error).len();
            self.update_session(session_id, session.clone())?;
        }

        let extraction = SourceExtraction {
            facts,
            parses,
            unclaimed,
        };

        // Step 6: Build snapshot
        self.advance(
            &mut session,
            IndexingStatus::Verifying,
            "Building source snapshot".into(),
        )?;
        let snapshot = SourceSnapshot::new(
            snapshot_id,
            session.workspace_id.clone(),
            env!("CARGO_PKG_VERSION").to_string(),
            config_hash,
            adapter_versions,
            file_entries,
            current_timestamp(),
        );

        // Step 7: Verify snapshot consistency
        self.advance(
            &mut session,
            IndexingStatus::Verifying,
            "Verifying snapshot consistency".into(),
        )?;

        // Re-discover and verify. The second pass builds its entries exactly
        // like the first one, so a file that cannot be read is compared as an
        // unadmitted entry instead of aborting the run.
        let current_classified =
            walker::discover_and_classify(&workspace_root, &config, &mut ignore)?;
        let mut current_entries = std::collections::BTreeMap::new();

        for file in &current_classified.files {
            let hash = if file.is_admitted() {
                hashing::hash_file(&file.path, config.max_file_size)
            } else {
                Err(AppError::Internal {
                    message: "file not hashed".into(),
                })
            };
            current_entries.insert(file.relative_path.clone(), snapshot_entry(file, &hash));
        }

        let verification = snapshot.verify(&current_entries);
        if !verification.is_consistent {
            // Snapshot changed during indexing - fail
            session.fail(
                "Snapshot verification failed: workspace changed during indexing".into(),
                current_timestamp(),
            );
            self.update_session(session_id, session)?;
            return Err(AppError::Internal {
                message: "Snapshot verification failed".into(),
            });
        }

        // Step 8: Complete the session atomically. Observers must never see a
        // completed session without its snapshot id, and cancelled work must
        // never publish a snapshot.
        if cancellation_token.is_cancelled() {
            self.cancel_session(session_id)?;
            return Ok(());
        }

        // The counts are the run's observable report of pass 2. The facts themselves stay
        // held under the session id, for the step that will assemble and persist them.
        let counts = extraction.parse_counts();
        session.progress.message = Some(format!(
            "Indexing completed: {} facts from {} source files ({} complete, {} partial, {} failed, {} unclaimed)",
            extraction.facts.len(),
            extraction.parses.len(),
            counts.complete,
            counts.partial,
            counts.failed,
            extraction.unclaimed,
        ));
        session.complete(snapshot.id, current_timestamp());
        self.update_session(session_id, session)?;
        self.extractions
            .write()
            .map_err(|_| AppError::PoisonedLock {
                lock: EXTRACTIONS_LOCK,
            })?
            .insert(session_id.clone(), extraction);

        Ok(())
    }

    /// Update session status and message.
    ///
    /// A terminal status is never overwritten, so cancelling a running session
    /// cannot be undone by a late progress update. The resulting state is published
    /// into the bus, which is where a watcher observes it.
    pub(crate) fn update_session_status(
        &self,
        session_id: &SessionId,
        status: IndexingStatus,
        message: Option<String>,
    ) -> Result<(), AppError> {
        let mut sessions = self.sessions.write().map_err(|_| AppError::PoisonedLock {
            lock: SESSIONS_LOCK,
        })?;
        if let Some(session) = sessions.get_mut(session_id) {
            if session.progress.status.is_terminal() {
                return Ok(());
            }
            session.progress.status = status;
            session.progress.message = message;
            let published = session.clone();
            self.bus.publish(&published, current_timestamp())?;
        }
        Ok(())
    }

    /// Move the run to `status`, in the stored session and in the run's working copy.
    ///
    /// `run_indexing` writes the whole session back at several points, so a working copy
    /// that did not follow every published status would roll it backwards — a phase could
    /// report `Pending` after it had already reported `Hashing`. One transition updates
    /// both, and the terminal guard in [`Self::update_session_status`] still wins.
    fn advance(
        &self,
        session: &mut IndexingSession,
        status: IndexingStatus,
        message: String,
    ) -> Result<(), AppError> {
        session.progress.status = status;
        session.progress.message = Some(message.clone());
        self.update_session_status(&session.id, status, Some(message))
    }

    /// Update session progress, preserving a terminal status.
    fn update_session_progress(
        &self,
        session_id: &SessionId,
        progress: IndexingProgress,
    ) -> Result<(), AppError> {
        let mut sessions = self.sessions.write().map_err(|_| AppError::PoisonedLock {
            lock: SESSIONS_LOCK,
        })?;
        if let Some(session) = sessions.get_mut(session_id) {
            if session.progress.status.is_terminal() {
                return Ok(());
            }
            session.progress = progress;
            let published = session.clone();
            self.bus.publish(&published, current_timestamp())?;
        }
        Ok(())
    }

    /// Update entire session, preserving a terminal status.
    ///
    /// The state that is published is the one the map now holds, not the argument: a
    /// caller that passes a stale clone cannot make the event stream disagree with
    /// `get_session`.
    fn update_session(
        &self,
        session_id: &SessionId,
        session: IndexingSession,
    ) -> Result<(), AppError> {
        let mut sessions = self.sessions.write().map_err(|_| AppError::PoisonedLock {
            lock: SESSIONS_LOCK,
        })?;
        if sessions
            .get(session_id)
            .is_some_and(|current| current.is_terminal())
        {
            return Ok(());
        }
        sessions.insert(session_id.clone(), session);
        if let Some(published) = sessions.get(session_id).cloned() {
            self.bus.publish(&published, current_timestamp())?;
        }
        Ok(())
    }

    /// Get the global thread pool (for external use if needed).
    #[allow(
        dead_code,
        reason = "shared-pool identity is inspected by tests and diagnostics"
    )]
    pub fn thread_pool(&self) -> &rayon::ThreadPool {
        self.thread_pool
    }

    /// Get manifest registry.
    #[allow(
        dead_code,
        reason = "registry is inspected by tests until project discovery consumes it"
    )]
    pub fn manifest_registry(&self) -> &ManifestRegistry {
        &self.manifest_registry
    }

    /// The frontend registry the run reads source files with.
    ///
    /// Exposed so a composition root can prove the instance it injected is the one the run
    /// uses, exactly as `manifest_registry` is.
    #[must_use]
    pub fn frontend_registry(&self) -> Arc<dyn FrontendRegistryPort> {
        Arc::clone(&self.frontends)
    }

    /// What pass 2 extracted for `session_id`, held by the run and never persisted.
    ///
    /// `Ok(None)` until a run completes: a cancelled or failed run publishes no snapshot,
    /// and its facts would describe an inventory that was never sealed. A poisoned map is
    /// the typed failure and not `Ok(None)`, for the same reason the session getter
    /// reports it (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5).
    pub fn extraction(&self, session_id: &SessionId) -> Result<Option<SourceExtraction>, AppError> {
        Ok(self
            .extractions
            .read()
            .map_err(|_| AppError::PoisonedLock {
                lock: EXTRACTIONS_LOCK,
            })?
            .get(session_id)
            .cloned())
    }
}

/// The indexing coordinator as the application's [`SessionCoordinator`] port.
///
/// The coordinator implements the port directly instead of the desktop host
/// wrapping it in a pass-through adapter: a second type whose every method forwards
/// one call adds an indirection with no behaviour, and the F6b-1 brief removed the
/// host's `CoordinatorAdapter` for exactly that reason. The only thing the port
/// shape changes is the error type, which is translated here with the message kept
/// verbatim so no behaviour or wording drifts.
impl SessionCoordinator for IndexingCoordinator {
    fn start_session(
        &self,
        workspace_id: WorkspaceId,
        config: IndexingConfig,
    ) -> Result<SessionId, PortError> {
        Self::start_session(self, workspace_id, config).map_err(port_error)
    }

    fn cancel_session(&self, session_id: &SessionId) -> Result<(), PortError> {
        Self::cancel_session(self, session_id).map_err(port_error)
    }

    fn retry_session(&self, session_id: &SessionId) -> Result<SessionId, PortError> {
        Self::retry_session(self, session_id).map_err(port_error)
    }

    fn get_session(&self, session_id: &SessionId) -> Result<Option<IndexingSession>, PortError> {
        Self::get_session(self, session_id).map_err(port_error)
    }

    fn list_sessions(&self) -> Result<Vec<IndexingSession>, PortError> {
        Self::list_sessions(self).map_err(port_error)
    }

    fn list_active_sessions(&self) -> Result<Vec<IndexingSession>, PortError> {
        Self::list_active_sessions(self).map_err(port_error)
    }

    fn watch_session(
        &self,
        session_id: &SessionId,
        from_sequence: u64,
    ) -> Result<Box<dyn SessionWatch>, WatchError> {
        self.bus.watch(session_id, from_sequence)
    }

    /// The streaming transport's entry point for starting the work a session was
    /// created for. It delegates to the coordinator's own method, so the host's
    /// background command and the transport run one engine and cannot drift apart.
    fn run_indexing(&self, session_id: &SessionId) -> Result<(), PortError> {
        Self::run_indexing(self, session_id).map_err(port_error)
    }

    /// Marks the session failed/terminal when the launcher's detached run fails or
    /// panics, translating the layer error into the port's error.
    fn fail_session(&self, session_id: &SessionId, error: String) -> Result<(), PortError> {
        Self::fail_session(self, session_id, error).map_err(port_error)
    }
}

/// Turn a layer error into the port's error, keeping its message verbatim.
fn port_error(error: AppError) -> PortError {
    PortError::new(error.to_string())
}

/// Poison tests for this file's three maps (issue #30, H4).
///
/// The module is declared in this file on purpose. A `std::sync::RwLock` is poisoned only
/// by a thread that panics while it holds the guard, so inducing the state needs the
/// guard, which needs the field. A `pub(crate)` accessor, or a `#[cfg(test)]` method on the
/// coordinator, would hand a test the one state a production path can only meet by
/// accident — and a lock rule satisfied by adding code instead of by fixing the
/// acquisition is not the rule. Here the fields are visible because they are declared
/// here, and no accessor is added for a test.
#[cfg(test)]
mod poison_tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use tempfile::TempDir;

    /// Poison `lock` by holding its guard in a thread that panics.
    fn poison<T>(lock: &Arc<RwLock<T>>) {
        let handle = Arc::clone(lock);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _guard = handle.write().expect("a fresh lock is not poisoned");
            panic!("a thread panicked while it held this lock");
        }))
        .is_err();
        assert!(
            panicked,
            "the guard must be alive when the thread panics, or nothing is poisoned"
        );
    }

    /// True when `result` reports exactly `expected` as the poisoned lock.
    fn reports_poison<T>(result: Result<T, AppError>, expected: &'static str) -> bool {
        matches!(result, Err(AppError::PoisonedLock { lock }) if lock == expected)
    }

    /// A minimal workspace the pipeline can read: one manifest and one source file.
    fn workspace() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().expect("a temp workspace");
        let root = temp_dir.path().to_path_buf();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"poison\"\nversion = \"0.1.0\"\nedition = \"2021\"",
        )
        .expect("a manifest");
        fs::create_dir_all(root.join("src")).expect("a source directory");
        fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("a source file");
        (temp_dir, root)
    }

    fn unrelated_session_id() -> SessionId {
        SessionId::from_string("sess-poison".to_string())
    }

    /// A poisoned session map is one typed failure on every entry point that reads it.
    #[test]
    fn test_a_poisoned_session_map_is_a_typed_failure() {
        let coordinator = IndexingCoordinator::new();
        let session_id = unrelated_session_id();
        poison(&coordinator.sessions);

        assert!(reports_poison(
            coordinator.get_session(&session_id),
            SESSIONS_LOCK
        ));
        assert!(reports_poison(coordinator.list_sessions(), SESSIONS_LOCK));
        assert!(reports_poison(
            coordinator.list_active_sessions(),
            SESSIONS_LOCK
        ));
        assert!(reports_poison(
            coordinator.cancel_session(&session_id),
            SESSIONS_LOCK
        ));
        assert!(reports_poison(
            coordinator.retry_session(&session_id),
            SESSIONS_LOCK
        ));
        assert!(reports_poison(
            coordinator.run_indexing(&session_id),
            SESSIONS_LOCK
        ));
        assert!(reports_poison(
            coordinator.remove_session(&session_id),
            SESSIONS_LOCK
        ));
        assert!(reports_poison(
            coordinator.update_session_status(&session_id, IndexingStatus::Discovering, None),
            SESSIONS_LOCK
        ));
        assert!(reports_poison(
            coordinator.update_session_progress(&session_id, IndexingProgress::default()),
            SESSIONS_LOCK
        ));
        assert!(reports_poison(
            coordinator.update_session(
                &session_id,
                IndexingSession::new(
                    session_id.clone(),
                    WorkspaceId::new("/fake/poison".to_string()),
                    IndexingConfig::default(),
                    Timestamp::from_millis(0),
                ),
            ),
            SESSIONS_LOCK
        ));
        assert!(reports_poison(
            coordinator.start_session(
                WorkspaceId::new("/fake/poison".to_string()),
                IndexingConfig::default()
            ),
            SESSIONS_LOCK
        ));
    }

    /// A poisoned token map is reported where it is read, including the start that
    /// registers a session and the remove that keeps the two maps in step.
    #[test]
    fn test_a_poisoned_token_map_is_a_typed_failure() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = workspace();
        let workspace_id = WorkspaceId::from_path(&root);
        let session_id = coordinator
            .start_session(workspace_id.clone(), IndexingConfig::default())
            .expect("a fresh coordinator starts a session");
        poison(&coordinator.tokens);

        assert!(reports_poison(
            coordinator.cancel_session(&session_id),
            TOKENS_LOCK
        ));
        assert!(reports_poison(
            coordinator.run_indexing(&session_id),
            TOKENS_LOCK
        ));
        assert!(reports_poison(
            coordinator.remove_session(&session_id),
            TOKENS_LOCK
        ));
        // A second workspace, so the one-active-session-per-workspace rule does not
        // refuse the start before the token map is reached.
        assert!(reports_poison(
            coordinator.start_session(
                WorkspaceId::new("/fake/other".to_string()),
                IndexingConfig::default()
            ),
            TOKENS_LOCK
        ));
    }

    /// A poisoned extraction map is reported by both of its entry points, and the one
    /// inside a run reports the run's own failure after the session reached its terminal
    /// state.
    #[test]
    fn test_a_poisoned_extraction_map_is_a_typed_failure() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = workspace();
        let session_id = coordinator
            .start_session(WorkspaceId::from_path(&root), IndexingConfig::default())
            .expect("a fresh coordinator starts a session");
        poison(&coordinator.extractions);

        assert!(reports_poison(
            coordinator.extraction(&session_id),
            EXTRACTIONS_LOCK
        ));
        assert!(reports_poison(
            coordinator.remove_session(&session_id),
            EXTRACTIONS_LOCK
        ));
    }

    /// The extraction write at the end of a run is a guarded site too: the run does its
    /// work, the session reaches its terminal state, and the failure that would have been
    /// a panic comes back as the typed value.
    #[test]
    fn test_a_run_reports_a_poisoned_extraction_map() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = workspace();
        let session_id = coordinator
            .start_session(WorkspaceId::from_path(&root), IndexingConfig::default())
            .expect("a fresh coordinator starts a session");
        poison(&coordinator.extractions);

        assert!(reports_poison(
            coordinator.run_indexing(&session_id),
            EXTRACTIONS_LOCK
        ));
        let session = coordinator
            .get_session(&session_id)
            .expect("the session map is not poisoned")
            .expect("the run registered the session");
        assert!(
            session.progress.status.is_terminal(),
            "the run ran to its end before the unreadable map was written"
        );
    }

    /// The healthy path still answers values rather than errors, so a conversion cannot
    /// pass this module by reporting a poison it does not have.
    #[test]
    fn test_a_healthy_coordinator_reports_no_poison() {
        let coordinator = IndexingCoordinator::new();
        let (_temp_dir, root) = workspace();
        let session_id = coordinator
            .start_session(WorkspaceId::from_path(&root), IndexingConfig::default())
            .expect("a fresh coordinator starts a session");

        assert!(
            coordinator
                .get_session(&session_id)
                .expect("readable")
                .is_some()
        );
        assert_eq!(coordinator.list_sessions().expect("readable").len(), 1);
        assert_eq!(
            coordinator.list_active_sessions().expect("readable").len(),
            1
        );
        assert!(
            coordinator
                .extraction(&session_id)
                .expect("readable")
                .is_none()
        );
    }
}
