//! Bound every request with the configured timeout.
//!
//! `tonic`'s own `Server::timeout` wraps the service and returns a bare
//! `TimeoutExpired` error; what a client observes then depends on how the transport
//! renders that error, and the F0.2 spike did not measure it. This layer is
//! deliberately explicit instead: it turns an expired request into the documented
//! `DEADLINE_EXCEEDED` status with its `deadline_exceeded` `error-code` entry
//! (`ERROR-BOUNDARIES.md` §3.1), which is the same shape every other failure has.
//!
//! It is the outermost layer, so a request cannot spend the timeout budget inside
//! the CORS, guard or service layers and then be answered late.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use http::{Request, Response};
use tonic::body::Body;
use tower::{Layer, Service};

use crate::error_mapping;

/// The layer carrying the configured timeout.
#[derive(Clone, Copy)]
pub(crate) struct RequestTimeoutLayer {
    timeout: Duration,
}

impl RequestTimeoutLayer {
    /// The timeout is validated by [`crate::server::ServerSettings`] (positive), so
    /// this constructor does not repeat the check.
    pub(crate) fn new(timeout: Duration) -> Self {
        Self { timeout }
    }
}

impl<S> Layer<S> for RequestTimeoutLayer {
    type Service = RequestTimeoutService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        RequestTimeoutService {
            inner,
            timeout: self.timeout,
        }
    }
}

#[derive(Clone)]
pub(crate) struct RequestTimeoutService<S> {
    inner: S,
    timeout: Duration,
}

impl<S> Service<Request<Body>> for RequestTimeoutService<S>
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
        let timeout = self.timeout;
        let future = self.inner.call(request);

        Box::pin(async move {
            match tokio::time::timeout(timeout, future).await {
                Ok(result) => result,
                Err(_elapsed) => Ok(error_mapping::deadline_exceeded().into_http::<Body>()),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;
    use tonic::Status;

    /// A service that never answers, so the timeout is the only thing that can
    /// decide the outcome.
    #[derive(Clone)]
    struct Pending;

    impl Service<Request<Body>> for Pending {
        type Response = Response<Body>;
        type Error = Infallible;
        type Future = std::future::Pending<Result<Response<Body>, Infallible>>;

        fn poll_ready(&mut self, _context: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn call(&mut self, _request: Request<Body>) -> Self::Future {
            std::future::pending()
        }
    }

    /// An expired request becomes `DEADLINE_EXCEEDED` with the documented
    /// `error-code`, not a bare transport error.
    #[tokio::test]
    async fn an_expired_request_becomes_deadline_exceeded() {
        let mut service = RequestTimeoutLayer::new(Duration::from_millis(20)).layer(Pending);
        let response = service
            .call(Request::new(Body::empty()))
            .await
            .expect("the layer answers instead of erroring");

        assert_eq!(
            response
                .headers()
                .get("grpc-status")
                .and_then(|value| value.to_str().ok()),
            Some("4"),
            "grpc-status 4 is DEADLINE_EXCEEDED"
        );
        let status = response
            .extensions()
            .get::<Status>()
            .expect("the mapped status is in the response");
        assert_eq!(status.code(), tonic::Code::DeadlineExceeded);
        assert_eq!(
            status
                .metadata()
                .get(error_mapping::ERROR_CODE_METADATA_KEY)
                .and_then(|value| value.to_str().ok()),
            Some("deadline_exceeded")
        );
    }
}
