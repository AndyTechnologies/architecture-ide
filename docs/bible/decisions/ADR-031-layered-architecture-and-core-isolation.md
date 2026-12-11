# ADR-031 — Layered architecture and core isolation

- **Status:** Accepted with amendments (2026-12-08)
- **Date:** 2026-12-06
- **Accepted:** 2026-12-08 — the split is in `main`, not a proposal: F1 created the
  workspace, F4 moved the application behind ports
  (`crates/architecture-application/src/ports.rs`) and F6/F7 built the transport and host
  on top. Measured now: `cargo tree -p architecture-application --depth 1 -e normal`
  lists `architecture-domain` alone, `cargo tree -p architecture-domain --depth 1 -e normal`
  lists `serde` alone, `cargo tree -p architecture-domain -i tauri` answers
  `package ID specification tauri did not match any packages`, and
  `grep -rn architecture_infrastructure crates/architecture-application/src` is empty.
  The amendments are the rows of "Divergences measured on 2026-12-08" below.
- **Amended:** 2026-12-06 — supporting decision 1 (port placement) superseded in part by DR-002 (`docs/rfc/RFC-002-canonical-ir.md` §14.2 CF-02 / §14.3; log entry L7 in `odd/tasks/refactor-grpc-and-layering.md`).
- **Amended:** 2026-12-06 — domain purity and crate count recorded by DR-004 (`docs/rfc/RFC-002-canonical-ir.md` §7.2 / §14.3; log entry L8 in `odd/tasks/refactor-grpc-and-layering.md`). `architecture-domain` depends on no crate outside itself except `serde` with `derive`, recorded as the single deliberate exception because the domain value objects need a stable canonical encoding and removing it would force every consumer to reimplement it; identity derivation (`NodeId::from_canonical_identity`, `EdgeId::from_parts`, `SnapshotId::from_manifest`, `WarningId::from_content`) is owned by `architecture-ir`, which carries `blake3` and `hex`; `chrono` is replaced by `Timestamp(u64)` epoch milliseconds supplied by the caller, so `Workspace::new()` no longer reads the wall clock. The same decision makes `architecture-ir` a crate of F1, so the split above creates six crates rather than five and `apps/desktop` depends on all six; the crate table rows and every original sentence remain as written. **Corrected 2026-12-08:** the "six crates" half stands and the "depends on all six" half is false. `apps/desktop` declares **five** path dependencies and receives `architecture-ir` only transitively: `cargo tree -p architecture-ide --depth 1 -e normal` lists `architecture-application`, `architecture-domain`, `architecture-infrastructure`, `architecture-models`, `architecture-transport-grpc` (plus `serde`, `serde_json`, `tauri`), and `cargo tree -p architecture-ide -i architecture-ir -e normal` shows the single path `architecture-ir` ← `architecture-infrastructure` ← `architecture-ide`. The host manifest is `apps/desktop/src-tauri/Cargo.toml`, which names no `architecture-ir` entry.
- **Amended:** 2026-12-06 — domain metadata recorded as a typed closed model by DR-005 (`docs/rfc/RFC-002-canonical-ir.md` §8.12 / §14.3; log entry L9 in `odd/tasks/refactor-grpc-and-layering.md`). Domain metadata is a typed closed model — `MetadataMap` over `BTreeMap<String, MetadataValue>` with a closed value enum (`String`, `Int`, `Float`, `Bool`, `List`, `Nested`, explicit `Null`), finite floats only and a `METADATA_SCHEMA_VERSION` constant — and JSON conversion lives at the `architecture-models` boundary, so `serde_json` is 0 uses inside `architecture-domain` and the `architecture-domain` row above is satisfied by removing uses rather than by forbidding imports. Every original sentence and the crate table remain as written.
- **Amended:** 2026-12-09 — the `models` half of the `architecture-transport-grpc` row was removed (issue #40, Q1; `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §3, amendment of 2026-12-09). No code under `crates/architecture-transport-grpc/src/` ever used `architecture_models` — the one mention was prose in the crate's module doc-comment, whose dependency list was the defect — so the declaration was a false statement in the crate graph. The crate table row stays as written, with the dated note below it.
- **Amended:** 2026-12-10 — the `models` half of the `architecture-application` row was removed (issue #75; `6763ee6`, 2026-12-07; `docs/rfc/RFC-002-canonical-ir.md` §7.2, amendment of 2026-12-10). No file under `crates/architecture-application/src/` ever named `architecture_models` and the crate has no tests directory, so the declaration was residue F4 left in the manifest rather than an edge the code used; `crates/architecture-application/Cargo.toml:7@sha256:2993baf3a6d385fe` declares `architecture-domain` alone. The same note classifies the row's other entry, and does not withdraw it: the `architecture-ir` permission stated below the table is a permission that stands with no measurement yet. The crate table row stays as written, with the dated note below it.
- **Amended:** 2026-12-11 — the `core` module and `StatisticsSummaryDTO` are deleted, so the `models → core` consequence in "Consequences" records a fact instead of a plan (issue #107; F9 landed as `9445c73` for the demo and `94b27a8` for the host's command layer; `docs/rfc/f0.2/DEPENDENCY-GRAPH.md` §5, amendment of 2026-12-11). The invariant that bullet protected — no `models → core` edge in the target architecture — no longer rests on a plan: `scripts/check_ipc.py` (`5f63a06`, PR #106) fails the build if the host declares a `#[tauri::command]` or the frontend imports `@tauri-apps/api/core`, and those are the only door that edge came through. The consequence bullet still reads "until D3 deletes them with `StatisticsDemo` in F9", because this repository does not retro-edit an accepted ADR.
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
| `architecture-transport-grpc` | application, models, domain | infrastructure, tauri |
| `apps/desktop` | all five | — (only crate allowed to use tauri) |

`architecture-ir` (RFC-002 §7.2) is added by RFC-002 as a leaf consumed by
`architecture-models`, `architecture-application` and `architecture-infrastructure`.
`architecture-domain` gains **no** edge to it and keeps no workspace dependency at
all (DR-001, option O2, answered NO, 2026-12-06), so the `architecture-domain` row
above is unchanged.

**Amended 2026-12-09 (issue #40, Q1): the `models` half of the
`architecture-transport-grpc` row is removed.** The row above still reads
`application, models, domain`, because this repository does not retro-edit an
accepted ADR. `architecture-models` was declared there from F6 and never used: no
code under `crates/architecture-transport-grpc/src/` ever used it; the one mention
was prose in the crate's module doc-comment, whose dependency list was the defect —
and the conversion goes protobuf → domain directly, so the DTOs are the vocabulary
of the consumer the host serves rather than this crate's. The manifest now declares
`architecture-application` and `architecture-domain`
(`crates/architecture-transport-grpc/Cargo.toml:7,20@sha256:50752173763a3692`), and
`cargo tree -p architecture-transport-grpc --depth 1 -e normal` lists those two only
— no `architecture-models`, no `architecture-infrastructure`, no `tauri`. The
`architecture-domain` edge stays permitted, for the reason row 3 of "Divergences
measured on 2026-12-08" records.

**Amended 2026-12-10 (issue #75): the `models` half of the
`architecture-application` row is removed, and the `architecture-ir` permission is
classified rather than changed.** The row above still reads `domain, models`,
because this repository does not retro-edit an accepted ADR; the two entries are
corrected by different notes, because they are not the same kind of claim.

**`models` — a permission that was withdrawn.** `architecture-application` declared
`architecture-models` and never used it: no file under
`crates/architecture-application/src/` names `architecture_models` or a `models::`
path, and the crate has no `tests/` directory, so the declaration was residue F4 left
in the manifest rather than an edge the code exercised. `6763ee6` dropped it on
2026-12-07 and recorded it as "Residue from F4". The manifest is the authority now:
`crates/architecture-application/Cargo.toml:7@sha256:2993baf3a6d385fe` declares `architecture-domain` alone,
and `cargo tree -p architecture-application --depth 1 -e normal` lists that one edge.
The "Accepted" block above measured exactly that on 2026-12-08, so the measurement
was already in this ADR while the row contradicting it carried no note.

**`architecture-ir` — a permission that stands, with the measurement absent.** The
paragraph above the table makes `architecture-ir` a leaf consumed by
`architecture-models`, `architecture-application` and `architecture-infrastructure`,
so application is permitted the edge; the row above never listed it, and nothing about
that permission changed. DR-001 option O2's consumer budget still permits it and
RFC-002 §7.2 assigns the IR → `ArchitectureGraph` assembler to application, but no
such dependency is declared — `crates/architecture-application/Cargo.toml:7@sha256:2993baf3a6d385fe` is the
crate's only path dependency — and what is missing is IR-9, the assembler step
itself, not a permission. This is the split RFC-002 §7.2's amendment of 2026-12-10
records for the same two entries, stated here in the same terms so the two documents
cannot be read as disagreeing.

The prohibitions the row carries are unchanged: infrastructure, transport, `tauri`,
`petgraph`, `tonic`, `prost` and `rayon` stay forbidden to `architecture-application`.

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

## Divergences measured on 2026-12-08

Each row states a claim this ADR makes, what the tree actually contains, and what is
owed. Nothing below was resolved by rewriting the decision: the original wording stays
visible above, and a row marked **open** needs its own authorization.

| # | Claim in this ADR | Measured | Evidence | Owed |
| --- | --- | --- | --- | --- |
| 1 | The workspace has five library crates plus the desktop host | **Six** library crates plus the host; `architecture-ir` was added as a leaf after this ADR | `ls crates` → `architecture-application`, `architecture-domain`, `architecture-infrastructure`, `architecture-ir`, `architecture-models`, `architecture-transport-grpc`; root `Cargo.toml` `members = ["crates/*", "apps/desktop/src-tauri"]` | Recorded by the DR-004 amendment above (and its correction); no action |
| 2 | `apps/desktop` may depend on "all five" and, per the DR-004 amendment, on all six | Five **direct** path dependencies; `architecture-ir` arrives transitively | `cargo tree -p architecture-ide --depth 1 -e normal`; `cargo tree -p architecture-ide -i architecture-ir -e normal` | Corrected in the DR-004 amendment bullet above; no action |
| 3 | **Originally:** the `architecture-transport-grpc` row: may depend on application and models; **forbidden:** domain | The crate declares `architecture-domain` | `crates/architecture-transport-grpc/Cargo.toml:16@sha256:2df2cdbfcd4af2b7`; `cargo tree -p architecture-transport-grpc --depth 1 -e normal` lists `architecture-domain`, and lists neither `architecture-infrastructure` nor `tauri`. **Corrected 2026-12-08:** the declaration is `Cargo.toml:17`, because line 16 is the amendment comment | **Closed 2026-12-08.** The row changed and the edge stayed: application's public surface is domain typed, so a transport that converts protobuf into `Workspace`, `WorkspaceId`, `ProjectRef` and `Timestamp` must name them (`crates/architecture-transport-grpc/src/conversion/mod.rs:12-14,36@sha256:a2c1613110e5277b`); naming the domain's public value types consumes the contract those types are made of rather than reaching into domain **internals**, and a declared edge the gate can check is better than the same type forwarded through `architecture-models`. The crate table row and the gate below now say so |
| 4 | Supporting decision 1, as superseded by DR-002: `ManifestAdapter`/`ManifestRegistry` leave Domain for `architecture-application::ports` | The trait and the registry are still in Domain | `crates/architecture-domain/src/project/mod.rs`, line 242 (`pub trait ManifestAdapter`), registered at `crates/architecture-infrastructure/src/manifest.rs:6,431@sha256:f07b3a029822a993` | **Open execution item.** DR-002 was decided on 2026-12-06 and never executed; see the matching item in the ADR-030 Follow-up and in `## Follow-up` below. **Closed 2026-12-08.** The move landed in `164678f` (issue #37, log entry L37): the port is `crates/architecture-application/src/ports.rs:221@sha256:0beb7dcd38a86450` and `ManifestRegistry` is `crates/architecture-infrastructure/src/manifest.rs:436@sha256:eba2f7df071723bb`; the Measured column was correct on the day it was taken |
| 5 | Supporting decision 1's technical port list: `FileWalker`, `Hasher`, `ConfigStore`, `TaskExecutor`, `SessionStore` | Different names and granularity: the ports are the ones the services call after F4 | `crates/architecture-application/src/ports.rs:78@sha256:51e990547b8e39d3` (`SessionCoordinator`), `:177` (`WorkspaceDiscovery`), `:207` (`ProjectConfigStore`), `:229` (`GlobalConfigStore`), each documented with its caller. **Corrected 2026-12-08:** after DR-002 landed the same ports are at `:79` (`SessionCoordinator`), `:178` (`WorkspaceDiscovery`), `:245` (`ProjectConfigStore`) and `:267` (`GlobalConfigStore`), with `ManifestAdapter` joining them at `:221` | Amendment: the list was a design sketch; the built port set is the one above |
| 6 | Decision 2: "models exposes a sanitised `ErrorDto`" | `architecture-models` has no error type at all | `grep -rn "ErrorDto" crates/architecture-models/src` prints nothing; the sanitising conversion is `crates/architecture-transport-grpc/src/error_mapping.rs:12-17,29,225@sha256:1d5b70ebd3418d99` (`ERROR_CODE_METADATA_KEY`, constant messages only) | Amendment: sanitisation is implemented in the transport, not as a models DTO |
| 7 | Verification: `grep -rn "use super::*" crates/architecture-infrastructure/src  # empty` | Two matches, both inside a file-local test module | `crates/architecture-infrastructure/src/session_bus.rs:560@sha256:06e7127a6c254c17` and `crates/architecture-infrastructure/src/config.rs:200@sha256:e9f7cddde6961bc3`, each under `#[cfg(test)] mod tests` | Amendment: no module-level sibling glob remains; the gate as written needs the `#[cfg(test)]` exclusion |

## Alternatives considered

- **Keep the single crate and rely on discipline.** Rejected: the current state
  already has eight application→infrastructure call sites and a `tauri` import in
  the core despite the documented layer intent. Discipline without a failing check
  has already failed once.
- **Extract only a transport crate** (gRPC next to the monolith). Rejected: it
  would put the transport in the same crate as infrastructure and `tauri`, so the
  transport→infrastructure edge could not be forbidden, the transport's use of the
  domain's public value types could not be separated from access to domain internals,
  and D12's mapping could not be enforced.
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

  **Corrected 2026-12-08.** `models` is not the only vocabulary the transport may
  see: application returns domain value types at its boundary, and the crate row
  above now permits the declared transport→domain edge for those public value types.
- The `core` module and `StatisticsSummaryDTO` (the `models → core` edge) have no
  home in the target architecture; they stay in `apps/desktop` until D3 deletes
  them with `StatisticsDemo` in F9.

  **Amended 2026-12-11 (issue #107): the `core` module and `StatisticsSummaryDTO`
  are deleted, and the consequence above is now the record of a deletion rather
  than a plan.** F9 deleted both with `StatisticsDemo` (`9445c73`) and the host's
  command layer — `commands/mod.rs`, `core/mod.rs`, `legacy_statistics.rs`
  (`94b27a8`) — so the `models → core` edge has no target destination left, and
  `grep -rn "calculate_statistics" src/ apps/` prints nothing. The sentence above
  is not rewritten, because this repository does not retro-edit an accepted ADR.
  What the sentence protected stands, with a different owner: no `models → core`
  edge exists in the target architecture, and `scripts/check_ipc.py` (`5f63a06`,
  PR #106) now fails the build if the host declares a `#[tauri::command]` or the
  frontend imports `@tauri-apps/api/core` — the only door that edge came through,
  which is why the rule is stated as those two predicates rather than as a name
  list.
- Build times change shape: the desktop stack is no longer compiled for every
  domain test.

## Verification

```text
cargo tree -p architecture-application --depth 1 -e normal     # no infrastructure
cargo tree -p architecture-transport-grpc --depth 1 -e normal  # no infrastructure, no tauri
cargo tree -p architecture-domain -i tauri                     # empty
grep -rn architecture_infrastructure crates/architecture-application  # empty
grep -rn "use super::\*" crates/architecture-infrastructure/src       # empty
grep -rn "#\[tauri::command\]" crates apps                     # host only, and none after F9
```

F1 gate additionally requires: workspace `cargo check`, workspace `cargo test`
with 119 green, `clippy --all-targets -- -D warnings`, `fmt --check`, and an
explicit review of any `pub` widened to satisfy tests.

## Follow-up

- **DR-002 is decided and not executed (measured 2026-12-08).** Row 4 above: the
  discovery and interpretation port still lives at
  `crates/architecture-domain/src/project/mod.rs`, line 242, so the supersession recorded in
  supporting decision 1 has not been carried out. Recorded so it cannot be forgotten;
  not moved here.

  **Closed 2026-12-08.** The move landed in `164678f` (issue #37, log entry L37): the port is
  `crates/architecture-application/src/ports.rs:221@sha256:0beb7dcd38a86450` and `ManifestRegistry` is
  `crates/architecture-infrastructure/src/manifest.rs:436@sha256:eba2f7df071723bb`. The measurement was correct
  on the day; the supersession recorded in supporting decision 1 is carried out.
- F1 implements the seven slices; F4 replaces the eight infrastructure call sites
  with injected ports; F9 removes the business Tauri commands.
- CI does not exist at the baseline, so the gates above are local until F10/F12
  add enforcement.
