# F0.2 — Host bootstrap contract (F7)

- **Phase:** F7 (Tauri host plus bootstrap). The transport it starts is F6's.
- **Refactor baseline:** `main` at the F6 merge; branch `refactor/layered-grpc`.
- **Status:** Implemented and exercised by a real dev run under a virtual display
  (log entry L36). The frontend does **not** consume the published object yet; F8 is
  its first consumer.
- **Related:** `LOCAL-SERVER-SECURITY.md` (threat model, S-1…S-14),
  `GRPC-WEB-COMPATIBILITY.md` (CSP3 port wildcard, measured), `STREAMING-PROTOCOL.md`,
  ADR-033 (gRPC-Web), ADR-034 (local server lifecycle and security).

This document states the contract between the desktop host and the page it hosts. It
is not a walkthrough of the implementation; the code carries that.

## 1. What the host owns, and in what order

Four owners: the composition root owns the object graph; the transport crate owns
the listener, credential, origin/Host/token checks, limits and drain; Tauri owns the
runtime, window and exit event; this contract owns what is published and the guards
around it.

The startup sequence is part of the contract, once per process: the composition root
builds one `AppState` and one server over it (the server takes the services, the host
takes the server); `prepare` **binds first** (`127.0.0.1:0`) and returns the
OS-assigned port plus a per-process credential, so the endpoint exists before any page
does; `serve` is spawned on `tauri::async_runtime` (no second runtime, no signal
handler); the window is created from its `tauri.conf.json` entry with an
initialization script and a navigation guard and nothing else; on exit the host
requests shutdown and waits a bounded time for `serve` to return.

The window is therefore created by the host (`create: false` in the configuration),
not by Tauri before setup: an initialization script cannot be attached to an existing
window, and a script that carries a guessed port would publish a dead endpoint.

## 2. What is published, and when

The property is `window.__ARCHITECTURE_IDE_BOOTSTRAP__`. Its value is a frozen
object with exactly three fields and no methods:

```json
{
  "schemaVersion": 1,
  "endpoint": "http://127.0.0.1:37019",
  "token": "<64 lower-case hex characters>"
}
```

- `endpoint` is the loopback URI of the bound listener; it never contains the token.
- `token` is the prepared server's bearer credential, valid until the server stops. It
  is not an account, not a session and not user authentication.
- `schemaVersion` is the shape version: a breaking change bumps it, and a consumer
  that sees an unknown version must treat the bootstrap as absent.

The property is defined `writable: false`, `enumerable: false`, `configurable: false`
and the object is frozen, so a page cannot replace or mutate it.

**When.** The script is a main-frame initialization script: it runs on every top-level
document, after the global object exists and before the document is parsed or any page
script runs. The values are fixed for the process lifetime — a navigation republishes
the same payload and never rotates it.

**When not.** The object is **absent** — not `null`, not empty — in four cases: the
server could not be prepared (§7); the prepared credential was already invalidated;
the script runs in a subframe; the page origin is not allowlisted. There is no event,
no promise and no retry: absence means "no server in this process". Nor is it
withdrawn when the server stops: the transport invalidates the credential, so a call
fails as `UNAUTHENTICATED` or connection refused, and a client must read that as "the
endpoint is gone", not re-read the object expecting a new one.

## 3. The two guards

An initialization script runs in every page the webview loads. The failure this
control prevents is a remote page — reached by navigation, an injected frame or a
redirect — reading the credential and driving the local server. Two independent
checks must both hold before anything is published; if either fails, nothing is.

**Guard 1 — the frame.** `window.top !== window.self` returns immediately. A subframe
is never the application frame, and a nested document must not inherit the host's
credential. The script is registered for the main frame only; the guard is the
second, independent check and stays because a platform that runs the script in
subframes anyway must still publish nothing there.

**Guard 2 — the origin.** The page origin must be in the allowlist before the payload
is even named. The origin is read from `window.location.origin`; when the engine
reports `"null"` or nothing — an opaque origin, which is what WebKit reports for the
custom `tauri:` scheme — the origin is composed as `protocol + "//" + host`. Both
halves come from the document's own URL, so a remote page cannot present the app's
identity.

The allowlist is the transport's own list (`ServerSettings::for_desktop`), read and
canonicalised by the host, never a second list written by hand: `tauri://localhost`
(the Linux asset origin), `http://tauri.localhost` (Windows/WebView2) and
`http://localhost:1420` (the dev server). The server enforces the same list on the
wire, so publishing to an origin the server refuses — a page that can never call — or
publishing more broadly — the credential in a page the server trusts — are both
impossible by construction.

This is defence in depth, not authentication: a compromised renderer, a debugger or a
same-user process reading memory can still read the token (out of scope,
`LOCAL-SERVER-SECURITY.md` §3.2). The guards stop a *page* from receiving it.

## 4. Navigation policy

A top-level navigation is allowed only when the URL's origin (scheme, host, explicit
port) is in the allowlist. Refused: a foreign host or suffix trick
(`http://localhost.evil.example:1420`), the same host on another scheme or port, a URL
carrying credentials (`http://user:password@localhost:1420`), `file:`, `about:blank`,
and the server's own origin (`http://127.0.0.1:<port>` — the transport is not a page).
A refused navigation does not load and the current document stays; because the policy
is checked before a document exists, the script never runs on that URL either.

## 5. CSP and its trade-off

The port is ephemeral, so the rule cannot name it. Both CSP strings gain the
host-source with a **port** wildcard, limited to loopback:

| String | Before `connect-src` | After `connect-src` |
| --- | --- | --- |
| `csp` (production) | `ipc: http://ipc.localhost` | `ipc: http://ipc.localhost http://127.0.0.1:*` |
| `devCsp` (dev) | `ipc: http://ipc.localhost http://localhost:1420 ws://localhost:1420` | `ipc: http://ipc.localhost http://localhost:1420 ws://localhost:1420 http://127.0.0.1:*` |

Nothing else changes: no `unsafe-eval` is added, no `default-src` widening, and the
wildcard is a port wildcard on `127.0.0.1`, not a bare `*`. `http://127.0.0.1:*` was
observed to work in WebKitGTK 2.54.4 by the F0.2 spike
(`GRPC-WEB-COMPATIBILITY.md` §4), so the rule is measured rather than assumed.

**The consequence, stated rather than hidden:** the rule lets the app's own page
attempt a connection to *any* service listening on loopback, including one it did not
start. It grants that service nothing and authorises no request — the transport still
requires the token and still refuses a foreign `Origin` and `Host` before dispatch. The
wildcard buys reachability for the one listener whose port nobody can know in advance;
it costs the ability of a page script to probe local ports. CSP is a webview
restriction, not authentication: SECURITY S-8 pins the two strings, this paragraph the
trade-off.

## 6. Shutdown

Shutdown is a request and an observation, not a scope end: a dropped handle is not a
request (the transport's own rule).

1. The `ShutdownHandle` and the serving task handle live in Tauri's managed state, not
   in a local, so they survive the setup closure and are reachable on the exit path.
2. On `RunEvent::Exit` the host requests shutdown, then waits for `serve` to return,
   bounded by a two-second deadline.
3. `serve` drains in-flight work, invalidates the credential and releases the port
   when it returns. Token invalidation is the transport's lifecycle guard, so it also
   covers a `serve` that ends by error.
4. If the deadline expires the task is cancelled, which drops the prepared server,
   invalidates the credential and closes the listener. That is reported; a task left
   running past exit is not.
5. A second request, or an exit before setup registered a server, is a no-op.

The order matters: request first, wait second. Killing the process would release the
port too, but it would not drain, and the F0.2 spike measured that a shutdown without
a drain expires its grace period and leaves the stream broken
(`GRPC-WEB-COMPATIBILITY.md` §2 G-8).

## 7. Failure modes

| Failure | Contract |
| --- | --- |
| **No configuration directory** | Not a startup failure. The per-user configuration adapter reads defaults and refuses writes with a sanitised error; the server starts and `ConfigService` answers defaults. No path reaches the wire or a log. |
| **Bind or credential failure** | One sanitised log line (the bind address only), nothing published, window still opens. During F7–F8 the deprecated IPC channel keeps the app usable; **after F9**, when that channel is deleted, this must become a startup failure — a recorded follow-up, not done here. |
| **Server crash after the window opened** | The serving task's error is logged once (sanitised: status wording, no path, no credential) and the transport invalidates the token. The published object stays but no longer authenticates: calls fail as `UNAVAILABLE`/`UNAUTHENTICATED`. No restart, no republish, no page reload; recovery is an app restart. |
| **Unusable allowlist** (empty, wildcard, unparsable) | The host refuses to open the window: a window without the navigation policy is the exact hole the guard exists for. Unreachable with the desktop settings; a programming error if it happens. |
| **Missing window entry** | Startup failure naming the label; there is no window to guard. |
| **Drain deadline exceeded** | The serving task is cancelled and the cancellation is logged. Exit is not blocked beyond the deadline. |

Every message is fixed wording plus the transport's own sanitised error. No message
contains the credential, and no failure path formats the payload.

## 8. What a future web host does differently

A web host has no injected script: it cannot hand state to a page through the engine,
and the page could be any browser. Three consequences, recorded so nothing here is
mistaken for a web design:

1. **There is no bootstrap object.** The endpoint would arrive through the host's own
   served configuration, so the origin and frame guards have no analogue and are
   replaced by same-origin policy.
2. **It needs a real authentication story.** A bearer token placed in a page is
   readable by any script on that origin and survives in history and devtools. The web
   host must issue short-lived credentials bound to a session (for example an
   `HttpOnly`, `Secure`, `SameSite` cookie over TLS, rotated) and identify the user,
   not the process. That is a new design, not an extension of this one.
3. **TLS stops being optional.** Loopback plaintext is defensible because there is no
   network path; a web host has one, so the loopback-only bind and the Origin/Host
   controls would be replaced by a deployment behind TLS with a real authorization
   model.

Unchanged: the server API (`prepare`/`serve`/`shutdown`), the sanitised error table,
and the rule that CSP is a client restriction, not authentication.

## 9. What is proved, and what is not

Proved without a display: the payload's shape and redacted `Debug`; its refusal to
publish an invalidated credential; the publication decision (frame × origin truth
table); the navigation decision (allowed pages and eleven refused forms); the generated
script's order — frame guard, origin guard, one publication — its single copy of the
payload and its freedom from storage APIs; the policy's refusal of a meaningless
allowlist; and the shutdown path (drained, port rebindable, credential invalidated,
second request a no-op).

Proved by the F7 dev run under Xvfb (log entry L36): the window opens (800×600, labelled
`architecture-ide`), the server binds `127.0.0.1:<port>` in the app's own process before
the window, the page renders and its IPC round trip still works, and a real
`WM_DELETE_WINDOW` close exits with status 0, no drain failure and no listening socket.

**Not verified in this slice, named rather than claimed:**

1. That a real WebView executed the guards and published the object: the dev run does
   not read the WebView's JavaScript context and the frontend does not consume the
   object until F8, so the guards are proven as functions and as generated text, not as
   an observed page assignment.
2. Which `Origin` the production asset scheme sends on Linux. WebKit reports an opaque
   origin for the custom scheme, so a `fetch` from such a page may send `Origin: null`,
   which the transport refuses. F8 owns that observation; if it happens the fix is an
   allowlist entry carrying the observed value, not a relaxation of the check.
3. That WKWebView and WebView2 honour the port wildcard; only Linux/WebKitGTK was
   verified (`GRPC-WEB-COMPATIBILITY.md` §3).
