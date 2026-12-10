//! The event vocabulary an indexing session speaks, and the pull-based watch
//! handle a watcher consumes it through.
//!
//! `docs/rfc/f0.2/STREAMING-PROTOCOL.md` §2 fixes the shape of one event: a
//! position, the instant it was produced, and exactly one payload. This module is
//! that envelope in Rust, and it is the *only* session event model in the
//! workspace: the streaming transport projects these values onto
//! `proto/architecture/v1/indexing.proto` and invents nothing of its own, which is
//! what keeps the concurrency contract (sequences, replay, lagged resync,
//! terminal retention) in the layers that own the state instead of in the wire
//! adapter.
//!
//! The four payloads are named for what they do to a watcher's state, not for
//! what they contain, because that is the rule the protocol states:
//!
//! | Payload | Effect on the watcher |
//! | --- | --- |
//! | [`SessionSnapshot`] | **replaces** the whole state |
//! | [`SessionDelta`] | **mutates** status, progress and the published snapshot id |
//! | [`WarningBatch`] | **mutates** the warning list by adding and removing |
//! | [`SessionTerminal`] | **ends** the stream; always the last payload |
//!
//! The vocabulary is synchronous and pull based on purpose. `architecture-application`
//! holds no runtime, so it cannot expose a `Stream`; it declares
//! [`SessionWatch::pull`], which blocks until the next event is available, and the
//! transport adapts that one method onto whatever its runtime needs. That is also
//! why the enum in [`WatchPoll::Finished`] carries *why* a stream ended: the
//! transport has to answer a different gRPC status for a lagged close
//! (`RESOURCE_EXHAUSTED`, §7) than for an orderly terminal end.
//!
//! Nothing here reads a clock, assigns a sequence or stores an event: those are
//! the bus's job (`architecture-infrastructure`), and the values below are what it
//! hands out.

use architecture_domain::{
    AnalysisWarning, IndexingProgress, IndexingSession, IndexingStatus, SessionId, SnapshotId,
    Timestamp, WarningCollection, WarningId,
};
use std::fmt;

/// A full capture of a session's state. **Replaces** the watcher's state.
///
/// It is idempotent by construction: it carries everything a watcher needs —
/// status, progress, the complete warning list, the published snapshot id and
/// whether the captured state is terminal — so applying it twice is applying it
/// once, and applying it after any number of deltas resets the watcher to the
/// server's truth (`STREAMING-PROTOCOL.md` §4).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    /// The session this state belongs to.
    pub session_id: SessionId,
    /// The session status at capture time.
    ///
    /// `progress` carries the same status, as the proto's two messages do; both
    /// are filled from the same value so a consumer may read either.
    pub status: IndexingStatus,
    /// Progress at capture time.
    pub progress: IndexingProgress,
    /// The complete warning list, ordered by warning identity.
    pub warnings: WarningCollection,
    /// The snapshot the run published; absent until one exists.
    pub snapshot_id: Option<SnapshotId>,
    /// Whether the captured state is terminal.
    ///
    /// A replay of a finished session sets this, so a reconnecting watcher learns
    /// that the stream ends here without having to infer it from a delta (§8).
    pub terminal: bool,
}

impl SessionSnapshot {
    /// Capture the full state of `session`.
    ///
    /// This is the one place the envelope's fields are read from a domain session,
    /// so the bus's live snapshot, its replay snapshot and the terminal snapshot
    /// cannot drift apart.
    pub fn capture(session: &IndexingSession) -> Self {
        Self {
            session_id: session.id.clone(),
            status: session.progress.status,
            progress: session.progress.clone(),
            warnings: session.warnings.clone(),
            snapshot_id: session.snapshot_id,
            terminal: session.is_terminal(),
        }
    }
}

/// An incremental change. **Mutates** what the snapshot established.
///
/// It never restates the whole warning list: warnings travel in
/// [`WarningBatch`], which is why this payload does not mention them.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionDelta {
    /// Present only when the status changed.
    pub status: Option<IndexingStatus>,
    /// The progress after the change.
    pub progress: IndexingProgress,
    /// Present only when a snapshot was just published.
    pub snapshot_id: Option<SnapshotId>,
}

/// Warnings to add and to drop. **Mutates** the warning list.
///
/// Warnings are produced per pipeline step rather than incrementally, so they are
/// batched into one payload instead of widening [`SessionDelta`] with two fields
/// (`STREAMING-PROTOCOL.md` §2, L30).
#[derive(Debug, Clone, PartialEq)]
pub struct WarningBatch {
    /// Warnings to add.
    pub added: Vec<AnalysisWarning>,
    /// Identities of the warnings to drop.
    pub removed: Vec<WarningId>,
}

/// The session became terminal. **Ends** the stream.
///
/// It is its own payload rather than a flag on a delta so a watcher can match on
/// the end of a session directly, and it is always the last payload a live
/// subscription receives (§2, §8).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionTerminal {
    /// The terminal status: completed, cancelled or failed.
    pub status: IndexingStatus,
    /// The snapshot the run published; absent for a cancelled or failed run.
    pub snapshot_id: Option<SnapshotId>,
}

impl SessionTerminal {
    /// Read the terminal payload out of `session`.
    pub fn of(session: &IndexingSession) -> Self {
        Self {
            status: session.progress.status,
            snapshot_id: session.snapshot_id,
        }
    }
}

/// The one payload an event carries.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEventPayload {
    /// Full state; replaces the watcher's state.
    Snapshot(SessionSnapshot),
    /// Incremental change; mutates status, progress and the published snapshot id.
    Delta(SessionDelta),
    /// Warnings to add and drop; mutates the warning list.
    Warnings(WarningBatch),
    /// The session became terminal; ends the stream.
    Terminal(SessionTerminal),
}

impl SessionEventPayload {
    /// Whether this payload ends the stream.
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Terminal(_))
    }
}

/// One sequenced event.
///
/// `sequence` is the sole ordering fact: it is 1-based, strictly increasing and
/// gap-free within a session, and `0` is reserved for "no sequence" in requests so
/// it never appears here (§3). `emitted_at` is the server instant and is
/// informative only — the domain holds no clock, so the boundary reads it once per
/// event and passes it in.
///
/// The payload structs deliberately carry no sequence of their own: the wire
/// projection fills each proto payload's `sequence` from this field, so the two
/// can never disagree.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionEvent {
    /// 1-based position in the session's stream.
    pub sequence: u64,
    /// The instant the event was produced, read at the boundary.
    pub emitted_at: Timestamp,
    /// Exactly one payload.
    pub payload: SessionEventPayload,
}

impl SessionEvent {
    /// Build one event. The caller assigns the sequence while it holds the state
    /// lock, which is what makes the sequence and the state it describes
    /// consistent by construction (§3 rule 5).
    pub fn new(sequence: u64, emitted_at: Timestamp, payload: SessionEventPayload) -> Self {
        Self {
            sequence,
            emitted_at,
            payload,
        }
    }
}

/// Why a watch ended.
///
/// The distinction is not cosmetic: an orderly end is a normal end of stream,
/// while a lagged close is `RESOURCE_EXHAUSTED` on the wire (§7), and the
/// transport cannot infer which one it was from a stream that has simply stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchEnd {
    /// The terminal payload was delivered; the session produces nothing more.
    Terminal,
    /// The watcher did not drain its queue even after the resync snapshot, so the
    /// watch was closed. The transport reports `RESOURCE_EXHAUSTED`.
    Lagged,
}

/// One result of [`SessionWatch::pull`].
///
/// The event is held inline rather than boxed on purpose: a poll is a transient
/// return value that is never stored in bulk, and an allocation per published event
/// is a cost on the pipeline's hot path for no gain.
#[allow(
    clippy::large_enum_variant,
    reason = "a poll is returned by value and never stored in bulk; boxing would allocate per event"
)]
#[derive(Debug, Clone, PartialEq)]
pub enum WatchPoll {
    /// The next event of the session.
    Event(SessionEvent),
    /// The stream is over; `Finished` is returned at most once per watch and never
    /// before the queued events are drained.
    Finished(WatchEnd),
    /// The bus that holds this session could not be read: a thread panicked while it
    /// held the state's lock, so the state may be half-written and a pull has nothing
    /// it can safely report.
    ///
    /// This is a failure and not an end of stream: reporting it as
    /// `Finished(WatchEnd::Terminal)` would tell a watcher the session ended, and
    /// reporting an empty queue would tell it there is nothing to see. A poisoned
    /// store is neither (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5), so the transport
    /// answers `INTERNAL`.
    Poisoned {
        /// The name of the lock that was poisoned. It is local detail — for the log,
        /// never for the client — and it is a constant, not client data.
        lock: &'static str,
    },
}

/// A watch on one session: a blocking pull, and nothing else.
///
/// The handle is the application's whole concurrency contract with a watcher. It
/// is `Send` because the transport owns it from its own task, and it is not
/// `Sync`: pulling is exclusive, so one watcher cannot be driven from two threads.
///
/// Dropping it **removes the subscription and nothing else**. It must never fire
/// the session's cancellation token, change the session's status or stop the
/// indexing work — only the cancel use case does that (§9).
pub trait SessionWatch: Send {
    /// Block until the next event of this session is available and return it.
    ///
    /// Returns [`WatchPoll::Finished`] once the stream is over: after the terminal
    /// payload was delivered, or because the watcher lagged (§7). The queue is
    /// always drained first, so an event is never dropped in favour of the end of
    /// the stream.
    ///
    /// A bus whose state lock is poisoned is reported as [`WatchPoll::Poisoned`] and
    /// never as an end of stream: the session may be intact, and a failure to read it
    /// must not look like an orderly close.
    fn pull(&mut self) -> WatchPoll;
}

/// Why a watch could not be opened.
///
/// These are the conditions `WatchIndexingSession` reports before it sends any
/// message (`STREAMING-PROTOCOL.md` §6 and §11), so this type carries enough for the
/// transport to choose the status without inspecting a message string: `NOT_FOUND` for
/// an unknown session, `INVALID_ARGUMENT` for a `from_sequence` the session cannot
/// satisfy, and `INTERNAL` for a state behind a poisoned lock — which is neither of the
/// other two, because the session may exist and still be unreadable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchError {
    /// No session with this id exists.
    SessionNotFound {
        /// The id that was asked for.
        session_id: SessionId,
    },
    /// `from_sequence` is beyond `last + 1`, so it cannot be served without
    /// inventing state.
    SequenceOutOfRange {
        /// The requested position.
        requested: u64,
        /// The newest sequence the session has assigned.
        last_sequence: u64,
    },
    /// The state a watch would read is behind a poisoned lock, so the session exists
    /// but cannot be served.
    ///
    /// It is its own condition and not [`Self::SessionNotFound`]: the session is not
    /// absent, the store that holds it is unusable, and
    /// `docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5 forbids reporting a poisoned store as
    /// `NOT_FOUND`. The transport answers `INTERNAL`.
    Poisoned {
        /// The name of the lock that was poisoned. Local detail, never sent to a
        /// client.
        lock: &'static str,
    },
}

impl fmt::Display for WatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SessionNotFound { session_id } => {
                write!(formatter, "indexing session not found: {}", session_id.0)
            }
            Self::SequenceOutOfRange {
                requested,
                last_sequence,
            } => write!(
                formatter,
                "from_sequence {requested} is beyond the session's last sequence {last_sequence}"
            ),
            Self::Poisoned { lock } => {
                write!(
                    formatter,
                    "indexing session state unavailable: {lock} is poisoned"
                )
            }
        }
    }
}

impl std::error::Error for WatchError {}
