# `proto/` — the Protocol Buffers contract

The files under `proto/architecture/v1/` are the **single source of truth** for the
business contract between the desktop application and any client that is not the
Tauri IPC channel. The Rust types and service stubs are generated from them at build
time, and the TypeScript messages and gRPC-Web service definitions are generated into
`src/lib/grpc/generated/`; neither is edited by hand, so a change to the contract is
always a change to a `.proto` file first and a generated diff second.

```text
proto/architecture/v1/
  common.proto      # ErrorCode, ErrorDetail, IgnoreConfiguration, metadata value types
  workspace.proto   # WorkspaceService, Workspace and its requests/responses
  config.proto      # ConfigService, ConfigScope, Configuration and its requests/responses
  indexing.proto    # IndexingService (including WatchIndexingSession), session, warnings
```

One package (`architecture.v1`), proto3, one service per file, and no file that does
not correspond to a service or to a shared vocabulary. `graph.proto` does not exist
(see [Why `graph.proto` is absent](#why-graphproto-is-absent)).

## Services and RPCs

Every RPC below maps one to one to an operation that exists today; nothing was
invented for the contract.

| Service | RPC | Request → Response | Kind |
| --- | --- | --- | --- |
| `WorkspaceService` | `OpenWorkspace` | `OpenWorkspaceRequest` → `OpenWorkspaceResponse` | unary |
| | `CloseWorkspace` | `CloseWorkspaceRequest` → `CloseWorkspaceResponse` | unary |
| | `ListWorkspaces` | `ListWorkspacesRequest` → `ListWorkspacesResponse` | unary |
| `ConfigService` | `GetConfig` | `GetConfigRequest` → `GetConfigResponse` | unary |
| | `UpdateConfig` | `UpdateConfigRequest` → `UpdateConfigResponse` | unary |
| `IndexingService` | `StartIndexing` | `StartIndexingRequest` → `StartIndexingResponse` | unary |
| | `GetIndexingSession` | `GetIndexingSessionRequest` → `GetIndexingSessionResponse` | unary |
| | `ListIndexingSessions` | `ListIndexingSessionsRequest` → `ListIndexingSessionsResponse` | unary |
| | `CancelIndexing` | `CancelIndexingRequest` → `CancelIndexingResponse` | unary |
| | `RetryIndexing` | `RetryIndexingRequest` → `RetryIndexingResponse` | unary |
| | `WatchIndexingSession` | `WatchIndexingSessionRequest` → `stream IndexingEvent` | server streaming |

There is **no `GetWorkspace`**: a workspace is returned by `OpenWorkspace` and
enumerated by `ListWorkspaces`, and no read-by-id use case exists on the transport
surface. `WatchIndexingSession` is the only stream in the contract; client-streaming
and bidirectional streaming are not a requirement anywhere, so neither appears.

`ConfigService` states the global/project distinction once, as a `ConfigScope` value
inside a `ConfigTarget`, instead of the four IPC commands that carry it today
(`get_global_config`, `save_global_config`, `get_project_config`,
`save_project_config`). RFC-001 §7.2 sketched those as four RPCs; F5 collapsed them
into two scope-carrying RPCs as the task specifies, because two operations times two
scopes is one distinction, not four operations. Adding a scope is a new enum value,
not a new RPC.

## Why `graph.proto` is absent

`GraphService` is deferred beyond F6: `architecture-application`'s graph service is
still a stub with no behaviour to migrate, and RFC-002 owns the projection shape, so a
`.proto` today would freeze an API that does not exist.

## Why there is no statistics RPC

`calculate_statistics` is scaffolding, not product API (RFC-001 D3, ADR-032 decision
6). It stays a Tauri command until F9, when it is deleted together with
`StatisticsDemo` and its 26 frontend tests. Putting it on the transport surface would
migrate a demo into a compatibility obligation.

## Rules every file follows

### Requests and responses are messages

Every request and every response is a named message. No RPC takes or returns a bare
primitive, and none returns a bare `repeated` field, so a request or response can gain
a field later without breaking a caller. Empty responses (`CloseWorkspaceResponse`,
`CancelIndexingResponse`, `UpdateConfigResponse`, `ListWorkspacesRequest`) are explicit
messages for exactly this reason.

### Enums start with a zero value suffixed `_UNSPECIFIED`

proto3 requires a zero value, and it must not be a meaningful default. Every enum in
this package therefore opens with a sentinel that means "not set" and is never emitted
by a correct server: `ERROR_CODE_UNSPECIFIED`, `CONFIG_SCOPE_UNSPECIFIED`,
`INDEXING_STATUS_UNSPECIFIED`, `SEVERITY_UNSPECIFIED`, `WARNING_CODE_UNSPECIFIED`. A
sentinel that doubles as a real value is how a client silently reads a default it never
received.

### Well-known types, not hand-rolled scalars

Every instant is a `google.protobuf.Timestamp`, never an integer count and never a
pre-formatted string. The domain stores milliseconds in
`architecture_domain::Timestamp`; the conversion in both directions happens at the
**transport boundary in F6**, so no DTO string format and no millisecond convention
leaks into the contract. The same rule applies to the explicit-null case, which uses
`google.protobuf.NullValue` rather than a sentinel of our own.

Presence is expressed with proto3 `optional` where absence is a fact the domain can
represent: `last_indexed_at`, `completed_at`, `snapshot_id`, `eta_millis`,
`current_file`, `message`, `project_id`, `file_path`, `adapter_id`,
`cache_directory`. "Never indexed" is not "indexed at the epoch", and "unknown
remaining time" is not "zero milliseconds".

### Field numbering and reservation

A field number is **never reused** and **never renumbered**, in any file of this
package. A field that is removed has its **number and name reserved** with `reserved`
so neither can be reintroduced with a different meaning, and so an old client cannot
silently decode a new field into an old one.

Nothing has been removed yet, so no file currently contains a `reserved` statement.
The rule is stated here, and repeated at the top of each file, so the first removal
follows it instead of starting a new convention.

A protobuf `map` is also avoided where ordering matters: `MetadataMap` is a repeated
entry message rather than `map<string, MetadataValue>`, because protobuf maps serialise
in an unspecified order and the determinism contract requires equal metadata to produce
equal bytes. The transport sorts entries by key, which is the domain `BTreeMap`'s order.

## Generated Rust

`crates/architecture-transport-grpc/build.rs` compiles the four files with
`tonic-prost-build` into `OUT_DIR`, and `crates/architecture-transport-grpc/src/generated.rs`
includes the result. Because all four files share one package, the output is a single
`architecture.v1.rs` module, reachable as
`architecture_transport_grpc::generated::*`.

```text
# Regenerate (and compile) from the repository root
cargo build -p architecture-transport-grpc

# What the build produces, named after the package
target/debug/build/architecture-transport-grpc-*/out/architecture.v1.rs

# Prove generation works from nothing
cargo clean && cargo check --workspace --all-targets
```

The generated code is **not committed**: it is produced on every clean build, so there
is no checked-in copy that could go stale against the `.proto` files. The staleness gate
is therefore the build itself — a clean checkout either regenerates the contract or
fails (`build.rs` declares `rerun-if-changed` on the proto directory and on each file,
and `rerun-if-env-changed=PROTOC`).

### `protoc` is an external requirement, not a vendored one

`prost-build` shells out to `protoc`, resolving it from the `PROTOC` environment
variable and then from `PATH`; without it the build fails with
`Could not find protoc`. The version observed on this machine is:

```text
$ protoc --version
libprotoc 36.1
```

Debian/Ubuntu: `apt-get install protobuf-compiler`. **CI and packaging must install it
(or set `PROTOC`)**; a vendored-`protoc` route was never evaluated and is NOT VERIFIED
(RFC-001 R11, ADR-032). `build.rs` checks for it before generating and reports an
actionable error instead of a bare spawn failure.

### Resolved versions

The transport family is declared once in the root `Cargo.toml` and referenced by
`crates/architecture-transport-grpc/Cargo.toml`. The versions are the ones ADR-032
records as observed in the F0.2 spike, and they are what crates.io resolves today:

| Crate | Requirement | Resolved | Verified by |
| --- | --- | --- | --- |
| `tonic` | `0.14.9` | **0.14.9** | `cargo search tonic --limit 1` → `tonic = "0.14.9"`; `Cargo.lock` |
| `tonic-prost` | `0.14.9` | **0.14.9** | `cargo search tonic-prost --limit 1` → `tonic-prost = "0.14.9"`; `Cargo.lock` |
| `tonic-prost-build` | `0.14.9` | **0.14.9** | `cargo search tonic-prost-build --limit 1` → `0.14.9`; `Cargo.lock` |
| `prost` | `0.14.6` | **0.14.6** | `cargo search prost --limit 1` → `prost = "0.14.6"`; `Cargo.lock` |
| `prost-types` | `0.14.6` | **0.14.6** | `Cargo.lock` |
| `prost-build` | *(transitive)* | 0.14.6 | `Cargo.lock` (arrives through `tonic-prost-build`) |
| `protoc` | external | libprotoc 36.1 | `protoc --version` |

`tonic-web` is also 0.14.9 in the ADR table but is **not** declared yet: nothing
listens in F5, and this workspace declares no dependency it does not use. It arrives
in F6 together with the listener.

## Generated TypeScript (the gRPC-Web client contract)

The frontend is generated from the **same** four files with `ts-proto`, into
`src/lib/grpc/generated/`. There is no second `.proto` and no hand-written DTO, so the
Rust and TypeScript sides cannot drift: both read `proto/architecture/v1/`.

```text
# Regenerate from the repository root (needs `protoc`, see below)
bun run proto:gen
```

The script is one `protoc` invocation, and it resolves the plugin from the local
`node_modules` bin so a fresh clone works after `bun install` with no globally
installed plugin and no `npm i -g`:

```text
protoc -I proto \
  --plugin=protoc-gen-ts_proto=./node_modules/.bin/protoc-gen-ts_proto \
  --ts_proto_out=src/lib/grpc/generated \
  --ts_proto_opt=outputServices=generic-definitions,esModuleInterop=true,useExactTypes=false,env=browser \
  proto/architecture/v1/common.proto proto/architecture/v1/config.proto \
  proto/architecture/v1/indexing.proto proto/architecture/v1/workspace.proto
```

`-I proto` is the include root, so the output mirrors the proto path
(`architecture/v1/*.ts`); protoc rejects a file that is not under one of its
`--proto_path` entries. The script checks `protoc` and the local plugin **before**
running and exits `1` with an actionable message instead of a bare spawn failure.

### Generator flags and why

| Flag | Why |
| --- | --- |
| `outputServices=generic-definitions` | Emits the `*ServiceDefinition` object `nice-grpc-web` consumes. Without it ts-proto emits `@grpc/grpc-js` shaped services (`ServiceClient`/`handleUnaryCall`), which cannot run in a WebView. |
| `esModuleInterop=true` | Import style that matches the bundler (`moduleResolution: "bundler"`); a plain `import` of a message module works without `import * as`. |
| `useExactTypes=false` | The generated definition accepts plain message objects at the call site instead of exact message types, which is the ergonomics `nice-grpc-web` clients expect. |
| `env=browser` | No Node-only import anywhere in the output: this code runs in the WebView, not in Node. |
| `importSuffix` (default, empty) | Generated imports stay extensionless (`./common`), resolved by TypeScript's bundler mode and by Vite. |

Messages are generated as plain interfaces plus their `encode`/`decode`/`fromJSON`/
`toJSON`/`fromPartial` helpers, and timestamps are `Date`, not a string or a
millisecond count.

### The generated output is committed on purpose

```text
src/lib/grpc/generated/
  architecture/v1/common.ts        900 lines
  architecture/v1/config.ts        861
  architecture/v1/indexing.ts     3070
  architecture/v1/workspace.ts     887
  google/protobuf/struct.ts        670   # NullValue, for MetadataValue
  google/protobuf/timestamp.ts     259   # Timestamp
```

This is the opposite of the Rust choice, deliberately: Rust regenerates on every
build, but the frontend must **build and test on a machine without `protoc`**, so the
output is committed and the reproducibility gate is a separate check — run
`bun run proto:gen` twice and `git diff --exit-code` must be clean (protoc output is
deterministic for a pinned generator). The generated directory is in the eslint
ignores: it is not linted and it carries no hand-added disable, because a hand edit
under it is overwritten by the next run.

`src/lib/grpc/generated.test.ts` is the wiring proof, not a transport test: one
`IndexingEvent` round-trips through `encode`/`decode` with a nested snapshot, a
`Date`, and optional fields whose presence (a zero `eta_millis`, an empty
`current_file`) a plain JSON object would lose, and
`IndexingServiceDefinition.methods.watchIndexingSession` is asserted to be
server-streaming while a unary sibling is not.

### Resolved versions

Observed by reading each installed `package.json` after `bun install`, and `protoc`
from `PATH`:

| Package | Requirement | Resolved | Verified by |
| --- | --- | --- | --- |
| `ts-proto` (generator) | `2.23.13` | **2.23.13** | `node -e "…require('./node_modules/ts-proto/package.json').version"`; `bun.lock` |
| `nice-grpc-web` (runtime client, F8) | `3.3.13` | **3.3.13** | same, `nice-grpc-web/package.json`; `bun.lock` |
| `@bufbuild/protobuf` (encoder/decoder) | `2.17.0` | **2.17.0** | same; imported by every generated file as `@bufbuild/protobuf/wire` |
| `nice-grpc-common` | *(transitive)* | 2.0.4 | `nice-grpc-web`'s dependency; not imported by generated code |
| `protoc` | external | libprotoc 36.1 | `protoc --version` |

These are the versions the F0.2 spike recorded as observed
(`docs/rfc/f0.2/GRPC-WEB-COMPATIBILITY.md` §4, ADR-032), pinned exactly. `ts-proto`
2.x moved the low-level reader/writer to `@bufbuild/protobuf`, and the committed
generated source imports it at runtime, so it is a direct dependency of the app and
not a devDependency; `ts-proto` itself is build-time only and stays a devDependency
with `nice-grpc-web`, which F8 consumes.

### `protoc` is required for the TypeScript side too

`bun run proto:gen` needs `protoc` on `PATH` (or in `PROTOC`), exactly like the Rust
build: `libprotoc 36.1` was what worked here, and Debian/Ubuntu installs it with
`apt-get install protobuf-compiler`. It is **not** vendored and no vendored route was
evaluated (RFC-001 R11, ADR-032). Building and testing the frontend do **not** need
it — the committed output is the build input; only regeneration does.

## Streaming: `WatchIndexingSession`

The semantics are `docs/rfc/f0.2/STREAMING-PROTOCOL.md` §1–§12, and the invariants a
reader of the messages cannot see — assign-and-register in one critical section,
sequence rules, the replay table, per-subscriber backpressure, disconnection versus
cancellation, client bookkeeping, terminal retention — are copied as comments onto
`IndexingEvent`, `WatchIndexingSessionRequest` and `SessionSnapshot`, where they
constrain a reader.

The envelope shape differs from the §2 sketch in one respect, recorded here so the
difference is deliberate and visible: §2 sketches a two-member oneof
(`snapshot | delta`) whose delta also carries `warnings_added`, `warnings_removed` and
a `terminal` flag. This contract keeps the same "exactly one payload per event"
property but names four members — `snapshot`, `delta`, `warnings`, `terminal` — and
adds `emitted_at` beside the sequence, so progress, warnings and the end of the
session are separate events instead of optional parts of one delta. The rules §2
states still hold unchanged: a snapshot replaces state and is idempotent, a delta
mutates it and never restates the warning list, sequences start at 1 and are strictly
increasing and gap-free, `0` means "no sequence", and the terminal event consumes the
next sequence like any other event.

`IndexingStatus` carries only the stages the pipeline reaches — pending, discovering,
hashing, verifying, completed, cancelled, failed. The four domain values with no
production code path (`Parsing`, `Extracting`, `Resolving`, `BuildingGraph`) are
deliberately absent, because the recorded F5 gate is "either implemented or absent" at
the moment the enum becomes a wire contract (F1 log entry L7, RFC-002 G-07). A stage
that becomes reachable is added as a new value; the numbers stay free until then.
