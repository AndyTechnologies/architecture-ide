# ADR-034 — Local gRPC server lifecycle and security

- **Status:** Proposed
- **Date:** 2026-12-06
- **Decision owners:** architecture-ide maintainers
- **Related docs:** `docs/rfc/f0.2/LOCAL-SERVER-SECURITY.md`,
  `docs/rfc/f0.2/STREAMING-PROTOCOL.md`,
  `docs/rfc/f0.2/ERROR-BOUNDARIES.md`,
  `docs/bible/decisions/ADR-032-grpc-transport-and-protocol-buffers.md`

## Context

Moving the business surface to gRPC means the desktop application embeds an
HTTP server. On a developer machine, `127.0.0.1` is shared with every other local
process and every page any WebView can load. The app has no user accounts and no
remote deployment, yet it exposes operations that read the user's workspaces. The
current capabilities are minimal (windows `[main]`, permissions `core:default`),
CSP allows only `ipc:` and `http://ipc.localhost`, and there is no server, no token
and no Origin policy to reuse.

## Decision

1. The server runs **in process** inside the desktop host, started before the
   window is created, and is the only component that binds a socket.
2. Bind **`127.0.0.1` only** (never `0.0.0.0`, never a public interface) on an
   **OS-assigned ephemeral port** (`:0`). No fixed port in configuration.
3. **One CSPRNG token per process**, compared in constant time, injected into the
   WebView by host-owned plumbing. The token is never placed in a URL query, never
   logged, never stored in the DOM or `localStorage`.
4. **Origin allowlist per platform** (`tauri://localhost`,
   `http://tauri.localhost`, dev origin), **strict Host validation** against the
   bound address, and **CORS without wildcard**. Because CORS does not reject a
   foreign origin server-side (§ below), the Origin and Host checks are an
   **explicit server check returning `PERMISSION_DENIED` before dispatch** — the
   CORS layer is neither authorization nor authentication.
5. CSP `connect-src http://127.0.0.1:*` in **both** `csp` and `devCsp`; CSP is
   never disabled. It is a WebView restriction, not authentication.
6. **Limits**: maximum message size, maximum concurrent connections, maximum
   streams, one stream per session per subscriber. The spike measured the
   transport's default on the wire: a 1 MiB message passes and a 4 MiB message is
   rejected with `OutOfRange` (code 11) naming the configured limit, so any
   snapshot or diff above that size needs an explicit limit decision plus an
   error-table mapping (`GRPC-WEB-COMPATIBILITY.md` §6).
7. **Sanitised errors only** (`ErrorDto`): allowlisted code plus a safe message; no
   paths, no RON text, no source chains, no backtraces.
8. **Shutdown invalidation**: on exit, invalidate the token, close the listener and
   drain in-flight streams with a deadline. The spike showed that `serve_with_shutdown`
   alone does **not** drain an in-flight stream: with a stream-level drain the
   process exited in 7 ms with `active_streams=0` and the port freed; without it
   the grace period expired at 3008 ms, the process exited 3 and the client saw a
   protocol error (`GRPC-WEB-COMPATIBILITY.md` §2 G-8). A handler-level drain is
   therefore part of the requirement, not an implementation detail. Restart
   generates a new token and a new port.
9. The injected bootstrap token is **not a security control on its own** and is not
   described as authentication. No fictional auth mechanism based only on CORS is
   accepted.
10. Disconnecting an observer **does not cancel indexing**; only
    `CancelIndexing` fires the cancellation token. The spike observed this
    directly: an abrupt client disconnect mid-stream left the server alive and its
    background work still progressing (`work delta=31`,
    `GRPC-WEB-COMPATIBILITY.md` §2 G-7).

### Observed behaviour that shapes these controls

All three items are observations of the F0.2 spike, recorded with command output in
`docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md`; none of them is implemented in the
product yet.

1. **CORS does not reject.** With `origin: http://evil.example`, the preflight and
   the actual POST both returned `200`; only the `access-control-allow-origin`
   header was omitted. The browser refuses to read such a response, the server
   still serves it. Justification for the explicit Origin/Host check in item 4 and
   against any "CORS is our auth" reading: a non-browser local client ignores CORS
   entirely (`GRPC-WEB-COMPATIBILITY.md` §6).
2. **Shutdown needs a drain, not just a shutdown signal.** Drain: exit 0 in 7 ms,
   `active_streams=0`, port free. Grace expiry: exit 3 after 3008 ms,
   `active_streams=1`, client protocol error, port left in `TIME-WAIT`
   (`GRPC-WEB-COMPATIBILITY.md` §2 G-8).
3. **Message size is a live limit, and its code is `OutOfRange` (11), not
   `RESOURCE_EXHAUSTED`.** 1 MiB passed, 4 MiB failed reporting the limit
   (`GRPC-WEB-COMPATIBILITY.md` §6). The limit value and the code mapping are
   open decisions for F6/F11; the observation is the input.

## Alternatives considered

- **Fixed port (e.g. 50051).** Rejected: trivially scannable and squattable, and it
  forces a conflict policy the app does not need.
- **Bind `0.0.0.0` or a LAN interface.** Rejected outright by the binding
  constraint and by the threat model: it exposes workspace reading to the network.
- **No token, rely on loopback + CORS.** Rejected: another local process ignores
  CORS entirely, so loopback alone is not a control; CORS alone is not
  authentication.
- **Token in a URL query parameter.** Rejected: it lands in history, logs and
  referrers, and would be readable by any page in the same WebView.
- **TLS with a self-signed certificate on loopback.** Rejected for this phase: it
  does not defend against a same-user attacker, and it adds trust-store and
  packaging cost without changing the threat model.
- **A separate daemon process owned by the OS user.** Rejected for this phase: a
  socket owned by the user is reachable by every other process of that user anyway,
  so it adds lifecycle complexity without a security gain.
- **`catch_unwind` as the poison defence.** Rejected: poisoning is handled as a
  typed error (D5); panic policy is deferred to F11.

## Consequences

- The host becomes a composition root with a lifecycle: configure, build executor,
  select backend, construct application, bind, publish endpoint, drain on exit.
- The endpoint and token must travel from host to frontend outside the business
  command surface; that plumbing becomes part of the host's contract.
- Restart invalidates clients by design; a stale client sees
  `UNAVAILABLE`/`UNAUTHENTICATED` and must obtain a fresh endpoint.
- D6 is verified: one listener serves both transports. If the two-listener
  fallback is ever used, both listeners must enforce the same controls; a second
  listener is not a second security policy.
- A test must prove both that navigation is blocked and that the token is not
  reachable there; otherwise a remote page inside the WebView would hold the app's
  own credential.

## Verification

- Checklist S-1…S-14 of `LOCAL-SERVER-SECURITY.md`: loopback bind with `:0`,
  missing/wrong token → `UNAUTHENTICATED`, foreign Host/Origin →
  `PERMISSION_DENIED`, CORS preflight behaviour, both CSP strings, disallowed
  navigation blocked with no token reachable, oversize/connection limits,
  sanitised errors, graceful shutdown, restart invalidation, token never logged.
  S-4 and S-5 must be explicit server checks rather than CORS expectations: in the
  spike, a foreign `Origin` was served with `200` and only the allow header was
  missing (`GRPC-WEB-COMPATIBILITY.md` §6).
- S-10's expected `RESOURCE_EXHAUSTED` must be reconciled with the observed
  `OutOfRange` (11) before the checklist is treated as closed; the observation is
  recorded in the compatibility document §6 and in the decision above.
- Streaming test ST-9: disconnect does not cancel work; `CancelIndexing` reaches a
  cancelled terminal state with zero observers.

## Follow-up

- F6 implements the server and its security controls; F7 implements host bootstrap
  and endpoint publication; F11 revisits panic policy and any token rotation.
- Per-platform origin strings are fixed in F7 from observed WebView behaviour, not
  guessed here.
