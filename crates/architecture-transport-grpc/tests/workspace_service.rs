//! `WorkspaceService` end to end, over a real listener and a real tonic client.
//!
//! Each test starts the server on an ephemeral loopback port, connects the generated
//! client, and asserts what the client observes. Nothing here mocks the transport:
//! the point of the slice is that the whole path — bind, token, origin, conversion,
//! error mapping, shutdown — works when it is actually running.

mod support;

use architecture_transport_grpc::generated::{
    CloseWorkspaceRequest, ListWorkspacesRequest, OpenWorkspaceRequest,
};
use support::{Fixture, Harness, authorized, error_code, project, workspace};
use tonic::Code;

#[tokio::test]
async fn the_three_workspace_rpcs_round_trip_against_fakes() {
    let root = "/fake/alpha";
    let mut discovered = workspace(root, Vec::new());
    let project_ref = project(&discovered, "Cargo.toml", "alpha-crate");
    discovered.projects.push(project_ref.clone());

    let harness_fixture = Fixture::new(vec![discovered.clone()]);
    let mut harness = Harness::start(harness_fixture).await;
    let authorization = harness.authorization.clone();

    // OpenWorkspace: the proto request becomes a domain root, the application
    // answer becomes a proto workspace.
    let opened = harness
        .client
        .open_workspace(authorized(
            OpenWorkspaceRequest {
                root_path: root.to_string(),
            },
            &authorization,
        ))
        .await
        .expect("OpenWorkspace succeeds")
        .into_inner();
    let presented = opened
        .workspace
        .expect("the response carries the workspace");

    assert_eq!(presented.id, discovered.id.0);
    assert_eq!(presented.root_path, root);
    assert_eq!(presented.name, "alpha");
    assert!(presented.is_active, "the fake fixture is open");
    assert_eq!(presented.projects.len(), 1);
    assert_eq!(presented.projects[0].id, project_ref.id.0);
    assert_eq!(presented.projects[0].name, "alpha-crate");
    assert_eq!(presented.projects[0].manifest_path, "Cargo.toml");

    let ignore = presented
        .ignore_config
        .expect("the response carries the ignore configuration");
    assert!(ignore.use_gitignore);
    assert!(!ignore.use_ignore);
    assert!(ignore.use_archide_ignore);
    assert_eq!(ignore.custom_patterns, vec!["*.tmp", "/generated"]);

    // Milliseconds travel as `google.protobuf.Timestamp`, not as a number or a
    // pre-formatted string.
    assert_eq!(
        presented.created_at,
        Some(prost_types::Timestamp {
            seconds: 1_700_000_000,
            nanos: 123_000_000,
        })
    );
    assert_eq!(
        presented.last_indexed_at,
        Some(prost_types::Timestamp {
            seconds: 1_700_000_060,
            nanos: 0,
        })
    );

    // ListWorkspaces: the application's deterministic order arrives unchanged.
    let listed = harness
        .client
        .list_workspaces(authorized(ListWorkspacesRequest {}, &authorization))
        .await
        .expect("ListWorkspaces succeeds")
        .into_inner();
    assert_eq!(listed.workspaces.len(), 1);
    assert_eq!(listed.workspaces[0].id, discovered.id.0);

    // CloseWorkspace: idempotent, and the empty response is the whole answer.
    harness
        .client
        .close_workspace(authorized(
            CloseWorkspaceRequest {
                workspace_id: discovered.id.0.clone(),
            },
            &authorization,
        ))
        .await
        .expect("CloseWorkspace succeeds");

    let after_close = harness
        .client
        .list_workspaces(authorized(ListWorkspacesRequest {}, &authorization))
        .await
        .expect("ListWorkspaces succeeds after a close")
        .into_inner();
    assert!(
        after_close.workspaces.is_empty(),
        "closing the only workspace leaves an empty listing"
    );

    harness
        .client
        .close_workspace(authorized(
            CloseWorkspaceRequest {
                workspace_id: discovered.id.0.clone(),
            },
            &authorization,
        ))
        .await
        .expect("CloseWorkspace is idempotent");

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn reopening_the_same_root_returns_the_registered_workspace() {
    let root = "/fake/reopen";
    let discovered = workspace(root, Vec::new());
    let mut harness = Harness::start(Fixture::new(vec![discovered.clone()])).await;
    let authorization = harness.authorization.clone();
    let request = || {
        authorized(
            OpenWorkspaceRequest {
                root_path: root.to_string(),
            },
            &authorization,
        )
    };

    let first = harness
        .client
        .open_workspace(request())
        .await
        .expect("the first open succeeds")
        .into_inner()
        .workspace
        .expect("a workspace");
    let second = harness
        .client
        .open_workspace(request())
        .await
        .expect("a reopen succeeds")
        .into_inner()
        .workspace
        .expect("a workspace");

    assert_eq!(first, second);
    assert_eq!(
        harness.fixture.discovery.opened_roots(),
        vec![std::path::PathBuf::from(root)],
        "the second open must reuse the registered workspace"
    );

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn transport_level_validation_rejects_before_the_use_case_runs() {
    let harness_fixture = Fixture::new(Vec::new());
    let mut harness = Harness::start(harness_fixture).await;
    let authorization = harness.authorization.clone();

    let blank_root = harness
        .client
        .open_workspace(authorized(
            OpenWorkspaceRequest {
                root_path: "   ".to_string(),
            },
            &authorization,
        ))
        .await
        .expect_err("a blank root is rejected");
    assert_eq!(blank_root.code(), Code::InvalidArgument);
    assert_eq!(error_code(&blank_root), Some("invalid_argument"));

    let empty_id = harness
        .client
        .close_workspace(authorized(
            CloseWorkspaceRequest {
                workspace_id: String::new(),
            },
            &authorization,
        ))
        .await
        .expect_err("an empty identifier is rejected");
    assert_eq!(empty_id.code(), Code::InvalidArgument);
    assert_eq!(error_code(&empty_id), Some("invalid_argument"));

    assert!(
        harness.fixture.discovery.resolved_roots().is_empty(),
        "a request rejected by the transport must not reach the application"
    );

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn an_application_failure_is_sanitised_before_it_crosses_the_boundary() {
    let fixture = Fixture::failing("workspace path does not exist: /secret/workspace/config.ron");
    let mut harness = Harness::start(fixture).await;
    let authorization = harness.authorization.clone();

    let status = harness
        .client
        .open_workspace(authorized(
            OpenWorkspaceRequest {
                root_path: "/secret/workspace".to_string(),
            },
            &authorization,
        ))
        .await
        .expect_err("the adapter failure reaches the client as a status");

    assert_eq!(status.code(), Code::Internal);
    assert_eq!(error_code(&status), Some("internal"));
    assert_eq!(status.message(), "internal error");
    assert!(
        !status.message().contains("secret") && !status.message().contains("config.ron"),
        "no path and no adapter detail may cross the boundary: {}",
        status.message()
    );

    harness.shutdown().await.expect("the server stops cleanly");
}
