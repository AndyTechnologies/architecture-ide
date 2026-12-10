# poisoned-locks — a lock that panics stops being how poisoning surfaces

Issue: #30 (H4, option 1: full closure, contract included). Branch: `fix/poisoned-locks`.

## Specs

**S1.** A poisoned mutex in the session bus is a typed failure at every acquisition,
never a panic. The bus has seven: `register`, `publish`, `watch`, `remove`,
`subscriber_count`, `pull` and `Drop for SessionWatchHandle`. One more acquisition
shape sits beside them — the `Condvar` reacquisition inside the pull loop, which
reacquires the same mutex and reports the same poison. S5 is the one decided
exception among those seven.

**S2.** The typed failure is the one each layer already owns: inside
`architecture-infrastructure` it is `AppError::PoisonedLock { lock: &'static str }`,
projected to `AppErrorIpc::Internal` so the IPC surface does not widen; at the port
boundary it is `WatchError::Poisoned { lock }` and `WatchPoll::Poisoned { lock }`,
because the transport matches on those two values and cannot see an `AppError`.

**S3.** A poison is never reported as an absent resource and never as an empty one:
not `NOT_FOUND`, not an end of stream, not `0` subscribers. Every one of them maps to
`INTERNAL` with code `internal`, the row
`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §3.1 already fixes for `Poisoned`, and the lock's
name stays in the local log.

**S4.** Recovering the guard is not a fix. `unwrap_or_else(|error| error.into_inner())`
and `unwrap_or_default()` on a lock are forbidden: continuing past a poison means
continuing on state a panicking thread may have left half-written.

**S5.** `Drop for SessionWatchHandle` is the one decided non-panicking path. `Drop`
cannot return an error and runs while a panic may already be unwinding, so it skips
the subscriber removal and says so in the code and here.

**S6.** The gate is not a `grep`. `python3 scripts/check-locks.py` reads tokens, so it
finds an acquisition whose unwrap is on another line, and it finds a `Condvar` wait
whose result is unwrapped — the two shapes `grep -c 'lock().unwrap()' = 0` measured as
zero while both remained.

**S7.** The locking strategy, the critical sections and what each guard protects do not
change. What changes is how a poison surfaces.

**S8.** No new dependency, and the gate is stdlib-only like `scripts/check-docs.py`.

## Tasks

| ID | Spec | Route |
| --- | --- | --- |
| T1 | S6, S8 | `scripts/check-locks.py`, `scripts/check_locks_test.py` |
| T2 | S1, S2, S3 | `crates/architecture-infrastructure/src/session_bus.rs`, `crates/architecture-infrastructure/src/error.rs` |
| T3 | S1, S2, S3 | `crates/architecture-application/src/session_event.rs`, `crates/architecture-application/src/ports.rs` |
| T4 | S3 | `crates/architecture-transport-grpc/src/error_mapping.rs`, `crates/architecture-transport-grpc/src/services/indexing.rs` |
| T5 | S5 | the `Drop` implementation, quoted in `ERROR-BOUNDARIES.md` §5.1 |
| T6 | S1, S3 | the tests: the poisoned-lock behaviour test in the bus and the transport's table row |
| T7 | S1, S3 | `docs/rfc/f0.2/ERROR-BOUNDARIES.md` §3.1.1 and §5.1 |

## Log

L1. «Item H4 of issue #30, option 1: full closure, contract included.» The owner
authorised widening `WatchError`/`WatchPoll` and its gRPC mapping; the scope was the
six production `lock().unwrap()` the issue counted, and the two the count missed.

L2. The count was wrong in the issue's favour. `grep -c 'lock().unwrap()'` reported
six; measured over tokens there are **seven** acquisitions plus one `Condvar`
reacquisition: `subscriber_count` splits `.lock()` from `.unwrap()` across two lines,
and `Condvar::wait(state).unwrap()` in the pull loop reacquires the same mutex where
no line contains the pattern. Both are recorded as findings `L1` and `L3` before the
fix and as zero after it, in this order.

L3. Decided: the gate runs first and fails on the current tree (eight findings), then
the code changes. A gate written after the fix only proves that the fix happened to
have the shape the gate looks for.

L4. Decided: `AppError::PoisonedLock { lock }` carries a `&'static str` and not a
`String`. The name is a constant — it identifies the lock in a log and cannot smuggle
a path, a configuration value or client input into an error message.

L5. Decided: the `Condvar` reacquisition returns `WatchPoll::Poisoned` rather than
`Finished(...)`. A stream that ends because the state cannot be read would tell the
client the session ended, which is the report the error boundary forbids for a
poisoned store.

L6. Open, and recorded rather than hidden: the coordinator's `RwLock`
`read()`/`write()` acquisitions are still unwrapped. Same defect class, different
mechanism, outside what H4 measured; the gate says so in its own docstring rather
than implying coverage it does not have.
