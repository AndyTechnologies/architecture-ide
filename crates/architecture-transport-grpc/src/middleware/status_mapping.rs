//! Rewrite the one status the transport decides for itself.
//!
//! tonic enforces `max_decoding_message_size` inside the generated service and
//! reports the overrun as `OutOfRange` (code 11). The F0.2 spike measured exactly
//! that (`LOCAL-SERVER-SECURITY.md` §3.3 point 3, `GRPC-WEB-COMPATIBILITY.md` §6):
//! `1 MiB` passed, `4 MiB` failed with `code=OutOfRange code_num=11`, not
//! `RESOURCE_EXHAUSTED`. `ERROR-BOUNDARIES.md` §3.1 maps a quota failure to
//! `RESOURCE_EXHAUSTED` / `resource_exhausted`, and `S-10` records that the code was
//! an open decision; this slice closes it by mapping the transport's code to the
//! documented one rather than passing the transport's decision through.
//!
//! The layer sits immediately above the services and inside `GrpcWebLayer`, so it
//! sees the native response (the `Status` is in the response extensions) before
//! gRPC-Web framing is applied to it. Nothing else about a status is touched: a
//! `NOT_FOUND` or a `PERMISSION_DENIED` keeps its code and its metadata.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use http::{Request, Response};
use tonic::Status;
use tonic::body::Body;
use tower::{Layer, Service};

use crate::error_mapping;

/// The layer that owns the `OutOfRange` rewrite.
#[derive(Clone, Copy, Default)]
pub(crate) struct StatusMappingLayer;

impl StatusMappingLayer {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl<S> Layer<S> for StatusMappingLayer {
    type Service = StatusMappingService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        StatusMappingService { inner }
    }
}

#[derive(Clone)]
pub(crate) struct StatusMappingService<S> {
    inner: S,
}

impl<S> Service<Request<Body>> for StatusMappingService<S>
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
        let future = self.inner.call(request);
        Box::pin(async move {
            let response = future.await?;
            Ok(remap(response))
        })
    }
}

fn remap(mut response: Response<Body>) -> Response<Body> {
    let Some(status) = response.extensions_mut().remove::<Status>() else {
        return response;
    };

    if status.code() == tonic::Code::OutOfRange {
        return error_mapping::request_too_large().into_http();
    }

    response.extensions_mut().insert(status);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use tonic::metadata::{MetadataMap, MetadataValue};

    fn status_code(response: &Response<Body>) -> Option<String> {
        response
            .headers()
            .get("grpc-status")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    }

    /// The transport's `OutOfRange` becomes the documented status and carries the
    /// allowlisted `error-code`, so a client branches on one token.
    #[test]
    fn an_out_of_range_failure_becomes_resource_exhausted() {
        let response = Status::out_of_range("decoded message length too large").into_http::<Body>();
        let remapped = remap(response);

        assert_eq!(status_code(&remapped).as_deref(), Some("8"));
        let status = remapped
            .extensions()
            .get::<Status>()
            .expect("the mapped status is in the response");
        assert_eq!(status.code(), tonic::Code::ResourceExhausted);
        assert_eq!(
            status
                .metadata()
                .get(error_mapping::ERROR_CODE_METADATA_KEY)
                .and_then(|value| value.to_str().ok()),
            Some("resource_exhausted")
        );
        assert!(
            !status.message().contains("4194304") && !status.message().contains("4194309"),
            "the configured limit must not be echoed to the client: {}",
            status.message()
        );
    }

    /// Any other status is preserved untouched, metadata included: the layer is a
    /// mapping, not a filter.
    #[test]
    fn every_other_status_is_preserved() {
        let mut metadata = MetadataMap::new();
        metadata.insert(
            "error-code",
            MetadataValue::from_static("permission_denied"),
        );
        let response = Status::with_metadata(
            tonic::Code::PermissionDenied,
            "origin not allowed",
            metadata,
        )
        .into_http::<Body>();

        let remapped = remap(response);
        assert_eq!(status_code(&remapped).as_deref(), Some("7"));
        let status = remapped
            .extensions()
            .get::<Status>()
            .expect("the status survives");
        assert_eq!(status.code(), tonic::Code::PermissionDenied);
        assert_eq!(
            status
                .metadata()
                .get(error_mapping::ERROR_CODE_METADATA_KEY)
                .and_then(|value| value.to_str().ok()),
            Some("permission_denied")
        );
    }

    /// A successful response has no status extension and is returned as it was.
    #[test]
    fn a_successful_response_is_untouched() {
        let response = Response::new(Body::empty());
        let remapped = remap(response);
        assert!(remapped.extensions().get::<Status>().is_none());
    }
}
