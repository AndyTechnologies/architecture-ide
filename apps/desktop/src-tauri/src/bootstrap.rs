//! The host bootstrap: start the local server and publish its endpoint to the WebView.
//!
//! # What this module owns
//!
//! Three things and nothing else: the startup order, the payload the host publishes,
//! and the two guards that decide whether publishing is allowed at all. The business
//! object graph is [`crate::composition`]'s, the listener, the credential and the
//! services are `architecture-transport-grpc`'s, and the runtime and the window are
//! Tauri's.
//!
//! # The startup order
//!
//! 1. `composition` builds the one application state; [`crate::composition::transport_settings`]
//!    gives the desktop transport its validated settings (loopback, ephemeral port,
//!    explicit origin allowlist).
//! 2. [`crate::composition::AppComposition::grpc_server`] hands that state to the three
//!    services, which is the composition root's job: the server takes the services.
//! 3. `GrpcServer::prepare` **binds first** and reads back the port the OS assigned, so
//!    the endpoint exists before any page does. It runs on `tauri::async_runtime`, the
//!    one runtime this process uses — there is no nested `tokio::Runtime` here.
//! 4. `PreparedServer::serve` is spawned on the same runtime; its lifecycle (drain,
//!    token invalidation, port release) belongs to the transport.
//! 5. The window is built from its `tauri.conf.json` entry with an initialization
//!    script, a navigation guard, and nothing else.
//!
//! # Why the payload is not simply injected
//!
//! An initialization script runs in **every page the webview loads**. A remote page
//! that reached the webview would receive the credential if the script published
//! unconditionally, so the generated script publishes only when both guards hold:
//!
//! * `window.top === window.self` — a subframe is never the app frame;
//! * the page origin is one of the transport's allowlisted origins — the same list the
//!   server enforces, so the two cannot disagree.
//!
//! The script is registered for the main frame only; the frame guard is the second,
//! independent check, and it stays because a platform that runs the script in subframes
//! anyway must still publish nothing there.
//!
//! # The credential
//!
//! It is published to `window.__ARCHITECTURE_IDE_BOOTSTRAP__` in memory, once, and never
//! to a URL, a log line, storage or an error message. [`BootstrapPayload`]'s `Debug` is
//! redacted and has no `Display`, and every failure logged here is the transport's own
//! sanitised message (no path, no token). CSP is a webview restriction and the token is
//! not authentication (`LOCAL-SERVER-SECURITY.md` §3.1).

use std::error::Error;
use std::sync::Mutex;
use std::time::Duration;

use architecture_transport_grpc::server::{
    ServerEndpoint, ServerError, ServerSettings, ShutdownHandle,
};
use tauri::{Manager, Url};

use crate::composition::AppComposition;

/// The window the host serves, as `tauri.conf.json` names it.
const MAIN_WINDOW_LABEL: &str = "main";

/// How long the exit path waits for the server to drain before cancelling it.
const SHUTDOWN_DEADLINE: Duration = Duration::from_secs(2);

/// The global property the WebView reads the endpoint and credential from.
pub const BOOTSTRAP_PROPERTY: &str = "__ARCHITECTURE_IDE_BOOTSTRAP__";

/// Version of the published object. A breaking change to its shape bumps this.
const BOOTSTRAP_SCHEMA_VERSION: u32 = 1;

/// What the host publishes: one loopback endpoint and one per-process credential.
///
/// The fields are private and there is no accessor for the credential: the only way out
/// is [`Self::object_literal`], which is what the generated script embeds. `Debug` is
/// redacted so the credential cannot reach a log through a derived format string.
pub struct BootstrapPayload {
    schema_version: u32,
    endpoint: String,
    token: String,
}

impl BootstrapPayload {
    /// Build the payload from the two facts a prepared server exposes.
    fn from_parts(endpoint: impl Into<String>, token: impl Into<String>) -> Self {
        Self {
            schema_version: BOOTSTRAP_SCHEMA_VERSION,
            endpoint: endpoint.into(),
            token: token.into(),
        }
    }

    /// The payload of a prepared server, or `None` when its credential is already gone.
    ///
    /// A stopped server's token no longer authenticates, so publishing it would hand the
    /// page a guaranteed `UNAUTHENTICATED` instead of an honest absence.
    pub fn from_endpoint(endpoint: &ServerEndpoint) -> Option<Self> {
        endpoint
            .token()
            .credential()
            .map(|credential| Self::from_parts(endpoint.uri(), credential))
    }

    /// The published object's schema version.
    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// The loopback endpoint, `http://127.0.0.1:<port>`. Never carries the credential.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// The JSON object literal the script assigns to [`BOOTSTRAP_PROPERTY`].
    ///
    /// Built by hand with one fixed key order rather than through a map, so the
    /// published shape is byte-stable and assertable.
    fn object_literal(&self) -> String {
        format!(
            r#"{{"schemaVersion":{},"endpoint":{},"token":{}}}"#,
            self.schema_version,
            json_string(&self.endpoint),
            json_string(&self.token)
        )
    }
}

impl std::fmt::Debug for BootstrapPayload {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BootstrapPayload")
            .field("schema_version", &self.schema_version)
            .field("endpoint", &self.endpoint)
            .field("token", &"<redacted>")
            .finish()
    }
}

/// Encode a string as a JSON (and therefore JavaScript) string literal.
fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("serialising a string to JSON cannot fail")
}

/// A rejected origin allowlist. Returned instead of a policy that would publish too much.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyError {
    /// No origin was supplied, so the policy could never publish anything.
    EmptyAllowlist,
    /// `*` was supplied. A wildcard is not an allowlist.
    WildcardOrigin,
    /// The entry is not an origin URL.
    UnparsableOrigin(String),
}

impl std::fmt::Display for PolicyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PolicyError::EmptyAllowlist => {
                formatter.write_str("the origin allowlist must name at least one origin")
            }
            PolicyError::WildcardOrigin => {
                formatter.write_str("a wildcard origin is not an allowlist")
            }
            PolicyError::UnparsableOrigin(origin) => {
                write!(formatter, "not an origin URL: {origin:?}")
            }
        }
    }
}

impl Error for PolicyError {}

/// Whether a navigation may proceed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Navigation {
    /// The URL is an allowlisted app page.
    Allow,
    /// The URL is anything else, and the navigation is cancelled.
    Deny,
}

/// Why the script published nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithholdReason {
    /// The script is not running in the top frame.
    NotTheTopFrame,
    /// The page origin is not in the allowlist.
    OriginNotAllowlisted,
}

/// The decision the injected guard makes before it publishes anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Publication {
    /// Both guards held: the payload is published.
    Publish,
    /// At least one guard failed: nothing is published.
    Withhold(WithholdReason),
}

/// The origin and frame policy the injected script and the navigation handler share.
///
/// The allowlist is canonicalised here (scheme, host and explicit port, lower case) so
/// the strings in the generated script and the comparisons in this module are the same
/// strings: a drift between the two would either publish too much or block the app.
#[derive(Debug, Clone)]
pub struct BootstrapPolicy {
    allowed_origins: Vec<String>,
}

impl BootstrapPolicy {
    /// Build the policy from serialized origins, refusing a list that means nothing.
    pub fn new<I, S>(origins: I) -> Result<Self, PolicyError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut allowed_origins: Vec<String> = Vec::new();
        for origin in origins {
            let origin = origin.as_ref();
            if origin == "*" {
                return Err(PolicyError::WildcardOrigin);
            }
            let parsed = Url::parse(origin)
                .map_err(|_| PolicyError::UnparsableOrigin(origin.to_string()))?;
            let canonical = origin_of(&parsed)
                .ok_or_else(|| PolicyError::UnparsableOrigin(origin.to_string()))?;
            if !allowed_origins.contains(&canonical) {
                allowed_origins.push(canonical);
            }
        }

        if allowed_origins.is_empty() {
            return Err(PolicyError::EmptyAllowlist);
        }

        Ok(Self { allowed_origins })
    }

    /// The policy over the transport's own allowlist, so both sides enforce one list.
    pub fn from_settings(settings: &ServerSettings) -> Result<Self, PolicyError> {
        let origins = settings
            .allowed_origins()
            .iter()
            .map(|origin| {
                origin
                    .to_str()
                    .map(str::to_string)
                    .map_err(|_| PolicyError::UnparsableOrigin(format!("{origin:?}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Self::new(origins)
    }

    /// The canonical origins this policy allows, in allowlist order.
    pub fn allowed_origins(&self) -> &[String] {
        &self.allowed_origins
    }

    /// Whether a top-level navigation may proceed. Anything but an app page is refused.
    pub fn decide_navigation(&self, url: &Url) -> Navigation {
        // A URL carrying credentials is never an app page, whatever its host looks like.
        if !url.username().is_empty() || url.password().is_some() {
            return Navigation::Deny;
        }

        match origin_of(url) {
            Some(origin) if self.allows(&origin) => Navigation::Allow,
            _ => Navigation::Deny,
        }
    }

    /// The guard the injected script evaluates: top frame and allowlisted origin.
    ///
    /// `location_origin`, `protocol` and `host` are what the page's own `window.location`
    /// reports, so the caller does not have to resolve the opaque-origin case itself.
    /// This is the Rust statement of the rule the generated JavaScript runs. The
    /// JavaScript must run in the page because the origin is only known at navigation
    /// time; the allowlist it reads comes from this policy, and the script's structure is
    /// asserted by the tests, so the two cannot drift apart silently.
    pub fn decide_publication(
        &self,
        location_origin: &str,
        protocol: &str,
        host: &str,
        is_top_frame: bool,
    ) -> Publication {
        if !is_top_frame {
            return Publication::Withhold(WithholdReason::NotTheTopFrame);
        }
        if !self.allows(&page_origin(location_origin, protocol, host)) {
            return Publication::Withhold(WithholdReason::OriginNotAllowlisted);
        }
        Publication::Publish
    }

    /// Generate the initialization script for one payload.
    ///
    /// The script publishes nothing unless both guards hold and it never writes outside
    /// `window`, so the credential reaches neither a URL nor storage.
    pub fn initialization_script(&self, payload: &BootstrapPayload) -> String {
        let origins = self
            .allowed_origins
            .iter()
            .map(|origin| json_string(origin))
            .collect::<Vec<_>>()
            .join(", ");
        let property = json_string(BOOTSTRAP_PROPERTY);

        let mut script = String::new();
        script.push_str(
            "/* architecture-ide: the local server bootstrap, injected by the desktop \
             host. It publishes the endpoint and credential only in the top frame and \
             only on an allowlisted origin. */\n",
        );
        script.push_str("(function () {\n  \"use strict\";\n");
        script.push_str(&format!("  var allowedOrigins = [{origins}];\n"));
        script.push_str(&format!("  var payload = {};\n", payload.object_literal()));
        script.push_str("  if (window.top !== window.self) { return; }\n");
        script.push_str("  var origin = \"\";\n");
        script.push_str(
            "  try { origin = String(window.location.origin || \"\"); } catch (error) { origin = \"\"; }\n",
        );
        script.push_str(
            "  if (origin === \"\" || origin === \"null\") { origin = String(window.location.protocol) + \"//\" + String(window.location.host); }\n",
        );
        script.push_str("  if (allowedOrigins.indexOf(origin) === -1) { return; }\n");
        script.push_str(&format!(
            "  Object.defineProperty(window, {property}, {{ value: Object.freeze(payload), writable: false, enumerable: false, configurable: false }});\n"
        ));
        script.push_str("}());\n");
        script
    }

    /// Exact match against the canonical allowlist.
    fn allows(&self, origin: &str) -> bool {
        self.allowed_origins.iter().any(|allowed| allowed == origin)
    }
}

/// The serialized origin of a URL, or `None` when it has no host.
///
/// Built from the URL's own components rather than from `Url::origin`, because the
/// desktop asset scheme is not a special scheme: its origin is opaque, and the value
/// the webview reports for `location.origin` is `"null"`. Scheme, host and explicit
/// port are the identity that survives either representation.
fn origin_of(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    if host.is_empty() {
        return None;
    }
    let mut origin = format!("{}://{}", url.scheme(), host);
    if let Some(port) = url.port() {
        origin.push(':');
        origin.push_str(&port.to_string());
    }
    Some(origin)
}

/// The page origin, from what the webview reports, with the opaque case composed.
///
/// The JavaScript guard runs exactly this rule: use `location.origin`; when it is
/// empty or `"null"` (opaque origin), compose `protocol + "//" + host`, which is the
/// same page identity for a custom scheme and cannot be forged by a remote page,
/// because both halves come from the document's own URL.
pub fn page_origin(location_origin: &str, protocol: &str, host: &str) -> String {
    let reported = location_origin.trim();
    if !reported.is_empty() && reported != "null" {
        return reported.to_string();
    }
    format!("{protocol}//{host}")
}

/// The server the host started, kept alive for the life of the app.
///
/// The shutdown handle lives here rather than in a local, because a dropped handle is
/// not a shutdown request: the state is dropped with the app, and the exit path calls
/// [`Self::shutdown_and_drain`] explicitly so the stop is a request and not a side
/// effect of scope.
struct HostServer {
    shutdown: ShutdownHandle,
    served: Mutex<Option<ServedServer>>,
}

/// One running `serve` future and the channel it signals through.
struct ServedServer {
    task: tauri::async_runtime::JoinHandle<()>,
    done: std::sync::mpsc::Receiver<()>,
}

/// What the exit path observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DrainOutcome {
    /// `serve` returned within the deadline: the listener is closed and the port free.
    Drained,
    /// The server had already stopped.
    AlreadyStopped,
    /// The deadline expired; the task was cancelled so nothing is left behind.
    TimedOut,
}

impl HostServer {
    /// Prepare the server, spawn `serve` on Tauri's runtime and keep what the exit path
    /// needs.
    ///
    /// The listener is bound before this returns, so the endpoint is real when it is
    /// published. `serve` is a plain future driven by `tauri::async_runtime` — the one
    /// runtime this process uses — so the transport owns no runtime of its own.
    fn start(composition: &AppComposition) -> Result<StartedServer, ServerError> {
        let settings = crate::composition::transport_settings();
        let prepared = tauri::async_runtime::block_on(composition.grpc_server(settings).prepare())?;
        let endpoint = prepared.endpoint();
        let shutdown = prepared.shutdown_handle();

        let (done_sender, done_receiver) = std::sync::mpsc::channel();
        let task = tauri::async_runtime::spawn(async move {
            if let Err(error) = prepared.serve().await {
                // Sanitised by the transport: no path, no credential.
                eprintln!("architecture-ide: the local server stopped: {error}");
            }
            let _ = done_sender.send(());
        });

        let payload = BootstrapPayload::from_endpoint(&endpoint);
        Ok(StartedServer {
            endpoint,
            payload,
            server: Self {
                shutdown,
                served: Mutex::new(Some(ServedServer {
                    task,
                    done: done_receiver,
                })),
            },
        })
    }

    /// Stop the server and wait for it, bounded by `deadline`.
    ///
    /// Shutdown is requested first, then observed: the transport drains in-flight work
    /// and invalidates the token when `serve` returns. If it does not return in time the
    /// task is cancelled, which drops the prepared server and releases the port — a
    /// failure that is reported, never a task left running past exit.
    fn shutdown_and_drain(&self, deadline: Duration) -> DrainOutcome {
        let served = match self.served.lock() {
            Ok(mut slot) => slot.take(),
            // The only code holding this lock takes the value and returns; a poisoned
            // lock still has a value to take, and no lock is unwrapped here.
            Err(poisoned) => poisoned.into_inner().take(),
        };
        let Some(served) = served else {
            return DrainOutcome::AlreadyStopped;
        };

        self.shutdown.shutdown();
        match served.done.recv_timeout(deadline) {
            Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => DrainOutcome::Drained,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                served.task.abort();
                DrainOutcome::TimedOut
            }
        }
    }
}

/// A server that was prepared and is already serving on Tauri's runtime.
struct StartedServer {
    /// The address and credential of the running server.
    endpoint: ServerEndpoint,
    /// The payload to publish, or `None` if the credential was already gone.
    payload: Option<BootstrapPayload>,
    /// The running server, kept for the exit path.
    server: HostServer,
}

/// Start the local server, publish its endpoint to the window, and register the window.
///
/// Called once from Tauri's setup hook, and fallible on purpose. During F7–F8 the
/// deprecated IPC channel is what the frontend used, so a transport that could not
/// start was only logged and the window opened anyway. After F9 there is no IPC channel
/// and no frontend caller left, so tolerance would now mean a window in which every
/// action is impossible: a host that could not open its server does not start as if it
/// had. The transport's error leaves this function, `setup` returns it, and `run`'s
/// `Builder::build(...).expect(...)` aborts startup instead of opening a window that has
/// nothing to talk to. The message stays the transport's own sanitised one — the bind
/// failure, never a credential and never a filesystem path.
pub fn install(app: &mut tauri::App, composition: &AppComposition) -> Result<(), Box<dyn Error>> {
    // One allowlist for both sides: the transport validates it, the policy canonicalises
    // it, and the generated script and the navigation handler both read the result.
    let settings = crate::composition::transport_settings();
    let policy = BootstrapPolicy::from_settings(&settings)?;

    // Sanitised by the transport: the bind address or a token refusal, never a
    // credential and never a filesystem path — and fatal, because a window that cannot
    // reach the engine can do nothing at all.
    let started = HostServer::start(composition)?;

    // The endpoint is a loopback address, not a credential: logging it makes the bound
    // port observable without ever putting the token in a log.
    eprintln!(
        "architecture-ide: the local server is listening on {}",
        started.endpoint.uri()
    );
    app.manage(started.server);

    // `None` here is a different fact from a failed bind: the server is live but its
    // credential was already invalidated, so there is an endpoint and nothing to publish.
    let payload = started.payload;

    let window_config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_WINDOW_LABEL)
        .cloned()
        .ok_or_else(|| {
            std::io::Error::other(format!(
                "tauri.conf.json declares no {MAIN_WINDOW_LABEL} window"
            ))
        })?;

    let navigation_policy = policy.clone();
    let mut window = tauri::WebviewWindowBuilder::from_config(app.handle(), &window_config)?
        .on_navigation(move |url| navigation_policy.decide_navigation(url) == Navigation::Allow);

    if let Some(payload) = &payload {
        window = window.initialization_script(policy.initialization_script(payload));
    }

    window.build()?;
    Ok(())
}

/// Stop the server on the way out, from Tauri's exit event.
///
/// The call is bounded (see [`SHUTDOWN_DEADLINE`]) so a wedged stream cannot hold the
/// exit, and the transport's own lifecycle invalidates the token and releases the port
/// when `serve` returns.
pub fn shutdown(app: &tauri::AppHandle) {
    let Some(server) = app.try_state::<HostServer>() else {
        // The app is shutting down before setup completed. A server that never started
        // is not a case here: it failed closed in `install`, so startup aborted before
        // any exit event.
        return;
    };

    if server.shutdown_and_drain(SHUTDOWN_DEADLINE) == DrainOutcome::TimedOut {
        eprintln!(
            "architecture-ide: the local server did not drain within {SHUTDOWN_DEADLINE:?}; its task was cancelled"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::Url;

    fn desktop_policy() -> BootstrapPolicy {
        BootstrapPolicy::new([
            "tauri://localhost",
            "http://tauri.localhost",
            "http://localhost:1420",
        ])
        .expect("the desktop allowlist is valid")
    }

    fn payload() -> BootstrapPayload {
        BootstrapPayload::from_parts("http://127.0.0.1:45123", "0".repeat(64))
    }

    #[test]
    fn the_payload_is_the_documented_shape() {
        let payload = payload();

        assert_eq!(payload.schema_version(), 1);
        assert_eq!(payload.endpoint(), "http://127.0.0.1:45123");
        assert_eq!(
            payload.object_literal(),
            format!(
                r#"{{"schemaVersion":1,"endpoint":"http://127.0.0.1:45123","token":"{}"}}"#,
                "0".repeat(64)
            )
        );
        assert_eq!(payload.token.len(), 64);
    }

    #[test]
    fn the_payload_never_shows_the_credential_in_debug_output() {
        let payload = payload();
        let debug = format!("{payload:?}");

        assert!(debug.contains("<redacted>"));
        assert!(!debug.contains(&payload.token));
        assert!(!debug.contains(&payload.token[..8]));
        assert!(debug.contains("http://127.0.0.1:45123"));
    }

    #[test]
    fn the_payload_comes_from_the_prepared_endpoint_and_is_withheld_once_the_credential_dies() {
        let composition = crate::composition::build();
        let settings = crate::composition::transport_settings();
        let prepared = tauri::async_runtime::block_on(composition.grpc_server(settings).prepare())
            .expect("the loopback listener binds");

        let endpoint = prepared.endpoint();
        let payload =
            BootstrapPayload::from_endpoint(&endpoint).expect("a live endpoint is publishable");

        assert_eq!(payload.endpoint(), endpoint.uri());
        assert!(
            payload.endpoint().starts_with("http://127.0.0.1:"),
            "the published endpoint must be loopback: {}",
            payload.endpoint()
        );
        assert!(
            !payload.endpoint().contains(&payload.token),
            "the credential must never be part of the endpoint"
        );
        assert_eq!(
            Some(payload.token.as_str()),
            endpoint.token().credential(),
            "the published credential is the server's own"
        );

        // Dropping the prepared server invalidates the credential: the host must not
        // publish a token that can no longer authenticate.
        drop(prepared);
        assert!(BootstrapPayload::from_endpoint(&endpoint).is_none());
    }

    #[test]
    fn a_page_origin_is_read_as_the_engine_reports_it_and_composed_when_opaque() {
        assert_eq!(
            page_origin("http://localhost:1420", "http:", "localhost:1420"),
            "http://localhost:1420"
        );
        // WebKit reports an opaque origin for the custom `tauri:` scheme; the scheme
        // and host are still the real page identity.
        assert_eq!(
            page_origin("null", "tauri:", "localhost"),
            "tauri://localhost"
        );
        assert_eq!(page_origin("", "file:", ""), "file://");
    }

    #[test]
    fn publication_happens_only_in_the_top_frame_and_only_on_an_allowed_origin() {
        let policy = desktop_policy();

        // The three allowed pages, as the engine reports them: a normal origin, the
        // opaque `tauri:` origin and its composed form, and the Windows asset origin.
        let allowed = [
            ("http://localhost:1420", "http:", "localhost:1420"),
            ("null", "tauri:", "localhost"),
            ("http://tauri.localhost", "http:", "tauri.localhost"),
        ];
        for (origin, protocol, host) in allowed {
            assert_eq!(
                policy.decide_publication(origin, protocol, host, true),
                Publication::Publish,
                "{origin} is in the allowlist"
            );
            assert_eq!(
                policy.decide_publication(origin, protocol, host, false),
                Publication::Withhold(WithholdReason::NotTheTopFrame),
                "{origin} in a subframe must not receive the credential"
            );
        }

        let foreign = [
            ("http://evil.example", "http:", "evil.example"),
            ("https://localhost:1420", "https:", "localhost:1420"),
            ("http://localhost:1421", "http:", "localhost:1421"),
            (
                "http://localhost:1420.evil.example",
                "http:",
                "localhost:1420.evil.example",
            ),
            ("tauri://evil.example", "tauri:", "evil.example"),
            ("http://127.0.0.1:45123", "http:", "127.0.0.1:45123"),
            ("null", "file:", ""),
            ("", "", ""),
        ];
        for (origin, protocol, host) in foreign {
            assert_eq!(
                policy.decide_publication(origin, protocol, host, true),
                Publication::Withhold(WithholdReason::OriginNotAllowlisted),
                "{origin} must not receive the credential"
            );
        }
    }

    #[test]
    fn navigation_is_allowed_only_on_the_allowlist() {
        let policy = desktop_policy();

        for url in [
            "tauri://localhost",
            "http://tauri.localhost",
            "http://tauri.localhost/",
            "http://localhost:1420",
            "http://localhost:1420/index.html",
        ] {
            assert_eq!(
                policy.decide_navigation(&Url::parse(url).expect("a test URL parses")),
                Navigation::Allow,
                "{url} is an app page"
            );
        }

        for url in [
            "http://evil.example/index.html",
            "http://localhost:1421/",
            "https://localhost:1420/",
            "http://localhost.evil.example:1420/",
            "http://localhost:1420@evil.example/",
            "http://user:password@localhost:1420/",
            "tauri://evil.example",
            "file:///etc/passwd",
            "about:blank",
            "http://127.0.0.1:45123/",
        ] {
            assert_eq!(
                policy.decide_navigation(&Url::parse(url).expect("a test URL parses")),
                Navigation::Deny,
                "{url} is not an app page"
            );
        }
    }

    #[test]
    fn the_guard_is_evaluated_before_anything_is_published() {
        let policy = desktop_policy();
        let payload = payload();
        let script = policy.initialization_script(&payload);

        let frame_guard = script
            .find("if (window.top !== window.self)")
            .expect("the script carries the frame guard");
        let origin_guard = script
            .find("if (allowedOrigins.indexOf(origin) === -1)")
            .expect("the script carries the origin guard");
        let publication = script
            .find("Object.defineProperty(window,")
            .expect("the script carries the publication");

        assert!(
            frame_guard < origin_guard,
            "the frame must be checked before the origin is even read"
        );
        assert!(
            origin_guard < publication,
            "the origin must be checked before anything is published"
        );
        assert_eq!(
            script.matches(payload.object_literal().as_str()).count(),
            1,
            "the payload is embedded exactly once"
        );
        assert_eq!(
            script.matches(payload.token.as_str()).count(),
            1,
            "the credential appears once, inside the payload"
        );
        for origin in policy.allowed_origins() {
            assert!(
                script.contains(origin.as_str()),
                "the script checks the same allowlist as the host: {origin} is missing"
            );
        }
        for origin in ["http://evil.example", "https://localhost:1420"] {
            assert!(
                !script.contains(origin),
                "{origin} must not be named by the script"
            );
        }
        for forbidden in ["localStorage", "sessionStorage", "document.cookie"] {
            assert!(
                !script.contains(forbidden),
                "the credential is published to memory only, not to {forbidden}"
            );
        }
    }

    #[test]
    fn the_exit_path_drains_the_server_and_releases_the_port() {
        let composition = crate::composition::build();
        let started = HostServer::start(&composition).expect("the loopback listener binds");
        let address = started.endpoint.address();
        assert!(
            started.payload.is_some(),
            "a server that just started has a publishable endpoint"
        );

        assert_eq!(
            started.server.shutdown_and_drain(Duration::from_secs(5)),
            DrainOutcome::Drained,
            "the server stops when the exit path asks it to"
        );
        assert!(
            std::net::TcpListener::bind(address).is_ok(),
            "the drained server released its port"
        );
        assert!(
            !started.endpoint.token().is_valid(),
            "the credential of a stopped server is invalidated"
        );
        assert_eq!(
            started.server.shutdown_and_drain(Duration::from_secs(5)),
            DrainOutcome::AlreadyStopped,
            "a second request on the way out is not an error"
        );
    }

    #[test]
    fn the_policy_refuses_a_meaningless_allowlist() {
        assert_eq!(
            BootstrapPolicy::new(Vec::<String>::new()).err(),
            Some(PolicyError::EmptyAllowlist)
        );
        assert_eq!(
            BootstrapPolicy::new(["*"]).err(),
            Some(PolicyError::WildcardOrigin)
        );
        assert_eq!(
            BootstrapPolicy::new(["not an origin"]).err(),
            Some(PolicyError::UnparsableOrigin("not an origin".to_string()))
        );
        // Duplicates collapse, so the script does not name an origin twice.
        let policy = BootstrapPolicy::new(["http://localhost:1420", "http://localhost:1420"])
            .expect("a duplicate origin is still a valid origin");
        assert_eq!(policy.allowed_origins().len(), 1);
        assert_eq!(policy.allowed_origins()[0], "http://localhost:1420");
    }
}
