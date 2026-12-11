# ADR-033 — gRPC-Web for the Tauri WebView

- **Status:** Accepted with amendments (2026-12-08) — the server half is implemented in
  `main`; the client half is not.
- **Date:** 2026-12-06
- **Accepted:** 2026-12-08 — F6 built the single listener with both mandatory flags and
  F7 published the endpoint to the WebView. Measured:
  `crates/architecture-transport-grpc/src/server/mod.rs:291@sha256:be4b374b195c3307` `.accept_http1(true)`,
  `:295` `.layer(tonic_web::GrpcWebLayer::new())`, with the `CorsLayer` outside it at
  `:294` and the order documented at `:250-263`; the explicit Origin/Host rejection is
  `crates/architecture-transport-grpc/src/middleware/security.rs:85@sha256:b252000e4c4345e0`; both CSP
  strings carry the loopback wildcard (`apps/desktop/src-tauri/tauri.conf.json:25@sha256:090215ea3932f9a9` for
  `csp`, `:35` for `devCsp`). The amendments are the rows of "Amendments measured on
  2026-12-08" below.
- **Decision owners:** architecture-ide maintainers
- **Related docs:** `docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md`,
  `docs/rfc/f0.2/LOCAL-SERVER-SECURITY.md`,
  `docs/rfc/f0.2/STREAMING-PROTOCOL.md`, `docs/bible/decisions/ADR-032-grpc-transport-and-protocol-buffers.md`

## Context

The desktop UI runs in a platform WebView (Linux WebKitGTK, macOS WKWebView,
Windows WebView2). A browser context speaks HTTP/1.1 well, but native gRPC needs
HTTP/2 with trailers, which a WebView `fetch`/XHR path cannot be assumed to
provide. The frontend today has a single `invoke` (`src/lib/tauri/commands.ts`)
and no streaming consumer, so there is no existing client to preserve beyond that
one call. The frontend must reach the local server whose endpoint is injected by
the host, and the WebView's CSP currently allows only `ipc:` and
`http://ipc.localhost` in `connect-src` (`tauri.conf.json:21-30` and `31-41`).

**Corrected 2026-12-11.** The context above describes 2026-12-06 and the file it cites is
gone: F9 deleted `src/lib/tauri/commands.ts` with the statistics demo (`9445c73`) and the
thirteen command adapters with the host's registration (`94b27a8`). The client half of this
ADR's decision exists now as well, landed as F8 (`0a46a1a`, `a06eda1`), so the sentence is
preserved as what the ADR decided against, not as what the frontend is: the only place in
`src/` that dials the engine is `src/lib/grpc/client.ts:2@sha256:42fe4ff51b3df17e`.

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

## Amendments measured on 2026-12-08

| # | Decision in this ADR | Built | Evidence | Owed |
| --- | --- | --- | --- | --- |
| 1 | Decision 1: gRPC-Web over HTTP/1.1, server-streaming only | Server side implemented | `crates/architecture-transport-grpc/src/server/mod.rs:291,294,295@sha256:034c9ea4c38a142f`; `proto/architecture/v1/indexing.proto:56@sha256:aa17599c94fda663` is the only streaming RPC and it is server streaming | Confirmed for the server; the client does not exist yet (row 2) |
| 2 | Decision 2: the frontend gains one client layer under `src/lib/grpc/` — `client.ts`, `workspace.ts`, `config.ts`, `indexing.ts`, `errors.ts`, `types.ts` | **Not implemented.** Only the generated types are committed | `ls src/lib/grpc` → `generated`, `generated.test.ts`; none of the six files exists | **Not claimed.** This is F8, and F8 is explicitly not authorized by `docs/rfc/RFC-001-refactor-grpc.md` §1, §13 |
| 3 | Decision 3: streaming consumers keep `lastSeenSeq` and reconnect from `lastSeenSeq + 1` | **Not implemented** — it is a client rule and there is no client | `ls src/lib/grpc/generated` contains the generated messages only; `grep -rn lastSeenSeq src` prints nothing | **Not claimed.** Depends on row 2; the resume semantics themselves are proved server-side (`crates/architecture-transport-grpc/tests/indexing_stream.rs`, the resume case at `:221-233`) |
| 4 | Decisions 4–8: CSP in both strings, one listener, both flags mandatory, CORS not authorization, no two-listener fallback | Implemented | `apps/desktop/src-tauri/tauri.conf.json:25,35@sha256:4b74368b1e34a905`; `server/mod.rs:250-263,291,294,295`; `middleware/security.rs:11` names `PERMISSION_DENIED` for a foreign `Host`/Origin, and `:171-207` tests it | Confirmed, no action |
| 5 | Decision 9: no new product UI | Holds | no feature component consumed a transport client when this row was measured; the single remaining `invoke` was `src/lib/tauri/commands.ts`, deleted by F9 (`9445c73`, 2026-12-11), and `src/lib/grpc/client.ts:2@sha256:42fe4ff51b3df17e` is now the only place in `src/` that dials the engine | Confirmed, no action for the `invoke` half — **and one correction owed there:** the other half is no longer true, because F8 wired `src/features/IndexingFlow` to the client (`src/hooks/useIndexingFlow.ts:57-60@sha256:dde8a21d71b3d630`), and reconciling decision 9 against that measurement is F8's record, not this pass's |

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

- F5 fixed the generated TypeScript client and its version; F6 built the server. F8 — the
  client layer and the streaming consumers — has not run, so decisions 2 and 3 remain
  unimplemented.
- The D6 outcome is recorded here from the spike (`GRPC-WEB-COMPATIBILITY.md`
  §5). Of what F6 owed, the explicit Origin/Host rejection is implemented
  (`crates/architecture-transport-grpc/src/middleware/security.rs:85@sha256:b252000e4c4345e0`); the
  connection limits and the ordered shutdown are still owed and are tabulated in
  ADR-034 rows 3 and 4.
