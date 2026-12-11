# F0.2 — Baseline audit and ref reconciliation

- **Phase:** F0.2 (architecture and transport design review)
- **Status:** audit complete; no source change was made to produce it
- **Refactor baseline:** `main` = `origin/main` = `33bb4eb`, **merged to main: YES**
  (Phase 1 landed as `0490972`, `ce2dee7`, `b733367`, `7a0203f`, `33bb4eb`)
- **Refactor branch:** `refactor/layered-grpc`, created from `33bb4eb`, currently in
  sync with `origin/main`
- **Worktree state:** tracked files clean; the only untracked paths are the F0.2
  deliverables (`docs/rfc/`, `odd/tasks/refactor-grpc-and-layering.md`)
- **Historical refs:** pre-Phase-1 trunk `main` @ `131bb81`; old Phase 1 branch tip
  `feat/phase-01-workspace-discovery` @ `59be556`
- **Method:** every number was read per ref with `git show <ref>:<path>` and line
  counting, never from the working tree, so no untracked document can leak into a
  measurement.

## 1. Why this document exists

Two earlier RFC revisions measured the wrong tree. RFC-001 v1 read `main` at
`131bb81` while the Phase 1 worktree was dirty, so its numbers described a tree
that existed in no commit. RFC-001 v2 read the then-unmerged branch tip
`59be556`, so it measured a clean commit but not the ref the refactor starts from.
Neither audited the current base. This document records the history, proves the
current base, and states which findings belong to which state.

## 2. Identity and ancestry

| Item | Value |
| --- | --- |
| Current `main` | `33bb4eb5b096559fbe32ae9da93c85b2479292ac` |
| `origin/main` | `33bb4eb5b096559fbe32ae9da93c85b2479292ac` (identical) |
| Refactor branch | `refactor/layered-grpc` = `33bb4eb` (in sync with `origin/main`) |
| Pre-Phase-1 trunk | `131bb81b45c0fb9ab8f956017b8169016345423f` |
| Old Phase 1 branch tip | `59be556970690980ddcce2aa3d6220132269ec2e` |
| Phase 1 commits on `main` | `0490972`, `ce2dee7`, `b733367`, `7a0203f`, `33bb4eb` |
| Merged to `main`? | **Yes** — without a merge commit; the five Phase 1 changes were replayed with new SHAs |
| Is `59be556` an ancestor of `33bb4eb`? | **No** (`git merge-base --is-ancestor 59be556 origin/main` exits 1) |
| Is `131bb81` an ancestor of `33bb4eb`? | **Yes** |
| Commits between `131bb81` and `33bb4eb` | 6: `0ca35b0` (Engram memory) plus the five Phase 1 commits |
| Diff `59be556`..`33bb4eb` | 5 files, no `.rs` file: `.engram/chunks/…`, `.engram/config.json`, `.engram/manifest.json`, `README.md`, `docs/ENGRAM.md` |

Consequences that matter for every other F0.2 document:

1. The Rust content of the refactor base is **byte-identical** to `59be556`, so
   every Rust line number, test count, command count and file size measured on the
   old branch tip remains valid on `33bb4eb`. Nothing needs re-deriving.
2. The branch rewrite means `feat/phase-01-workspace-discovery` is a dead ref for
   baseline purposes: it exists, it is not an ancestor of `main`, and its content
   is already on `main`. It must not be described as pending or unmerged work.
3. `131bb81` survives only as the pre-Phase-1 historical column.

## 3. Structural comparison per state

| Metric | Pre-Phase-1 `main` `131bb81` (historical) | Current `main` `33bb4eb` (refactor base) |
| --- | --- | --- |
| Rust lines under `src-tauri/src` | 3 295 | 8 842 |
| `infrastructure/mod.rs` | 347 | 2 116 |
| Infrastructure test files | none | 4 files: 902 / 549 / 444 / 254 (2 149 lines) |
| `application/mod.rs` | 226 | 523 |
| `models/mod.rs` | 87 | 604 |
| `commands/mod.rs` | 117 | 275 |
| `error.rs` | 74 | 97 |
| `lib.rs` | 50 | 71 |
| `core/mod.rs` | 146 | 146 |
| `domain/architecture/identifiers.rs` | 306 | 379 |
| `domain/architecture/snapshot.rs` | 245 | 468 |
| `domain/architecture/warnings.rs` | 237 | 442 |
| `domain/architecture/graph.rs` | 265 | 265 |
| `domain/architecture/node.rs` | 333 | 333 |
| `domain/architecture/edge.rs` | 197 | 197 |
| `domain/architecture/session.rs` | 249 | 249 |
| `domain/project/mod.rs` | 233 | 303 |
| `domain/workspace/mod.rs` | 138 | 153 |
| Tauri commands | 1 (`calculate_statistics`) | 13 |
| `tauri::ipc::Channel` occurrences | 0 | 3 (`commands/mod.rs:8`, `infrastructure/mod.rs:1753`, `:1772`) |
| `crate::infrastructure` refs in `application/` | 0 (one doc-comment mention, line 5) | 8 (28, 40, 44, 68, 69, 245, 259, 263) |
| `use super::*` in `infrastructure/mod.rs` | 5 (27, 94, 183, 202, 288) | 8 (20, 60, 198, 217, 324, 408, 863, 1824) |
| `tauri` references in `infrastructure/` | 0 | 2 (1 753, 1 772) |
| Lock unwraps | not measured (no coordinator) | 22 (17 infrastructure + 5 application) |
| `#[test]` occurrences | 17 | 120 (119 real; 1 inside a string literal at `walker_tests.rs:24`) |
| RON in `error.rs` | none (the two "ron" matches are the word "frontend") | imports 1–2, variants 21 / 23, IPC mapping 83–84 |
| Root `Cargo.toml`, `crates/`, `apps/`, `proto/`, `rust-toolchain.toml`, CI | absent | absent |
| `tests/fixtures/` trees | 11 (from `3917004`) | 11, still no Rust consumer |

The same table measured on `59be556` is identical column for column to the
`33bb4eb` column, because the only differences between those two refs are the
`.engram/*` memory files, `README.md` and `docs/ENGRAM.md`.

## 4. What the rewrite changed and did not change

- **Changed:** the SHAs and the branch topology. `main` advanced past
  `131bb81` through `0ca35b0` and then the five Phase 1 commits, so there is no
  merge commit and `feat/phase-01-workspace-discovery` is not an ancestor.
- **Did not change:** every `.rs` file, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`,
  `tauri.conf.json`, capabilities and `tests/fixtures/`. The Rust content is
  byte-identical to `59be556`.
- **Consequence for citation:** line numbers such as
  `application/mod.rs:179-207`, `infrastructure/mod.rs:1180-1186` or
  `tauri.conf.json:21-30` address the same bytes on the refactor base. A later
  reader who diffs against `131bb81` will instead see the pre-Phase-1 skeleton.

## 5. Why layer names are not evidence of layering

The pre-Phase-1 trunk and the current base share the same directory layout
(`domain/`, `application/`, `infrastructure/`, `models/`, `commands/`, `core/`,
`error.rs`) and the same `ArchitectureGraph` shape: a concrete struct at
`domain/architecture/graph.rs:11-29` with `pub nodes: BTreeMap` at 22,
`pub edges: BTreeMap` at 24, private serde-skipped `outgoing`/`incoming` at 25 and
28, rebuilt by `rebuild_indices` at 198. `graph.rs`, `node.rs`, `edge.rs` and
`session.rs` are unchanged in shape across the two states.

A reader diffing only names would conclude nothing changed architecturally. What
actually changed is the direction and number of real edges: on `131bb81` the
application layer never referenced infrastructure (0 code references); on
`33bb4eb` it does so eight times, infrastructure imports `tauri` twice, and the
graph service is a stub. The audit therefore records *edges and call sites*, not
layer names.

## 6. Finding applicability per state

| ID | Finding | Pre-Phase-1 `131bb81` | Current `33bb4eb` |
| --- | --- | --- | --- |
| H1 | Application hard-wires infrastructure (8 sites) | no (0 sites) | yes |
| H2 | Infrastructure imports `tauri` | no | yes |
| H3 | Monolithic infrastructure with `use super::*` | partial (347 lines, 5 globs) | yes (2 116 lines, 8 globs) |
| H4 | 22 lock unwraps | no (no coordinator) | yes |
| H5 | Process-global Rayon pool | n/a | yes |
| H6 | Dead Tauri-typed `SessionManager` | n/a | yes |
| H7 | Four `pub(crate)` functions welded to tests | n/a | yes |
| H8 | No transport crate; business logic only via Tauri | yes (1 command) | yes (13 commands) |
| H9 | No frontend streaming consumer | yes (0 `listen`) | yes (0 `listen`) |
| H10 | One error enum carrying `io`/RON to the boundary | partial (io only) | yes (io + RON) |
| H11 | `graph_service` is a stub | yes | yes |
| H12 | `ArchitectureGraph` materialised for every read | yes | yes |
| H13 | Single crate; no workspace/toolchain | yes | yes |
| H14 | Dead dependencies | **resolved** | **resolved** |
| H15 | No CI | yes | yes |
| H16 | Fixtures with no Rust consumer | yes | yes |
| H17 | CSP lacks a loopback `connect-src` | yes | yes |
| H18 | `panic = "abort"` plus unwrap sites | yes (profile) | yes |
| H19 | No graph repository contract | yes | yes |
| H20 | Test modules welded to internals; no cross-backend suite | yes (less severe) | yes |
| H21 | Documentation drift / ambiguous audit baselines | yes | yes |

Eighteen of twenty-one findings apply to the current base; only the five
Phase-1-specific ones (H1, H4, H5, H6, H7) arrived with that work. The refactor
therefore starts from the base that already contains them.

**Corrected 2026-12-11 (`9445c73`, `94b27a8`, PR #105):** the two counts of thirteen Tauri commands, in the `Tauri commands` row of §3 and in the H8 row of §6, are measurements at the commits their columns name (`131bb81` and `33bb4eb`) and are left as written. What changed is the plan behind them: "deleted at F9" is no longer scheduled. F9 landed as PR #105 — `9445c73` deleted `StatisticsDemo`, `useStatistics` and `src/lib/tauri/commands.ts`, and `94b27a8` deleted the host's `commands/mod.rs` with the thirteen adapters, `core/mod.rs` and `legacy_statistics.rs`. Measured on `8013ccf`, `grep -rn "#[tauri::command]" apps/` prints nothing, so H8 describes `33bb4eb` only: the business channel is retired and what remains is the gRPC transport of `proto/README.md`.

## 7. Decision

1. The refactor base is **`main` at `33bb4eb`**, which already contains Phase 1.
   The refactor proceeds on `refactor/layered-grpc`, created from that commit and
   in sync with `origin/main`.
2. Decision 1 from the user ("merge Phase 1 to `main` and refactor from `main`") is
   **satisfied**, by a replayed history rather than a merge commit.
3. `131bb81` is retained as the pre-Phase-1 historical column only. It must not be
   used as a measurement baseline for the refactor.
4. `59be556` is a valid *measurement* alias for the current base because the Rust
   content matches byte for byte, but it is not an ancestor and not a refactor
   base.
5. Every subsequent document states SHA, ref, merged yes/no and worktree state, so
   a fourth ambiguous audit cannot happen.

## 8. Unverified items

- `cargo test`, `cargo check`, `cargo clippy` and `cargo fmt` were **not** run for
  this audit: the phase forbids builds, so there is no build evidence for any ref
  inside this document. The 119 / 17 test counts are textual counts of `#[test]`,
  corrected for one string-literal false positive.
- `bun tauri dev` was not run (it is also recorded as unverified in the Phase 1
  document).
- No CI run exists for any ref, so "green" remains a local claim recorded in the
  Phase 1 log, not an audit observation.
- The Engram memory commit `0ca35b0` is not analysed; it adds `.engram/*` and
  `docs/ENGRAM.md`, which no statement in this audit depends on.
