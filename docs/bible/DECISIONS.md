# Architecture Decision Register

This register summarizes the product decisions approved for architecture-ide v1.0. Detailed ADR files may be added as implementation-level trade-offs are tested.

| ID | Decision | Status | Consequence |
|---|---|---|---|
| ADR-001 | Product is an architecture-first desktop IDE, not a source editor | Accepted | UI and roadmap optimize for structural understanding. |
| ADR-002 | React + TypeScript + Tauri v2 + Rust | Accepted / existing baseline | React presents; Rust analyzes; Tauri provides desktop and IPC. |
| ADR-003 | Canonical Architecture Graph is the central artifact | Accepted | ASTs are transient analysis inputs, never the domain model. |
| ADR-004 | Physical and Logical models are separate projections | Accepted | Four MVP combinations of viewpoint and abstraction. |
| ADR-005 | MVP levels are Project and Module | Accepted | Symbol and deeper semantic views are deferred. |
| ADR-006 | Primary languages are Rust, TypeScript and JavaScript, including TSX/JSX | Accepted | Tree-sitter grammar modes and per-language capabilities. |
| ADR-007 | Language support is capability-based | Accepted | Future languages may provide a subset of parsing/extraction/resolution features. |
| ADR-008 | MVP resolution is Level A plus practical Level B for primary languages | Accepted | Common imports/aliases/manifests are resolved; deep semantic resolution is deferred. |
| ADR-009 | Multiple and nested manifests/workspaces are supported | Accepted | Workspace is not assumed to equal one project or one manifest. |
| ADR-010 | `ignore` performs discovery/filtering; Rayon handles CPU parallelism | Accepted | No direct Tokio dependency in the initial domain engine. |
| ADR-011 | Full deterministic pass first; incremental indexing later | Accepted | BLAKE3 hashes are recorded from the beginning. |
| ADR-012 | Source Snapshot is verified before publication | Accepted | Mutated/inconsistent candidates are not published. |
| ADR-013 | RON stores global/project configuration; SQLite stores graph/index/cache | Accepted | Project config lives inside workspace; DB/cache outside workspace. |
| ADR-014 | BLAKE3 is used for exact source content hashing | Accepted | Hashes refer to bytes actually analyzed. |
| ADR-015 | MVP graph and layout are deterministic | Accepted | Canonical ordering and versioned hierarchical layout are required. |
| ADR-016 | Unresolved/ambiguous imports become warnings | Accepted | No guessed confirmed dependency edges. |
| ADR-017 | `.archide.ignore` is generated when absent and never overwritten | Accepted | Generated defaults are user-owned afterward. |
| ADR-018 | Indexing is static and never executes project code | Accepted | No scripts, package managers, builds, compilers, tests or hooks. |
| ADR-019 | Multiple workspaces can be open and index concurrently | Accepted | Shared bounded worker pool and isolated sessions. |
| ADR-020 | Progress, cancellation and retry are MVP requirements | Accepted | Retry creates a new session, not resume. |
| ADR-021 | Archify-inspired component canvas; Atlas-inspired dependency perspective | Accepted as visual direction | Do not copy Archify internals or fixed-size constraints. |
| ADR-022 | Architecture Analysis is separate and graph-derived | Accepted | MVP includes basic metrics/diagnostics only. |
| ADR-023 | Internal extension interfaces now; plugin system later | Accepted | No dynamic/WASM/native plugin loading in MVP. |
| ADR-024 | AI does not participate in indexing/graph reconstruction | Accepted | Future agents may design/evolve architecture separately from verified source facts. |
| ADR-025 | Linux, macOS and Windows are target platforms | Accepted | Cross-platform path/permission/database tests required. |
| ADR-026 | Editor, source editing and automated refactoring are not product goals | Accepted | Keep the product focused on architecture visualization/understanding. |
| ADR-027 | One process-global Rayon pool is shared by every indexing session | Accepted (Phase 1) | `once_cell::sync::Lazy` + `num_cpus::get()`; sessions never create their own pool, so worker use stays bounded and `IndexingCoordinator` instances are interchangeable. |
| ADR-028 | The backend crate has no direct Tokio dependency | Accepted (Phase 1) | Removed `tokio`; shared state uses `std::sync::RwLock`, CPU work uses Rayon, and Tauri's `async_runtime` is used only at the command boundary. Tokio remains a transitive Tauri dependency. |
| ADR-029 | Snapshot identity covers the full snapshot manifest | Accepted (Phase 1) | `SnapshotId::from_manifest` hashes workspace, normalised paths, content hashes, classification, admission, config hash, analyzer version, adapter versions and schema version; timestamps/sizes/modified times stay metadata only. |
| ADR-030 | ArchitectureGraph is a domain value object and ArchitectureGraphRepository is the single polymorphic contract; no trait for the graph itself | Accepted (2026-12-08) | Landed in F2/F3 inside the F1 workspace: Legacy and Petgraph repositories are interchangeable behind one Level A suite, and petgraph indices never leave infrastructure. DR-002 (move `ManifestAdapter` out of the domain) was executed on 2026-12-08 (L37, `164678f`): the port is `architecture_application::ports::ManifestAdapter` (`crates/architecture-application/src/ports.rs:231@sha256:0beb7dcd38a86450`) and the registry is `ManifestRegistry` in `crates/architecture-infrastructure/src/manifest.rs:436@sha256:eba2f7df071723bb`. |
| ADR-031 | Layered Cargo workspace with a domain that cannot depend on Tauri or gRPC; adapters depend on ports | Accepted with amendments (2026-12-08) | Six library crates plus the desktop host; the host declares five direct path dependencies and receives `architecture-ir` transitively. Dependency direction is verified by cargo tree gates. The transport→domain edge is declared and limited to domain public value types (2026-12-08). The transport→`models` edge declared from F6 was removed on 2026-12-09 (issue #40, Q1): no code under `crates/architecture-transport-grpc/src/` used the crate, the manifest declares `architecture-application` and `architecture-domain` only, and the ADR carries the dated amendment below its crate table. DR-002 was executed on 2026-12-08 (L37, `164678f`): `ManifestAdapter` is `architecture_application::ports` and `ManifestRegistry` is `crates/architecture-infrastructure/src/manifest.rs:436@sha256:eba2f7df071723bb`. Both are tabulated in the ADR. |
| ADR-032 | gRPC over Protocol Buffers as the business transport, with protobuf generated from a single proto source for Rust and TypeScript | Accepted with amendments (2026-12-08) | Landed in F5/F6/F7: three services over `proto/`, `protoc` is an external build requirement. Amendments: the transport also depends on domain, `ErrorDto` lives in the transport, and `ConfigService` has two scoped RPCs instead of four. Business IPC retirement stays F9. |
| ADR-033 | gRPC-Web as the WebView transport, served by the same single listener as native gRPC | Accepted with amendments (2026-12-08) | The listener half is in `main`: `accept_http1`, an outer CORS layer and the loopback CSP wildcard. The frontend client layer under `src/lib/grpc/` is not built — that is F8 and is not claimed. |
| ADR-034 | Local gRPC server binds loopback only with an ephemeral port and a per-process token, validating Origin and Host explicitly | Accepted with amendments (2026-12-08) | Loopback `:0`, 32-byte CSPRNG token compared in constant time, and explicit Origin/Host rejection are in `main`; shutdown invalidates the credential. Owed: the per-platform origin list, the connection/stream limits and the deadline drain. |
| ADR-035 | `panic = "abort"` stays in the release profile and poisoning stays a typed error, not a recovery | Proposed — draft for signature (2026-12-14) | No production lock acquisition turns a poison into a panic (0 sites, `check-locks.py` green over 8 acquisitions) and the only catcher `unwind` would enable is the server task, whose death the host reports as a clean drain; `abort` costs 1 561 568 B less. Measured in the ADR. |
| RFC-006 | Consumer-agnostic contract for any consumer of the engine: refusal vocabulary, the concurrency token a write carries, and the semantics of an answer about a buffer | Proposed — acceptance requested in the pull request that carries this registration | Registers `docs/rfc/RFC-006-consumer-agnostic-contract.md` as `RFC-SERIES-MAP.md` §5.6 requires; the wire-contract area is assigned to it there, identity and evidence stay RFC-002's, the projection and service surface stay RFC-005's, and implementation is tracked separately in issue #32. |

**Register convention:** this register owns the ADR sequence. From ADR-030 onward a tracked ADR file and its register row share the same identifier one to one, while the older file-backed ADRs 001..007 each cover several register rows.

## Deferred or provisional implementation decisions

| Topic | Current recommendation | Required validation |
|---|---|---|
| SQLite Rust binding | Evaluate `rusqlite` first | Cross-platform build, transactions, thread model, bundled/system SQLite trade-off. |
| Graph algorithm library | Decided: `petgraph` 0.8.3 with `StableGraph`, behind `ArchitectureGraphRepository`; the domain keeps its own graph value object for snapshot and transfer (ADR-030; `docs/rfc/f0.2/PETGRAPH-EVALUATION.md` §6) | Closed in F2/F3: one Level A contract suite runs against both backends and `crates/architecture-infrastructure/tests/petgraph_equivalence.rs` proves them equivalent; only `architecture-infrastructure` may name `petgraph`. |
| Canvas renderer | Evaluate `@xyflow/react` first | Large graph rendering, grouping, routing, viewport performance and replaceability. |
| Layout algorithm | Deterministic hierarchical/layered layout | Stable geometry across runs and supported platforms. |
| Session controller | Explicit state enum/coordinator first | Add Statig only if state complexity justifies it. |
| Runtime | No direct Tokio dependency in core; use Tauri boundary facilities where needed | Verify commands return promptly and heavy work never blocks UI. Phase 1 removed the dependency (ADR-028). |
| Directory picker | Narrow Tauri dialog permission/plugin or native dialog | Cross-platform behavior and least-privilege configuration. |
| Global config path | Platform app config directory | Select a maintained path crate/API and test OS-specific locations. |
| Performance budgets | Establish baselines before numeric promises | Benchmark small, medium and large data on recorded hardware. |

## Change policy

A coding agent may resolve open implementation details when doing so does not contradict an accepted decision. Changes to accepted decisions require a written ADR with context, alternatives, evidence, migration impact and tests, and must be surfaced to the project owner before implementation.
