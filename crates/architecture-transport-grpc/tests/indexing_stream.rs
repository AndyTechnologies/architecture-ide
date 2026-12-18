//! `WatchIndexingSession`, end to end over a real listener.
//!
//! The adapter under test is deliberately thin: it asks the session port for a watch,
//! pulls it on a blocking task, projects each poll onto the `IndexingEvent` envelope
//! and maps the two rejections and the two ends. The protocol itself — sequence
//! assignment, replay windows, lagged resync, terminal retention — is proved against
//! the real bus in `architecture-infrastructure`; here the port is the scripted
//! fixture in `support`, so what these tests pin is the wire projection and the
//! adapter's behaviour when a client disconnects, reconnects or watches twice.

mod support;

use std::sync::Arc;

use architecture_domain::{IndexingStatus as DomainStatus, SnapshotId};
use architecture_transport_grpc::generated::{
    IndexingEvent, IndexingStatus, WatchIndexingSessionRequest, indexing_event,
};
use support::{
    Fixture, Harness, ScriptedCoordinator, authorized, delta_event, error_code, session,
    snapshot_event, terminal_event,
};
use tonic::Code;
use tonic::transport::Channel;

/// The `session_id` a snapshot payload names, or a failure explaining what arrived.
fn snapshot_of(event: &IndexingEvent) -> &architecture_transport_grpc::generated::SessionSnapshot {
    match &event.payload {
        Some(indexing_event::Payload::Snapshot(snapshot)) => snapshot,
        other => panic!("expected a snapshot payload, got {other:?}"),
    }
}

/// Drain a stream to its end, returning every event it delivered.
async fn drain(stream: &mut tonic::Streaming<IndexingEvent>) -> Vec<IndexingEvent> {
    let mut events = Vec::new();
    while let Some(event) = stream
        .message()
        .await
        .expect("the stream delivers an event")
    {
        events.push(event);
    }
    events
}

/// Open a watch and return the stream, asserting the call itself succeeded.
async fn watch(
    client: &mut architecture_transport_grpc::generated::indexing_service_client::IndexingServiceClient<Channel>,
    session_id: &str,
    from_sequence: u64,
    authorization: &str,
) -> tonic::Streaming<IndexingEvent> {
    client
        .watch_indexing_session(authorized(
            WatchIndexingSessionRequest {
                session_id: session_id.to_string(),
                from_sequence,
            },
            authorization,
        ))
        .await
        .expect("the watch opens")
        .into_inner()
}

/// The payload of a delta event, or a failure explaining what arrived.
fn delta_of(event: &IndexingEvent) -> &architecture_transport_grpc::generated::SessionDelta {
    match &event.payload {
        Some(indexing_event::Payload::Delta(delta)) => delta,
        other => panic!("expected a delta payload, got {other:?}"),
    }
}

/// The payload of a terminal event, or a failure explaining what arrived.
fn terminal_of(event: &IndexingEvent) -> &architecture_transport_grpc::generated::SessionTerminal {
    match &event.payload {
        Some(indexing_event::Payload::Terminal(terminal)) => terminal,
        other => panic!("expected a terminal payload, got {other:?}"),
    }
}

/// A watch delivers the opening snapshot, then the deltas, then the terminal, and the
/// stream closes cleanly.
///
/// The script is the session's whole log; opening at `from_sequence = 2` is served the
/// way the bus serves it (log entry L33 (h)1): the snapshot labelled `from_sequence -
/// 1` and then the contiguous events. Every payload repeats the envelope's sequence,
/// which is the one fact the wire must not invent.
#[tokio::test]
async fn a_watch_delivers_the_snapshot_the_deltas_and_the_terminal_then_closes() {
    let snapshot_id = SnapshotId::from_bytes([0x5a; 32]);
    let pending = session("sess-1", "/fake/alpha", DomainStatus::Pending);
    let script = vec![
        snapshot_event(1, &pending),
        delta_event(2, Some(DomainStatus::Hashing), 1, 3),
        delta_event(3, None, 2, 3),
        delta_event(4, None, 3, 3),
        terminal_event(5, DomainStatus::Completed, Some(snapshot_id)),
    ];
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(pending, script));
    let mut harness = Harness::start(Fixture::scripted(Arc::clone(&coordinator))).await;
    let authorization = harness.authorization.clone();

    let mut stream = watch(&mut harness.indexing, "sess-1", 2, &authorization).await;
    let events = drain(&mut stream).await;

    let sequences: Vec<u64> = events.iter().map(|event| event.sequence).collect();
    assert_eq!(
        sequences,
        vec![1, 2, 3, 4, 5],
        "the stream is gap-free and strictly increasing from the replay base"
    );

    let opening = snapshot_of(&events[0]);
    assert_eq!(opening.session_id, "sess-1");
    assert_eq!(opening.sequence, events[0].sequence);
    assert_eq!(opening.status, IndexingStatus::Pending as i32);
    assert!(!opening.terminal);
    assert!(opening.progress.is_some(), "a snapshot carries progress");
    assert!(
        events[0].emitted_at.is_some(),
        "every event carries the instant it was produced"
    );

    let first_delta = delta_of(&events[1]);
    assert_eq!(first_delta.sequence, events[1].sequence);
    assert_eq!(first_delta.status, Some(IndexingStatus::Hashing as i32));
    let progress = first_delta
        .progress
        .as_ref()
        .expect("a delta carries progress");
    assert_eq!(progress.total_files, 3);
    assert_eq!(progress.processed_files, 1);
    assert_eq!(
        delta_of(&events[2]).status,
        None,
        "a delta reports a status only when the status changed"
    );
    assert_eq!(
        delta_of(&events[3])
            .progress
            .as_ref()
            .expect("a delta carries progress")
            .processed_files,
        3
    );

    let terminal = terminal_of(&events[4]);
    assert_eq!(terminal.sequence, events[4].sequence);
    assert_eq!(terminal.status, IndexingStatus::Completed as i32);
    assert_eq!(
        terminal.snapshot_id.as_deref(),
        Some(snapshot_id.hex().as_str()),
        "the published snapshot travels as its lowercase hex identity"
    );

    assert_eq!(
        coordinator.watched(),
        vec![(
            architecture_domain::SessionId::from_string("sess-1".to_string()),
            2
        )],
        "the requested position reaches the port unchanged"
    );
}

/// A first watch (`from_sequence = 0`) is served the current state and no replay, and
/// a finished session's snapshot says it is terminal.
#[tokio::test]
async fn a_first_watch_receives_the_current_state_and_no_replay() {
    let snapshot_id = SnapshotId::from_bytes([0x11; 32]);
    let mut completed = session("sess-1", "/fake/alpha", DomainStatus::Completed);
    completed.snapshot_id = Some(snapshot_id);
    let script = vec![
        snapshot_event(1, &session("sess-1", "/fake/alpha", DomainStatus::Pending)),
        terminal_event(2, DomainStatus::Completed, Some(snapshot_id)),
    ];
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(completed, script));
    let mut harness = Harness::start(Fixture::scripted(coordinator)).await;
    let authorization = harness.authorization.clone();

    let mut stream = watch(&mut harness.indexing, "sess-1", 0, &authorization).await;
    let events = drain(&mut stream).await;

    assert_eq!(
        events.len(),
        1,
        "0 asks for the current snapshot, not for a replay of the log"
    );
    assert_eq!(events[0].sequence, 2, "the snapshot is the newest position");
    let opening = snapshot_of(&events[0]);
    assert_eq!(opening.sequence, events[0].sequence);
    assert_eq!(opening.status, IndexingStatus::Completed as i32);
    assert!(
        opening.terminal,
        "a finished session's snapshot is terminal"
    );
    assert_eq!(
        opening.snapshot_id.as_deref(),
        Some(snapshot_id.hex().as_str())
    );
}

/// A reconnect with `from_sequence` resumes where the client left off: no event before
/// the replay base is resent, and `last + 1` attaches without a snapshot at all.
#[tokio::test]
async fn a_reconnect_with_from_sequence_resumes_without_duplicating() {
    let running = session("sess-1", "/fake/alpha", DomainStatus::Hashing);
    let script = vec![
        snapshot_event(1, &running),
        delta_event(2, Some(DomainStatus::Hashing), 1, 4),
        delta_event(3, None, 2, 4),
    ];
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(running, script));
    let mut harness = Harness::start(Fixture::scripted(Arc::clone(&coordinator))).await;
    let authorization = harness.authorization.clone();

    // A first-time watcher: the current state only.
    let mut first = watch(&mut harness.indexing, "sess-1", 0, &authorization).await;
    let first_events = drain(&mut first).await;
    assert_eq!(
        first_events
            .iter()
            .map(|event| event.sequence)
            .collect::<Vec<_>>(),
        vec![3]
    );

    // The reconnect: the replay base at `from_sequence - 1` and the contiguous events
    // after it. Sequence 1 is not resent and no sequence is delivered twice.
    let mut resumed = watch(&mut harness.indexing, "sess-1", 3, &authorization).await;
    let resumed_events = drain(&mut resumed).await;
    let sequences: Vec<u64> = resumed_events.iter().map(|event| event.sequence).collect();
    assert_eq!(sequences, vec![2, 3], "resume from the position asked for");
    assert!(
        sequences.windows(2).all(|pair| pair[0] < pair[1]),
        "the resumed stream is strictly increasing"
    );
    assert_eq!(
        delta_of(&resumed_events[1]).sequence,
        3,
        "the delta the client had not seen is delivered once, at its own position"
    );

    // `last + 1` attaches with no snapshot and no replay: the client already has the
    // state, so the stream has nothing to deliver and closes.
    let mut attached = watch(&mut harness.indexing, "sess-1", 4, &authorization).await;
    assert!(
        drain(&mut attached).await.is_empty(),
        "attaching at last + 1 must not resend a snapshot"
    );

    assert_eq!(
        coordinator
            .watched()
            .iter()
            .map(|(_, from_sequence)| *from_sequence)
            .collect::<Vec<_>>(),
        vec![0, 3, 4],
        "every requested position reaches the port unchanged"
    );
}

/// Two watchers on one session see the same sequences: the adapter fans nothing out
/// itself, so each subscriber's stream is the port's own.
#[tokio::test]
async fn two_concurrent_watchers_see_the_same_sequences() {
    let running = session("sess-1", "/fake/alpha", DomainStatus::Hashing);
    let script = vec![
        snapshot_event(1, &running),
        delta_event(2, Some(DomainStatus::Hashing), 1, 2),
        delta_event(3, None, 2, 2),
        terminal_event(4, DomainStatus::Completed, None),
    ];
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(running, script));
    let mut harness = Harness::start(Fixture::scripted(Arc::clone(&coordinator))).await;
    let authorization = harness.authorization.clone();

    // Both watches are open before either is drained, so they overlap in time.
    let mut left = watch(&mut harness.indexing, "sess-1", 2, &authorization).await;
    let mut right = watch(&mut harness.indexing, "sess-1", 2, &authorization).await;

    let left_events = drain(&mut left).await;
    let right_events = drain(&mut right).await;

    assert_eq!(
        left_events, right_events,
        "both watchers see the same stream"
    );
    assert_eq!(
        left_events
            .iter()
            .map(|event| event.sequence)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(coordinator.watched().len(), 2);
}

/// A client that disconnects mid-stream leaves the work running and the session
/// queryable: dropping the stream drops the subscription and never cancels the run.
#[tokio::test]
async fn a_client_that_disconnects_leaves_the_indexing_running_and_the_session_queryable() {
    let coordinator = Arc::new(ScriptedCoordinator::new());
    let mut harness = Harness::start(Fixture::scripted(Arc::clone(&coordinator))).await;
    let authorization = harness.authorization.clone();

    let started = harness
        .indexing
        .start_indexing(authorized(
            architecture_transport_grpc::generated::StartIndexingRequest {
                workspace_id: "/fake/alpha".to_string(),
                config: None,
            },
            &authorization,
        ))
        .await
        .expect("StartIndexing succeeds")
        .into_inner()
        .session
        .expect("the response carries the created session");
    let session_id = started.id.clone();
    let launcher = harness.fixture.indexing_launcher.clone();
    let _ = support::wait_for("the launch the RPC requested", || {
        launcher.launched().first().cloned()
    })
    .await;

    // Read one message and walk away, the way a client that loses interest does.
    let mut stream = watch(&mut harness.indexing, &session_id, 0, &authorization).await;
    let opening = stream
        .message()
        .await
        .expect("the first message arrives")
        .expect("the stream carries the opening snapshot");
    assert!(matches!(
        opening.payload,
        Some(indexing_event::Payload::Snapshot(_))
    ));
    drop(stream);

    // The session is still there, still running, and nothing cancelled it.
    let observed = harness
        .indexing
        .get_indexing_session(authorized(
            architecture_transport_grpc::generated::GetIndexingSessionRequest {
                session_id: session_id.clone(),
            },
            &authorization,
        ))
        .await
        .expect("the session stays queryable after the disconnect")
        .into_inner()
        .session
        .expect("the response carries the session");
    assert_eq!(observed.id, session_id);
    // The session was launched and the background work is running or about to run.
    // It should not be in a terminal state.
    let status = observed.progress.as_ref().map(|progress| progress.status);
    assert!(status.is_some(), "the session has progress");
    let status = status.unwrap();
    assert!(
        status == IndexingStatus::Hashing as i32
            || status == IndexingStatus::Discovering as i32
            || status == IndexingStatus::Pending as i32,
        "the session should be active (pending, discovering, or hashing), got {}",
        status
    );
    assert_eq!(observed.completed_at, None);
    assert!(
        coordinator.cancelled().is_empty(),
        "disconnecting an observer is not cancelling the work"
    );
}

/// An unknown session is `NOT_FOUND` and an out-of-range `from_sequence` is
/// `INVALID_ARGUMENT`, both before any message: the call itself fails, so no stream
/// exists for a message to arrive on.
#[tokio::test]
async fn the_two_rejections_arrive_before_any_message() {
    let running = session("sess-1", "/fake/alpha", DomainStatus::Hashing);
    let script = vec![
        snapshot_event(1, &running),
        delta_event(2, Some(DomainStatus::Hashing), 1, 1),
    ];
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(running, script));
    let mut harness = Harness::start(Fixture::scripted(Arc::clone(&coordinator))).await;
    let authorization = harness.authorization.clone();

    let error = harness
        .indexing
        .watch_indexing_session(authorized(
            WatchIndexingSessionRequest {
                session_id: "sess-missing".to_string(),
                from_sequence: 0,
            },
            &authorization,
        ))
        .await
        .expect_err("an unknown session is not watchable");
    assert_eq!(error.code(), Code::NotFound);
    assert_eq!(error_code(&error), Some("not_found"));

    // The scripted session's newest sequence is 2, so 4 is beyond `last + 1`.
    let error = harness
        .indexing
        .watch_indexing_session(authorized(
            WatchIndexingSessionRequest {
                session_id: "sess-1".to_string(),
                from_sequence: 4,
            },
            &authorization,
        ))
        .await
        .expect_err("a position beyond the stream is refused");
    assert_eq!(error.code(), Code::InvalidArgument);
    assert_eq!(error_code(&error), Some("invalid_argument"));
    assert!(
        !error.message().contains('/'),
        "no path or server state may cross the boundary: {}",
        error.message()
    );
    assert!(
        coordinator.watched().is_empty(),
        "a rejected watch must not register a subscriber"
    );
}

/// A lagged watch ends the stream with `RESOURCE_EXHAUSTED` after the messages it did
/// receive, and that end never touches the cancellation token.
#[tokio::test]
async fn a_lagged_watch_ends_with_resource_exhausted() {
    let running = session("sess-1", "/fake/alpha", DomainStatus::Hashing);
    let script = vec![
        snapshot_event(1, &running),
        delta_event(2, Some(DomainStatus::Hashing), 1, 1),
    ];
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(running, script));
    coordinator.lag(&architecture_domain::SessionId::from_string(
        "sess-1".to_string(),
    ));
    let mut harness = Harness::start(Fixture::scripted(Arc::clone(&coordinator))).await;
    let authorization = harness.authorization.clone();

    let mut stream = watch(&mut harness.indexing, "sess-1", 1, &authorization).await;
    let mut delivered = 0;
    let status = loop {
        match stream.message().await {
            Ok(Some(_)) => delivered += 1,
            Ok(None) => panic!("a lagged watch must end with a status, not a clean close"),
            Err(status) => break status,
        }
    };

    assert_eq!(
        delivered, 2,
        "the events queued before the close are still delivered"
    );
    assert_eq!(status.code(), Code::ResourceExhausted);
    assert_eq!(error_code(&status), Some("resource_exhausted"));
    assert!(
        coordinator.cancelled().is_empty(),
        "a lagged close is not a cancellation"
    );
}

/// A poisoned bus mid-stream ends the stream with `INTERNAL` and delivers nothing: the
/// session did not finish, so the client must not see a clean close, and the poison is
/// not a cancellation (issue #30, H4).
///
/// This is the adapter arm's test, not the mapping table's. `forward` has to choose the
/// status for `WatchPoll::Poisoned` and stop, and the failure this pins is the one a
/// client cannot distinguish from success: a stream that ended with `Ok(None)` would say
/// the session produced everything it was going to.
#[tokio::test]
async fn a_poisoned_watch_ends_with_internal_error() {
    let running = session("sess-1", "/fake/alpha", DomainStatus::Hashing);
    let script = vec![
        snapshot_event(1, &running),
        delta_event(2, Some(DomainStatus::Hashing), 1, 1),
    ];
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(running, script));
    coordinator.poison(&architecture_domain::SessionId::from_string(
        "sess-1".to_string(),
    ));
    let mut harness = Harness::start(Fixture::scripted(Arc::clone(&coordinator))).await;
    let authorization = harness.authorization.clone();

    let mut stream = watch(&mut harness.indexing, "sess-1", 1, &authorization).await;
    let mut delivered = 0;
    let status = loop {
        match stream.message().await {
            Ok(Some(_)) => delivered += 1,
            Ok(None) => panic!("a poisoned bus must end with a status, not a clean close"),
            Err(status) => break status,
        }
    };

    assert_eq!(
        delivered, 0,
        "a state nobody can read serves no event, not even the replay it had queued"
    );
    assert_eq!(status.code(), Code::Internal);
    assert_eq!(error_code(&status), Some("internal"));
    assert_eq!(
        status.message(),
        "internal error",
        "the lock's name is local detail and never reaches the wire"
    );
    assert!(
        coordinator.cancelled().is_empty(),
        "a poison is not a cancellation"
    );
}
