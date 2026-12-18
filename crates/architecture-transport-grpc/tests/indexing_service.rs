//! `IndexingService`'s five unary RPCs, end to end over a real listener.
//!
//! Each test starts the server on an ephemeral loopback port, connects the generated
//! client and asserts what the client observes. The session port behind it is the
//! scripted fixture in `support`, so a session exists to read and a run is a recorded
//! fact; the bus and the pipeline are tested in their own crates.

mod support;

use std::sync::Arc;

use architecture_domain::IndexingStatus as DomainStatus;
use architecture_transport_grpc::generated::{
    CancelIndexingRequest, GetIndexingSessionRequest, IndexingConfiguration, IndexingStatus,
    ListIndexingSessionsRequest, RetryIndexingRequest, StartIndexingRequest,
};
use support::{
    FakeIndexingTaskLauncher, Fixture, Harness, ScriptedCoordinator, authorized, error_code,
    session, wait_for,
};
use tonic::Code;

/// One workspace-scoped listing over the generated client.
async fn list_sessions(
    client: &mut architecture_transport_grpc::generated::indexing_service_client::IndexingServiceClient<
        tonic::transport::Channel,
    >,
    workspace: &str,
    authorization: &str,
) -> architecture_transport_grpc::generated::ListIndexingSessionsResponse {
    client
        .list_indexing_sessions(authorized(
            ListIndexingSessionsRequest {
                workspace_id: workspace.to_string(),
            },
            authorization,
        ))
        .await
        .expect("ListIndexingSessions succeeds")
        .into_inner()
}

/// Start a server over a scripted coordinator and hand the coordinator back, so a
/// test can assert what the use case was asked to do.
async fn harness(
    coordinator: Arc<ScriptedCoordinator>,
) -> (
    Harness,
    Arc<ScriptedCoordinator>,
    Arc<FakeIndexingTaskLauncher>,
) {
    let fixture = Fixture::scripted(Arc::clone(&coordinator));
    let launcher = Arc::clone(&fixture.indexing_launcher);
    let harness = Harness::start(fixture).await;
    (harness, coordinator, launcher)
}

/// `StartIndexing` creates the session, presents it, and starts the work.
///
/// The response carries the created session so a client needs no follow-up read
/// (`indexing.proto`), and the run is started off the runtime's blocking pool — the
/// test waits for it instead of racing it.
#[tokio::test]
async fn start_indexing_creates_the_session_and_starts_the_work() {
    let (mut harness, coordinator, launcher) = harness(Arc::new(ScriptedCoordinator::new())).await;
    let authorization = harness.authorization.clone();

    let response = harness
        .indexing
        .start_indexing(authorized(
            StartIndexingRequest {
                workspace_id: "/fake/alpha".to_string(),
                config: Some(IndexingConfiguration {
                    max_file_size: 4096,
                    follow_symlinks: true,
                    incremental_parsing: true,
                    worker_threads: 2,
                    custom_ignore_patterns: vec!["/dist".to_string()],
                    language_config: None,
                }),
            },
            &authorization,
        ))
        .await
        .expect("StartIndexing succeeds")
        .into_inner();

    let presented = response
        .session
        .expect("the response carries the created session");
    assert_eq!(presented.workspace_id, "/fake/alpha");
    assert!(!presented.id.is_empty(), "the session has an identity");
    assert_eq!(
        presented.progress.as_ref().map(|progress| progress.status),
        Some(IndexingStatus::Pending as i32),
        "a created session is pending until the run advances it"
    );
    assert!(
        presented.started_at.is_some(),
        "the creation instant is presented"
    );
    assert_eq!(presented.completed_at, None);
    assert_eq!(presented.snapshot_id, None);

    let config = presented.config.expect("the response carries the config");
    assert_eq!(config.max_file_size, 4096);
    assert!(config.follow_symlinks);
    assert!(config.incremental_parsing);
    assert_eq!(config.worker_threads, 2);
    assert_eq!(config.custom_ignore_patterns, vec!["/dist"]);

    assert_eq!(
        coordinator.started(),
        vec![architecture_domain::WorkspaceId::new(
            "/fake/alpha".to_string()
        )]
    );
    let session_id = architecture_domain::SessionId::from_string(presented.id.clone());
    let launched = wait_for("the launch the RPC requested", || {
        let launched = launcher.launched();
        (!launched.is_empty()).then_some(launched)
    })
    .await;
    assert_eq!(launched, vec![session_id]);
}

/// `GetIndexingSession` presents every field of the session, and an unknown
/// identifier is `NOT_FOUND` rather than an empty response.
#[tokio::test]
async fn get_indexing_session_presents_the_session_and_unknown_is_not_found() {
    let mut running = session("sess-1", "/fake/alpha", DomainStatus::Hashing);
    running.progress.processed_files = 3;
    running.progress.total_files = 7;
    running.progress.current_file = Some("src/main.rs".to_string());
    running.progress.eta = Some(std::time::Duration::from_millis(0));
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(running, Vec::new()));
    let (mut harness, _, _) = harness(coordinator).await;
    let authorization = harness.authorization.clone();

    let presented = harness
        .indexing
        .get_indexing_session(authorized(
            GetIndexingSessionRequest {
                session_id: "sess-1".to_string(),
            },
            &authorization,
        ))
        .await
        .expect("GetIndexingSession succeeds")
        .into_inner()
        .session
        .expect("the response carries the session");

    assert_eq!(presented.id, "sess-1");
    assert_eq!(presented.workspace_id, "/fake/alpha");
    assert_eq!(
        presented.started_at,
        Some(prost_types::Timestamp {
            seconds: 1_700_000_000,
            nanos: 0,
        })
    );
    assert_eq!(presented.completed_at, None);

    let progress = presented.progress.expect("the session carries progress");
    assert_eq!(progress.status, IndexingStatus::Hashing as i32);
    assert_eq!(progress.total_files, 7);
    assert_eq!(progress.processed_files, 3);
    assert_eq!(progress.current_file.as_deref(), Some("src/main.rs"));
    assert_eq!(
        progress.eta_millis,
        Some(0),
        "an explicit zero estimate is not the same fact as an absent one"
    );

    let error = harness
        .indexing
        .get_indexing_session(authorized(
            GetIndexingSessionRequest {
                session_id: "sess-missing".to_string(),
            },
            &authorization,
        ))
        .await
        .expect_err("an unknown session is not found");
    assert_eq!(error.code(), Code::NotFound);
    assert_eq!(error_code(&error), Some("not_found"));
    assert!(
        !error.message().contains("sess-missing"),
        "the message is a constant, not the identifier the client sent"
    );

    let error = harness
        .indexing
        .get_indexing_session(authorized(
            GetIndexingSessionRequest {
                session_id: "  ".to_string(),
            },
            &authorization,
        ))
        .await
        .expect_err("a blank identifier is refused");
    assert_eq!(error.code(), Code::InvalidArgument);
    assert_eq!(error_code(&error), Some("invalid_argument"));
}

/// `ListIndexingSessions` is scoped to the workspace the request names, terminal and
/// active sessions alike, in the order the application produced.
#[tokio::test]
async fn list_indexing_sessions_is_scoped_to_the_workspace() {
    let coordinator = Arc::new(
        ScriptedCoordinator::new()
            .with_session(
                session("alpha-running", "/fake/alpha", DomainStatus::Hashing),
                Vec::new(),
            )
            .with_session(
                session("alpha-done", "/fake/alpha", DomainStatus::Completed),
                Vec::new(),
            )
            .with_session(
                session("beta-done", "/fake/beta", DomainStatus::Failed),
                Vec::new(),
            ),
    );
    let (mut harness, _, _) = harness(coordinator).await;
    let authorization = harness.authorization.clone();
    let mut client = harness.indexing.clone();

    let alpha = list_sessions(&mut client, "/fake/alpha", &authorization).await;
    let ids: Vec<&str> = alpha
        .sessions
        .iter()
        .map(|session| session.id.as_str())
        .collect();
    assert_eq!(
        ids,
        vec!["alpha-running", "alpha-done"],
        "the listing keeps the application's order and holds both terminal and active sessions"
    );

    let beta = list_sessions(&mut client, "/fake/beta", &authorization).await;
    assert_eq!(beta.sessions.len(), 1);
    assert_eq!(beta.sessions[0].id, "beta-done");

    let none = list_sessions(&mut client, "/fake/none", &authorization).await;
    assert!(
        none.sessions.is_empty(),
        "a workspace with no session answers with an empty listing, not an error"
    );

    let error = harness
        .indexing
        .list_indexing_sessions(authorized(
            ListIndexingSessionsRequest {
                workspace_id: " ".to_string(),
            },
            &authorization,
        ))
        .await
        .expect_err("a blank workspace identifier is refused");
    assert_eq!(error.code(), Code::InvalidArgument);
}

/// `CancelIndexing` reaches the coordinator's cancel use case, and the session it
/// cancelled reads back as terminal.
#[tokio::test]
async fn cancel_indexing_marks_the_session_cancelled() {
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(
        session("sess-1", "/fake/alpha", DomainStatus::Hashing),
        Vec::new(),
    ));
    let (mut harness, coordinator, _launcher) = harness(coordinator).await;
    let authorization = harness.authorization.clone();

    harness
        .indexing
        .cancel_indexing(authorized(
            CancelIndexingRequest {
                session_id: "sess-1".to_string(),
            },
            &authorization,
        ))
        .await
        .expect("CancelIndexing succeeds");

    assert_eq!(
        coordinator.cancelled(),
        vec![architecture_domain::SessionId::from_string(
            "sess-1".to_string()
        )],
        "cancel must reach the injected coordinator port"
    );

    let presented = harness
        .indexing
        .get_indexing_session(authorized(
            GetIndexingSessionRequest {
                session_id: "sess-1".to_string(),
            },
            &authorization,
        ))
        .await
        .expect("the session is still queryable")
        .into_inner()
        .session
        .expect("the response carries the session");
    assert_eq!(
        presented.progress.as_ref().map(|progress| progress.status),
        Some(IndexingStatus::Cancelled as i32)
    );
    assert!(presented.completed_at.is_some());
}

/// `RetryIndexing` creates a new session with its own identity and starts its work;
/// the session that was retried keeps its own state.
#[tokio::test]
async fn retry_indexing_creates_a_new_session_and_starts_the_work() {
    let coordinator = Arc::new(ScriptedCoordinator::new().with_session(
        session("sess-old", "/fake/alpha", DomainStatus::Cancelled),
        Vec::new(),
    ));
    let (mut harness, _coordinator, launcher) = harness(coordinator).await;
    let authorization = harness.authorization.clone();

    let retried = harness
        .indexing
        .retry_indexing(authorized(
            RetryIndexingRequest {
                session_id: "sess-old".to_string(),
            },
            &authorization,
        ))
        .await
        .expect("RetryIndexing succeeds")
        .into_inner()
        .session
        .expect("the response carries the new session");

    assert_ne!(retried.id, "sess-old", "a retry starts a new session");
    assert_eq!(retried.workspace_id, "/fake/alpha");
    assert_eq!(
        retried.progress.as_ref().map(|progress| progress.status),
        Some(IndexingStatus::Pending as i32)
    );

    let new_session_id = architecture_domain::SessionId::from_string(retried.id.clone());
    let launched = wait_for("the launch the retry requested", || {
        let launched = launcher.launched();
        launched.contains(&new_session_id).then_some(launched)
    })
    .await;
    assert_eq!(launched, vec![new_session_id]);

    let original = harness
        .indexing
        .get_indexing_session(authorized(
            GetIndexingSessionRequest {
                session_id: "sess-old".to_string(),
            },
            &authorization,
        ))
        .await
        .expect("the retried session is still queryable")
        .into_inner()
        .session
        .expect("the response carries the session");
    assert_eq!(
        original.progress.as_ref().map(|progress| progress.status),
        Some(IndexingStatus::Cancelled as i32),
        "a retry never continues the session it retried"
    );
}
