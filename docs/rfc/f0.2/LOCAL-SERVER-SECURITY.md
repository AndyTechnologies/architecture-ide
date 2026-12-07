# F0.2 — Local server security

- **Phase:** F0.2 (design review; documentation only)
- **Refactor baseline:** `main` = `origin/main` = `33bb4eb`, Phase 1 **merged**;
  branch `refactor/layered-grpc`. Rust content is byte-identical to the old branch
  tip `59be556`.
- **Worktree:** tracked files clean; only the F0.2 documents are untracked
- **Status:** Proposed model. No listener, token or CSP change exists in code. The
  security-relevant behaviour of the transport was observed out of tree by the
  F0.2 spike; §3.3 records only what that changed in this model, and
  `GRPC-WEB-COMPATIBILITY.md` holds the evidence.
- **Related:** RFC-001 §8, ADR-034 (local server lifecycle and security), `STREAMING-PROTOCOL.md`, ADR-033 (gRPC-Web)

## 1. What is being protected

A gRPC server embedded in a desktop application, listening on loopback, serving
workspace, configuration and indexing operations to the app's own WebView. The
server has no user accounts, no remote deployment and no multi-user model. Its
security objective is narrow and explicit:

1. No other machine can reach it.
2. No other local *page* can drive it.
3. No casual local process can impersonate the app's client, given that a
   same-user process with full memory access is out of scope.
4. Failures leak no filesystem paths, configuration text or internals.

## 2. Threat model

| Threat | Vector | Realistic outcome without controls |
| --- | --- | --- |
| T1 Another local process | connects to `127.0.0.1:<port>` and calls RPCs | reads workspace contents, starts indexing, cancels sessions |
| T2 Port scan / predictable port | fixed port (e.g. 50051) is trivially found and squatted | denial of service; a malicious server can occupy the port first |
| T3 DNS rebinding | attacker page resolves a hostname to `127.0.0.1` and talks to the server via `fetch`/XHR | bypasses "it's just loopback" reasoning; CORS alone does not stop non-browser and some browser paths |
| T4 Malicious or compromised page in the WebView | injected script, remote content, navigation to an external origin | uses the app's own token if it can read it, drives business RPCs |
| T5 Token leakage | token in a URL, log line, crash report, DOM attribute, `localStorage`, error message | any local reader or any page script obtains persistent access |
| T6 Host header confusion | request with a foreign `Host` reaching a loopback server | rebinding and virtual-host attacks; server acts as an open proxy to its own API |
| T7 CORS misconfiguration | `Access-Control-Allow-Origin: *` | any page in the WebView (or a browser on the machine) can drive the API |
| T8 Resource exhaustion | unbounded message size or connections from a local process | memory/CPU pressure on the desktop app |
| T9 Error leakage | internal error messages surfaced verbatim | path disclosure, configuration disclosure, attack surface mapping |
| T10 Stale credentials after shutdown/restart | old token still accepted, old port still bound | a process that captured the endpoint keeps access across restarts |

## 3. Controls

| Control | Decision | Rationale | Applies to |
| --- | --- | --- | --- |
| Bind address | `127.0.0.1` only; never `0.0.0.0`, never a public interface (binding constraint) | removes network reachability entirely | T1, T3 |
| Port | OS-assigned ephemeral port (`:0`), learned after bind | eliminates squatting and scanning heuristics | T2 |
| Auth token | one per-process CSPRNG token, compared in constant time | a local process must guess or read a 256-bit value | T1, T5 |
| Token injection | delivered to the WebView through host-owned plumbing (initialisation script), never a business RPC, never a URL query, never a log | keeps it out of history, logs and DOM | T4, T5 |
| Origin allowlist | per platform (`tauri://localhost`, `http://tauri.localhost`, the dev origin `http://localhost:1420`); enforced by an **explicit server check** returning `PERMISSION_DENIED`, never by the CORS layer | a foreign page origin is rejected even if it reaches the port | T3, T4, T7 |
| Host validation | strict: request `Host` must match the bound loopback address and port | blocks DNS rebinding and virtual-host tricks | T3, T6 |
| CORS | explicit origin echo from the allowlist; **no wildcard**; credentials not required. A browser-facing allowlist only — **not** a rejection control (§3.3) | the WebView is the only allowed browser origin; the server still answers a foreign origin | T7 |
| CSP | `connect-src http://127.0.0.1:*` (CSP3 port wildcard, loopback only) in **both** `csp` and `devCsp` | the WebView must be allowed to reach the loopback transport; nothing else changes | T4 |
| Message limits | maximum request/response size, maximum concurrent connections, one stream per session per subscriber | a local flood cannot exhaust the app | T8 |
| Error sanitisation | `ErrorDto` only: stable code + safe message; no paths, no RON text, no backtraces | do not hand an attacker a map | T9 |
| Shutdown invalidation | token invalidated, listener closed, streams drained with a deadline; the drain is at stream-handler level (§3.3); restart generates a new token and port | captured endpoints expire | T10 |

### 3.1 The bootstrap token is not a security control on its own

The token is **injected by the host into its own WebView**. Anything that can read
the WebView's script context — a compromised page, a malicious extension, a
debugger, a same-user process reading process memory — can read the token. It
therefore cannot authenticate the *user* and cannot defend against a compromised
renderer. It exists to stop *other* local clients and *other* pages from casually
talking to the server, and to make a captured endpoint useless after restart.

Consequences that must be stated in code and documentation:

- Do not describe the token as authentication. There are no accounts.
- Do not add a fictional auth mechanism built only on CORS (binding constraint).
- Do not treat CSP as authentication: it is a WebView restriction that limits
  which origins the app's own page may contact.

### 3.2 What this model does not defend against

- A same-user process with memory-read access to the app (full compromise).
- A user who deliberately launches the app with a modified WebView or debugging
  enabled and extracts the token.
- Kernel-level or root attackers.
- Malicious code already executing inside the app's own frontend bundle.

These are documented as out of scope, not silently ignored.

### 3.3 What the spike observed about these controls

The F0.2 spike observed three behaviours that shape the controls above. The
evidence lives in `GRPC-WEB-COMPATIBILITY.md` (§2 cases G-6/G-8, §5, §6) and is
cross-referenced here rather than restated, so the compatibility document stays the
single source of truth.

1. **CORS does not reject; it only withholds permission to read.** With
   `origin: http://evil.example` the preflight *and* the actual POST both returned
   `200`, with no `access-control-allow-origin` header. The browser refuses to hand
   that response to the page; the server serves it anyway. Two consequences bind
   here: the Origin allowlist and the Host check are an **explicit server check**
   returning `PERMISSION_DENIED` before dispatch (S-4, S-5), and no part of this
   model may describe CORS as authorization, as authentication or as a rejection
   control. A non-browser local client ignores CORS entirely, which is exactly the
   T1/T3 case this model must hold against.
2. **Shutdown needs a handler-level drain, not just a shutdown signal.** With a
   stream-level drain the server exited 0 in 7 ms with `active_streams=0` and the
   port free; without it the grace period expired at 3008 ms, the server exited 3,
   the stream died with a protocol error and the port was left in `TIME-WAIT`
   (`GRPC-WEB-COMPATIBILITY.md` §2 G-8). S-12 therefore asserts the drained
   outcome — clean stream end, port released, expected exit status — not merely
   that the process stopped.
3. **The message-size limit is real and its error code is `OutOfRange` (11).** A
   1 MiB message passed and a 4 MiB message failed with a code that names the
   configured limit (`GRPC-WEB-COMPATIBILITY.md` §6). The observed code is **not**
   `RESOURCE_EXHAUSTED`, so S-10's expectation is an open mapping decision: the
   limit value and the code mapping belong in the error table
   (`ERROR-BOUNDARIES.md`), decided in F6/F11 from this observation.

Nothing above changes a control; the observations only fix *where* the control is
enforced (explicit server check, handler-level drain) and *which* error code must
be decided.

## 4. Platform specifics

| Platform | WebView | Origin to allowlist | Status |
| --- | --- | --- | --- |
| Linux | WebKitGTK | dev origin plus Tauri's asset origin | locally verifiable |
| macOS | WKWebView | Tauri asset origin on macOS | NOT VERIFIED |
| Windows | WebView2 | Tauri asset origin on Windows | NOT VERIFIED |

The exact origin string per platform is fixed by F7 from observed behaviour, not
guessed here. `GRPC-WEB-COMPATIBILITY.md` records the verification status.

## 5. Verification checklist

Each item is a required test or an explicit manual check, and each names the
failure it prevents.

| # | Check | Expected result | Prevents |
| --- | --- | --- | --- |
| S-1 | Bind with port `0` | bound address is `127.0.0.1:<ephemeral>`; never `0.0.0.0` | T1, T2 |
| S-2 | Request with no token | `UNAUTHENTICATED` | T1 |
| S-3 | Request with a wrong token | `UNAUTHENTICATED`, constant-time path exercised | T1, T5 |
| S-4 | Request with a foreign `Host` header | `PERMISSION_DENIED` before dispatch | T3, T6 |
| S-5 | Request from a disallowed `Origin` | `PERMISSION_DENIED` from an explicit server check before dispatch (§3.3); no CORS wildcard in the response | T4, T7 |
| S-6 | CORS preflight from an allowed origin | preflight succeeds with the exact origin echoed | T7 |
| S-7 | CORS preflight from a disallowed origin | no permissive headers | T7 |
| S-8 | CSP after the change | both `csp` and `devCsp` contain `connect-src http://127.0.0.1:*`, everything else unchanged | T4 |
| S-9 | **Disallowed navigation is blocked and the token is not published there** | navigating the WebView to a non-allowlisted origin is refused; the token is not present in that context, in any URL, and not readable from the DOM or `localStorage` | T4, T5 |
| S-10 | Oversized message / too many connections | rejected, process stays healthy; the code is an open decision because the spike observed `OutOfRange` (11) for an oversized message (§3.3), not `RESOURCE_EXHAUSTED` | T8 |
| S-11 | Internal failure surfaced to the client | sanitised `ErrorDto`; no path, no RON, no backtrace | T9 |
| S-12 | Graceful shutdown | token rejected, listener closed, in-flight streams drained with a deadline | T10 |
| S-13 | Restart | new port and new token; the previous endpoint fails with `UNAVAILABLE` / `UNAUTHENTICATED` | T10 |
| S-14 | Token never logged | grep of logs and error paths finds no token value | T5 |

S-9 is the check that keeps the whole model honest: blocking navigation without
also proving the token is unreachable there would leave a remote page inside the
WebView with the app's own credential.

## 6. Residual risk and follow-up

- Per-process token lifetime is bounded by app lifetime; there is no rotation
  while the process lives. Rotation is deferred and, if added, must keep S-2/S-3
  semantics.
- The listener is HTTP (gRPC-Web) plus HTTP/2 on loopback; TLS is not proposed for
  loopback and would not add meaningful protection against a same-user attacker.
- D6 (one listener or two) is settled by observation: one listener served both
  transports (`GRPC-WEB-COMPATIBILITY.md` §5), so the fallback is a contingency
  only. If it is ever used, each listener must enforce the same token, Origin, Host
  and CORS rules; a second listener is not a second policy.
- The security controls are verified by level B tests in F6/F7, not by this
  document.
