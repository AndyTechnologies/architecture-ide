//! The security controls, each exercised against a real listener.
//!
//! These tests exist because the F0.2 spike measured that the CORS layer does *not*
//! reject a foreign origin server-side: it serves the request and merely withholds
//! the allow header, so the browser discards the response. The rejection has to be
//! an explicit check, and [`a_foreign_origin_is_permission_denied_by_an_explicit_check`]
//! is the test that proves it exists.

mod support;

use architecture_transport_grpc::generated::ListWorkspacesRequest;
use support::{
    Fixture, Harness, LIST_WORKSPACES_PATH, authorized, authorized_from, body_contains, error_code,
    grpc_web_post, grpc_web_preflight, header_value, raw_exchange, status_line, workspace,
};
use tonic::Code;

const DEV_ORIGIN: &str = "http://localhost:1420";
const FOREIGN_ORIGIN: &str = "http://evil.example";

#[tokio::test]
async fn a_missing_token_is_unauthenticated() {
    let mut harness = Harness::start(Fixture::new(Vec::new())).await;

    let status = harness
        .client
        .list_workspaces(tonic::Request::new(ListWorkspacesRequest {}))
        .await
        .expect_err("a request without a token is refused");

    assert_eq!(status.code(), Code::Unauthenticated);
    assert_eq!(error_code(&status), Some("unauthenticated"));

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn a_wrong_token_is_unauthenticated() {
    let mut harness = Harness::start(Fixture::new(Vec::new())).await;

    let wrong = authorized(
        ListWorkspacesRequest {},
        "Bearer 0000000000000000000000000000000000000000000000000000000000000000",
    );
    let status = harness
        .client
        .list_workspaces(wrong)
        .await
        .expect_err("a wrong token is refused");
    assert_eq!(status.code(), Code::Unauthenticated);
    assert_eq!(error_code(&status), Some("unauthenticated"));

    // A credential of the right length but one byte different, and a header that is
    // not a bearer credential at all, take the same path.
    let mut mutated = harness.credential.clone().into_bytes();
    if let Some(last) = mutated.last_mut() {
        *last = if *last == b'0' { b'1' } else { b'0' };
    }
    let near_miss = String::from_utf8(mutated).expect("hex is ASCII");
    let status = harness
        .client
        .list_workspaces(authorized(
            ListWorkspacesRequest {},
            &format!("Bearer {near_miss}"),
        ))
        .await
        .expect_err("a near-miss token is refused");
    assert_eq!(status.code(), Code::Unauthenticated);

    let status = harness
        .client
        .list_workspaces(authorized(ListWorkspacesRequest {}, "Basic abc"))
        .await
        .expect_err("another scheme is refused");
    assert_eq!(status.code(), Code::Unauthenticated);

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn a_foreign_origin_is_permission_denied_by_an_explicit_check() {
    let harness_fixture = Fixture::new(vec![workspace("/fake/origin", Vec::new())]);
    let mut harness = Harness::start(harness_fixture).await;
    let authorization = harness.authorization.clone();

    let status = harness
        .client
        .list_workspaces(authorized_from(
            ListWorkspacesRequest {},
            &authorization,
            FOREIGN_ORIGIN,
        ))
        .await
        .expect_err("a foreign origin is refused");

    assert_eq!(status.code(), Code::PermissionDenied);
    assert_eq!(error_code(&status), Some("permission_denied"));
    assert!(
        harness.fixture.discovery.resolved_roots().is_empty(),
        "the check must run before the service, not after it"
    );

    // The allowed origin is not refused: the check is an allowlist, not a ban.
    harness
        .client
        .list_workspaces(authorized_from(
            ListWorkspacesRequest {},
            &authorization,
            DEV_ORIGIN,
        ))
        .await
        .expect("an allowed origin reaches the service");

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn a_foreign_host_is_permission_denied() {
    let harness_fixture = Fixture::new(vec![workspace("/fake/host", Vec::new())]);
    let harness = Harness::start(harness_fixture).await;

    // HTTP/1.1 is where a rebinding attack presents a Host header, so the check is
    // exercised there: the authority of an h2 request is the same fact in another
    // header.
    let refusal = raw_exchange(
        harness.address,
        grpc_web_post(
            LIST_WORKSPACES_PATH,
            "evil.example",
            Some(&harness.authorization),
            Some(DEV_ORIGIN),
            &[],
        ),
    )
    .await;

    assert!(
        header_value(&refusal, "grpc-status").as_deref() == Some("7"),
        "a foreign Host must be PERMISSION_DENIED: {}",
        status_line(&refusal)
    );
    assert!(
        harness.fixture.discovery.resolved_roots().is_empty(),
        "the Host check must run before the service"
    );

    // The bound authority passes the same check.
    let accepted = raw_exchange(
        harness.address,
        grpc_web_post(
            LIST_WORKSPACES_PATH,
            &harness.expected_host(),
            Some(&harness.authorization),
            Some(DEV_ORIGIN),
            &[],
        ),
    )
    .await;
    assert!(
        body_contains(&accepted, "grpc-status:0"),
        "the bound host is accepted: {}",
        status_line(&accepted)
    );

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn a_grpc_web_call_over_http1_succeeds_with_the_cors_layer() {
    let harness_fixture = Fixture::new(vec![workspace("/fake/web", Vec::new())]);
    let harness = Harness::start(harness_fixture).await;

    // Preflight from an allowed origin: the CORS layer answers it, echoing exactly
    // that origin and naming only the headers and methods gRPC-Web needs.
    let preflight = raw_exchange(
        harness.address,
        grpc_web_preflight(LIST_WORKSPACES_PATH, &harness.expected_host(), DEV_ORIGIN),
    )
    .await;
    assert!(
        status_line(&preflight).contains("200"),
        "preflight from an allowed origin succeeds: {}",
        status_line(&preflight)
    );
    assert_eq!(
        header_value(&preflight, "access-control-allow-origin").as_deref(),
        Some(DEV_ORIGIN),
        "the exact origin is echoed, never a wildcard"
    );
    let methods = header_value(&preflight, "access-control-allow-methods").unwrap_or_default();
    assert!(methods.contains("POST") && methods.contains("OPTIONS"));
    let headers = header_value(&preflight, "access-control-allow-headers").unwrap_or_default();
    assert!(headers.contains("x-grpc-web") && headers.contains("authorization"));
    assert!(
        header_value(&preflight, "access-control-allow-credentials").is_none(),
        "credentials are not required and must not be allowed"
    );

    // Preflight from a foreign origin still returns 200 without an allow header.
    // That is the measured behaviour S-5 records: CORS withholds the response, it
    // does not refuse the request, which is why the Origin check above exists.
    let foreign_preflight = raw_exchange(
        harness.address,
        grpc_web_preflight(
            LIST_WORKSPACES_PATH,
            &harness.expected_host(),
            FOREIGN_ORIGIN,
        ),
    )
    .await;
    assert!(
        status_line(&foreign_preflight).contains("200"),
        "the CORS layer does not reject: {}",
        status_line(&foreign_preflight)
    );
    assert!(
        header_value(&foreign_preflight, "access-control-allow-origin").is_none(),
        "and it grants nothing to a foreign origin"
    );

    // The actual unary call over HTTP/1.1: this is the WebView path, and it only
    // works when `accept_http1` is enabled and `GrpcWebLayer` is wired.
    let response = raw_exchange(
        harness.address,
        grpc_web_post(
            LIST_WORKSPACES_PATH,
            &harness.expected_host(),
            Some(&harness.authorization),
            Some(DEV_ORIGIN),
            &[],
        ),
    )
    .await;
    assert!(
        status_line(&response).contains("200"),
        "the gRPC-Web POST is served: {}",
        status_line(&response)
    );
    assert_eq!(
        header_value(&response, "access-control-allow-origin").as_deref(),
        Some(DEV_ORIGIN)
    );
    assert!(
        body_contains(&response, "grpc-status:0"),
        "the trailer frame reports success"
    );

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn a_foreign_origin_over_http1_is_refused_before_the_service() {
    let harness_fixture = Fixture::new(vec![workspace("/fake/web-origin", Vec::new())]);
    let harness = Harness::start(harness_fixture).await;

    // The same foreign origin the CORS layer only withholds from: here the explicit
    // server check decides, and it refuses with the documented status.
    let response = raw_exchange(
        harness.address,
        grpc_web_post(
            LIST_WORKSPACES_PATH,
            &harness.expected_host(),
            Some(&harness.authorization),
            Some(FOREIGN_ORIGIN),
            &[],
        ),
    )
    .await;

    assert!(
        header_value(&response, "grpc-status").as_deref() == Some("7"),
        "a foreign origin is PERMISSION_DENIED on the gRPC-Web path too: {}",
        status_line(&response)
    );
    assert!(harness.fixture.discovery.resolved_roots().is_empty());

    harness.shutdown().await.expect("the server stops cleanly");
}

#[tokio::test]
async fn native_grpc_and_grpc_web_share_one_listener() {
    let discovered = workspace("/fake/both", Vec::new());
    let mut harness = Harness::start(Fixture::new(vec![discovered.clone()])).await;
    let authorization = harness.authorization.clone();
    let address = harness.address;

    // Native gRPC over HTTP/2 on the same address the web path uses.
    let native = harness
        .client
        .list_workspaces(authorized(ListWorkspacesRequest {}, &authorization))
        .await
        .expect("the native path works on the shared listener")
        .into_inner();
    assert!(native.workspaces.is_empty());

    // gRPC-Web over HTTP/1.1 on that very address.
    let web = raw_exchange(
        address,
        grpc_web_post(
            LIST_WORKSPACES_PATH,
            &harness.expected_host(),
            Some(&authorization),
            Some(DEV_ORIGIN),
            &[],
        ),
    )
    .await;
    assert!(
        body_contains(&web, "grpc-status:0"),
        "both transports answer on one port: {}",
        status_line(&web)
    );

    harness.shutdown().await.expect("the server stops cleanly");
}
