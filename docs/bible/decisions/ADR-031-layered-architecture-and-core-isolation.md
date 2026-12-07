# ADR-031 — Layered architecture and core isolation

- **Status:** Proposed
- **Date:** 2026-12-06
- **Amended:** 2026-12-06 — supporting decision 1 (port placement) superseded in part by DR-002 (`docs/rfc/RFC-002-canonical-ir.md` §14.2 CF-02 / §14.3; log entry L7 in `odd/tasks/refactor-grpc-and-layering.md`).
- **Amended:** 2026-12-06 — domain purity and crate count recorded by DR-004 (`docs/rfc/RFC-002-canonical-ir.md` §7.2 / §14.3; log entry L8 in `odd/tasks/refactor-grpc-and-layering.md`). `architecture-domain` depends on no crate outside itself except `serde` with `derive`, recorded as the single deliberate exception because the domain value objects need a stable canonical encoding and removing it would force every consumer to reimplement it; identity derivation (`NodeId::from_canonical_identity`, `EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content`) is owned by `architecture-ir`, which carries `blake3` and `hex`; `chrono` is replaced by `Timestamp(u64)` epoch milliseconds supplied by the caller, so `Workspace::new()` no longer reads the wall clock. The same decision makes `architecture-ir` a crate of F1, so the split above creates six crates rather than five and `apps/desktop` depends on all six; the crate table rows and every original sentence remain as written.
- **Amended:** 2026-12-06 — domain metadata recorded as a typed closed model by DR-005 (`docs/rfc/RFC-002-canonical-ir.md` §8.12 / §14.3; log entry L9 in `odd/tasks/refactor-grpc-and-layering.md`). Domain metadata is a typed closed model — `MetadataMap` over `BTreeMap<String, MetadataValue>` with a closed value enum (`String`, `Int`, `Float`, `Bool`, `List`, `Nested`, explicit `Null`), finite floats only and a `METADATA_SCHEMA_VERSION` constant — and JSON conversion lives at the `architecture-models` boundary, so `serde_json` is 0 uses inside `architecture-domain` and the `architecture-domain` row above is satisfied by removing uses rather than by forbidding imports. Every original sentence and the crate table remain as written.
- **Decision owners:** architecture-ide maintainers
- **Related docs:** `docs/rfc/RFC-001-refactor-grpc.md`,
  `docs/rfc/f0.2/DEPENDENCY-GRAPH.md`, `docs/rfc/f0.2/ERROR-BOUNDARIES.md`,
  `docs/bible/DECISIONS.md`

## Context

At the refactor baseline (`main` = `33bb4eb`, Phase 1 merged) the whole backend is
one crate, `src-tauri`: 8 842 Rust lines, no root `Cargo.toml`, no `crates/`, no
`rust-toolchain.toml` and no CI. `application/mod.rs` hard-wires infrastructure at
eight call sites (28, 40, 44, 68, 69, 245, 259, 263), infrastructure imports
`tauri` (1 753, 1 772), `commands` reaches infrastructure directly (120, 121, 128),
and `infrastructure/mod.rs` is 2 116 lines with eight `use super::*` globs (20, 60,
198, 217, 324, 408, 863, 1 824). Layer names exist, but no dependency direction is
enforced and no test can substitute a backend.

## Decision

Split the backend into a workspace with enforced compilation edges:

| Crate | May depend on | Forbidden |
| --- | --- | --- |
| `architecture-domain` | — | infrastructure, application, models, transport, desktop, tauri, petgraph, prost, tonic, rayon, ron |
| `architecture-models` | domain | infrastructure, application |
| `architecture-application` | domain, models | infrastructure, transport, tauri, petgraph, tonic, prost, rayon |
| `architecture-infrastructure` | domain, application | transport, tauri |
| `architecture-transport-grpc` | application, models | infrastructure, domain, tauri |
| `apps/desktop` | all five | — (only crate allowed to use tauri) |

`architecture-ir` (RFC-002 §7.2) is added by RFC-002 as a leaf consumed by
`architecture-models`, `architecture-application` and `architecture-infrastructure`.
`architecture-domain` gains **no** edge to it and keeps no workspace dependency at
all (DR-001, option O2, answered NO, 2026-12-06), so the `architecture-domain` row
above is unchanged.

Supporting decisions:

1. **Port placement (P1).** Business contracts live in domain
   (`ArchitectureGraphRepository`, `ManifestAdapter`/`ManifestRegistry`). Technical
   capabilities live in `architecture-application::ports` (`FileWalker`, `Hasher`,
   `ConfigStore`, `TaskExecutor`, `SessionStore`). Infrastructure depends on
   application for those ports, which removes the process-global Rayon pool without
   application depending on `rayon`.

   **Superseded in part on 2026-12-06 by DR-002** (RFC-002 §14.2 CF-02 / §14.3; log
   entry L7). C6 is adopted: `ManifestAdapter` and `ManifestRegistry` are **not**
   domain business contracts. Domain keeps only the pure models of projects,
   packages and manifests; the discovery and interpretation port lives in
   `architecture-application::ports`, split into smaller capabilities — manifest
   pattern and capability declaration, project detection, package reading,
   dependency reading — and its concrete implementations live in
   `architecture-infrastructure`. The rest of P1 stands: `ArchitectureGraphRepository`
   is still a domain business contract, the technical ports stay in
   `architecture-application::ports`, and infrastructure depends on application for
   both. The original wording is kept above so the supersession is auditable.
2. **Error boundaries.** `DomainError` carries no `ron`/`io`/`tonic`/`prost`;
   `InfrastructureError` carries `io`/`ron`/filesystem detail; `ApplicationError`
   translates; models exposes a sanitised `ErrorDto`; transport maps to
   `tonic::Status` plus ASCII error-code metadata.
3. **No Tauri in the core.** `tauri` appears only in `apps/desktop`.
4. **Explicit imports.** The eight `use super::*` globs are replaced by explicit
   imports so a module cannot silently depend on a sibling's prelude.
5. **Visibility is not widened for tests.** The four `pub(crate)` functions used
   only by sibling tests through `super::super` (1 214, 1 251, 1 300, 1 676 used at
   `indexing_coordinator_tests.rs:770, 791, 845`) are resolved without enlarging
   the public surface.

## Alternatives considered

- **Keep the single crate and rely on discipline.** Rejected: the current state
  already has eight application→infrastructure call sites and a `tauri` import in
  the core despite the documented layer intent. Discipline without a failing check
  has already failed once.
- **Extract only a transport crate** (gRPC next to the monolith). Rejected: it
  would put the transport in the same crate as infrastructure and `tauri`, so the
  transport→infrastructure/domain edge could not be forbidden and D12's mapping
  could not be enforced.
- **Two crates only (core + shell).** Rejected: it cannot separate domain from
  models or infrastructure from application, so the dependency gates that motivate
  the split would not exist.
- **Make domain depend on models** (reverse the DTO direction). Rejected: domain
  would then carry serialisation concerns and transport types; the current
  direction (models → domain) matches the existing code.
- **Separate process/daemon for the core.** Rejected for this phase: it multiplies
  lifecycle and packaging costs before the transport exists, and the user
  constraint is a local desktop app. The in-process server in F6/F7 is far
  cheaper; a future daemon would reuse the same contracts.

## Consequences

- F1 is **not mechanical**: it changes visibility, test topology and dependency
  configuration, so 119 green tests are necessary but not sufficient.
- `application` must define ports before infrastructure can implement them (F4
  after F2), and the static Rayon pool is replaced by an injected executor.
- `models` becomes the only vocabulary transport may see, which forces application
  to return models types at its boundary.
- The `core` module and `StatisticsSummaryDTO` (the `models → core` edge) have no
  home in the target architecture; they stay in `apps/desktop` until D3 deletes
  them with `StatisticsDemo` in F9.
- Build times change shape: the desktop stack is no longer compiled for every
  domain test.

## Verification

```text
cargo tree -p architecture-application --depth 1 -e normal     # no infrastructure
cargo tree -p architecture-transport-grpc --depth 1 -e normal  # no infrastructure, no domain
cargo tree -p architecture-domain -i tauri                     # empty
grep -rn architecture_infrastructure crates/architecture-application  # empty
grep -rn "use super::\*" crates/architecture-infrastructure/src       # empty
grep -rn "#\[tauri::command\]" crates apps                     # host only, and none after F9
```

F1 gate additionally requires: workspace `cargo check`, workspace `cargo test`
with 119 green, `clippy --all-targets -- -D warnings`, `fmt --check`, and an
explicit review of any `pub` widened to satisfy tests.

## Follow-up

- F1 implements the seven slices; F4 replaces the eight infrastructure call sites
  with injected ports; F9 removes the business Tauri commands.
- CI does not exist at the baseline, so the gates above are local until F10/F12
  add enforcement.
