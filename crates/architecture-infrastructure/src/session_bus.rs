//! The per-session event bus: sequencing, replay and fan-out.
//!
//! `docs/rfc/f0.2/STREAMING-PROTOCOL.md` is the specification this module
//! implements, invariant by invariant. The bus is the state that makes
//! `WatchIndexingSession` possible without a transport: it owns the sequence
//! counter, the replay ring, the subscriber registry and the terminal record, and
//! it hands out [`SessionWatch`] handles whose only operation is a blocking pull.
//!
//! ## Why the state lives here and not in the transport
//!
//! The protocol's hard part is concurrency, not serialisation. Four rules cannot
//! be honoured by an adapter that reads the coordinator's map and then subscribes:
//!
//! 1. **Snapshot and registration are one critical section** (§5). Reading the
//!    state and registering the subscriber under *separate* locks leaves a window
//!    in which a published event is invisible to the new watcher. Here both happen
//!    while one lock is held, and the ring buffer is deliberately *not* used to
//!    paper over the window — it exists only for reconnect replay.
//! 2. **Sequence assignment and the state it describes are consistent by
//!    construction** (§3 rule 5). The counter and the state sit under the same
//!    lock, so an event's sequence and payload cannot disagree.
//! 3. **A slow watcher cannot block the pipeline** (§7). Delivery into a
//!    subscriber's bounded queue is a push, never a wait: the publish path only
//!    ever locks, pushes and notifies.
//! 4. **The terminal record is retained while the session lives** (§8), including
//!    the ring, so a late watcher replays the end instead of reopening the session.
//!
//! ## Lock discipline
//!
//! There is exactly one lock, [`BusInner::state`], and one lock *order*: the
//! coordinator takes its own session lock first and the bus lock second, and the
//! bus never calls back into the coordinator. So the two can never deadlock, and a
//! watcher that is waiting for the next event holds no lock at all — it waits on
//! [`BusInner::published`], which releases the mutex while waiting.
//!
//! One `Condvar` serves every session. A waiter can therefore wake for another
//! session's event and find nothing to pull; the pull loop re-checks its own
//! subscriber queue and waits again, so a spurious wake-up costs one lock
//! acquisition and never a delivered event.
//!
//! ## Poisoning
//!
//! A mutex is poisoned when a thread panicked while it held the guard, and the state
//! behind it may be half-written. The bus therefore never unwraps an acquisition and
//! never recovers the inner value: all seven of them — `register`, `publish`, `watch`,
//! `remove`, `subscriber_count`, `pull` and the `Condvar` reacquisition inside `pull`
//! — report [`AppError::PoisonedLock`] or its port-boundary counterparts
//! ([`WatchError::Poisoned`], [`WatchPoll::Poisoned`]) instead of panicking, which is
//! typed at the boundary and `INTERNAL` on the wire
//! (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5). The one decided exception is
//! [`Drop` for `SessionWatchHandle`](SessionWatchHandle): it cannot return an error
//! and it runs during unwinding, so it skips the removal and says so rather than
//! panicking while a panic is already in flight.
//!
//! `scripts/check-locks.py` is that rule's gate: it finds an acquisition whose result
//! is unwrapped even when the acquisition and the unwrap sit on different lines, and
//! it finds a `Condvar` wait on a mutex that can be poisoned — the two shapes a
//! `grep 'lock().unwrap()'` cannot see.
//!
//! ## Two bounds that meet
//!
//! The replay ring holds 256 events (§6) and a subscriber's queue holds 128 (§7).
//! A watch that replays a full ring therefore queues up to 257 events *at
//! subscription time*: replay is bounded by the ring and is the client's
//! resynchronisation path, while the 128 limit governs live delivery from the
//! moment the watch is open. Capping the replay at 128 would have to drop events
//! the caller explicitly asked for, which is the one thing the protocol forbids, so
//! the ring bound wins for the opening queue and this is recorded rather than
//! hidden (log entry L33).

use architecture_application::session_event::{
    SessionDelta, SessionEvent, SessionEventPayload, SessionSnapshot, SessionTerminal,
    SessionWatch, WarningBatch, WatchEnd, WatchError, WatchPoll,
};
use architecture_domain::{
    AnalysisWarning, IndexingSession, SessionId, Timestamp, WarningCollection, WarningId,
};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use crate::error::AppError;

/// The number of events a session retains for replay (§6): sequences
/// `[max(1, last - 255), last]`.
pub const REPLAY_CAPACITY: usize = 256;

/// The number of undelivered events one subscriber may hold (§7).
pub const SUBSCRIBER_CAPACITY: usize = 128;

/// The name every typed poison failure reports for the bus's one lock.
///
/// A static name, not a path and not a value: it identifies the lock in a log and it
/// is the same string the IPC projection prints. It is what the transport keeps out
/// of the wire, because a client is told the failure is internal and not which
/// structure failed.
const BUS_LOCK: &str = "session bus state";

/// The event bus every indexing session publishes into.
///
/// Cloning is cheap and shares the same bus: the coordinator owns one handle and
/// every watch it returns shares the state behind it.
#[derive(Clone)]
pub struct SessionBus {
    inner: Arc<BusInner>,
}

impl Default for SessionBus {
    fn default() -> Self {
        Self::new()
    }
}

struct BusInner {
    state: Mutex<BusState>,
    /// Signalled whenever an event is published or a subscriber is closed.
    published: Condvar,
}

impl BusInner {
    /// Acquire the bus's one lock, reporting a poisoned mutex as a typed failure.
    ///
    /// Poisoning means a thread panicked while it held the guard, so the state may be
    /// half-written; recovering it with `into_inner()` would be continuing on that
    /// half-written state, which is the one thing this module refuses to do
    /// (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5). Every caller propagates instead.
    fn lock(&self) -> Result<MutexGuard<'_, BusState>, AppError> {
        self.state
            .lock()
            .map_err(|_| AppError::PoisonedLock { lock: BUS_LOCK })
    }
}

#[derive(Default)]
struct BusState {
    sessions: HashMap<SessionId, SessionRecord>,
}

/// One session's sequenced event history.
struct SessionRecord {
    /// The newest assigned sequence. A registered session starts at 1 — its
    /// creation snapshot — so a live session's `last` is never 0 and no snapshot
    /// ever carries the reserved value (§3 rule 3).
    sequence: u64,
    /// The state the newest event describes, and the base every snapshot is read
    /// from.
    snapshot: SessionSnapshot,
    /// The instant the newest event was produced, reused by a snapshot that is
    /// delivered outside the publish path (an opening snapshot or a resync).
    emitted_at: Timestamp,
    /// The last [`REPLAY_CAPACITY`] events, oldest first.
    ring: VecDeque<SessionEvent>,
    /// The attached watches, in registration order.
    subscribers: Vec<Subscriber>,
    /// Source of subscriber identities, unique within the session.
    next_subscriber: u64,
    /// Whether the terminal payload has been published. Once it has, nothing else
    /// is published for this session (§8).
    terminal: bool,
}

/// One attached watch's undelivered events.
struct Subscriber {
    /// Identity of the watch that owns this queue.
    id: u64,
    /// Undelivered events, oldest first.
    queue: VecDeque<SessionEvent>,
    /// Set once a resync snapshot was pushed after an overflow. It is cleared when
    /// the queue drains, so a watcher that catches up gets a fresh resync budget
    /// instead of being closed for a past overflow (§7).
    lagged: bool,
    /// Set once the stream is over for this watch: the terminal payload was
    /// published, or the watch lagged out. The queued events still drain first.
    closed: Option<WatchEnd>,
}

impl SessionRecord {
    /// The snapshot event of the record's current state, labelled with the current
    /// sequence.
    ///
    /// The sequence on a snapshot is the position it represents, never a fresh one
    /// (§2), so this allocates nothing from the counter.
    fn snapshot_event(&self) -> SessionEvent {
        SessionEvent::new(
            self.sequence,
            self.emitted_at,
            SessionEventPayload::Snapshot(self.snapshot.clone()),
        )
    }

    /// Append one event to the ring and deliver it to every live subscriber.
    ///
    /// Sequences are assigned by the caller, so the order of this method's calls is
    /// the order of the sequences.
    fn append(&mut self, event: SessionEvent) {
        self.emitted_at = event.emitted_at;
        self.ring.push_back(event.clone());
        while self.ring.len() > REPLAY_CAPACITY {
            self.ring.pop_front();
        }

        let terminal = event.payload.is_terminal();
        if terminal {
            self.terminal = true;
        }

        // A resync snapshot describes the *newest* state, which is the event just
        // appended, so it is built after the ring update. It is only built when
        // some subscriber is actually full and still allowed a resync.
        let resync = self
            .subscribers
            .iter()
            .any(|subscriber| {
                subscriber.closed.is_none()
                    && !subscriber.lagged
                    && subscriber.queue.len() >= SUBSCRIBER_CAPACITY
            })
            .then(|| self.snapshot_event());

        for subscriber in &mut self.subscribers {
            if subscriber.closed.is_some() {
                continue;
            }
            if terminal {
                // The terminal payload is never dropped: it is the last thing a
                // watcher receives and the only way it learns the session ended. A
                // full queue is displaced to make room for it, because there is no
                // later event that could carry the news.
                if subscriber.queue.len() >= SUBSCRIBER_CAPACITY {
                    subscriber.queue.clear();
                }
                subscriber.queue.push_back(event.clone());
                subscriber.closed = Some(WatchEnd::Terminal);
            } else if subscriber.queue.len() < SUBSCRIBER_CAPACITY {
                subscriber.queue.push_back(event.clone());
            } else if !subscriber.lagged {
                // Overflow: the deltas are dropped for this subscriber only, and one
                // resync snapshot replaces them. The queue is cleared because the
                // snapshot is the complete state — keeping the undelivered deltas
                // would deliver a state that the snapshot has already superseded.
                subscriber.lagged = true;
                subscriber.queue.clear();
                if let Some(resync) = &resync {
                    subscriber.queue.push_back(resync.clone());
                }
            } else {
                // Still not drained after the resync: the watch ends. What is
                // already queued — the resync snapshot — is kept, so the watcher
                // does receive the one resync §7 promises before it is closed.
                subscriber.closed = Some(WatchEnd::Lagged);
            }
        }
    }
}

impl SessionBus {
    /// Build an empty bus.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(BusInner {
                state: Mutex::new(BusState::default()),
                published: Condvar::new(),
            }),
        }
    }

    /// Start recording a session and publish its creation snapshot.
    ///
    /// Registration is itself the session's first event, so `last` starts at 1
    /// rather than 0 and no snapshot can ever carry the reserved sequence 0
    /// (§3 rule 3). A watch opened before the run publishes anything is therefore
    /// complete: it has the full pending state and a position to reconnect from.
    ///
    /// Called by the coordinator when it creates a session; a session that was
    /// never registered has no events and cannot be watched.
    ///
    /// The only failure is [`AppError::PoisonedLock`]: another thread panicked while
    /// it held the bus lock, so this registration is refused rather than applied to
    /// state nobody can trust.
    pub fn register(
        &self,
        session: &IndexingSession,
        emitted_at: Timestamp,
    ) -> Result<(), AppError> {
        let mut state = self.inner.lock()?;
        let snapshot = SessionSnapshot::capture(session);
        let mut record = SessionRecord {
            sequence: 1,
            snapshot: snapshot.clone(),
            emitted_at,
            ring: VecDeque::new(),
            subscribers: Vec::new(),
            next_subscriber: 0,
            terminal: false,
        };
        record.append(SessionEvent::new(
            1,
            emitted_at,
            SessionEventPayload::Snapshot(snapshot),
        ));
        state.sessions.insert(session.id.clone(), record);
        drop(state);
        self.inner.published.notify_all();
        Ok(())
    }

    /// Publish the state `session` currently holds.
    ///
    /// The bus diffs it against the state its newest event describes and emits only
    /// what changed: a [`WarningBatch`] for warnings added or removed, a
    /// [`SessionDelta`] for status, progress or a newly published snapshot id, and
    /// a [`SessionTerminal`] for the transition into a terminal status. Nothing is
    /// emitted for a call that changed nothing, so sequences stay gap-free by
    /// construction rather than by the coordinator's discipline (§3 rule 2).
    ///
    /// A terminal payload is the last event published for the session; later calls
    /// are ignored, which is what "the terminal record is retained, not reopened"
    /// means in practice (§8).
    ///
    /// Publishing never waits for a subscriber: a full queue is handled by the
    /// lagged path, never by blocking the caller (§7).
    ///
    /// The only failure is [`AppError::PoisonedLock`], and it is reported before any
    /// event is assigned: a poisoned bus takes no sequence and delivers nothing.
    pub fn publish(
        &self,
        session: &IndexingSession,
        emitted_at: Timestamp,
    ) -> Result<(), AppError> {
        let mut state = self.inner.lock()?;
        let Some(record) = state.sessions.get_mut(&session.id) else {
            // A session that was never registered has no stream to publish into.
            // Registration is the coordinator's job (`register`), so this is a
            // caller defect, not a recoverable condition; the mutation itself has
            // already happened in the coordinator's own map.
            debug_assert!(
                false,
                "publish for an unregistered session: {}",
                session.id.0
            );
            return Ok(());
        };
        if record.terminal {
            return Ok(());
        }

        let next = SessionSnapshot::capture(session);
        let mut payloads: Vec<SessionEventPayload> = Vec::new();

        let (added, removed) = warning_diff(&record.snapshot.warnings, &next.warnings);
        if !added.is_empty() || !removed.is_empty() {
            payloads.push(SessionEventPayload::Warnings(WarningBatch {
                added,
                removed,
            }));
        }

        let status_changed = next.status != record.snapshot.status;
        let snapshot_changed = next.snapshot_id != record.snapshot.snapshot_id;
        let progress_changed = next.progress != record.snapshot.progress;
        let becomes_terminal = next.terminal && !record.snapshot.terminal;
        if status_changed || snapshot_changed || progress_changed || becomes_terminal {
            payloads.push(SessionEventPayload::Delta(SessionDelta {
                status: status_changed.then_some(next.status),
                progress: next.progress.clone(),
                snapshot_id: if snapshot_changed {
                    next.snapshot_id
                } else {
                    None
                },
            }));
        }
        if becomes_terminal {
            // The terminal payload carries the lifecycle end; the delta above still
            // carries the final progress, so a live watcher and a watcher that
            // reconnects afterwards end up with the same state.
            payloads.push(SessionEventPayload::Terminal(SessionTerminal::of(session)));
        }

        // The state is advanced before the events are delivered: a resync snapshot
        // built during delivery must describe the newest state, not the previous
        // one.
        record.snapshot = next;
        for payload in payloads {
            let sequence = record.sequence + 1;
            record.sequence = sequence;
            record.append(SessionEvent::new(sequence, emitted_at, payload));
        }

        drop(state);
        self.inner.published.notify_all();
        Ok(())
    }

    /// Open a watch on one session, replaying from `from_sequence`.
    ///
    /// The whole of it — reading the state, labelling the snapshot, validating the
    /// request and registering the subscriber — happens while the one lock is held,
    /// which is the atomicity §5 requires: an event published afterwards has a
    /// sequence of at least `snapshot + 1` and finds the subscriber, and an event
    /// published earlier is already part of the state.
    ///
    /// Replay follows §6 exactly:
    ///
    /// | `from_sequence` | Opening queue |
    /// | --- | --- |
    /// | `0` | the current snapshot only |
    /// | inside the ring, contiguous | a base snapshot, then every retained event from `from_sequence` |
    /// | inside the range but past the ring | the current snapshot only |
    /// | `last + 1` | nothing: attach, no snapshot, no replay |
    /// | above `last + 1` | [`WatchError::SequenceOutOfRange`] |
    ///
    /// The base snapshot of a contiguous replay is labelled `from_sequence - 1` (or
    /// 1 when that would be 0, in which case replay starts at 2): it is the position
    /// the following events resume from, so a subscriber never sees a sequence twice
    /// and never sees a hole. A request that the ring cannot serve is answered with
    /// the current snapshot at the newest sequence instead, because a base below the
    /// retained window could not be continued without a hole. Because a delta carries the complete progress value and a warning batch
    /// is relative, replaying the contiguous suffix over any base ends at the state
    /// the newest event describes.
    ///
    /// A poisoned bus is [`WatchError::Poisoned`] and not
    /// [`WatchError::SessionNotFound`]: the session may well exist, and a lock nobody
    /// can acquire is not evidence of an absent session
    /// (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5).
    pub fn watch(
        &self,
        session_id: &SessionId,
        from_sequence: u64,
    ) -> Result<Box<dyn SessionWatch>, WatchError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| WatchError::Poisoned { lock: BUS_LOCK })?;
        let Some(record) = state.sessions.get_mut(session_id) else {
            return Err(WatchError::SessionNotFound {
                session_id: session_id.clone(),
            });
        };

        let last = record.sequence;
        if from_sequence > last + 1 {
            return Err(WatchError::SequenceOutOfRange {
                requested: from_sequence,
                last_sequence: last,
            });
        }

        let mut queue = VecDeque::new();
        if from_sequence <= last {
            // The oldest position the ring can still serve. A request below it is
            // inside the session's range but past the buffer, so it gets the current
            // state as a fresh base instead of a base the client could not continue
            // from without a hole.
            let oldest_retained = record.ring.front().map_or(last + 1, |event| event.sequence);
            let contiguous = from_sequence > 0 && from_sequence >= oldest_retained;
            let base = if contiguous {
                // The position the following events resume from, never 0.
                from_sequence.saturating_sub(1).max(1)
            } else {
                last
            };
            queue.push_back(SessionEvent::new(
                base,
                record.emitted_at,
                SessionEventPayload::Snapshot(record.snapshot.clone()),
            ));
            if contiguous {
                for event in &record.ring {
                    if event.sequence >= from_sequence && event.sequence > base {
                        queue.push_back(event.clone());
                    }
                }
            }
        }

        let subscriber_id = record.next_subscriber;
        record.next_subscriber += 1;
        let closed = record.terminal.then_some(WatchEnd::Terminal);
        record.subscribers.push(Subscriber {
            id: subscriber_id,
            queue,
            lagged: false,
            closed,
        });

        Ok(Box::new(SessionWatchHandle {
            inner: Arc::clone(&self.inner),
            session_id: session_id.clone(),
            subscriber_id,
        }))
    }

    /// Forget a session's record, ending every watch on it.
    ///
    /// Called when the coordinator removes a session. It does not touch the
    /// cancellation token or the session status: removing the record is bookkeeping,
    /// not cancellation (§9).
    ///
    /// The only failure is [`AppError::PoisonedLock`]: the removal did not happen, and
    /// reporting `false` instead would claim the session was already gone.
    pub fn remove(&self, session_id: &SessionId) -> Result<bool, AppError> {
        let mut state = self.inner.lock()?;
        let removed = state.sessions.remove(session_id).is_some();
        drop(state);
        self.inner.published.notify_all();
        Ok(removed)
    }

    /// How many watches are attached to one session.
    ///
    /// Diagnostics, and the observable behind "dropping a watch removes the
    /// subscriber": a transport can log it, and the tests read it instead of
    /// inspecting the record.
    ///
    /// A poisoned bus is an error and not `0`: zero is the answer "nobody is watching
    /// this session", which is exactly the claim a poisoned store cannot support
    /// (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5).
    pub fn subscriber_count(&self, session_id: &SessionId) -> Result<usize, AppError> {
        let state = self.inner.lock()?;
        Ok(state
            .sessions
            .get(session_id)
            .map_or(0, |record| record.subscribers.len()))
    }
}

/// The warnings `old` does not have and the ones `new` dropped.
///
/// Identity is the warning's own [`WarningId`], which is content derived, so a
/// re-reported warning is the same warning and not an addition (§2: a delta never
/// restates the whole list).
fn warning_diff(
    old: &WarningCollection,
    new: &WarningCollection,
) -> (Vec<AnalysisWarning>, Vec<WarningId>) {
    let added = new
        .iter()
        .filter(|candidate| !old.iter().any(|existing| existing.id == candidate.id))
        .cloned()
        .collect();
    let removed = old
        .iter()
        .filter(|existing| !new.iter().any(|candidate| candidate.id == existing.id))
        .map(|existing| existing.id.clone())
        .collect();
    (added, removed)
}

/// One attached watcher.
///
/// It holds no queue of its own: the events live in the session record, because
/// the producer must reach them without knowing which threads are watching.
struct SessionWatchHandle {
    inner: Arc<BusInner>,
    session_id: SessionId,
    subscriber_id: u64,
}

impl SessionWatch for SessionWatchHandle {
    fn pull(&mut self) -> WatchPoll {
        // Both acquisitions of the bus's one lock report a poison: the acquisition
        // below, and the `Condvar` wait that reacquires it on every wake-up. Neither
        // can fall back to a panic, because the caller of `pull` is the transport's
        // blocking task and a panic there is a poisoned lock nobody hears about.
        let mut state = match self.inner.lock() {
            Ok(state) => state,
            Err(_) => return WatchPoll::Poisoned { lock: BUS_LOCK },
        };
        loop {
            match next_poll(&mut state, &self.session_id, self.subscriber_id) {
                NextPoll::Poll(poll) => return poll,
                NextPoll::Gone => return WatchPoll::Finished(WatchEnd::Terminal),
                NextPoll::Wait => match self.inner.published.wait(state) {
                    Ok(guard) => state = guard,
                    Err(_) => return WatchPoll::Poisoned { lock: BUS_LOCK },
                },
            }
        }
    }
}

/// What a pull found, before the decision to wait is made.
#[allow(
    clippy::large_enum_variant,
    reason = "a transient decision value, moved straight back to the caller; boxing it would allocate per event"
)]
enum NextPoll {
    /// Something to hand back: an event or the end of the stream.
    Poll(WatchPoll),
    /// Nothing queued and the stream is still open.
    Wait,
    /// The session record or the subscriber no longer exists, so the stream is
    /// over; the watch cannot be reopened.
    Gone,
}

fn next_poll(state: &mut BusState, session_id: &SessionId, subscriber_id: u64) -> NextPoll {
    let Some(record) = state.sessions.get_mut(session_id) else {
        return NextPoll::Gone;
    };
    let Some(index) = record
        .subscribers
        .iter()
        .position(|subscriber| subscriber.id == subscriber_id)
    else {
        return NextPoll::Gone;
    };

    let subscriber = &mut record.subscribers[index];
    if let Some(event) = subscriber.queue.pop_front() {
        if subscriber.queue.is_empty() {
            // Drained: a later overflow earns a fresh resync instead of closing a
            // stream that has caught up.
            subscriber.lagged = false;
        }
        return NextPoll::Poll(WatchPoll::Event(event));
    }
    let closed = subscriber.closed;
    if let Some(end) = closed {
        record.subscribers.remove(index);
        return NextPoll::Poll(WatchPoll::Finished(end));
    }

    NextPoll::Wait
}

impl Drop for SessionWatchHandle {
    fn drop(&mut self) {
        // Dropping a watch removes the subscription and nothing else: no
        // cancellation token is fired, no status changes and the run continues
        // (§9).
        //
        // A poisoned lock is the one decided non-panicking path in this module. `Drop`
        // cannot report a failure and it runs while a panic may already be unwinding,
        // so panicking here would abort the process instead of reporting anything. The
        // removal is skipped and the record keeps a subscriber that can never be
        // polled again, which is the lesser defect: the alternative is a second panic
        // on top of the first. `scripts/check-locks.py` allows this shape because the
        // acquisition's result is matched, not unwrapped.
        let Ok(mut state) = self.inner.lock() else {
            return;
        };
        if let Some(record) = state.sessions.get_mut(&self.session_id) {
            record
                .subscribers
                .retain(|subscriber| subscriber.id != self.subscriber_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use architecture_domain::{
        IndexingConfig, IndexingStatus, Severity, SnapshotId, WarningCode, WorkspaceId,
    };

    fn ts(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn session(id: &str) -> IndexingSession {
        IndexingSession::new(
            SessionId::from_string(id.to_string()),
            WorkspaceId::new("/workspace".to_string()),
            IndexingConfig::default(),
            ts(0),
        )
    }

    /// A registered session: the bus already holds its creation snapshot.
    fn registered(id: &str) -> (SessionBus, IndexingSession) {
        let bus = SessionBus::new();
        let session = session(id);
        bus.register(&session, ts(0)).unwrap();
        (bus, session)
    }

    fn warning(id: &str) -> AnalysisWarning {
        AnalysisWarning::new(
            WarningId(id.to_string()),
            WarningCode::FileUnreadable,
            Severity::Warning,
            WorkspaceId::new("/workspace".to_string()),
            "subject".to_string(),
            "message".to_string(),
        )
    }

    fn pull_one(watch: &mut dyn SessionWatch) -> SessionEvent {
        match watch.pull() {
            WatchPoll::Event(event) => event,
            other => panic!("expected an event, got {other:?}"),
        }
    }

    fn pull_events(watch: &mut dyn SessionWatch, count: usize) -> Vec<SessionEvent> {
        (0..count).map(|_| pull_one(watch)).collect()
    }

    fn drain(watch: &mut dyn SessionWatch) -> (Vec<SessionEvent>, WatchEnd) {
        let mut events = Vec::new();
        loop {
            match watch.pull() {
                WatchPoll::Event(event) => events.push(event),
                WatchPoll::Finished(end) => return (events, end),
                WatchPoll::Poisoned { lock } => {
                    panic!("this bus is not poisoned, but {lock} was reported")
                }
            }
        }
    }

    /// The typed rejection a watch reports; `Box<dyn SessionWatch>` has no `Debug`,
    /// so `unwrap_err` cannot be used on the result.
    fn watch_error(bus: &SessionBus, session_id: &SessionId, from_sequence: u64) -> WatchError {
        match bus.watch(session_id, from_sequence) {
            Ok(_) => panic!("expected the watch at {from_sequence} to be rejected"),
            Err(error) => error,
        }
    }

    fn sequences(events: &[SessionEvent]) -> Vec<u64> {
        events.iter().map(|event| event.sequence).collect()
    }

    fn is_snapshot(event: &SessionEvent) -> bool {
        matches!(event.payload, SessionEventPayload::Snapshot(_))
    }

    /// §3 rules 1 and 2, and rule 3 by the absence of 0: sequences start at 1,
    /// strictly increase and have no gap, and a publish that changes nothing
    /// consumes none.
    #[test]
    fn test_sequences_start_at_one_and_increase_gap_free() {
        let (bus, mut session) = registered("sess-sequences");

        // A watch opened at position 1 gets the creation snapshot as its base.
        let mut watch = bus.watch(&session.id, 1).unwrap();
        assert_eq!(pull_one(&mut *watch).sequence, 1);

        for processed in 1..=3 {
            session.progress.processed_files = processed;
            bus.publish(&session, ts(processed as u64)).unwrap();
        }
        let deltas = pull_events(&mut *watch, 3);
        assert_eq!(sequences(&deltas), vec![2, 3, 4]);
        for pair in deltas.windows(2) {
            assert_eq!(
                pair[1].sequence,
                pair[0].sequence + 1,
                "a gap in the sequence would break every reconnect rule"
            );
        }

        // A publish that changes nothing is not an event, so it takes no sequence:
        // gap-freeness is a property of the bus, not of the caller's discipline.
        bus.publish(&session, ts(99)).unwrap();
        let mut current = bus.watch(&session.id, 0).unwrap();
        assert_eq!(pull_one(&mut *current).sequence, 4);
    }

    /// §2 and §4: the four payloads, and what each does to a watcher's state.
    #[test]
    fn test_the_opening_snapshot_replaces_and_deltas_mutate() {
        let (bus, mut session) = registered("sess-payloads");
        let mut watch = bus.watch(&session.id, 0).unwrap();

        let snapshot = pull_one(&mut *watch);
        match &snapshot.payload {
            SessionEventPayload::Snapshot(state) => {
                assert_eq!(state.session_id, session.id);
                assert_eq!(state.status, IndexingStatus::Pending);
                assert_eq!(state.progress, session.progress);
                assert_eq!(state.warnings, session.warnings);
                assert_eq!(state.snapshot_id, None);
                assert!(!state.terminal, "a fresh session is not terminal");
            }
            other => panic!("a watch must open with a snapshot, got {other:?}"),
        }

        // A status change is a delta that carries the status, never a snapshot.
        session.progress.status = IndexingStatus::Hashing;
        session.progress.message = Some("Reading and hashing files".into());
        bus.publish(&session, ts(1)).unwrap();
        let delta = pull_one(&mut *watch);
        match &delta.payload {
            SessionEventPayload::Delta(delta) => {
                assert_eq!(delta.status, Some(IndexingStatus::Hashing));
                assert_eq!(delta.progress, session.progress);
                assert_eq!(delta.snapshot_id, None);
            }
            other => panic!("a status change must be a delta, got {other:?}"),
        }

        // A new warning is a batch that mutates the list, not a restatement of it.
        session.add_warning(warning("w-1"));
        bus.publish(&session, ts(2)).unwrap();
        let batch = pull_one(&mut *watch);
        match &batch.payload {
            SessionEventPayload::Warnings(warnings) => {
                assert_eq!(warnings.added.len(), 1);
                assert_eq!(warnings.added[0].id.0, "w-1");
                assert!(warnings.removed.is_empty());
            }
            other => panic!("a warning must arrive as a batch, got {other:?}"),
        }

        // The warning count it moved is a progress change, so a delta follows the
        // batch instead of the batch restating the whole list.
        session.progress.warning_count = session.warnings.len();
        bus.publish(&session, ts(3)).unwrap();
        let follow_up = pull_one(&mut *watch);
        match &follow_up.payload {
            SessionEventPayload::Delta(delta) => {
                assert_eq!(delta.status, None, "the status did not change");
                assert_eq!(delta.snapshot_id, None);
            }
            other => panic!("expected a progress delta after the batch, got {other:?}"),
        }

        // Publishing a snapshot id is a delta carrying it.
        session.snapshot_id = Some(SnapshotId::from_bytes([7u8; 32]));
        bus.publish(&session, ts(4)).unwrap();
        let delta = pull_one(&mut *watch);
        match &delta.payload {
            SessionEventPayload::Delta(delta) => assert_eq!(delta.snapshot_id, session.snapshot_id),
            other => panic!("expected a delta, got {other:?}"),
        }
    }

    /// §5: capturing the snapshot and registering the subscriber are one critical
    /// section, so no event published by a concurrent producer is lost or delivered
    /// twice. A hole between the two would show up here as `snapshot + 2`.
    #[test]
    fn test_no_event_slips_between_reading_the_state_and_subscribing() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

        let (bus, session) = registered("sess-race");
        let stop = Arc::new(AtomicBool::new(false));
        let published = Arc::new(AtomicU64::new(0));

        let producer_bus = bus.clone();
        let producer_stop = Arc::clone(&stop);
        let producer_published = Arc::clone(&published);
        let mut producer_session = session.clone();
        let producer = std::thread::spawn(move || {
            while !producer_stop.load(Ordering::Relaxed) {
                let n = producer_published.fetch_add(1, Ordering::Relaxed) + 1;
                producer_session.progress.processed_files = n as usize;
                producer_session.progress.total_files = n as usize;
                producer_bus.publish(&producer_session, ts(n)).unwrap();
            }
        });

        let mut contiguous_steps = 0;
        for _ in 0..2_000 {
            let mut watch = bus
                .watch(&session.id, 0)
                .expect("the session is registered");
            let opening = pull_one(&mut *watch);
            assert!(is_snapshot(&opening));
            let mut previous = opening;
            for _ in 0..64 {
                let event = pull_one(&mut *watch);
                if is_snapshot(&event) {
                    // The producer outran this watcher and the bus resynced it. That
                    // is the documented lag path (§7), not a lost event: the resync
                    // state is the newest one and the following delta resumes from it.
                    assert!(
                        event.sequence > previous.sequence,
                        "a resync must move forward, never back"
                    );
                    previous = event;
                    continue;
                }
                assert_eq!(
                    event.sequence,
                    previous.sequence + 1,
                    "an event published between reading the state and registering the \
                     subscriber would leave a hole right here"
                );
                contiguous_steps += 1;
                break;
            }
        }

        stop.store(true, Ordering::Relaxed);
        producer.join().unwrap();
        assert!(
            contiguous_steps > 0,
            "the test must observe at least one contiguous step to prove anything"
        );
    }

    /// §6: every row of the replay table.
    #[test]
    fn test_replay_follows_from_sequence() {
        let (bus, mut session) = registered("sess-replay");
        for n in 1..=10usize {
            session.progress.processed_files = n;
            bus.publish(&session, ts(n as u64)).unwrap();
        }
        // The creation snapshot plus ten deltas.
        let mut last = 11u64;

        // 0 = "no sequence": the current snapshot and nothing else.
        let mut watch = bus.watch(&session.id, 0).unwrap();
        let opening = pull_one(&mut *watch);
        assert!(is_snapshot(&opening));
        assert_eq!(opening.sequence, last);
        session.progress.processed_files = 11;
        bus.publish(&session, ts(11)).unwrap();
        last += 1;
        assert_eq!(
            pull_one(&mut *watch).sequence,
            last,
            "a snapshot-only watch must have nothing else queued"
        );

        // Contiguous inside the retained window: a base snapshot, then every event
        // from the requested position.
        let mut replay = bus.watch(&session.id, 5).unwrap();
        let events = pull_events(&mut *replay, (last - 5 + 2) as usize);
        assert_eq!(sequences(&events), (4..=last).collect::<Vec<_>>());
        assert!(
            is_snapshot(&events[0]),
            "the base of a replay is a snapshot"
        );
        assert!(
            !events[1..].iter().any(is_snapshot),
            "replay must not repeat the snapshot for every event"
        );

        // `last + 1` attaches with no snapshot at all and no replay.
        let mut attach = bus.watch(&session.id, last + 1).unwrap();
        session.progress.processed_files = last as usize;
        bus.publish(&session, ts(last)).unwrap();
        last += 1;
        let attached = pull_one(&mut *attach);
        assert_eq!(attached.sequence, last);
        assert!(
            !is_snapshot(&attached),
            "attaching at last + 1 must not send a snapshot: the watcher already has the state"
        );

        // Beyond `last + 1` cannot be served without inventing state.
        assert_eq!(
            watch_error(&bus, &session.id, last + 2),
            WatchError::SequenceOutOfRange {
                requested: last + 2,
                last_sequence: last,
            }
        );
    }

    /// §6 and §11: the ring keeps the last 256 events, so one position before the
    /// window is past the buffer and is answered with the snapshot alone.
    #[test]
    fn test_the_ring_keeps_the_last_256_events() {
        let (bus, mut session) = registered("sess-ring");
        const DELTAS: usize = 300;
        for n in 1..=DELTAS {
            session.progress.processed_files = n;
            bus.publish(&session, ts(n as u64)).unwrap();
        }
        let last = 1 + DELTAS as u64;
        assert_eq!(REPLAY_CAPACITY, 256);
        let oldest_retained = last - (REPLAY_CAPACITY as u64 - 1);

        // The oldest retained position is served in full: base snapshot plus the
        // complete window.
        let mut in_buffer = bus.watch(&session.id, oldest_retained).unwrap();
        let events = pull_events(&mut *in_buffer, REPLAY_CAPACITY + 1);
        assert_eq!(events[0].sequence, oldest_retained - 1);
        assert!(is_snapshot(&events[0]));
        assert_eq!(events[REPLAY_CAPACITY].sequence, last);
        for pair in events.windows(2) {
            assert_eq!(pair[1].sequence, pair[0].sequence + 1);
        }

        // One position earlier is in the session's range but past the buffer, so the
        // snapshot is the whole answer.
        let mut past_buffer = bus.watch(&session.id, oldest_retained - 1).unwrap();
        let snapshot = pull_one(&mut *past_buffer);
        assert!(is_snapshot(&snapshot));
        assert_eq!(snapshot.sequence, last);
        session.progress.processed_files = DELTAS + 1;
        bus.publish(&session, ts(999)).unwrap();
        assert_eq!(
            pull_one(&mut *past_buffer).sequence,
            last + 1,
            "a past-buffer watch must be snapshot-only"
        );
    }

    /// §7: overflow drops the deltas for one subscriber, delivers one resync
    /// snapshot, and closes the stream if it still does not drain.
    #[test]
    fn test_a_lagged_subscriber_gets_one_resync_snapshot_then_ends() {
        let (bus, mut session) = registered("sess-lagged");
        let mut watch = bus.watch(&session.id, 0).unwrap();

        // The opening snapshot occupies one slot, so the queue is full after
        // `SUBSCRIBER_CAPACITY - 1` further events and this one overflows it.
        let mut published = 1u64;
        for _ in 0..(SUBSCRIBER_CAPACITY - 1) {
            published += 1;
            session.progress.processed_files = published as usize;
            bus.publish(&session, ts(published)).unwrap();
        }
        published += 1;
        session.progress.processed_files = published as usize;
        bus.publish(&session, ts(published)).unwrap();
        let resync_sequence = published;

        // Still not draining: the watch ends, keeping what it already had so the one
        // resync snapshot is actually delivered.
        for _ in 0..(2 * SUBSCRIBER_CAPACITY) {
            published += 1;
            session.progress.processed_files = published as usize;
            bus.publish(&session, ts(published)).unwrap();
        }

        let (events, end) = drain(&mut *watch);
        assert_eq!(end, WatchEnd::Lagged, "a stalled subscriber ends as lagged");
        assert_eq!(
            events[0].sequence, resync_sequence,
            "the stream resumes at the resync snapshot, not at the dropped deltas"
        );
        assert!(is_snapshot(&events[0]));
        assert_eq!(
            events.iter().filter(|event| is_snapshot(event)).count(),
            1,
            "overflow must send one resync snapshot, not one per dropped event"
        );
        for pair in events.windows(2) {
            assert_eq!(
                pair[1].sequence,
                pair[0].sequence + 1,
                "after the resync the subscriber's sequences are contiguous again"
            );
        }
    }

    /// §7 rule 5 and ST-7: the pipeline never blocks on a slow observer.
    #[test]
    fn test_the_producer_never_waits_for_a_watcher_that_does_not_pull() {
        let (bus, mut session) = registered("sess-slow");
        let mut watch = bus.watch(&session.id, 0).unwrap();
        let snapshot = pull_one(&mut *watch);

        // The watcher never pulls again. Every one of these publishes must complete
        // with a bounded, non-blocking push.
        for n in 1..=10_000u64 {
            session.progress.processed_files = n as usize;
            bus.publish(&session, ts(n)).unwrap();
        }

        let (events, end) = drain(&mut *watch);
        assert_eq!(end, WatchEnd::Lagged);
        assert_eq!(
            events[0].sequence,
            snapshot.sequence + SUBSCRIBER_CAPACITY as u64 + 1,
            "the resync arrives exactly one event after the bounded queue overflows"
        );
    }

    /// ST-5: two watchers on one session see the same sequences, and one lagging
    /// does not disturb the other.
    #[test]
    fn test_lag_is_isolated_between_two_watchers() {
        let (bus, mut session) = registered("sess-two");
        let mut fast = bus.watch(&session.id, 1).unwrap();
        let mut slow = bus.watch(&session.id, 0).unwrap();
        assert_eq!(bus.subscriber_count(&session.id).unwrap(), 2);

        // Enough steps that the watcher which never pulls overflows, receives its
        // resync snapshot and is closed, while the drained one never lags.
        const STEPS: usize = 300;
        let mut expected = pull_one(&mut *fast).sequence;
        assert_eq!(
            expected, 1,
            "the fast watcher opens on the creation snapshot"
        );
        for n in 1..=STEPS as u64 {
            session.progress.processed_files = n as usize;
            bus.publish(&session, ts(n)).unwrap();
            let event = pull_one(&mut *fast);
            expected += 1;
            assert_eq!(
                event.sequence, expected,
                "the drained watcher must see every sequence, contiguously"
            );
        }

        // The watcher that never pulled was closed as lagged; the fast one is still
        // open and still at the head of the stream.
        let (slow_events, slow_end) = drain(&mut *slow);
        assert_eq!(slow_end, WatchEnd::Lagged);
        assert!(is_snapshot(&slow_events[0]));
        session.progress.processed_files = STEPS + 1;
        bus.publish(&session, ts(STEPS as u64 + 1)).unwrap();
        assert_eq!(
            pull_one(&mut *fast).sequence,
            expected + 1,
            "one lagged subscriber must not affect another"
        );
    }

    /// §8: the terminal payload is the last event a watcher receives, it closes the
    /// stream, and nothing is published after it.
    #[test]
    fn test_the_terminal_event_is_last_and_closes_the_stream() {
        let (bus, mut session) = registered("sess-terminal");
        let mut watch = bus.watch(&session.id, 0).unwrap();
        let _opening = pull_one(&mut *watch);

        session.progress.total_files = 3;
        session.complete(SnapshotId::from_bytes([7u8; 32]), ts(5));
        bus.publish(&session, ts(5)).unwrap();

        let (events, end) = drain(&mut *watch);
        assert_eq!(end, WatchEnd::Terminal);
        let last = events.last().expect("the terminal is an event");
        assert!(
            last.payload.is_terminal(),
            "the stream must end with the terminal payload, never with a delta"
        );
        match &last.payload {
            SessionEventPayload::Terminal(terminal) => {
                assert_eq!(terminal.status, IndexingStatus::Completed);
                assert_eq!(terminal.snapshot_id, session.snapshot_id);
            }
            other => panic!("expected a terminal payload, got {other:?}"),
        }
        // The delta before it carried the final progress, so a live watcher and a
        // watcher that reconnects afterwards agree on the state.
        let delta_before_terminal = &events[events.len() - 2];
        assert_eq!(delta_before_terminal.sequence, last.sequence - 1);

        // A late mutation cannot reopen or extend the stream.
        session.progress.processed_files = 1;
        bus.publish(&session, ts(9)).unwrap();
        let mut late = bus.watch(&session.id, 0).unwrap();
        assert_eq!(pull_one(&mut *late).sequence, last.sequence);
    }

    /// ST-3 and §8: reconnecting after the terminal returns the terminal snapshot and
    /// then ends; it does not reopen the session.
    #[test]
    fn test_watching_after_the_terminal_replays_the_end_without_reopening() {
        let (bus, mut session) = registered("sess-after-terminal");
        session.progress.total_files = 2;
        session.progress.processed_files = 2;
        session.complete(SnapshotId::from_bytes([9u8; 32]), ts(3));
        bus.publish(&session, ts(3)).unwrap();

        let last = pull_one(&mut *bus.watch(&session.id, 0).unwrap());

        let mut watch = bus.watch(&session.id, 0).unwrap();
        let (events, end) = drain(&mut *watch);
        assert_eq!(end, WatchEnd::Terminal);
        assert_eq!(events.len(), 1, "a finished session replays its state once");
        match &events[0].payload {
            SessionEventPayload::Snapshot(snapshot) => {
                assert!(snapshot.terminal);
                assert_eq!(snapshot.status, IndexingStatus::Completed);
                assert_eq!(snapshot.snapshot_id, session.snapshot_id);
            }
            other => panic!("expected the terminal snapshot, got {other:?}"),
        }

        // `last + 1` attaches to a stream that will produce nothing more.
        let mut attached = bus.watch(&session.id, last.sequence + 1).unwrap();
        assert_eq!(attached.pull(), WatchPoll::Finished(WatchEnd::Terminal));
        // And beyond it is still a client error, not an extension of the session.
        assert_eq!(
            watch_error(&bus, &session.id, last.sequence + 2),
            WatchError::SequenceOutOfRange {
                requested: last.sequence + 2,
                last_sequence: last.sequence,
            }
        );
    }

    /// §9: dropping a watch removes the subscription and nothing else.
    #[test]
    fn test_dropping_a_watch_removes_only_the_subscriber() {
        let (bus, mut session) = registered("sess-drop");
        let watch = bus.watch(&session.id, 0).unwrap();
        assert_eq!(bus.subscriber_count(&session.id).unwrap(), 1);

        drop(watch);
        assert_eq!(bus.subscriber_count(&session.id).unwrap(), 0);

        // The record, its sequence and its ring outlive the subscription, so the
        // session can be watched again and continues where it was.
        session.progress.processed_files = 1;
        bus.publish(&session, ts(1)).unwrap();
        let mut later = bus.watch(&session.id, 0).unwrap();
        assert_eq!(pull_one(&mut *later).sequence, 2);
    }

    /// §3 rule 4 and ST-6: sequences are per session, and an event never crosses
    /// into another session's stream.
    #[test]
    fn test_sessions_have_independent_sequences_and_no_cross_delivery() {
        let bus = SessionBus::new();
        let mut left = session("sess-left");
        let mut right = session("sess-right");
        bus.register(&left, ts(0)).unwrap();
        bus.register(&right, ts(0)).unwrap();

        let mut left_watch = bus.watch(&left.id, 0).unwrap();
        let opening = pull_one(&mut *left_watch);
        assert_eq!(opening.sequence, 1);

        for n in 1..=3u64 {
            right.progress.processed_files = n as usize;
            bus.publish(&right, ts(n)).unwrap();
        }

        // The watcher on the left received nothing while the right session published:
        // its next event is the left session's own next sequence, carrying the left
        // session's progress.
        left.progress.processed_files = 1;
        bus.publish(&left, ts(4)).unwrap();
        let next = pull_one(&mut *left_watch);
        assert_eq!(
            next.sequence,
            opening.sequence + 1,
            "the left session's stream must not carry the right session's events"
        );
        match &next.payload {
            SessionEventPayload::Delta(delta) => assert_eq!(
                delta.progress.processed_files, 1,
                "the delivered delta must describe the left session"
            ),
            other => panic!("expected a delta, got {other:?}"),
        }

        // Each session's newest position counts only its own events.
        let left_last = pull_one(&mut *bus.watch(&left.id, 0).unwrap()).sequence;
        let right_last = pull_one(&mut *bus.watch(&right.id, 0).unwrap()).sequence;
        assert_eq!(left_last, 2);
        assert_eq!(right_last, 4);
    }

    /// Issue #30 (H4): a poisoned bus lock is a typed failure, never a panic.
    ///
    /// The poison is built inside this thread: a guard is taken and the thread
    /// panics while it is alive, so the guard's `Drop` marks the mutex poisoned.
    /// That is the state a panicking producer leaves behind, and every entry point
    /// must report it — panicking again on the poison is what took the process down
    /// (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5).
    #[test]
    fn test_a_poisoned_bus_lock_is_a_typed_failure() {
        let bus = SessionBus::new();
        let active = session("sess-poison");
        bus.register(&active, ts(0)).unwrap();

        // The watch is opened *before* the poison, so its own pull is one of the
        // paths under test rather than the opening failure.
        let mut watch = bus.watch(&active.id, 0).unwrap();
        assert_eq!(bus.subscriber_count(&active.id).unwrap(), 1);

        let inner = Arc::clone(&bus.inner);
        let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _guard = inner
                .state
                .lock()
                .expect("a fresh bus lock is not poisoned");
            panic!("a producer panicked while it held the bus lock");
        }));
        assert!(
            poisoned.is_err(),
            "the guard must be alive when the thread panics, or nothing is poisoned"
        );

        // The four infrastructure entry points report it as one typed value and do
        // not touch the state they cannot trust.
        assert!(matches!(
            bus.register(&active, ts(1)),
            Err(AppError::PoisonedLock { lock: BUS_LOCK })
        ));
        assert!(matches!(
            bus.publish(&active, ts(2)),
            Err(AppError::PoisonedLock { lock: BUS_LOCK })
        ));
        assert!(matches!(
            bus.remove(&active.id),
            Err(AppError::PoisonedLock { lock: BUS_LOCK })
        ));
        assert!(matches!(
            bus.subscriber_count(&active.id),
            Err(AppError::PoisonedLock { lock: BUS_LOCK })
        ));

        // The port's two contracts carry the same condition, because the transport
        // matches on them: an unreadable session is not an absent one.
        match bus.watch(&active.id, 0) {
            Err(WatchError::Poisoned { lock }) => assert_eq!(lock, BUS_LOCK),
            Ok(_) => panic!("a poisoned bus cannot serve a watch"),
            Err(other) => panic!("wrong condition for a poisoned lock: {other}"),
        }
        assert_eq!(watch.pull(), WatchPoll::Poisoned { lock: BUS_LOCK });

        // Dropping a watch after the poison skips the removal and does not panic:
        // the one decided non-panicking path, because `Drop` runs during unwinding.
        // The bus is still poisoned afterwards, which is what makes the skip a fact
        // instead of a comment: the drop neither panicked nor recovered the guard.
        drop(watch);
        assert!(matches!(
            bus.subscriber_count(&active.id),
            Err(AppError::PoisonedLock { lock: BUS_LOCK })
        ));
    }
}
