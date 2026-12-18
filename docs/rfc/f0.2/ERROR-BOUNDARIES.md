# F0.2 — Error boundaries

- **Phase:** F0.2 (design review; documentation only)
- **Refactor baseline:** `main` = `origin/main` = `33bb4eb`, Phase 1 **merged**;
  branch `refactor/layered-grpc`. Rust content is byte-identical to the old branch
  tip `59be556`.
- **Worktree:** tracked files clean; only the F0.2 documents are untracked
- **Status:** Proposed. No error type was added or changed.
- **Related:** RFC-001 §5 and §7.4, ADR-031 (layered architecture), ADR-032 (gRPC transport), `LOCAL-SERVER-SECURITY.md`

## 1. Today

There is one error type for the whole crate: `AppError` (`src-tauri/src/error.rs`),
with variants `EmptyInput`, `NonFiniteValue`, `TooManyValues`, `Internal`, `Io`,
`Ron`, `RonSpanned` (RON imports at lines 1–2, variants at 21 and 23) and `Walk`
(dead-code annotated). Serialisation uses a second enum, `AppErrorIpc`
(`#[serde(tag = "code", content = "message")]`, line 32), and
`AppError::to_ipc` maps at 44–86 with RON mapping at 83–84. Filesystem detail and
configuration-format detail therefore reach the IPC boundary directly, and the
domain has no error type of its own.

## 2. The five layers

| Layer | Type | May contain | Must not contain | Escapes to |
| --- | --- | --- | --- | --- |
| 1. Domain | `DomainError` (new in F1.2) | domain IDs (`NodeId`, `EdgeId`, `WorkspaceId`, `SessionId`, `SnapshotId`), `EdgeKind`/`NodeKind`/`Projection`, state facts ("node not found", "orphan endpoint", "self reference", "duplicate id", "unsupported projection"), invariant violations | `io::Error`, `ron`, `tonic`, `prost`, `PathBuf`, filesystem strings, HTTP/gRPC concepts, `tauri` | application only |
| 2. Infrastructure | `InfrastructureError` | `io::Error` (via `#[from]`), `ron::Error` / `ron::error::SpannedError` (via `#[from]`), walk errors, parse failures, filesystem path context, adapter failure detail | `tonic`, `prost`, `tauri`, business/state semantics that belong to domain, user-facing wording | application only, as an opaque `source` |
| 3. Application | `ApplicationError` | use-case failures: `WorkspaceNotFound`, `SessionNotFound`, `SessionAlreadyActive`, `InvalidArgument { field }`, `Cancelled`, `Timeout`, `ShuttingDown`, `StorageUnavailable`, `Poisoned { component }`, and an opaque `Backend(InfrastructureError)` | `tauri`, transport types, HTTP concepts, formatting of infrastructure detail for the user | transport and host |
| 4. Transport projection | `models::ErrorDto { code, message }` + `tonic::Status` + ASCII `error-code` metadata | allowlisted machine code, safe message, stable status, optional opaque IDs | source chains, paths, RON text, backtraces, `Debug` formatting of inner errors | frontend |
| 5. Presentation | typed frontend error and host log | the `ErrorDto` code plus a user-safe message; full detail only in the local log | token, paths, configuration content, stack traces shown to the user | user |

Layer 3 returns `models` types at its boundary because transport may not depend on
domain (D12). That is why `ErrorDto` lives in models: it is the transport-facing
vocabulary, not a domain error.

## 3. Mapping

### 3.1 Application → gRPC

| `ApplicationError` | gRPC status | `ErrorDto.code` (ASCII metadata) | Client action |
| --- | --- | --- | --- |
| `InvalidArgument { field }` | `INVALID_ARGUMENT` | `invalid_argument` | fix the request |
| `WorkspaceNotFound`, `SessionNotFound` | `NOT_FOUND` | `not_found` | refresh lists |
| `SessionAlreadyActive`, invalid state transition | `FAILED_PRECONDITION` | `failed_precondition` | inspect session state |
| `Cancelled` | `CANCELLED` | `cancelled` | show cancelled terminal state |
| `Timeout` | `DEADLINE_EXCEEDED` | `deadline_exceeded` | retry per policy |
| lagged subscriber that will not drain, quota exceeded | `RESOURCE_EXHAUSTED` | `resource_exhausted` | reconnect / reduce rate |
| `ShuttingDown`, server not ready | `UNAVAILABLE` | `unavailable` | reconnect after bootstrap |
| missing/invalid token | `UNAUTHENTICATED` | `unauthenticated` | do not retry with the same token |
| disallowed Origin/Host | `PERMISSION_DENIED` | `permission_denied` | treat as a defect |
| `StorageUnavailable`, `Poisoned`, `Backend(_)` | `INTERNAL` | `internal` | surface a generic failure |
| unknown/unmapped | `INTERNAL` | `internal` | generic failure |

The status is the coarse channel; `code` is the stable discriminator and the only
value the frontend may branch on. Codes are ASCII, lowercase, and frozen once
shipped; new failures get a new code rather than reusing one with different
meaning.

**Contract change (issue #30, H4).** `ApplicationError::Poisoned { lock }` exists as a
variant of the application type as of this change, and it uses the `Poisoned` row above
rather than a new one. It exists because this layer owns a registry of its own
(`AppState::workspaces`) behind an `RwLock`, and the alternative was answering an
unreadable registry as `Ok(None)`/`Ok(false)` — reporting a workspace that may exist as
absent, which §5 forbids. It widens no wire surface: the status is `INTERNAL`, the code
is `internal`, and the message is the constant `internal error`; the lock's name stays
in the local log (§4 rules 3 and 6). The adapter-side poisons that cross a port keep the
port's own contract — a `PortError` carrying the adapter's message, reported here as
`Port`, which is the same `INTERNAL` row — because the typed value is kept at the layer
that owns the lock.

### 3.1.1 Poison in the streaming contract

Two values of the session watch carry a poisoned lock into the transport without
being `ApplicationError`s, because the transport matches on them directly:
`WatchError::Poisoned { lock }` when a watch cannot be opened, and
`WatchPoll::Poisoned { lock }` when the state cannot be read mid-stream. Both use the
row this table already fixes for `Poisoned` — `INTERNAL` with code `internal` — and
neither invents a code. The two answers this table rules out are the two tempting
ones: a poisoned store is not `NOT_FOUND` (§5) and it is not an empty result, so a
watch is never closed as if the session had ended. The `lock` field names the lock
for the local log; the message on the wire stays the constant `internal error`, and
the name never crosses the boundary (§4 rules 3 and 6).

### 3.2 Current variants → target layer

| Current `AppError` variant | Target | Note |
| --- | --- | --- |
| `Io` | `InfrastructureError::Io` | never reaches `ErrorDto` verbatim |
| `Ron`, `RonSpanned` | `InfrastructureError::Ron` | same |
| `Walk` | `InfrastructureError::Walk` | same |
| `Internal` | replaced by concrete variants | a bare `Internal { message }` is not allowed in the target domain/application types |
| `EmptyInput`, `NonFiniteValue`, `TooManyValues` | `calculate_statistics` scaffolding | deleted at F9 with `StatisticsDemo`; never part of the transport contract — **done 2026-12-11 (`9445c73`, `94b27a8`, PR #105):** the deletion happened rather than being scheduled; the three variants went with `calculate_statistics`, and the host declares no `commands/` or `core/` module today |
| `AppErrorIpc` | `models::ErrorDto` | same serialisation intent, one sanitisation point |

### 3.3 Domain errors named by the graph contract

| `DomainError` variant | Trigger | gRPC status |
| --- | --- | --- |
| `NodeNotFound { id }` | mutation or read of an absent node | `NOT_FOUND` |
| `EdgeNotFound { id }` | mutation of an absent edge | `NOT_FOUND` |
| `OrphanEndpoint { edge, missing_node }` | edge insert without both endpoints | `INVALID_ARGUMENT` |
| `DuplicateId { id }` | batch contains the same ID twice | `INVALID_ARGUMENT` |
| `SelfReference { edge }` | non-`Contains` self edge | `INVALID_ARGUMENT` |
| `UnsupportedProjection { projection }` | projection not available | `INVALID_ARGUMENT` |
| `Poisoned { component }` | poisoned lock in the repository | `INTERNAL` |
| `HandleNotFound` | unknown `GraphHandle` | `NOT_FOUND` |

The exact variant set is fixed by the F2 contract; the column above is the F0.2
proposal and must not be extended by inventing transport concepts inside domain.

## 4. Sanitisation rules

1. **One conversion point.** Only the transport layer builds `ErrorDto` and
   `tonic::Status`. No other layer formats user-facing text.
2. **Allowlisted codes.** Codes come from the table in §3.1; an unmapped error
   becomes `internal`.
3. **Safe messages.** A message is either a fixed constant ("workspace not
   found") or a value the client already supplied (an opaque ID, a field name, a
   count). No `Display` output of `io::Error`, RON, or any source chain.
4. **No paths.** Absolute paths never leave the process. If context is needed,
   say "workspace root" without the path.
5. **No configuration content.** RON text, file fragments and config values are
   never echoed.
6. **No backtraces, no `{:?}` of inner errors, no token.** `Debug` formatting is
   for local logs only.
7. **Local detail is not lost:** the full chain is logged locally, correlated by a
   request id if one is introduced in F6; the client never sees it.
8. **Terminal and cancelled states use codes, not prose**, so the frontend can
   render them without parsing messages.

## 5. Lock unwraps before panic policy

D5 fixes the order of work: **eliminate the unwraps first, decide panic policy
later.** `catch_unwind` is not the fix.

| State | Count | Detail |
| --- | --- | --- |
| Infrastructure lock unwraps | 17 | `infrastructure/mod.rs:1379, 1398, 1406, 1413, 1420, 1436, 1437, 1443, 1453, 1463, 1479, 1493, 1682, 1699, 1715, 1778, 1792` |
| Application lock unwraps | 5 | `application/mod.rs:77, 99, 107, 113, 122` |
| Total | 22 | |

Target rule: every lock acquisition returns `Result<_, _>` mapped to a typed
`Poisoned { component }` error at the owning layer, which becomes `INTERNAL` with
code `internal`. No `unwrap()` on a lock remains, and a poisoned graph store must
not be reported as `NOT_FOUND` or as empty.

Panic policy (`panic = "abort"` in the release profile) is **decided, not deferred**:
`docs/bible/decisions/ADR-035-panic-and-poison-policy.md` keeps `abort` over `unwind`, on
two measured builds of `161f82e` (11 096 224 B/302 s against 12 657 792 B/336 s). The
contract above is unchanged — poison is a typed error — and recovery reopens ADR-035.

### 5.1 The session bus, closed (issue #30 H4, 2026-12-10)

The table above is the pre-refactor measurement, taken over the old
`infrastructure/mod.rs` and `application/mod.rs`. The session bus's acquisitions are
the first of that list to be eliminated, and they are eliminated as this section
demands rather than contained:

| Acquisition | Failure it now reports |
| --- | --- |
| `register`, `publish`, `remove`, `subscriber_count` | `AppError::PoisonedLock { lock }`, projected to `AppErrorIpc::Internal` so the IPC surface does not widen |
| `watch` | `WatchError::Poisoned { lock }`, mapped to `INTERNAL` / `internal` |
| `pull` and its `Condvar` reacquisition | `WatchPoll::Poisoned { lock }`, mapped to `INTERNAL` / `internal` |
| `Drop for SessionWatchHandle` | none: it skips the subscriber removal and does not panic |

The last row is the one decided non-panicking path in the workspace. `Drop` cannot
return an error and it runs while a panic may already be unwinding, so panicking
there would abort the process on top of the failure that caused the poison. Skipping
the removal leaves a subscriber nobody can poll again, which is the lesser defect and
is documented in the code.

Recovering the guard is not an alternative to any of these:
`unwrap_or_else(|error| error.into_inner())` is forbidden, because a poisoned bus is
state a panicking thread may have left half-written.

#### The criterion, and why a `grep` was not one

`grep -c 'lock().unwrap()' = 0` was the acceptance criterion, and it undercounts by
two on the tree it was written for: one acquisition and its unwrap sat on
consecutive lines, and the `Condvar` reacquisition reacquires the same mutex where no
line contains the pattern. A criterion that reports zero while two poisoning paths
remain certifies what it did not look at.

The rule is therefore enforced by `python3 scripts/check-locks.py`, which reads
tokens rather than lines: it reports an acquisition whose result is unwrapped even
when the two are on different lines (`L1`), a silent recovery of the same
acquisition (`L2`), and a `Condvar` wait whose result is unwrapped (`L3`). Its
behaviour tests, `scripts/check_locks_test.py`, pin both shapes the grep missed.

`RwLock` `read()`/`write()` acquisitions are the same defect class and are **not**
covered by that gate: they are the coordinator's own maps, they were not what H4
measured, and closing them is a separate edit. Saying so here is cheaper than a gate
whose summary implies coverage it does not have.

#### The coordinator's maps and the workspace registry, closed (issue #30, H4, T1)

The paragraph above recorded the `RwLock` shape as open and out of the gate's reach.
This change closed it, so the 0 below is a hand measurement and not a gate result.

| Measurement | Sites |
| --- | --- |
| Before | **23** acquisitions whose failure was a panic, all `.unwrap()`, all release-compiled: 18 in `architecture-infrastructure/src/indexing_coordinator.rs` and 5 in `architecture-application/src/application.rs` |
| After | **0** |

The 23 were re-counted from the tree rather than carried from §5's 22-row table, which
was measured over the pre-refactor `infrastructure/mod.rs` and `application/mod.rs`.
Sixteen of them sat in functions already returning `Result<_, _>`; the other seven were
getters returning `Option`, `Vec` or `bool`, which is why their signatures changed and
their callers — `architecture-transport-grpc`'s two services and the host's composition
tests — changed with them. The getters answer `Result<Option<_>, _>` rather than
`Option`, so "absent" and "unreadable" stay different answers.

What each acquisition now reports is the typed value the layer already owned:
`AppError::PoisonedLock { lock }` in the coordinator, naming `sessions`, `tokens` and
`extractions`, and `ApplicationError::Poisoned { lock }` in the registry (§3.1), naming
`workspaces`. No new infrastructure variant was added and the IPC projection did not
widen: `AppErrorIpc::Internal` and the `internal` code are the rows §3.1 and §5.1
already fixed.

The poison paths are pinned by tests declared **inside** the files that own the fields
(`indexing_coordinator.rs`, `application.rs`), because a `std::sync::RwLock` is poisoned
only by a thread that panics while holding the guard. No `pub(crate)` accessor and no
`#[cfg(test)]` method was added to a production type: an accessor that exists so a test
can inject a poison would let the rule be satisfied by adding code instead of by fixing
the acquisition.

One acquisition remains and is a case the rule allows: `HostServer::served` in
`apps/desktop/src-tauri/src/bootstrap.rs` matches the poison
(`Err(poisoned) => poisoned.into_inner().take()`) instead of unwrapping it. It is the
only site that locks that map, the guard is held for one `take()` on an `Option`, so no
half-written state can be observed, and it reports through `DrainOutcome` instead of a
panic. It is also outside the scanned surface, which the gate's docstring now states.

The second shape the gate declares out of scope — an acquisition bound to a variable
and unwrapped later — was checked the same way and holds **0** sites on the release
surface.

## 6. Verification

- Level A: every `DomainError` variant reachable through the repository contract
  has a test, including orphan batch rejection leaving the graph intact.
- Level B: one table-driven test mapping each `ApplicationError` to
  `(Status, code)`; one test asserting a poisoned store returns `internal` and not
  `not_found`.
- Level B: a test sending a request that triggers an `io::Error` and asserting the
  response contains no path, no RON text and no source chain.
- Level C: a grep gate forbidding `to_string()` of infrastructure errors at the
  transport boundary is *not* proposed (it is too weak); the table-driven mapping
  test is the enforceable gate.

## 7. Open items

- Variant names above are the F0.2 proposal; F2 fixes `DomainError`, F4 fixes
  `ApplicationError`. Names may change; the layer content rules may not.
- `ErrorDto` field set is fixed in F5 with the protobuf; a `details` map is not
  proposed until a consumer exists (no speculative abstractions).
