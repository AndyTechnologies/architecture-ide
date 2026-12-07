# ADR-033 — gRPC-Web for the Tauri WebView

- **Status:** Proposed — a decision recorded, not an implemented behaviour. The
  single-listener result is observed only in the out-of-tree F0.2 spike; nothing
  in this ADR exists in the product yet.
- **Date:** 2026-12-06
- **Decision owners:** architecture-ide maintainers
- **Related docs:** `docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md`,
  `docs/rfc/f0.2/LOCAL-SERVER-SECURITY.md`,
  `docs/rfc/f0.2/STREAMING-PROTOCOL.md`, `docs/bible/decisions/ADR-032-grpc-transport-and-protocol-buffers.md`

## Context

The desktop UI runs in a platform WebView (Linux WebKitGTK, macOS WKWebView,
Windows WebView2). A browser context speaks HTTP/1.1 well, but native gRPC needs
HTTP/2 with trailers, which a WebView `fetch`/XHR path cannot be assumed to
provide. The frontend today has a single `invoke` (`src/lib/tauri/commands.ts:31-34`)
and no streaming consumer, so there is no existing client to preserve beyond that
one call. The frontend must reach the local server whose endpoint is injected by
the host, and the WebView's CSP currently allows only `ipc:` and
`http://ipc.localhost` in `connect-src` (`tauri.conf.json:21-30` and `31-41`).

## Decision

1. The WebView uses **gRPC-Web over HTTP/1.1** as its client protocol, with
   **server-streaming only** (no client-streaming, no bidirectional streaming).
2. The frontend gains one client layer under `src/lib/grpc/` (`client.ts`,
   `workspace.ts`, `config.ts`, `indexing.ts`, `errors.ts`, `types.ts`).
   Components never import the generated client directly.
3. Streaming consumers keep `lastSeenSeq` per session, discard sequences
   `<= lastSeenSeq`, and reconnect from `lastSeenSeq + 1`.
4. CSP: add `connect-src http://127.0.0.1:*` (CSP3 port wildcard, loopback only) to
   **both** `csp` and `devCsp`. Runtime CSP mutation is considered only if Tauri v2
   exposes it, and must be verified first. CSP is a WebView restriction, not
   authentication, and is never disabled.
5. **One listener** serves both gRPC-Web (HTTP/1.1) and native gRPC (HTTP/2)
   simultaneously. In revision 1 this was a hypothesis; it is now **verified by
   the F0.2 spike**, which recorded one process, one socket and one port answering
   `application/grpc` over HTTP/2 and `application/grpc-web+proto` over HTTP/1.1
   in the same run, the two transports distinguished by content type with no
   proxy and no second port (`GRPC-WEB-COMPATIBILITY.md` §5, spike case G-2/G-3).
6. Two server flags are **mandatory**, each proven by removing it
   (`GRPC-WEB-COMPATIBILITY.md` §5 caveats 1–2):
   - `accept_http1(true)` — without it the same binary still served native HTTP/2
     but the HTTP/1.1 gRPC-Web request failed at the protocol level.
   - a `CorsLayer` placed **outside** `GrpcWebLayer` — without it preflight
     returned `400 Bad Request` and every WebView `fetch` failed with a load
     error.
7. **CORS is not authorization.** The spike observed that a request from
   `http://evil.example` is still served with `200`, only without the
   allow-origin header; the browser refuses to read the response, the server does
   not refuse to answer it (`GRPC-WEB-COMPATIBILITY.md` §6). Origin and Host
   validation must therefore be an **explicit server-side check** returning
   `PERMISSION_DENIED` (ADR-034, local server lifecycle and security), never delegated to the CORS layer.
8. **The two-listener fallback is not needed** on this evidence. It stays
   documented as a contingency — two listeners over the same service
   implementations, each enforcing the same token, Origin, Host and CORS rules —
   for a future `tonic` regression, not as part of this design.
9. Frontend scope is the client layer and streaming only. No new product UI; UI
   work is Phase 5 roadmap debt.

## Alternatives considered

- **Native gRPC from the WebView.** Rejected: it requires HTTP/2 with trailers in
  the browser context, which cannot be assumed across WebKitGTK/WKWebView/WebView2,
  and would need platform-specific verification for every row.
- **Keep Tauri IPC and add `listen` for streaming.** Rejected: it keeps the
  business surface bound to the shell, is unexercised today (zero `listen`), and
  contradicts the single-transport goal; it cannot serve any non-Tauri consumer.
- **A hand-written JSON bridge over `fetch`.** Rejected: it re-implements framing,
  error codes and streaming with no schema, and duplicates the protobuf contract.
- **A sidecar proxy on a second port as the primary design.** Kept only as the D6
  fallback, not the primary design: it adds lifecycle and an extra local listener
  to secure, and the D6 spike showed it is unnecessary.
- **Client-streaming for uploads.** Rejected as a requirement: bulk ingestion is a
  server-side operation (`replace_with`), and client-streaming support in
  gRPC-Web is the least portable part of the protocol.

## Consequences

- The frontend needs CSP changes in two strings; forgetting `devCsp` breaks
  development, forgetting `csp` breaks the release build.
- The client must own sequence bookkeeping and reconnect policy, because the
  protocol deliberately has no read/subscribe window to hide it.
- The compatibility matrix must be verified per platform before F8 sign-off; only
  Linux/WebKitGTK, Node/undici and jsdom/XHR are locally verifiable. The spike
  verified the WebKitGTK **engine** in a standalone GTK window, not the Tauri app
  shell, so the Linux app-shell row is still NOT VERIFIED.
- Two server flags are load-bearing and neither can be dropped: `accept_http1(true)`
  and an outer CORS layer. Removing either one breaks the WebView path while
  leaving the native path green, so a regression here is invisible to a
  native-only test.
- D6 is verified for one listener. If a future stack regresses it, two listeners
  are introduced and both must enforce identical security controls.

## Verification

- Spike cases G-1…G-8 of `GRPC-WEB-COMPATIBILITY.md`: native client over HTTP/2,
  TypeScript gRPC-Web over HTTP/1.1, unary, server streaming, auth metadata, CORS
  preflight and headers, abrupt disconnect, ordered shutdown. All eight cases were
  executed on 2026-12-06 and are recorded with command output in
  `GRPC-WEB-COMPATIBILITY.md` §2; §5 holds the single-listener (D6) evidence.
- Per-platform matrix rows promoted only with recorded evidence; macOS and Windows
  remain NOT VERIFIED until observed.
- A test asserting both `csp` and `devCsp` contain the loopback `connect-src`, and
  a test asserting a disallowed navigation is blocked and the token is not
  published there.
- Frontend streaming tests against a real local server (level B), including
  reconnect and duplicate suppression.

## Follow-up

- F5 fixes the generated TypeScript client and its version; F8 implements the
  client layer and the streaming consumers; F9 removes the business `invoke`.
- The D6 outcome is recorded here from the spike (`GRPC-WEB-COMPATIBILITY.md`
  §5). F6 still owes the explicit Origin/Host rejection, the message and
  connection limits and the ordered shutdown; those were observed in the spike
  but are not implemented in the product.
