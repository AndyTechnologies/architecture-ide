//! Lifecycle: limits mapped to documented statuses, and a shutdown that actually
//! releases everything.
//!
//! The spike's two measured facts drive this file. The message-size limit fails with
//! the transport's own `OutOfRange` (11) unless the server maps it, so the mapping is
//! asserted rather than assumed. A shutdown has to be observed as "the port is free
//! and nothing is left running", not as "the process stopped".

mod support;

use std::time::Duration;

use architecture_transport_grpc::generated::{ListWorkspacesRequest, OpenWorkspaceRequest};
use architecture_transport_grpc::server::ServerSettings;
use support::{Fixture, Harness, authorized, error_code, workspace};
use tokio::runtime::Handle;
use tonic::Code;

#[tokio::test]
async fn an_oversized_request_is_mapped_to_resource_exhausted() {
    // A deliberately small cap keeps the test quick; the production default is 4 MiB,
    // the limit the spike measured a 1 MiB request passing and a 4 MiB request
    // failing.
    let settings = ServerSettings::for_desktop()
        .with_max_decoding_message_size(1024)
        .expect("1 KiB is a legal limit");
    let mut harness = Harness::start_with(settings, Fixture::new(Vec::new())).await;
    let authorization = harness.authorization.clone();

    let status = harness
        .client
        .open_workspace(authorized(
            OpenWorkspaceRequest {
                root_path: "a".repeat(4096),
            },
            &authorization,
        ))
        .await
        .expect_err("a request above the limit is refused");

    assert_eq!(
        status.code(),
        Code::ResourceExhausted,
        "the transport's OutOfRange is mapped to the documented status, not passed through: {}",
        status.message()
    );
    assert_eq!(error_code(&status), Some("resource_exhausted"));
    assert!(
        harness.fixture.discovery.resolved_roots().is_empty(),
        "an oversized request never reaches the application"
    );

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn shutdown_releases_the_port_invalidates_the_token_and_leaves_no_task() {
    let baseline_tasks = Handle::current().metrics().num_alive_tasks();

    let discovered = workspace("/fake/shutdown", Vec::new());
    let mut harness = Harness::start(Fixture::new(vec![discovered])).await;
    let address = harness.address;
    let authorization = harness.authorization.clone();
    let credential = harness.credential.clone();
    let token = harness.token.clone();

    // The server is genuinely serving before the shutdown: a token, an origin and a
    // client that was accepted are not enough on their own.
    harness
        .client
        .list_workspaces(authorized(ListWorkspacesRequest {}, &authorization))
        .await
        .expect("the server serves before it is asked to stop");

    harness.shutdown().await.expect("the server stops cleanly");

    // The credential is invalidated in process memory, not merely unreachable over a
    // socket that closed.
    assert!(
        token.credential().is_none(),
        "a stopped server has no credential to hand out"
    );
    assert!(
        !token.verify_bearer(Some(&authorization)),
        "the credential that worked a moment ago must no longer verify"
    );
    assert_eq!(credential.len(), 64, "the token was a 32-byte CSPRNG value");

    // The listener is closed and the port is free for the next instance.
    assert!(
        tokio::net::TcpStream::connect(address).await.is_err(),
        "the closed listener refuses connections"
    );
    let rebound = tokio::net::TcpListener::bind(address)
        .await
        .expect("the port is released");
    drop(rebound);

    // Nothing the server spawned is still alive: the serve task was awaited, and the
    // count of live tasks returns to what it was before the server started.
    let mut alive = Handle::current().metrics().num_alive_tasks();
    for _ in 0..100 {
        if alive <= baseline_tasks {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        alive = Handle::current().metrics().num_alive_tasks();
    }
    assert!(
        alive <= baseline_tasks,
        "no task may outlive the shutdown: baseline {baseline_tasks}, now {alive}"
    );
}
