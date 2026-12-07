//! The explicit Host / Origin / token guard.
//!
//! This layer is the rejection control, and it exists because the CORS layer is not
//! one. The F0.2 spike measured that a request with a foreign `Origin` reached the
//! handler and was served with `200`; the browser refused to hand the response to
//! the page, but a non-browser local client ignores CORS entirely. So the three
//! checks below run before dispatch and answer with the documented status:
//!
//! | Check | Refusal | Why |
//! | --- | --- | --- |
//! | `Host` / `:authority` equals the bound loopback authority | `PERMISSION_DENIED` | `S-4`, threat `T3`/`T6`: DNS rebinding and virtual-host tricks |
//! | `Origin`, when present, is in the allowlist | `PERMISSION_DENIED` | `S-5`, threat `T4`/`T7`: a foreign page must not drive the API |
//! | `authorization: Bearer <credential>` verifies in constant time | `UNAUTHENTICATED` | `S-2`/`S-3`, threat `T1`/`T5` |
//!
//! # The Host check reads two places
//!
//! An HTTP/1.1 request carries `Host`; an HTTP/2 request carries `:authority`, which
//! hyper exposes as the request URI's authority. The layer checks the authority when
//! the URI has one and the `Host` header otherwise, so the same rule holds on both
//! transports rather than only on the one a browser uses.
//!
//! # A request with no `Origin` is allowed through
//!
//! Native gRPC clients — including the tests' and the spike's — send no `Origin`
//! header at all, and the spike's native path was a supported transport. Absence is
//! therefore not a violation; the token still applies to every request. Only a
//! *present and unexpected* origin is refused.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use http::{HeaderValue, Request, Response, header};
use tonic::Status;
use tonic::body::Body;
use tower::{Layer, Service};

use crate::error_mapping::{self, DeniedHeader};
use crate::server::ServerToken;

/// Wraps the service set in the explicit checks.
#[derive(Clone)]
pub(crate) struct SecurityLayer {
    policy: Arc<SecurityPolicy>,
}

impl SecurityLayer {
    /// `expected_host` is the bound loopback authority (`127.0.0.1:<port>`), not a
    /// caller-supplied hostname: the listener's own address is the only expected
    /// value.
    pub(crate) fn new(
        expected_host: String,
        allowed_origins: Vec<HeaderValue>,
        token: ServerToken,
    ) -> Self {
        Self {
            policy: Arc::new(SecurityPolicy {
                expected_host,
                allowed_origins,
                token,
            }),
        }
    }
}

impl<S> Layer<S> for SecurityLayer {
    type Service = SecurityService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        SecurityService {
            inner,
            policy: self.policy.clone(),
        }
    }
}

struct SecurityPolicy {
    expected_host: String,
    allowed_origins: Vec<HeaderValue>,
    token: ServerToken,
}

impl SecurityPolicy {
    fn check<B>(&self, request: &Request<B>) -> Result<(), Status> {
        self.check_host(request)?;
        self.check_origin(request)?;
        self.check_token(request)
    }

    /// The request must name the bound authority, in whichever place its protocol
    /// carries it.
    fn check_host<B>(&self, request: &Request<B>) -> Result<(), Status> {
        let presented = request
            .uri()
            .authority()
            .map(http::uri::Authority::as_str)
            .or_else(|| {
                request
                    .headers()
                    .get(header::HOST)
                    .and_then(|value| value.to_str().ok())
            });

        match presented {
            Some(host) if host.eq_ignore_ascii_case(&self.expected_host) => Ok(()),
            _ => Err(error_mapping::permission_denied(DeniedHeader::Host)),
        }
    }

    /// A present origin must be on the list. Absence is the native gRPC path.
    fn check_origin<B>(&self, request: &Request<B>) -> Result<(), Status> {
        match request.headers().get(header::ORIGIN) {
            None => Ok(()),
            Some(origin) if self.allowed_origins.contains(origin) => Ok(()),
            Some(_) => Err(error_mapping::permission_denied(DeniedHeader::Origin)),
        }
    }

    fn check_token<B>(&self, request: &Request<B>) -> Result<(), Status> {
        let authorization = request
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok());
        if self.token.verify_bearer(authorization) {
            Ok(())
        } else {
            Err(error_mapping::unauthenticated())
        }
    }
}

/// The guard as a tower service.
#[derive(Clone)]
pub(crate) struct SecurityService<S> {
    inner: S,
    policy: Arc<SecurityPolicy>,
}

impl<S> Service<Request<Body>> for SecurityService<S>
where
    S: Service<Request<Body>, Response = Response<Body>>,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
{
    type Response = Response<Body>;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(context)
    }

    fn call(&mut self, request: Request<Body>) -> Self::Future {
        if let Err(status) = self.policy.check(&request) {
            // A header-only gRPC response: the status is in `grpc-status`, which is
            // where the spike observed failing calls carry it on both transports.
            return Box::pin(std::future::ready(Ok(status.into_http::<Body>())));
        }

        Box::pin(self.inner.call(request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> SecurityPolicy {
        SecurityPolicy {
            expected_host: "127.0.0.1:43210".to_string(),
            allowed_origins: vec![HeaderValue::from_static("http://localhost:1420")],
            token: ServerToken::generate().expect("the OS CSPRNG answers"),
        }
    }

    fn request(headers: &[(&str, &str)]) -> Request<()> {
        let mut request = Request::new(());
        for (name, value) in headers {
            request.headers_mut().insert(
                http::HeaderName::from_bytes(name.as_bytes()).expect("a header name"),
                HeaderValue::from_str(value).expect("an ASCII header value"),
            );
        }
        request
    }

    /// The bound authority is the only accepted host, whether it arrives as the
    /// `Host` header (HTTP/1.1) or as the URI authority (HTTP/2).
    #[test]
    fn only_the_bound_authority_is_an_acceptable_host() {
        let policy = policy();

        assert!(
            policy
                .check_host(&request(&[("host", "127.0.0.1:43210")]))
                .is_ok()
        );
        for refused in ["evil.example", "127.0.0.1:1", "localhost:43210", ""] {
            let status = policy
                .check_host(&request(&[("host", refused)]))
                .expect_err("a foreign host is refused");
            assert_eq!(status.code(), tonic::Code::PermissionDenied);
        }
        assert!(
            policy.check_host(&request(&[])).is_err(),
            "a request that names no host is refused"
        );

        let mut with_authority = request(&[]);
        *with_authority.uri_mut() =
            "http://127.0.0.1:43210/architecture.v1.WorkspaceService/ListWorkspaces"
                .parse()
                .expect("a URI");
        assert!(policy.check_host(&with_authority).is_ok());
    }

    /// The origin allowlist refuses an unexpected value and permits absence.
    #[test]
    fn an_unexpected_origin_is_refused_and_absence_is_the_native_path() {
        let policy = policy();

        assert!(policy.check_origin(&request(&[])).is_ok());
        assert!(
            policy
                .check_origin(&request(&[("origin", "http://localhost:1420")]))
                .is_ok()
        );
        let status = policy
            .check_origin(&request(&[("origin", "http://evil.example")]))
            .expect_err("a foreign origin is refused");
        assert_eq!(status.code(), tonic::Code::PermissionDenied);
    }

    /// The token check is the third control and it does not accept a bare
    /// credential, another scheme or a wrong value.
    #[test]
    fn the_token_is_required_in_bearer_form() {
        let policy = policy();
        let bearer = policy.token.bearer().expect("a fresh bearer value");

        assert!(
            policy
                .check_token(&request(&[("authorization", &bearer)]))
                .is_ok()
        );
        let credential = policy.token.credential().expect("a credential").to_string();
        let cases = [String::new(), "Bearer 00".to_string(), credential];
        for refused in &cases {
            let status = policy
                .check_token(&request(&[("authorization", refused.as_str())]))
                .expect_err("the credential is required");
            assert_eq!(status.code(), tonic::Code::Unauthenticated);
        }
    }

    /// The checks are ordered: a foreign host is reported as such even when the token
    /// is also absent, so a client is told the first thing it got wrong.
    #[test]
    fn the_host_is_checked_before_the_token() {
        let policy = policy();
        let status = policy
            .check(&request(&[("host", "evil.example")]))
            .expect_err("refused");
        assert_eq!(status.code(), tonic::Code::PermissionDenied);
    }
}
