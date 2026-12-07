//! What the server is allowed to bind, allow, accept and wait for.
//!
//! A desktop shell must not be able to change the security-relevant part of the
//! transport by accident, so this type has exactly one constructor for the host —
//! [`ServerSettings::for_desktop`] — and every other setter validates its input and
//! reports a typed refusal instead of accepting it.
//!
//! | Setting | Desktop value | Refusal |
//! | --- | --- | --- |
//! | bind address | `127.0.0.1:0` | any non-loopback address, and any fixed port |
//! | origin allowlist | the two Tauri origins plus the dev origin | an empty list, a wildcard, a malformed header value |
//! | decoded message size | 4 MiB | zero, and anything above the measured 4 MiB |
//! | request timeout | 30 s | zero |
//!
//! The bind rules are the binding constraint, not a preference: `S7`/`S12` say
//! loopback only, an OS-assigned ephemeral port, never `0.0.0.0` and never a fixed
//! port. The spike's background is in `LOCAL-SERVER-SECURITY.md` §2 (T1/T2): a fixed
//! port is scannable and squattable, and a public bind is reachable from the network,
//! which no control in this crate is designed to face.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use http::HeaderValue;

/// The decoded message limit the F0.2 spike measured as working (1 MiB passed, 4 MiB
/// failed at the transport's own limit).
///
/// It is both the default and the ceiling: accepting a larger configured value would
/// let a caller raise a resource-exhaustion control beyond what was measured.
pub const DEFAULT_MAX_DECODING_MESSAGE_SIZE: usize = 4 * 1024 * 1024;

/// The largest decoded message size this server will accept as a configuration.
pub const MAX_DECODING_MESSAGE_SIZE_CEILING: usize = 4 * 1024 * 1024;

/// How long a request may take before the server answers `DEADLINE_EXCEEDED`.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// The origins the desktop host allows until F7 observes the per-platform set.
///
/// `tauri://localhost` and `http://tauri.localhost` are Tauri's asset origins; the
/// dev origin is the one the spike served its WebView page from. The final
/// per-platform list is F7's, fixed from observed behaviour
/// (`LOCAL-SERVER-SECURITY.md` §2, §4) — this list is the F6 default, and it is
/// explicit rather than a wildcard.
pub const DESKTOP_ALLOWED_ORIGINS: [&str; 3] = [
    "tauri://localhost",
    "http://tauri.localhost",
    "http://localhost:1420",
];

/// A rejected setting. Returned instead of silently corrected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// The address is not a loopback address.
    NonLoopbackAddress(SocketAddr),
    /// The address names a fixed port instead of letting the OS assign one.
    FixedPort(SocketAddr),
    /// No origin was supplied. An empty allowlist would refuse every browser client.
    EmptyOriginAllowlist,
    /// `*` was supplied. A wildcard makes the allowlist meaningless.
    WildcardOrigin,
    /// The origin is not a valid HTTP header value.
    InvalidOrigin(String),
    /// The decoded message limit is zero or above the measured ceiling.
    MessageSizeLimit { requested: usize, ceiling: usize },
    /// The timeout is zero, which would refuse every request immediately.
    ZeroTimeout,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::NonLoopbackAddress(address) => {
                write!(formatter, "the server binds loopback only, not {address}")
            }
            SettingsError::FixedPort(address) => write!(
                formatter,
                "port {} is fixed: the OS must assign an ephemeral port (bind port 0)",
                address.port()
            ),
            SettingsError::EmptyOriginAllowlist => {
                formatter.write_str("the origin allowlist must name at least one origin")
            }
            SettingsError::WildcardOrigin => {
                formatter.write_str("a wildcard origin is not an allowlist")
            }
            SettingsError::InvalidOrigin(origin) => {
                write!(formatter, "not a valid origin header value: {origin:?}")
            }
            SettingsError::MessageSizeLimit { requested, ceiling } => write!(
                formatter,
                "a decoded message limit of {requested} bytes is outside 1..={ceiling}"
            ),
            SettingsError::ZeroTimeout => {
                formatter.write_str("the request timeout must be positive")
            }
        }
    }
}

impl std::error::Error for SettingsError {}

/// The transport's configuration: where it binds, who may call it and what it caps.
///
/// Build it with [`ServerSettings::for_desktop`] and adjust with the fallible setters
/// below. There is deliberately no `Default` impl and no public field: a caller
/// cannot produce a bind address, an origin list or a limit that skipped validation.
#[derive(Debug, Clone)]
pub struct ServerSettings {
    bind_address: SocketAddr,
    allowed_origins: Vec<HeaderValue>,
    max_decoding_message_size: usize,
    request_timeout: Duration,
}

impl ServerSettings {
    /// The desktop host's transport settings: loopback, ephemeral port, the desktop
    /// origin list, the measured 4 MiB decode limit and a 30 s request timeout.
    pub fn for_desktop() -> Self {
        Self {
            bind_address: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            allowed_origins: DESKTOP_ALLOWED_ORIGINS
                .iter()
                .map(|origin| HeaderValue::from_static(origin))
                .collect(),
            max_decoding_message_size: DEFAULT_MAX_DECODING_MESSAGE_SIZE,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
        }
    }

    /// Replace the bind address, refusing anything but a loopback ephemeral port.
    pub fn with_bind_address(mut self, address: SocketAddr) -> Result<Self, SettingsError> {
        validate_bind_address(address)?;
        self.bind_address = address;
        Ok(self)
    }

    /// Replace the origin allowlist. The list must be non-empty and explicit.
    pub fn with_allowed_origins<I, S>(mut self, origins: I) -> Result<Self, SettingsError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut allowed: Vec<HeaderValue> = Vec::new();
        for origin in origins {
            let origin = origin.as_ref();
            if origin == "*" {
                return Err(SettingsError::WildcardOrigin);
            }
            if !is_serialized_origin(origin) {
                return Err(SettingsError::InvalidOrigin(origin.to_string()));
            }
            let value = HeaderValue::from_str(origin)
                .map_err(|_| SettingsError::InvalidOrigin(origin.to_string()))?;
            if !allowed.contains(&value) {
                allowed.push(value);
            }
        }
        if allowed.is_empty() {
            return Err(SettingsError::EmptyOriginAllowlist);
        }
        self.allowed_origins = allowed;
        Ok(self)
    }

    /// Cap the decoded request message size. `1..=MAX_DECODING_MESSAGE_SIZE_CEILING`.
    pub fn with_max_decoding_message_size(mut self, bytes: usize) -> Result<Self, SettingsError> {
        if bytes == 0 || bytes > MAX_DECODING_MESSAGE_SIZE_CEILING {
            return Err(SettingsError::MessageSizeLimit {
                requested: bytes,
                ceiling: MAX_DECODING_MESSAGE_SIZE_CEILING,
            });
        }
        self.max_decoding_message_size = bytes;
        Ok(self)
    }

    /// Set how long a request may take.
    pub fn with_request_timeout(mut self, timeout: Duration) -> Result<Self, SettingsError> {
        if timeout.is_zero() {
            return Err(SettingsError::ZeroTimeout);
        }
        self.request_timeout = timeout;
        Ok(self)
    }

    pub fn bind_address(&self) -> SocketAddr {
        self.bind_address
    }

    pub fn allowed_origins(&self) -> &[HeaderValue] {
        &self.allowed_origins
    }

    pub fn max_decoding_message_size(&self) -> usize {
        self.max_decoding_message_size
    }

    pub fn request_timeout(&self) -> Duration {
        self.request_timeout
    }
}

fn validate_bind_address(address: SocketAddr) -> Result<(), SettingsError> {
    if !address.ip().is_loopback() {
        return Err(SettingsError::NonLoopbackAddress(address));
    }
    if address.port() != 0 {
        return Err(SettingsError::FixedPort(address));
    }
    Ok(())
}

/// Whether `origin` is a serialised origin: `scheme://authority`, and nothing else.
///
/// The browser sends exactly that form (`Origin` is not a URL), so an allowlist entry
/// with a path, a query, a fragment or whitespace would never match and would hide a
/// configuration mistake behind a permanent `PERMISSION_DENIED`. The check is
/// structural rather than a full URL parse: this crate needs no URL parser to know
/// that `http://localhost:1420` is an origin and `http://localhost:1420/app` is not.
fn is_serialized_origin(origin: &str) -> bool {
    let Some((scheme, authority)) = origin.split_once("://") else {
        return false;
    };

    let scheme_is_valid = !scheme.is_empty()
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'));
    let authority_is_valid = !authority.is_empty()
        && !authority
            .chars()
            .any(|character| matches!(character, '/' | '?' | '#') || character.is_whitespace());

    scheme_is_valid && authority_is_valid
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv6Addr;

    fn origin_strings(settings: &ServerSettings) -> Vec<String> {
        settings
            .allowed_origins()
            .iter()
            .map(|origin| origin.to_str().expect("an ASCII origin").to_string())
            .collect()
    }

    /// The desktop constructor is the loopback ephemeral default, with every other
    /// control already set to its measured value.
    #[test]
    fn for_desktop_binds_loopback_on_an_ephemeral_port() {
        let settings = ServerSettings::for_desktop();

        assert_eq!(settings.bind_address(), "127.0.0.1:0".parse().unwrap());
        assert!(settings.bind_address().ip().is_loopback());
        assert_eq!(settings.bind_address().port(), 0);
        assert_eq!(
            settings.max_decoding_message_size(),
            DEFAULT_MAX_DECODING_MESSAGE_SIZE
        );
        assert_eq!(settings.request_timeout(), DEFAULT_REQUEST_TIMEOUT);
        assert_eq!(
            origin_strings(&settings),
            DESKTOP_ALLOWED_ORIGINS
                .iter()
                .map(|origin| origin.to_string())
                .collect::<Vec<_>>()
        );
    }

    /// A public or fixed bind is refused rather than corrected, so a host cannot
    /// expose the server by passing an address it read from the environment.
    #[test]
    fn a_public_or_fixed_bind_address_is_refused() {
        for refused in ["0.0.0.0:0", "192.168.1.10:0", "10.0.0.1:8080"] {
            let address: SocketAddr = refused.parse().unwrap();
            let error = ServerSettings::for_desktop()
                .with_bind_address(address)
                .expect_err("a non-loopback address is refused");
            assert!(
                matches!(error, SettingsError::NonLoopbackAddress(_)),
                "unexpected refusal: {error}"
            );
        }

        let fixed: SocketAddr = "127.0.0.1:50051".parse().unwrap();
        let error = ServerSettings::for_desktop()
            .with_bind_address(fixed)
            .expect_err("a fixed port is refused");
        assert_eq!(error, SettingsError::FixedPort(fixed));

        // Loopback, but IPv6: permitted, because the constraint is "loopback only"
        // and the desktop constructor still prefers 127.0.0.1.
        let ipv6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 0);
        let settings = ServerSettings::for_desktop()
            .with_bind_address(ipv6)
            .expect("loopback v6 is still loopback");
        assert_eq!(settings.bind_address(), ipv6);
    }

    /// The allowlist rejects a wildcard, an empty list and a malformed value, and
    /// keeps an explicit list as given (without duplicates).
    #[test]
    fn the_origin_allowlist_must_be_explicit() {
        assert_eq!(
            ServerSettings::for_desktop()
                .with_allowed_origins(["*"])
                .expect_err("a wildcard is refused"),
            SettingsError::WildcardOrigin
        );
        assert_eq!(
            ServerSettings::for_desktop()
                .with_allowed_origins(Vec::<String>::new())
                .expect_err("an empty list is refused"),
            SettingsError::EmptyOriginAllowlist
        );
        assert!(matches!(
            ServerSettings::for_desktop()
                .with_allowed_origins(["http://a b"])
                .expect_err("a malformed value is refused"),
            SettingsError::InvalidOrigin(_)
        ));
        for malformed in [
            "localhost:1420",
            "http://localhost:1420/app",
            "http://",
            "tauri:",
        ] {
            assert!(matches!(
                ServerSettings::for_desktop()
                    .with_allowed_origins([malformed])
                    .expect_err("a value that is not an origin is refused"),
                SettingsError::InvalidOrigin(_)
            ));
        }

        let settings = ServerSettings::for_desktop()
            .with_allowed_origins([
                "http://localhost:1420",
                "tauri://localhost",
                "http://localhost:1420",
            ])
            .expect("an explicit list is accepted");
        assert_eq!(
            origin_strings(&settings),
            vec!["http://localhost:1420", "tauri://localhost"]
        );
    }

    /// The decode limit can be lowered, never raised past the measured ceiling.
    #[test]
    fn the_decode_limit_is_capped_at_the_measured_value() {
        let lowered = ServerSettings::for_desktop()
            .with_max_decoding_message_size(1024)
            .expect("a smaller limit is accepted");
        assert_eq!(lowered.max_decoding_message_size(), 1024);

        let at_ceiling = ServerSettings::for_desktop()
            .with_max_decoding_message_size(MAX_DECODING_MESSAGE_SIZE_CEILING)
            .expect("the ceiling itself is accepted");
        assert_eq!(
            at_ceiling.max_decoding_message_size(),
            MAX_DECODING_MESSAGE_SIZE_CEILING
        );

        for refused in [0, MAX_DECODING_MESSAGE_SIZE_CEILING + 1] {
            assert!(matches!(
                ServerSettings::for_desktop()
                    .with_max_decoding_message_size(refused)
                    .expect_err("an out-of-range limit is refused"),
                SettingsError::MessageSizeLimit { .. }
            ));
        }
    }

    /// A zero timeout would refuse every request, so it is refused as a setting.
    #[test]
    fn a_zero_timeout_is_refused() {
        assert_eq!(
            ServerSettings::for_desktop()
                .with_request_timeout(Duration::ZERO)
                .expect_err("a zero timeout is refused"),
            SettingsError::ZeroTimeout
        );
        let settings = ServerSettings::for_desktop()
            .with_request_timeout(Duration::from_millis(250))
            .expect("a positive timeout is accepted");
        assert_eq!(settings.request_timeout(), Duration::from_millis(250));
    }
}
