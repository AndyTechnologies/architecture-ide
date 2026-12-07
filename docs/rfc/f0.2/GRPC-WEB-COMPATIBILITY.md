# F0.2 — gRPC-Web and WebView compatibility

- **Phase:** F0.2 (design review; documentation only)
- **Refactor baseline:** `main` = `origin/main` = `33bb4eb`, Phase 1 **merged**;
  branch `refactor/layered-grpc`.
- **Worktree:** tracked files clean; only the F0.2 documents are untracked
- **Status (2026-12-06, 13:46–14:05 UTC):** the spike **was executed** outside the
  repository (`/tmp/gpIC73Q2/gaXb6aiK/rfc-spike`, deleted with the session temp
  dir) with rustc 1.98.0, protoc 36.1, tonic/tonic-web 0.14.9 and
  nice-grpc-web 3.3.13, and **D6 is answered: one listener serves native gRPC
  over HTTP/2 and gRPC-Web over HTTP/1.1 simultaneously** (evidence in §5). Every
  cell below is either an observed command output or explicitly `NOT VERIFIED`;
  no version, API name or capability was written without a command.

## 1. Purpose and rules

This document is the compatibility evidence that F5/F8 need. It exists so the
missing evidence is explicit rather than assumed.

Rules:

1. **No version may be written without evidence.** Every version cell stays
   `PENDING` until a source is recorded next to it (release notes, crate metadata,
   or an observed build with a recorded command).
2. The spike runs **outside this repository**, in the OS temp directory, and
   commits nothing. It must not modify `src-tauri/Cargo.toml`, `package.json` or
   any lockfile in the workspace.
3. A platform row may only be marked `VERIFIED` with a recorded observation
   (command, version, output). "Should work" is `NOT VERIFIED`.
4. Only Linux/WebKitGTK, Node/undici and jsdom/XHR can be verified locally in
   this environment; macOS and Windows rows cannot be promoted here at all.
5. `VERIFIED` and `NOT VERIFIED` are the only statuses; `PENDING` means not yet
   attempted.

Nothing under `src-tauri/`, `crates/`, `package.json` or a lockfile was created,
modified or read by a build in this spike; the only repository change is this
document.

## 2. Spike cases

The spike exposed one unary RPC (`Echo`) and one server-streaming RPC
(`StreamEvents`) from `proto/spike.proto`, bound `127.0.0.1:0`, printed the
assigned port (`LISTENING addr=127.0.0.1:<port>`) and required a bearer token on
both methods (a tonic interceptor, in front of the service, so it sees translated
gRPC-Web requests too). The server also runs a background "indexing work" task
that increments a counter every 20 ms and reports it in both RPCs, so
"work continued" is observable rather than asserted.

| # | Case | Result | Evidence (command and observed output excerpt) | Status |
| --- | --- | --- | --- | --- |
| G-0 | Build the server and both clients from a small proto | `tonic-prost-build` generated server+client code; 6 binaries built; `protoc` **must exist** (`PROTOC`/`PATH`), it is not vendored | `cargo build --release` → `Finished \`release\` profile [optimized] target(s) in 35.09s`. `PROTOC=/nonexistent/protoc cargo build --release` → `Error: Custom { kind: NotFound, error: "Could not find \`protoc\`… To install it on Debian, run \`apt-get install protobuf-compiler\`…" }` (exit 1) | VERIFIED |
| G-1 | Native Rust gRPC client over HTTP/2 against the local server | the native path works with no proxy and no TLS | `./target/release/native_client 127.0.0.1:41135 s3cr3t` → `NATIVE connected url=http://127.0.0.1:41135 http2_prior_knowledge=true_alpn=false`, `NATIVE unary_ok text="echo:hello" work_counter=1` | VERIFIED |
| G-2 | TypeScript/JavaScript gRPC-Web client over HTTP/1.1 against the same server | the WebView path works; the client library speaks **binary** framing only | `node dist/main.js http://127.0.0.1:42021 s3cr3t` → `WEB unary_ok text="echo:hello-web" workCounter=457`, `WEB stream_end events=5 seqs=1,2,3,4,5`; plus a **real WebKitGTK 2.54.4** run (§3): `webview_unary_ok http=200 … body_trailer="grpc-status:0"` | VERIFIED |
| G-3 | Unary RPC end-to-end | request/response mapping and error mapping work | native: `NATIVE unary_ok text="echo:hello"`; web: `WEB unary_ok text="echo:hello-web"`; raw HTTP/1.1: `HTTP_CODE=200`, body frames `\0\0\0\0\v \n\aecho:hi 020…` + trailer frame `200 \0\0\0\017 grpc-status: 0\r\n` | VERIFIED |
| G-4 | Server streaming end-to-end | sequencing works on both transports; the browser sees chunks incrementally | native `NATIVE stream_end events=5 last_seq=5`; web `WEB stream_end events=5 seqs=1,2,3,4,5 texts=event-1\|…\|event-5`; WebKitGTK `webview_stream_ok http=200 events=5 first_chunk_ms=21 body_trailer="grpc-status:0"` (first chunk before the stream finished ⇒ no buffering to the end) | VERIFIED |
| G-5 | Auth metadata propagation (token on every call and on the stream) | the token reaches the server through every client; wrong token is rejected | `NATIVE unary_wrong_token code=Unauthenticated code_num=16 message="invalid or missing bearer token"`, `NATIVE unary_no_token code=Unauthenticated code_num=16`, `NATIVE stream_wrong_token_open code=Unauthenticated code_num=16`; web `WEB unary_wrong_token code=16 … details="invalid or missing bearer token"`, `WEB stream_wrong_token code=16`; WebKitGTK error responses carry it in **headers**: `header_grpc_status="16" header_grpc_message="invalid%20or%20missing%20bearer%20token"` | VERIFIED |
| G-6 | CORS preflight and headers (allowed and disallowed origin) | allowed origin passes, foreign origin gets no allow header; **the server still serves the foreign-origin request** | `OPTIONS` with `origin: http://127.0.0.1:1420` → `status=200 acao="http://127.0.0.1:1420" acah="content-type,authorization,x-grpc-web,x-user-agent,grpc-timeout" acam="POST,OPTIONS"`; `origin: http://evil.example` → `status=200 acao=null`; actual POST with `origin: http://evil.example` → `status=200 acao=null`; `tonic-web` alone (no `tower-http` CorsLayer) → preflight `HTTP/1.1 400 Bad Request` and the real WebView fails with `TypeError Load failed` | VERIFIED |
| G-7 | Abrupt client disconnect during streaming | the server detects the gone observer, does not cancel the work and keeps serving | native: `DISCONNECT stream_dropped=true`, `DISCONNECT work_counter_after=1414 delta=31`, `DISCONNECT server_alive=true work_continued=true`, `DISCONNECT new_stream_after_drop events=3`; server log `STREAM client_gone id=drop-1 at_seq=3`, `STREAM end id=drop-1 active_streams=0`; web: `WEB stream_aborted name=AbortError … got_events=2`, `WEB after_abort server_alive=true work_before=466 work_after=497 delta=31` | VERIFIED |
| G-8 | Ordered shutdown with an active stream | drain ends the stream cleanly, the process exits, the port is released, no task stays alive | `SIGTERM` with a stream in flight: `server_exit_status=0 server_exit_ms=7`, server log `STREAM drained_at_seq=5`, `WORK task stopping (work_counter=16)`, `SHUTDOWN serve_returned … active_streams=0`, client `LONG stream_closed_cleanly`, `PORT_STILL_BOUND=no`, `BIND_AFTER_EXIT=ok`. **Without** a stream-level drain the same signal produced `server_exit_status=3 server_exit_ms=3008`, `SHUTDOWN grace_expired … active_streams=1`, client `LONG stream_error code=Unknown code_num=2 message="h2 protocol error: error reading a body from connection"` | VERIFIED |

Notes on the two `G-8` runs: `serve_with_shutdown`'s graceful shutdown alone did
**not** end an in-flight server stream. The clean run ended because the hand-written stream
handler also watched the shutdown signal (`STREAM drained_at_seq=5`); the second
run shows what happens without it. This is a design requirement for F6, not an
implementation detail.

### 2.1 What the spike actually built

All of it lives in `/tmp/gpIC73Q2/gaXb6aiK/rfc-spike` (outside the repository):

- `proto/spike.proto` — one service, one unary, one server-streaming RPC.
- `rust/` — `spike-rs` crate; `build.rs` calls
  `tonic_prost_build::configure().compile_protos(...)`; binaries `server`,
  `native_client`, `disconnect`, `long_stream`, `limits`.
- `web/` — npm project; `ts-proto` codegen into `src/gen/spike.ts` with
  `outputServices=generic-definitions`, consumed by `nice-grpc-web`; `dist/main.js`
  is the browser-like client (Node 26 `fetch`/undici).
- `webview/` — standalone GTK3 + WebKit2 4.1 page and runner (real WebKit engine
  under `Xvfb`), raw `fetch`-based gRPC-Web with a CSP meta tag.
- `shutdown_test.sh` — SIGTERM harness that measures exit status, exit latency
  and port release.

Server shape that produced the single-listener result (§5):

```text
Server::builder()
    .accept_http1(true)                       // required for gRPC-Web over HTTP/1.1
    .layer(CorsLayer …)                       // outermost: answers preflight
    .layer(tonic_web::GrpcWebLayer::new())    // gRPC-Web translation
    .add_service(SpikeServer::with_interceptor(svc, auth))
    .serve_with_incoming_shutdown(TcpListenerStream::new(listener), shutdown)
```

## 3. Per-platform WebView matrix

| Platform | WebView | Transport under test | Locally verifiable | Status | Evidence |
| --- | --- | --- | --- | --- | --- |
| Linux | WebKitGTK **inside the Tauri app shell** | gRPC-Web over HTTP/1.1 | no | NOT VERIFIED | The Tauri app shell was not exercised: that would require building/modifying the repository, which this task forbids. The engine itself was verified in the row below. |
| Linux | **standalone** GTK3 WebKit2 4.1 window (`Xvfb`), page served from `http://127.0.0.1:1420` | gRPC-Web over HTTP/1.1 | yes | VERIFIED | `webkit2gtk-4.1 2.54.4`; UA `…AppleWebKit/605.1.15 (KHTML, like Gecko) Version/60.5 Safari/605.1.15`; `webview_unary_ok http=200 text="echo:hello-webview" counter=8921 body_trailer="grpc-status:0"`, `webview_stream_ok http=200 events=5 first_chunk_ms=21`, wrong token `header_grpc_status="16"` |
| Linux | WebKitGTK (same window) | native gRPC over HTTP/2 | yes | NOT VERIFIED (capability absent) | `fetch` with `content-type: application/grpc` from the WebView → `webview_native_grpc_attempt http=400`; browsers have no API for HTTP/2 trailers or prior-knowledge h2c, and the server answers HTTP/1.1 `application/grpc` with `400` (see §6). |
| macOS | WKWebView | gRPC-Web over HTTP/1.1 | no | NOT VERIFIED | Not reachable in this environment; no macOS host was used. |
| Windows | WebView2 (Chromium) | gRPC-Web over HTTP/1.1 | no | NOT VERIFIED | Not reachable in this environment; no Windows host was used. |
| Node (spike harness) | Node 26 `fetch` (undici) via `nice-grpc-web` 3.3.13 | gRPC-Web over HTTP/1.1 | yes | VERIFIED | `node dist/main.js http://127.0.0.1:42021 s3cr3t` → unary, streaming (`events=5`), 16 on bad token, `AbortError` on abort |
| Node (spike harness) | Node 26 `fetch` (undici), raw | gRPC-Web **text** (`application/grpc-web-text` + `accept`) | yes | VERIFIED | `curl … -H "content-type: application/grpc-web-text" -H "accept: application/grpc-web-text"` → `HTTP_CODE=200`, `content-type: application/grpc-web-text+proto`, body `AAAAAAwKB2VjaG86aGkQ3U8=gAAAAA9ncnBjLXN0YXR1czowDQo=` (= base64 per frame) |
| jsdom (frontend test env) | XHR | gRPC-Web over HTTP/1.1 | yes | NOT VERIFIED | Not exercised in this spike. jsdom has no streaming response body; a jsdom harness would prove only the request-building path. |

Notes that survive verification:

- **CSP3 `connect-src http://127.0.0.1:*` was observed to work** in WebKitGTK
  2.54.4: the page ran under `default-src 'none'; script-src 'unsafe-inline';
  connect-src http://127.0.0.1:*` and all of its `fetch` calls to a
  not-known-in-advance port succeeded (`webview_*` lines above). No fixed port and
  no re-publish on restart is required *for this engine version*; macOS and
  Windows rows still owe this observation (RFC-001 R5,
  `LOCAL-SERVER-SECURITY.md` §3).
- jsdom/XHR proves the frontend code path, not a real WebView. Passing in jsdom
  does not promote a platform row.
- No row may be promoted to VERIFIED by documentation reading alone; it needs an
  observed call.
- The `tauri://localhost` origin also passed the preflight allowlist
  (`acao="tauri://localhost"`), so a Tauri-production origin can be allowed
  without a wildcard.

## 4. Version matrix

Observed on 2026-12-06 with `rustc 1.98.0 (88d9e12ae 2026-08-18)`,
`cargo 1.98.0 (797e8a9bc 2026-08-05)`, `libprotoc 36.1`, `node v26.8.1`,
`npm 11.19.0`, Arch Linux rolling on x86_64. Cargo values are the versions
selected in the spike's `Cargo.lock`; npm values come from `npm ls --depth=0`.

| Component | Version | Status | Source |
| --- | --- | --- | --- |
| `tonic` | 0.14.9 | VERIFIED | `Cargo.lock` after `cargo fetch`; also `cargo add tonic --dry-run` → `Adding tonic v0.14.9` |
| `tonic-prost` | 0.14.9 | VERIFIED | `Cargo.lock` |
| `tonic-prost-build` | 0.14.9 | VERIFIED | `Cargo.lock` (build-dependency; `prost-build` 0.14.6 under it) |
| `tonic-web` | 0.14.9 | VERIFIED | `Cargo.lock`; `GrpcWebLayer` in use during every run |
| `prost` | 0.14.6 | VERIFIED | `Cargo.lock`; `cargo add prost --dry-run` → `Adding prost v0.14.6` |
| `prost-build` / `prost-types` | 0.14.6 | VERIFIED | `Cargo.lock` |
| `tokio` | 1.54.1 | VERIFIED | `Cargo.lock` |
| `tokio-stream` | 0.1.19 | VERIFIED | `Cargo.lock` |
| `tower` / `tower-http` / `tower-layer` | 0.5.3 / 0.7.1 / 0.3.3 | VERIFIED | `Cargo.lock` |
| `hyper` / `h2` / `http` / `axum` / `futures` | 1.13.0 / 0.4.21 / 1.6.0 / 0.8.9 / 0.3.34 | VERIFIED | `Cargo.lock` (transitive, printed by the resolution, not chosen by hand) |
| `protoc` | libprotoc 36.1, on `PATH` at `/usr/bin/protoc` | VERIFIED | `protoc --version` → `libprotoc 36.1`. **Required at build time**; removing it fails the build (G-0). No vendoring path was used; a vendored-`protoc` dependency (`protoc-bin-vendored` or similar) was **not** evaluated. |
| TypeScript gRPC-Web generator | `ts-proto` 2.23.13 (`outputServices=generic-definitions`) | VERIFIED | `npm ls --depth=0`; generated `src/gen/spike.ts` exports `SpikeDefinition` |
| Runtime gRPC-Web client (TS) | `nice-grpc-web` 3.3.13 (with `nice-grpc-common` 2.0.4) | VERIFIED | `npm ls --depth=0`; every `WEB …` line above |
| TypeScript compiler used for the spike | 7.0.2 | VERIFIED | `npx tsc --version` → `Version 7.0.2` |
| MSRV (Rust, observed set) | 1.88 (max of the observed `rust-version` fields) | VERIFIED | `tonic`/`tonic-prost`/`tonic-prost-build`/`tonic-web` 0.14.9 → `rust-version = "1.88"`; `prost`/`prost-build` 0.14.6 and `tokio` 1.54.1 → `1.85`; `tower-http` 0.7.1 → `1.65`. Toolchain used: 1.98.0 |
| WebKitGTK engine used for the real-WebView run | 2.54.4 (GTK 3.24.52) | VERIFIED | `pkg-config --modversion webkit2gtk-4.1` → `2.54.4`; `WebKit2.get_major_version()…` → `2 54 4` |
| `petgraph` (F3, unrelated to transport) | PENDING | PENDING | Not part of this spike. Note: `petgraph 0.8.3` appears in the spike lock only as a **build** dependency of `prost-build` (`cargo tree -i petgraph`); that is not a runtime result and does not settle the F3 choice. |

Nothing in this matrix is a recommendation; the versions are simply what was
executed. The repository still declares no transport dependency.

## 5. D6 — does ONE listener serve native gRPC and gRPC-Web simultaneously?

**Yes, one listener did serve both.** Recorded on a single process, single
socket, one port:

```text
$ ss -ltnp "sport = :42021"
LISTEN 0  128  127.0.0.1:42021  0.0.0.0:*  users:(("server",pid=610393,fd=9))
```

Simultaneous use of that one port, same run:

```text
$ ./target/release/long_stream 127.0.0.1:42021 s3cr3t &   # native, HTTP/2
$ curl --http1.1 -X POST http://127.0.0.1:42021/spike.v1.Spike/Echo \
    -H "content-type: application/grpc-web+proto" -H "x-grpc-web: 1" \
    -H "authorization: Bearer s3cr3t" --data-binary @req.bin
grpc-web-unary-1 http=200 http_version=1.1
grpc-web-unary-2 http=200 http_version=1.1
grpc-web-unary-3 http=200 http_version=1.1
native_stream_events=10
```

The two transports are distinguished by content type, no proxy and no second
port are involved:

| Request | Result on the same port |
| --- | --- |
| `content-type: application/grpc` over **HTTP/2 prior knowledge** | `HTTP/2 200`, `content-type: application/grpc`, trailers `grpc-status: 0` |
| `content-type: application/grpc-web+proto` over **HTTP/1.1** | `HTTP/1.1 200`, `content-type: application/grpc-web+proto`, in-band trailer frame `grpc-status: 0\r\n` |
| `content-type: application/grpc` over **HTTP/1.1** | `400 Bad Request` (empty body): native gRPC is HTTP/2-only here |
| `OPTIONS` preflight with an allowed origin | `200` + `access-control-allow-origin` |

**Fallback was not needed**, so the two-listener design and its doubled security
surface (`LOCAL-SERVER-SECURITY.md`, this document §5 step 6) are not required by
the evidence. If a later tonic release regresses this, the fallback stays
available: two listeners over the same service set, each enforcing the same
token, Origin, Host and CORS rules.

Single-listener caveats that are load-bearing:

1. `accept_http1(true)` is **mandatory**. With `SPIKE_HTTP1=0` the same binary
   served native HTTP/2 (`HTTP_CODE=200`) but the HTTP/1.1 gRPC-Web request failed
   at the protocol level: `curl: (1) Received HTTP/0.9 when not allowed` (exit 1).
2. A CORS layer is **mandatory** as well. `tonic-web` alone answered preflight
   with `HTTP/1.1 400 Bad Request`, and the real WebView then failed with
   `TypeError Load failed` for every call.
3. Native clients must use HTTP/2 with prior knowledge on cleartext loopback
   (observed: `Endpoint::from_shared("http://…").connect()` reached the server
   over HTTP/2 with no ALPN); there is no h2c upgrade path — the HTTP/1.1
   `application/grpc` request got `400`.

## 6. Constraints and friction discovered

- **`protoc` is an external build requirement.** `prost-build` 0.14.6 shells out
  to `protoc` from `PROTOC` or `PATH`; there is no vendoring inside the crates.
  Removing it produced the build-script error quoted in G-0. Packaging and CI for
  F5/F7 must install `protobuf-compiler` (or set `PROTOC`) — `libprotoc 36.1` was
  what worked here. Note that a "protoc-bin-vendored" style dependency was **not**
  evaluated, so that path is NOT VERIFIED.
- **Native gRPC needs HTTP/2, gRPC-Web needs HTTP/1.1 (or h2).** The same
  `application/grpc` request succeeded on HTTP/2 and returned `400` on HTTP/1.1.
  Browsers cannot set the required framing/trailers, so the WebView path is always
  gRPC-Web.
- **Required request headers on the browser path**: `content-type:
  application/grpc-web+proto`, `x-grpc-web: 1`, `x-user-agent` (sent by
  `nice-grpc-web`), `authorization` for auth, and `accept:
  application/grpc-web-text` only when text is wanted. The preflight allowlist
  that worked was `access-control-allow-headers: content-type, authorization,
  x-grpc-web, x-user-agent, grpc-timeout` and `access-control-allow-methods:
  POST, OPTIONS`, with `access-control-expose-headers: grpc-status, grpc-message,
  grpc-status-details-bin`.
- **Error status travels in different places per path.** Successful streaming
  responses carry `grpc-status: 0` in the **body** trailer frame (flag byte
  `0x80`); error responses carried `grpc-status: 16` in the **HTTP headers**
  instead, with the message percent-encoded
  (`grpc-message: invalid%20or%20missing%20bearer%20token`). A frontend interceptor
  that only reads body trailers sees `(none)` on failures — the real WebKitGTK run
  showed exactly that before the header was also read. F8 must handle both.
- **CORS is not server-side authorization.** A request with `origin:
  http://evil.example` was still served (`status=200`) with no
  `access-control-allow-origin`; only the browser refuses to read it. S7's
  "Origin allowlist, strict Host validation" must therefore be implemented as
  explicit server checks, not delegated to the CORS layer.
- **CORS configuration is not free.** Without an explicit
  `tower-http::cors::CorsLayer` (or equivalent) placed **outside**
  `GrpcWebLayer`, preflight returned `400` and the WebView could not call at all.
  With it, a non-allowlisted origin gets `200` and no allow header.
- **Message size limit is 4 MiB, and the error code is `OutOfRange` (11), not
  `ResourceExhausted`.** Observed:
  `request_bytes=1048576 mib=1 ok`;
  `request_bytes=4194304 mib=4 code=OutOfRange code_num=11 message="Error,
  decoded message length too large: found 4194309 bytes, the limit is: 4194304
  bytes"`. Any snapshot or diff larger than that needs an explicit limit decision
  plus a mapping rule in the error table (`ERROR-BOUNDARIES.md`).
- **Binary framing is enough; text format was not required.** Both clients
  (`nice-grpc-web` and the raw-fetch WebView page) streamed successfully with
  binary framing, and `nice-grpc-web` hardcodes `application/grpc-web+proto`
  (inspection of `makeCall.js`, not a guess). Text format works on the server only
  when the client sends `accept: application/grpc-web-text`; with content type
  alone the response came back `application/grpc-web+proto`. Text encoding is
  per-frame base64 concatenation, not one base64 stream. There is therefore no
  requirement to use text, and no measured reason to add it.
- **Graceful shutdown does not drain streams by itself.** Without a handler-level
  drain the process only exited when the harness grace timeout fired
  (`SHUTDOWN grace_expired … active_streams=1`, exit status 3) and the client saw
  `Unknown / "h2 protocol error: error reading a body from connection"`. With the
  drain it exited in 7 ms with `active_streams=0` and the client saw a clean
  stream end.
- **Port release after an abrupt exit is not instant.** The drained run left
  nothing (`ss` empty for the port, a plain `bind` succeeded). The forced-exit run
  left `TIME-WAIT 127.0.0.1:<port>` and a plain `bind` failed with
  `[Errno 98] Address already in use`, while `SO_REUSEADDR` bound fine. Restart
  logic for F7 should set `SO_REUSEADDR` on the listener.
- **Requested-port instability**: the spike bound port `0` and printed the
  assigned ephemeral port (`41135`, `42021`, `43717`, `45869`, …), which is what
  the CSP wildcard needs. A fixed port is not required by anything observed here.
- **Codegen command shape**: `protoc -I ../proto --plugin=./node_modules/.bin/protoc-gen-ts_proto --ts_proto_out=src/gen --ts_proto_opt=outputServices=generic-definitions,esModuleInterop=true,useExactTypes=false,env=node,importSuffix=.js spike.proto`.
  `protoc` rejected a proto path outside its `--proto_path`
  (`File does not reside within any path specified using --proto_path`), so the
  include directory must be an exact prefix of the proto filename.
- **`nice-grpc-web` requires `Metadata` objects, not plain objects.** A plain
  `{ authorization: … }` failed type-checking (`Type '…' is missing the following
  properties from type 'Metadata'`); `new Metadata().set('authorization', …)`
  worked. This is F8-relevant ergonomics, not a protocol issue.

## 7. What F7 and F8 must still prove

F7 (Tauri host and bootstrap) must still prove:

1. The real Tauri app WebView on Linux, macOS and Windows loads the page and calls
   the local server (this document verified the WebKitGTK **engine** only, in a
   standalone GTK window under `Xvfb`).
2. `csp`/`devCsp` with `connect-src http://127.0.0.1:*` in the app's own
   configuration, plus that the WKWebView/WebView2 engines honor the wildcard port
   (verified for WebKitGTK 2.54.4 only).
3. Bootstrap-token injection into the WebView, and that the token is invalidated on
   shutdown.
4. Listener lifecycle inside the app process: bind on startup, `SO_REUSEADDR`,
   port publication to the frontend, ordered shutdown on window close/`SIGTERM`.
5. Strict Host validation and server-side Origin rejection (the spike shows the
   CORS layer alone does not reject).

F8 (frontend gRPC-Web client) must still prove:

1. The chosen generator + runtime pair wired into the real build (the spike used
   `ts-proto` 2.23.13 + `nice-grpc-web` 3.3.13; that is an observation, not a
   decision), including the `protoc` requirement in CI and packaging.
2. Error surfacing from both places `grpc-status` appears (body trailer on success,
   HTTP header on failure) and mapping into the app's error model.
3. Streaming with cancellation/abort from the frontend, reconnection and
   `INVALID_ARGUMENT` handling for a `last_sequence` beyond the buffer.
4. That `RESOURCE_EXHAUSTED`/`OutOfRange` message-size limits are surfaced
   understandably and that large snapshots stay under 4 MiB or are chunked.
5. The jsdom/XHR test path (currently NOT VERIFIED), and that no frontend test
   claims WebView parity.

## Appendix A — spike protocol as executed

1. Scratch directory created outside the repository (`mktemp`-style temp path);
   nothing committed, and the repository was never added as a workspace member.
2. Server: one unary and one server-streaming method, `tonic` + `tonic-web` +
   `prost`, bound `127.0.0.1:0`, printed the assigned port.
3. Clients: tonic native client (unary, streaming, auth, limits, disconnect) and a
   TypeScript gRPC-Web client run both in Node 26 (undici) and in a real WebKitGTK
   WebView.
4. Recorded per case: command, versions, output, exit code, observation.
5. Only observations were copied here; no spike code was copied into the
   repository.
6. The fallback described in §5 step 6 (two listeners) was not needed.

Reproduction order that mattered (all in the temp directory):

```text
cargo build --release                                   # exit 0
PROTOC=/nonexistent/protoc cargo build --release        # exit 1, protoc required
./target/release/server                                 # prints LISTENING addr=127.0.0.1:<port>
./target/release/native_client <addr> s3cr3t            # exit 0
./target/release/disconnect <addr> s3cr3t               # exit 0
./target/release/limits <addr> s3cr3t                   # exit 0
node dist/main.js http://127.0.0.1:<port> s3cr3t        # exit 0
xvfb-run -a python3 webview/spike_webview.py "http://127.0.0.1:1420/index.html?grpc=…" 40   # exit 0
./shutdown_test.sh drain1 1                             # server exit 0, 7 ms, port released
./shutdown_test.sh nodrain 0                            # server exit 3 after 3008 ms, TIME-WAIT
```

## Appendix B — what this document still does not decide

- No listener architecture beyond the observation in §5; no proxy; no TLS
  (every run was cleartext loopback, so ALPN/TLS serve-path behavior and the
  "skip `accept_http1` with TLS" path are NOT VERIFIED).
- No port policy beyond "ephemeral port works"; no protobuf feature flags; no
  frontend framework integration; no message-size limit decision.
- No dependency and no lockfile change in this repository: none of the versions in
  §4 is a decision.
