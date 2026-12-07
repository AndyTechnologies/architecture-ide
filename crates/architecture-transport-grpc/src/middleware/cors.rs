//! The CORS layer: mandatory, explicit and not a rejection control.
//!
//! Two measured facts shape this configuration
//! (`docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md` §2 G-6, §5, §6):
//!
//! 1. **Without a `CorsLayer` placed outside `GrpcWebLayer`, the WebView cannot call
//!    at all.** `tonic-web` alone answered preflight with `HTTP/1.1 400 Bad Request`
//!    and the real WebKitGTK run failed with `TypeError Load failed` for every call.
//!    The layer is therefore part of the server, not an option.
//! 2. **CORS does not reject a foreign origin server-side.** With
//!    `origin: http://evil.example` the preflight and the actual POST both returned
//!    `200`, only without an allow header. The browser discards the response; the
//!    server still served the request. That is why the explicit check in
//!    [`super::security`] exists and why nothing here is described as authorization.
//!
//! The configuration is the one the spike measured as working:
//! `access-control-allow-headers: content-type, authorization, x-grpc-web,
//! x-user-agent, grpc-timeout`, `access-control-allow-methods: POST, OPTIONS`, the
//! exact origin echoed, and the `grpc-*` headers exposed so a frontend can read a
//! status. There is no wildcard and no `allow-credentials`: the token travels in the
//! `authorization` header, not in a cookie, so credentials mode is unnecessary and
//! allowing it would widen what a browser sends.

use http::HeaderValue;
use http::Method;
use http::header::{self, HeaderName};
use tower_http::cors::CorsLayer;

/// Build the CORS layer for an explicit origin list.
///
/// The list is never empty and never contains `*`: [`crate::server::ServerSettings`]
/// refuses both, so this function has no fallible path.
pub(crate) fn cors_layer(origins: &[HeaderValue]) -> CorsLayer {
    CorsLayer::new()
        .allow_origin(origins.to_vec())
        .allow_methods([Method::POST, Method::OPTIONS])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            // The gRPC-Web marker header and the browser-injected user agent.
            HeaderName::from_static("x-grpc-web"),
            HeaderName::from_static("x-user-agent"),
            // A client-supplied deadline; allowed by the measured configuration.
            HeaderName::from_static("grpc-timeout"),
        ])
        // gRPC-Web carries the status in trailers, and the browser only exposes the
        // headers this names. Without them a frontend cannot read a failure.
        .expose_headers([
            HeaderName::from_static("grpc-status"),
            HeaderName::from_static("grpc-message"),
            HeaderName::from_static("grpc-status-details-bin"),
        ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::settings::{DESKTOP_ALLOWED_ORIGINS, ServerSettings};

    /// The layer is built from the settings' list, with no wildcard entry.
    #[test]
    fn the_layer_is_built_from_an_explicit_origin_list() {
        let settings = ServerSettings::for_desktop();
        let origins = settings.allowed_origins();
        assert_eq!(origins.len(), DESKTOP_ALLOWED_ORIGINS.len());
        for origin in origins {
            assert_ne!(origin.to_str().expect("an ASCII origin"), "*");
        }

        // Building the layer is not fallible; the assertion is that it consumes the
        // same list the settings validated, so a caller cannot smuggle a wildcard.
        let _layer = cors_layer(origins);
    }
}
